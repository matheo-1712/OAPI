//! Data of the yearly retrospective card.

use super::cobblemon_actions::{in_party, type_name};
use crate::models::cobblemon::{CobblemonStats, StoredPokemon};
use crate::models::discord_activity::VoiceCompanion;
use crate::models::retrospective::{
    CobblemonYear, Connections, GangMember, GuessYear, MinecraftTotals, RetrospectiveExtras,
    ScreenshotPick, ScreenshotYear, SilhouetteYear, StoredConnection, StoredGuess, StoredScore,
    StoredScreenshot, StoredSilhouette,
};
use crate::models::{ImageResponse, MinecraftStats};
use crate::services::discord_activity::aggregate_year;
use crate::services::image_service::valid_uuid;
use crate::services::minecraft_names::{is_armor, item_name, mob_name};
use crate::services::mini_games::{guess_year, silhouette_year};
use crate::services::retrospective_card::{YEAR, generate_retrospective_card};
use crate::services::trainer_card::PARTY_SIZE;
use crate::utils::constants::{
    COBBLEMON_POKEMON_COLLECTION, COBBLEMON_STATS_COLLECTION, DISCORD_USERS_COLLECTION,
    MINECRAFT_PLAYERS_COLLECTION, MINECRAFT_SERVERS_COLLECTION, MINECRAFT_STATS_COLLECTION,
    PLAYER_CONNECTIONS_COLLECTION, PLAYER_SCREENSHOTS_COLLECTION, POKEDEVINER_STATS_COLLECTION,
    POKESILHOUETTE_GAMES_COLLECTION, POKESILHOUETTE_SCORES_COLLECTION,
};
use crate::utils::pocketbase::{PocketbaseClient, quote};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Year in review of a member, or `None` when nothing of theirs is dated from that year.
pub async fn get_retrospective_action(id: &str) -> Result<Option<ImageResponse>, String> {
    let snapshot = super::discord_actions::member_snapshot(id).await?;
    let user = snapshot.user.as_ref().ok_or("Missing Discord profile")?;
    let activity = aggregate_year(&user.stats, YEAR)?;
    let extras =
        tokio::time::timeout(std::time::Duration::from_secs(15), async {
            let mut pb = PocketbaseClient::new();
            pb.login().await?;
            let players = linked_players(&pb, &user.id, &user.discord_id).await?;
            let (gang, (guess, silhouette), connections, minecraft, cobblemon, screenshots) =
                tokio::try_join!(
                    gang(&pb, &activity.voice_companions),
                    games(&pb, &user.id, YEAR),
                    connections(&pb, &players, YEAR),
                    minecraft(&pb, &players),
                    cobblemon(&pb, &players, YEAR),
                    pick_screenshots(&pb, &user.id, YEAR)
                )?;
            Ok::<_, String>(RetrospectiveExtras {
                gang,
                guess,
                silhouette,
                connections,
                minecraft,
                cobblemon,
                screenshots,
            })
        })
        .await
        .map_err(|_| "Retrospective timeout")??;
    if activity.active_days == 0 && extras.is_empty() {
        return Ok(None);
    }
    generate_retrospective_card(user, activity, extras)
        .await
        .map(Some)
}

/// PocketBase filter keeping the dates of `field` that belong to `year` (UTC).
fn during(field: &str, year: i32) -> String {
    format!(
        "{field} >= '{year}-01-01 00:00:00.000Z' && {field} < '{}-01-01 00:00:00.000Z'",
        year + 1
    )
}

/// Display name and avatar of the members most often met in voice.
async fn gang(
    pb: &PocketbaseClient,
    companions: &[VoiceCompanion],
) -> Result<Vec<GangMember>, String> {
    if companions.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<_> = companions
        .iter()
        .map(|companion| format!("discord_id = {}", quote(&companion.id)))
        .collect();
    let users: Vec<serde_json::Value> = pb
        .list_bounded_records(DISCORD_USERS_COLLECTION, &ids.join(" || "))
        .await?;
    Ok(companions
        .iter()
        .map(|companion| {
            let user = users
                .iter()
                .find(|user| user["discord_id"] == companion.id.as_str());
            let text = |field: &str| {
                user.and_then(|user| user[field].as_str())
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            };
            GangMember {
                // A member who left keeps the name recorded with the voice time.
                name: text("username").unwrap_or_else(|| companion.username.clone()),
                avatar_url: text("avatar_url"),
                days: companion.records_together,
            }
        })
        .collect())
}

/// PokéDeviner and PokéSilhouette results of a member.
async fn games(
    pb: &PocketbaseClient,
    user: &str,
    year: i32,
) -> Result<(GuessYear, SilhouetteYear), String> {
    let member = quote(user);
    let guesses = format!("discord_user = {member} && {}", during("created", year));
    let hosted = format!("host = {member} && {}", during("started_at", year));
    // Scores have no date of their own: the one of their game applies.
    let scores = format!(
        "discord_user = {member} && {}",
        during("game.started_at", year)
    );
    let (guesses, hosted, scores) = tokio::try_join!(
        pb.list_bounded_records::<StoredGuess>(POKEDEVINER_STATS_COLLECTION, &guesses),
        pb.list_bounded_records::<StoredSilhouette>(POKESILHOUETTE_GAMES_COLLECTION, &hosted),
        pb.list_bounded_records::<StoredScore>(POKESILHOUETTE_SCORES_COLLECTION, &scores),
    )?;
    let mut silhouette = silhouette_year(&hosted, &scores);
    if let Some((game, time)) = silhouette.best.take() {
        let filter = format!("id = {}", quote(&game));
        let game: Option<StoredSilhouette> = pb
            .first_record(POKESILHOUETTE_GAMES_COLLECTION, &filter)
            .await?;
        let name = game.and_then(|game| game.pokemon_name).unwrap_or_default();
        silhouette.best = Some((name, time));
    }
    Ok((guess_year(&guesses), silhouette))
}

/// Player linked to the member: record ID, and UUID of a Minecraft account.
struct LinkedPlayer {
    id: String,
    uuid: Option<String>,
}

async fn linked_players(
    pb: &PocketbaseClient,
    user: &str,
    discord_id: &str,
) -> Result<Vec<LinkedPlayer>, String> {
    // Accept a Discord snowflake or the related PocketBase user record ID.
    let filter = format!(
        "discord_user = {} || discord_user = {}",
        quote(discord_id),
        quote(user)
    );
    let players: Vec<serde_json::Value> = pb
        .list_bounded_records(MINECRAFT_PLAYERS_COLLECTION, &filter)
        .await?;
    Ok(players
        .iter()
        .filter_map(|player| {
            Some(LinkedPlayer {
                id: player["id"].as_str()?.to_owned(),
                // The collection also holds Steam players.
                uuid: player["account_id"]
                    .as_str()
                    .filter(|id| valid_uuid(id))
                    .map(str::to_owned),
            })
        })
        .collect())
}

/// Filter keeping the rows of the linked Minecraft accounts, or `None` without any.
fn minecraft_owners(players: &[LinkedPlayer]) -> Option<String> {
    let owners: Vec<_> = players
        .iter()
        .filter(|player| player.uuid.is_some())
        .map(|player| format!("player = {}", quote(&player.id)))
        .collect();
    (!owners.is_empty()).then(|| format!("({})", owners.join(" || ")))
}

/// Counters of the linked accounts, all worlds together and since each of them opened.
async fn minecraft(
    pb: &PocketbaseClient,
    players: &[LinkedPlayer],
) -> Result<Option<MinecraftTotals>, String> {
    // Older rows are linked by record ID, the others by UUID.
    let owners: Vec<_> = players
        .iter()
        .filter_map(|player| Some([player.id.as_str(), player.uuid.as_deref()?]))
        .flatten()
        .map(|id| format!("account_id = {}", quote(id)))
        .collect();
    if owners.is_empty() {
        return Ok(None);
    }
    let mut worlds: Vec<MinecraftStats> = pb
        .list_bounded_records(MINECRAFT_STATS_COLLECTION, &owners.join(" || "))
        .await?;
    worlds.retain(|world| world.playtime > 0);
    if worlds.is_empty() {
        return Ok(None);
    }
    worlds.sort_by_key(|world| std::cmp::Reverse(world.playtime));
    let ids: Vec<_> = worlds
        .iter()
        .map(|world| format!("id = {}", quote(&world.server)))
        .collect();
    let servers: Vec<serde_json::Value> = pb
        .list_bounded_records(MINECRAFT_SERVERS_COLLECTION, &ids.join(" || "))
        .await?;
    let mut names: Vec<String> = Vec::new();
    for world in &worlds {
        let server = servers.iter().find(|s| s["id"] == world.server.as_str());
        // Two linked accounts may have played in the same world.
        if let Some(name) = server.and_then(|server| server["name"].as_str())
            && !names.iter().any(|known| known == name)
        {
            names.push(name.to_owned());
        }
    }
    let total = |count: fn(&MinecraftStats) -> i64| -> i64 { worlds.iter().map(count).sum() };
    let centimetres: f64 = worlds.iter().map(|world| world.total_distance).sum();
    Ok(Some(MinecraftTotals {
        worlds: names,
        // Minecraft counts playtime in ticks, 20 per second.
        playtime_seconds: total(|stats| stats.playtime) / 20,
        blocks_mined: total(|stats| stats.blocks_mined),
        blocks_placed: total(|stats| stats.blocks_placed),
        mob_kills: total(|stats| stats.mob_kills),
        deaths: total(|stats| stats.deaths),
        distance_km: (centimetres / 100_000.0).round() as i64,
        top_mob: most_counted(&worlds, |world| &world.mobs_killed, |_| true)
            .map(|(id, count)| (mob_name(id), count)),
        top_crafted: most_counted(
            &worlds,
            |world| &world.items_crafted,
            |id| id != "minecraft:air",
        )
        .map(|(id, count)| (item_name(id), count)),
        top_tool: most_counted(&worlds, |world| &world.items_broken, |id| !is_armor(id))
            .map(|(id, count)| (item_name(id), count)),
    }))
}

/// Identifier with the highest count of a `{"minecraft:zombie": 3}` counter, all worlds
/// together. The first identifier wins a tie.
fn most_counted(
    worlds: &[MinecraftStats],
    counter: fn(&MinecraftStats) -> &serde_json::Value,
    kept: fn(&str) -> bool,
) -> Option<(&str, i64)> {
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    for (id, count) in worlds
        .iter()
        .filter_map(|w| counter(w).as_object())
        .flatten()
    {
        let total = counts.entry(id).or_default();
        *total = total.saturating_add(count.as_i64().unwrap_or_default());
    }
    counts
        .into_iter()
        .filter(|(id, count)| *count > 0 && kept(id))
        .min_by_key(|(_, count)| std::cmp::Reverse(*count))
}

/// Record of `cobblemon_stats` with its player, whose party is read next.
#[derive(serde::Deserialize)]
struct PlayerWorld {
    player: String,
    #[serde(flatten)]
    stats: CobblemonStats,
}

/// Cobblemon progress of the linked accounts, in the worlds first recorded during `year`.
/// The counters are running totals: a world started another year cannot be split.
async fn cobblemon(
    pb: &PocketbaseClient,
    players: &[LinkedPlayer],
    year: i32,
) -> Result<Option<CobblemonYear>, String> {
    let Some(owners) = minecraft_owners(players) else {
        return Ok(None);
    };
    let filter = format!("{owners} && {}", during("created", year));
    let worlds: Vec<PlayerWorld> = pb
        .list_bounded_records(COBBLEMON_STATS_COLLECTION, &filter)
        .await?;
    let main = worlds
        .iter()
        .filter(|world| world.stats.captures > 0 || world.stats.battles_won > 0)
        .max_by_key(|world| world.stats.captures);
    let Some(main) = main else {
        return Ok(None);
    };
    let party = format!(
        "player = {} && server = {} && location = 'party'",
        quote(&main.player),
        quote(&main.stats.server)
    );
    let (pokemon, world) = tokio::try_join!(
        pb.list_bounded_records::<StoredPokemon>(COBBLEMON_POKEMON_COLLECTION, &party),
        server_name(pb, &main.stats.server)
    )?;
    let total = |count: fn(&CobblemonStats) -> i64| -> i64 {
        worlds.iter().map(|world| count(&world.stats)).sum()
    };
    let mut types: BTreeMap<&str, i64> = BTreeMap::new();
    for (id, count) in worlds
        .iter()
        .flat_map(|w| w.stats.captures_by_type.iter().flatten())
    {
        *types.entry(id).or_default() += count;
    }
    Ok(Some(CobblemonYear {
        world: world.unwrap_or_default(),
        captures: total(|stats| stats.captures),
        shiny_captures: total(|stats| stats.shiny_captures),
        battles_won: total(|stats| stats.battles_won),
        evolutions: total(|stats| stats.evolutions),
        trades: total(|stats| stats.trades),
        pokedex_caught: worlds
            .iter()
            .map(|world| world.stats.pokedex_caught)
            .max()
            .unwrap_or_default(),
        // The first identifier wins a tie.
        favorite_type: types
            .into_iter()
            .filter(|(_, count)| *count > 0)
            .min_by_key(|(_, count)| std::cmp::Reverse(*count))
            .map(|(id, count)| (type_name(id).to_owned(), count)),
        battles_won_wild: total(|stats| stats.battles_won_wild),
        battles_won_pvp: total(|stats| stats.battles_won_pvp),
        party: if pokemon.is_empty() {
            Vec::new()
        } else {
            (1..=PARTY_SIZE as i64)
                .map(|slot| pokemon.iter().find(|p| in_party(p) && p.slot == slot))
                .map(Option::<&StoredPokemon>::cloned)
                .collect()
        },
    }))
}

/// Connections of the linked Minecraft accounts, or `None` when there is no such account.
async fn connections(
    pb: &PocketbaseClient,
    players: &[LinkedPlayer],
    year: i32,
) -> Result<Option<Connections>, String> {
    let Some(owners) = minecraft_owners(players) else {
        return Ok(None);
    };
    let filter = format!("{owners} && {}", during("logged_at", year));
    let logs: Vec<StoredConnection> = pb
        .list_bounded_records(PLAYER_CONNECTIONS_COLLECTION, &filter)
        .await?;
    let mut servers: BTreeMap<&str, usize> = BTreeMap::new();
    for log in logs.iter().filter(|log| !log.server.is_empty()) {
        *servers.entry(&log.server).or_default() += 1;
    }
    let days: HashSet<_> = logs
        .iter()
        .filter_map(|log| log.logged_at.get(..10))
        .collect();
    let visited = servers.len();
    // The lowest ID wins a tie.
    let favorite = servers
        .into_iter()
        .min_by_key(|(_, count)| std::cmp::Reverse(*count));
    let favorite = match favorite {
        Some((server, _)) => server_name(pb, server).await?,
        None => None,
    };
    Ok(Some(Connections {
        count: logs.len(),
        days: days.len(),
        servers: visited,
        favorite,
    }))
}

async fn server_name(pb: &PocketbaseClient, id: &str) -> Result<Option<String>, String> {
    let server: Option<serde_json::Value> = pb
        .first_record(MINECRAFT_SERVERS_COLLECTION, &format!("id = {}", quote(id)))
        .await?;
    Ok(server.and_then(|server| server["name"].as_str().map(str::to_owned)))
}

fn file_url(collection: &str, record: &str, file: &str) -> String {
    let base = &crate::config::Config::global().auth.pb_url;
    format!(
        "{}/api/files/{collection}/{record}/{file}",
        base.trim_end_matches('/')
    )
}

/// Screenshots shown on a card.
const SCREENSHOTS_SHOWN: usize = 3;

/// Counts the screenshots a member posted during `year` and draws a few of them at random.
async fn pick_screenshots(
    pb: &PocketbaseClient,
    user: &str,
    year: i32,
) -> Result<Option<ScreenshotYear>, String> {
    use rand::seq::SliceRandom;
    let filter = format!(
        "discord_users = {} && {}",
        quote(user),
        during("created_at", year)
    );
    let mut screenshots: Vec<StoredScreenshot> = pb
        .list_bounded_records(PLAYER_SCREENSHOTS_COLLECTION, &filter)
        .await?;
    // A record without its file is not a posted screenshot.
    screenshots.retain(|stored| !stored.screenshot.is_empty());
    if screenshots.is_empty() {
        return Ok(None);
    }
    let picked: Vec<_> = screenshots
        .choose_multiple(&mut rand::thread_rng(), SCREENSHOTS_SHOWN)
        .collect();
    let mut picks = Vec::new();
    for shot in picked {
        let server = if shot.server.is_empty() {
            None
        } else {
            server_name(pb, &shot.server).await?
        };
        let collection = if shot.collection_id.is_empty() {
            PLAYER_SCREENSHOTS_COLLECTION
        } else {
            &shot.collection_id
        };
        picks.push(ScreenshotPick {
            url: file_url(collection, &shot.id, &shot.screenshot),
            name: shot.name.clone(),
            server: server.unwrap_or_default(),
            date: shot.created_at.clone(),
        });
    }
    Ok(Some(ScreenshotYear {
        count: screenshots.len(),
        picks,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{Matcher, Server};
    use serde_json::json;

    async fn respond(
        server: &mut Server,
        collection: &str,
        filter: &str,
        items: serde_json::Value,
    ) {
        let count = items.as_array().unwrap().len();
        server
            .mock(
                "GET",
                format!("/api/collections/{collection}/records").as_str(),
            )
            .match_query(Matcher::UrlEncoded("filter".into(), filter.into()))
            .with_body(
                json!({"page":1,"perPage":500,"totalPages":1,"totalItems":count,"items":items})
                    .to_string(),
            )
            .create_async()
            .await;
    }

    #[tokio::test]
    async fn screenshots_of_the_member_and_year_are_picked_and_counted() {
        crate::config::init();
        let mut server = Server::new_async().await;
        let filter = |user: &str| {
            format!(
                "discord_users = '{user}' && created_at >= '2026-01-01 00:00:00.000Z' && created_at < '2027-01-01 00:00:00.000Z'"
            )
        };
        let shot = |id: &str, file: &str| {
            json!({"id":id,"collectionId":"col","name":"Base","server":"s1",
                "screenshot":file,"created_at":"2026-06-14 10:00:00.000Z"})
        };
        let rows = json!([
            shot("a", "a.png"),
            shot("b", "b.png"),
            shot("c", ""),
            shot("d", "d.png"),
            shot("e", "e.png")
        ]);
        respond(&mut server, "player_screenshots", &filter("user"), rows).await;
        respond(
            &mut server,
            "player_screenshots",
            &filter("nobody"),
            json!([]),
        )
        .await;
        respond(
            &mut server,
            "servers",
            "id = 's1'",
            json!([{"id":"s1","name":"La Vanilla"}]),
        )
        .await;
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        let picked = pick_screenshots(&pb, "user", 2026).await.unwrap().unwrap();
        assert_eq!((picked.count, picked.picks.len()), (4, 3));
        let mut urls: Vec<_> = picked.picks.iter().map(|pick| pick.url.as_str()).collect();
        urls.sort_unstable();
        urls.dedup();
        assert_eq!(urls.len(), 3);
        for pick in &picked.picks {
            assert_eq!(pick.server, "La Vanilla");
            assert!(
                ["a", "b", "d", "e"]
                    .iter()
                    .any(|id| { pick.url.ends_with(&format!("/api/files/col/{id}/{id}.png")) })
            );
        }
        assert!(
            pick_screenshots(&pb, "nobody", 2026)
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn connections_follow_the_linked_accounts() {
        crate::config::init();
        let mut server = Server::new_async().await;
        let year = |field: &str| {
            format!("{field} >= '2026-01-01 00:00:00.000Z' && {field} < '2027-01-01 00:00:00.000Z'")
        };
        respond(
            &mut server,
            "players",
            "discord_user = '123' || discord_user = 'user'",
            json!([
                {"id":"java","account_id":"123456781234123412341234567890ab"},
                {"id":"steam","account_id":"76561198000000000"}
            ]),
        )
        .await;
        // Only the Minecraft account counts.
        respond(
            &mut server,
            "player_connections_logs",
            &format!("(player = 'java') && {}", year("logged_at")),
            json!([
                {"server":"s1","logged_at":"2026-06-01 10:00:00.000Z"},
                {"server":"s2","logged_at":"2026-06-01 18:00:00.000Z"},
                {"server":"s2","logged_at":"2026-06-02 10:00:00.000Z"},
                {"server":""}
            ]),
        )
        .await;
        respond(
            &mut server,
            "servers",
            "id = 's2'",
            json!([{"id":"s2","name":"Cobblemon"}]),
        )
        .await;
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        let players = linked_players(&pb, "user", "123").await.unwrap();
        let log = connections(&pb, &players, 2026).await.unwrap().unwrap();
        assert_eq!((log.count, log.favorite.as_deref()), (4, Some("Cobblemon")));
        assert_eq!((log.days, log.servers), (2, 2));
        // Without a Minecraft account there is nothing to show, not even a zero.
        let steam = &players[1..];
        assert!(connections(&pb, steam, 2026).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn the_gang_keeps_its_order_and_the_members_who_left() {
        let mut server = Server::new_async().await;
        respond(
            &mut server,
            "discord_users",
            "discord_id = '2' || discord_id = '1'",
            json!([{"id":"a","discord_id":"1","username":"Castor","avatar_url":"https://cdn.discordapp.com/a.png"}]),
        )
        .await;
        let companion = |id: &str, days| VoiceCompanion {
            id: id.into(),
            username: format!("tag{id}"),
            records_together: days,
        };
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        let members = gang(&pb, &[companion("2", 9), companion("1", 4)])
            .await
            .unwrap();
        let names: Vec<_> = members.iter().map(|m| (m.name.as_str(), m.days)).collect();
        assert_eq!(names, [("tag2", 9), ("Castor", 4)]);
        assert!(members[0].avatar_url.is_none() && members[1].avatar_url.is_some());
        assert!(gang(&pb, &[]).await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn minecraft_adds_every_world_up_the_most_played_first() {
        let mut server = Server::new_async().await;
        let world = |server: &str, playtime: i64| {
            json!({"id":server,"server":server,"account_id":"uuid",
                "playtime":playtime,"deaths":2,"mob_kills":30,"player_kills":0,"blocks_mined":500,
                "blocks_placed":400,"total_distance":150_000,"distance_walked":0,
                "distance_elytra":0,"distance_fligth":0,"items_crafted":null,
                "mobs_killed":{"minecraft:zombie":4,"minecraft:cow":playtime / 14_400},
                "items_broken":{"minecraft:iron_boots":9,"minecraft:stone_pickaxe":2}})
        };
        respond(
            &mut server,
            "players_stats",
            "account_id = 'java' || account_id = 'uuid'",
            json!([
                world("short", 1_200),
                world("long", 72_000),
                world("unplayed", 0)
            ]),
        )
        .await;
        respond(
            &mut server,
            "servers",
            "id = 'long' || id = 'short'",
            json!([{"id":"short","name":"Minecolonies"},{"id":"long","name":"La Vanilla"}]),
        )
        .await;
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        let player = |uuid: Option<&str>| LinkedPlayer {
            id: "java".into(),
            uuid: uuid.map(str::to_owned),
        };
        let players = [player(Some("uuid"))];
        let total = minecraft(&pb, &players).await.unwrap().unwrap();
        assert_eq!(total.worlds, ["La Vanilla", "Minecolonies"]);
        assert_eq!(total.playtime_seconds, 3_660);
        assert_eq!((total.blocks_mined, total.deaths), (1_000, 4));
        assert_eq!(total.distance_km, 3);
        // 8 zombies in two worlds, more than the 5 cows of a single one.
        assert_eq!(total.top_mob, Some(("zombie".into(), 8)));
        assert_eq!(total.top_crafted, None);
        assert_eq!(total.top_tool, Some(("pioche en pierre".into(), 4)));
        assert!(minecraft(&pb, &[player(None)]).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn cobblemon_adds_the_worlds_up_and_shows_the_party_of_the_main_one() {
        let mut server = Server::new_async().await;
        let year = "created >= '2026-01-01 00:00:00.000Z' && created < '2027-01-01 00:00:00.000Z'";
        let world = |player: &str, server: &str, captures: i64, types: serde_json::Value| {
            json!({"player":player,"server":server,"captures":captures,"shiny_captures":2,
                "battles_won":30,"battles_won_wild":25,"battles_won_pvp":5,"evolutions":4,
                "trades":1,"pokedex_caught":captures / 2,"captures_by_type":types})
        };
        respond(
            &mut server,
            "cobblemon_stats",
            &format!("(player = 'a' || player = 'b') && {year}"),
            json!([
                world("a", "s1", 40, json!({"water":12,"fire":20})),
                world("b", "s2", 100, json!({"water":30,"fire":10})),
            ]),
        )
        .await;
        respond(
            &mut server,
            "cobblemon_stats",
            &format!("(player = 'idle') && {year}"),
            json!([{"player":"idle","server":"s1","captures_by_type":null}]),
        )
        .await;
        respond(
            &mut server,
            "cobblemon_pokemon",
            "player = 'b' && server = 's2' && location = 'party'",
            json!([
                {"pokemon_uuid":"2","species":"cobblemon:luxray","location":"party","slot":3},
                {"pokemon_uuid":"1","species":"cobblemon:samurott","location":"party","slot":1}
            ]),
        )
        .await;
        respond(
            &mut server,
            "servers",
            "id = 's2'",
            json!([{"id":"s2","name":"Loutre Monde"}]),
        )
        .await;
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        let player = |id: &str, minecraft: bool| LinkedPlayer {
            id: id.into(),
            uuid: minecraft.then(|| "uuid".into()),
        };
        let players = [player("a", true), player("b", true), player("steam", false)];
        let total = cobblemon(&pb, &players, 2026).await.unwrap().unwrap();
        assert_eq!(total.world, "Loutre Monde");
        assert_eq!((total.captures, total.shiny_captures), (140, 4));
        assert_eq!((total.battles_won, total.pokedex_caught), (60, 50));
        assert_eq!(total.favorite_type, Some(("Eau".into(), 42)));
        let party: Vec<_> = total
            .party
            .iter()
            .map(|place| place.as_ref().map(|pokemon| pokemon.pokemon_uuid.as_str()))
            .collect();
        assert_eq!(party, [Some("1"), None, Some("2"), None, None, None]);
        // Neither an account that never played nor a Steam player gets a panel.
        for alone in [player("idle", true), player("steam", false)] {
            assert!(cobblemon(&pb, &[alone], 2026).await.unwrap().is_none());
        }
    }

    #[tokio::test]
    async fn games_are_read_for_the_year_and_name_the_fastest_silhouette() {
        let mut server = Server::new_async().await;
        let year = |field: &str| {
            format!("{field} >= '2026-01-01 00:00:00.000Z' && {field} < '2027-01-01 00:00:00.000Z'")
        };
        respond(
            &mut server,
            "pokedeviner_stats",
            &format!("discord_user = 'user' && {}", year("created")),
            json!([{"success_at":"2026-03-01 10:00:00.000Z","nb_try":3,"pokemon_name":"Luxray"}]),
        )
        .await;
        respond(
            &mut server,
            "pokesilhouette_games",
            &format!("host = 'user' && {}", year("started_at")),
            json!([{"pokemon_name":"Pikachu","found":true}]),
        )
        .await;
        // Scores have no date of their own: the one of their game applies.
        respond(
            &mut server,
            "pokesilhouette_scores",
            &format!("discord_user = 'user' && {}", year("game.started_at")),
            json!([{"game":"g1","rank":1,"elapsed_ms":1800}]),
        )
        .await;
        respond(
            &mut server,
            "pokesilhouette_games",
            "id = 'g1'",
            json!([{"pokemon_name":"Moustillon","found":true}]),
        )
        .await;
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        let (guess, silhouette) = games(&pb, "user", 2026).await.unwrap();
        assert_eq!(guess.best, Some(("Luxray".into(), 3)));
        assert_eq!(silhouette.hosted, 1);
        assert_eq!(silhouette.best, Some(("Moustillon".into(), 1800.0)));
    }
}
