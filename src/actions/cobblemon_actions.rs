//! Actions related to Cobblemon data.

use crate::models::cobblemon::{
    CobblemonStats, StoredPokemon, Trainer, TrainerCardChoice, TrainerCardOptions, TrainerPokemon,
    TrainerStat,
};
use crate::models::{ImageResponse, MinecraftPlayer, MinecraftStats};
use crate::services::image_service::latest_card;
use crate::services::trainer_card::{self, MAX_STATS, PARTY_SIZE};
use crate::utils::constants::{
    COBBLEMON_POKEMON_COLLECTION, COBBLEMON_STATS_COLLECTION, MINECRAFT_PLAYERS_COLLECTION,
    MINECRAFT_SERVERS_COLLECTION, MINECRAFT_STATS_COLLECTION,
};
use crate::utils::formatters::{format_minecraft_playtime, format_number};
use crate::utils::paths;
use crate::utils::pocketbase::{PocketbaseClient, quote};
use serde_json::Value;
use std::collections::HashSet;

const DEFAULT_STATS: [&str; MAX_STATS] =
    ["pokedex", "captures", "battles_won", "playtime", "world"];

#[derive(Debug, PartialEq)]
pub enum TrainerCardError {
    /// The player never played Cobblemon.
    NoData,
    /// The requested choice cannot be drawn.
    InvalidChoice(&'static str),
    Unavailable(String),
}

impl From<String> for TrainerCardError {
    fn from(error: String) -> Self {
        Self::Unavailable(error)
    }
}

/// A player's latest Cobblemon world.
#[derive(Debug)]
struct Profile {
    uuid: String,
    name: String,
    skin_url: String,
    stats: Vec<TrainerStat>,
    /// Party first, then the PC in box order.
    pokemon: Vec<StoredPokemon>,
}

/// Generates the trainer card of a player. Without a new choice, the saved one is used.
pub async fn generate(
    uuid: &str,
    choice: Option<TrainerCardChoice>,
) -> Result<ImageResponse, TrainerCardError> {
    let profile = load_profile(uuid).await?;
    let trainer = match &choice {
        Some(choice) => {
            check_choice(&profile, choice)?;
            compose(&profile, choice)
        }
        None => compose(&profile, &trainer_card::read_choice(&profile.uuid).await),
    };
    let card = trainer_card::generate_trainer_card(trainer).await?;
    if let Some(choice) = choice {
        trainer_card::save_choice(&profile.uuid, &choice).await?;
    }
    Ok(card)
}

/// Everything the composition page needs, without generating a card.
pub async fn options(uuid: &str) -> Result<TrainerCardOptions, TrainerCardError> {
    let profile = load_profile(uuid).await?;
    let saved = trainer_card::read_choice(&profile.uuid).await;
    // What would be drawn now: Pokémon released since the last card leave an empty place.
    let trainer = compose(&profile, &saved);
    let choice = TrainerCardChoice {
        party: saved.party.as_ref().map(|_| {
            let ids = trainer.party.iter();
            ids.map(|place| place.as_ref().map(|pokemon| pokemon.pokemon_uuid.clone()))
                .collect()
        }),
        stats: Some(trainer.stats.iter().map(|stat| stat.key.clone()).collect()),
        color: Some(trainer.color.clone()),
    };
    Ok(TrainerCardOptions {
        number: trainer_card::trainer_number(&profile.uuid),
        skin: trainer_card::skin_data_url(&trainer).await,
        max_stats: MAX_STATS,
        colors: trainer_card::colors(),
        pokemon: profile.pokemon.iter().map(describe).collect(),
        choice,
        card: latest_card(paths::TRAINER_CARD_DIR, &profile.uuid).await,
        name: profile.name,
        stats: profile.stats,
    })
}

fn describe(pokemon: &StoredPokemon) -> TrainerPokemon {
    TrainerPokemon {
        id: pokemon.pokemon_uuid.clone(),
        name: trainer_card::display_name(pokemon),
        species: trainer_card::species_name(pokemon),
        level: pokemon.level,
        gender: pokemon.gender.clone(),
        is_shiny: pokemon.is_shiny,
        party_slot: in_party(pokemon).then_some(pokemon.slot),
        sprites: trainer_card::sprite_urls(pokemon),
    }
}

pub(super) fn in_party(pokemon: &StoredPokemon) -> bool {
    pokemon.location == "party" && (1..=PARTY_SIZE as i64).contains(&pokemon.slot)
}

/// Rejects a new choice naming something the player does not have.
fn check_choice(profile: &Profile, choice: &TrainerCardChoice) -> Result<(), TrainerCardError> {
    use TrainerCardError::InvalidChoice;
    if let Some(party) = &choice.party {
        if party.len() > PARTY_SIZE {
            return Err(InvalidChoice("Six Pokémon au maximum."));
        }
        let mut seen = HashSet::new();
        for id in party.iter().flatten() {
            if !seen.insert(id) {
                return Err(InvalidChoice("Un Pokémon est présent deux fois."));
            }
            if !profile.pokemon.iter().any(|p| &p.pokemon_uuid == id) {
                return Err(InvalidChoice("Ce Pokémon n’appartient pas au joueur."));
            }
        }
    }
    if let Some(stats) = &choice.stats {
        if stats.len() > MAX_STATS {
            return Err(InvalidChoice("Cinq statistiques au maximum."));
        }
        let mut seen = HashSet::new();
        for key in stats {
            if !seen.insert(key) || !profile.stats.iter().any(|stat| &stat.key == key) {
                return Err(InvalidChoice("Statistique inconnue ou répétée."));
            }
        }
    }
    if let Some(color) = &choice.color
        && !trainer_card::is_color(color)
    {
        return Err(InvalidChoice("Couleur inconnue."));
    }
    Ok(())
}

/// Applies a choice, ignoring what no longer exists (a Pokémon released since, for example).
fn compose(profile: &Profile, choice: &TrainerCardChoice) -> Trainer {
    let party = match &choice.party {
        Some(ids) => ids
            .iter()
            .take(PARTY_SIZE)
            .map(|id| {
                let id = id.as_ref()?;
                let mut pokemon = profile.pokemon.iter();
                pokemon.find(|p| &p.pokemon_uuid == id).cloned()
            })
            .collect(),
        None => (1..=PARTY_SIZE as i64)
            .map(|slot| {
                let mut pokemon = profile.pokemon.iter();
                pokemon.find(|p| in_party(p) && p.slot == slot).cloned()
            })
            .collect(),
    };
    let keys = match &choice.stats {
        Some(keys) => keys.iter().map(String::as_str).take(MAX_STATS).collect(),
        None => DEFAULT_STATS.to_vec(),
    };
    Trainer {
        uuid: profile.uuid.clone(),
        name: profile.name.clone(),
        skin_url: profile.skin_url.clone(),
        color: choice
            .color
            .clone()
            .filter(|color| trainer_card::is_color(color))
            .unwrap_or_else(trainer_card::default_color),
        stats: keys
            .into_iter()
            .filter_map(|key| profile.stats.iter().find(|stat| stat.key == key).cloned())
            .collect(),
        party,
    }
}

/// French name of a type identifier.
pub(super) fn type_name(id: &str) -> &str {
    match id {
        "normal" => "Normal",
        "fire" => "Feu",
        "water" => "Eau",
        "grass" => "Plante",
        "electric" => "Électrik",
        "ice" => "Glace",
        "fighting" => "Combat",
        "poison" => "Poison",
        "ground" => "Sol",
        "flying" => "Vol",
        "psychic" => "Psy",
        "bug" => "Insecte",
        "rock" => "Roche",
        "ghost" => "Spectre",
        "dragon" => "Dragon",
        "dark" => "Ténèbres",
        "steel" => "Acier",
        "fairy" => "Fée",
        other => other,
    }
}

/// Every statistic a card can show, in the order of the composition page.
fn printable_stats(
    stats: &CobblemonStats,
    world: &str,
    playtime_seconds: i64,
    deaths: i64,
) -> Vec<TrainerStat> {
    let captures = match stats.shiny_captures {
        0 => format_number(stats.captures),
        shiny => format!(
            "{}, dont {} shiny",
            format_number(stats.captures),
            format_number(shiny)
        ),
    };
    let pokedex = format!(
        "{} capturés, {} vus",
        format_number(stats.pokedex_caught),
        format_number(stats.pokedex_seen)
    );
    let favorite = stats
        .captures_by_type
        .iter()
        .flatten()
        .filter(|(_, count)| **count > 0)
        // The first name wins a tie, so the value never changes without a new capture.
        .max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0)));
    let mut rows = vec![
        ("pokedex", "Pokédex", pokedex),
        ("captures", "Captures", captures),
        (
            "shiny_captures",
            "Shiny capturés",
            format_number(stats.shiny_captures),
        ),
        (
            "alpha_captures",
            "Alphas capturés",
            format_number(stats.alpha_captures),
        ),
    ];
    if let Some((id, count)) = favorite {
        let value = format!("{} ({})", type_name(id), format_number(*count));
        rows.push(("favorite_type", "Type le plus capturé", value));
    }
    rows.extend([
        (
            "battles_won",
            "Combats gagnés",
            format_number(stats.battles_won),
        ),
        (
            "battles_won_wild",
            "Victoires contre des sauvages",
            format_number(stats.battles_won_wild),
        ),
        (
            "battles_won_npc",
            "Victoires contre des PNJ",
            format_number(stats.battles_won_npc),
        ),
        (
            "battles_won_pvp",
            "Victoires contre des joueurs",
            format_number(stats.battles_won_pvp),
        ),
        ("evolutions", "Évolutions", format_number(stats.evolutions)),
        ("trades", "Échanges", format_number(stats.trades)),
        (
            "eggs_hatched",
            "Œufs éclos",
            format_number(stats.eggs_hatched),
        ),
        (
            "tms_learned",
            "CT apprises",
            format_number(stats.tms_learned),
        ),
        (
            "playtime",
            "Temps de jeu",
            format_minecraft_playtime(playtime_seconds),
        ),
        ("deaths", "Morts", format_number(deaths)),
        ("world", "Monde", world.to_owned()),
    ]);
    rows.into_iter()
        .map(|(key, label, value)| TrainerStat {
            key: key.into(),
            label: label.into(),
            value,
        })
        .collect()
}

async fn load_profile(uuid: &str) -> Result<Profile, TrainerCardError> {
    let mut pb = PocketbaseClient::new();
    pb.login().await?;
    let files_url = &crate::config::Config::global().auth.pb_url;
    fetch_profile(&pb, uuid, files_url)
        .await?
        .ok_or(TrainerCardError::NoData)
}

/// Gathers the Cobblemon world updated last: progress, Pokémon and playtime.
async fn fetch_profile(
    pb: &PocketbaseClient,
    uuid: &str,
    files_url: &str,
) -> Result<Option<Profile>, String> {
    let filter = format!("account_id = {}", quote(uuid));
    let player: Option<MinecraftPlayer> = pb
        .first_record(MINECRAFT_PLAYERS_COLLECTION, &filter)
        .await?;
    let Some(player) = player else {
        return Ok(None);
    };
    let filter = format!("player = {}", quote(&player.id));
    let worlds: Vec<CobblemonStats> = pb
        .list_all_records(COBBLEMON_STATS_COLLECTION, &filter)
        .await?;
    let Some(stats) = worlds.into_iter().max_by(|a, b| a.updated.cmp(&b.updated)) else {
        return Ok(None);
    };

    let pokemon_filter = format!("{filter} && server = {}", quote(&stats.server));
    let playtime_filter = format!(
        "server = {} && (account_id = {} || account_id = {})",
        quote(&stats.server),
        quote(&player.id),
        quote(&player.account_id)
    );
    let server_filter = format!("id = {}", quote(&stats.server));
    let (mut pokemon, minecraft, server) = tokio::try_join!(
        pb.list_all_records::<StoredPokemon>(COBBLEMON_POKEMON_COLLECTION, &pokemon_filter),
        pb.list_all_records::<MinecraftStats>(MINECRAFT_STATS_COLLECTION, &playtime_filter),
        pb.first_record::<Value>(MINECRAFT_SERVERS_COLLECTION, &server_filter),
    )?;
    pokemon.sort_by_key(|p| (!in_party(p), p.box_number, p.slot));

    let world = server
        .as_ref()
        .and_then(|server| server["name"].as_str())
        .unwrap_or("Monde inconnu");
    // Minecraft counts playtime in ticks, 20 per second.
    let seconds = minecraft.iter().map(|stat| stat.playtime).sum::<i64>() / 20;
    let deaths = minecraft.iter().map(|stat| stat.deaths).sum();
    let skin_url = if player.skin.is_empty() || player.collection_id.is_empty() {
        String::new()
    } else {
        format!(
            "{}/api/files/{}/{}/{}",
            files_url.trim_end_matches('/'),
            player.collection_id,
            player.id,
            player.skin
        )
    };
    Ok(Some(Profile {
        stats: printable_stats(&stats, world, seconds, deaths),
        uuid: player.account_id,
        name: player.playername,
        skin_url,
        pokemon,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{Matcher, Server, ServerGuard};
    use serde_json::json;

    const UUID: &str = "12345678-1234-1234-1234-1234567890ab";

    async fn collection(server: &mut ServerGuard, name: &str, items: Value) -> mockito::Mock {
        let count = items.as_array().unwrap().len();
        server
            .mock("GET", format!("/api/collections/{name}/records").as_str())
            .match_query(Matcher::Any)
            .with_body(
                json!({"page":1,"perPage":500,"totalPages":1,"totalItems":count,"items":items})
                    .to_string(),
            )
            .create_async()
            .await
    }

    async fn player(server: &mut ServerGuard) -> mockito::Mock {
        collection(
            server,
            "players",
            json!([{"id":"p1","collectionId":"players","discord_user":"d1","platform":"java",
                "account_id":UUID,"playername":"Loutre","first_connected_at":"","last_connected_at":"",
                "skin":"skin.png"}]),
        )
        .await
    }

    #[tokio::test]
    async fn a_trainer_gathers_its_world_party_and_playtime() {
        let mut server = Server::new_async().await;
        let _player = player(&mut server).await;
        let _stats = collection(
            &mut server,
            "cobblemon_stats",
            json!([{"server":"s1","captures":116,"shiny_captures":8,"battles_won":540,
                "pokedex_caught":386,"pokedex_seen":570}]),
        )
        .await;
        let party = server
            .mock("GET", "/api/collections/cobblemon_pokemon/records")
            .match_query(Matcher::UrlEncoded(
                "filter".into(),
                "player = 'p1' && server = 's1'".into(),
            ))
            .with_body(
                json!({"page":1,"perPage":500,"totalPages":1,"totalItems":2,"items":[
                    {"pokemon_uuid":"u2","location":"pc","box":1,"slot":4,"species":"cobblemon:ditto"},
                    {"pokemon_uuid":"u1","location":"party","box":0,"slot":1,"species":"cobblemon:luxray","form":"normal","nickname":"Rem",
                     "level":100,"gender":"FEMALE","is_shiny":false}]})
                .to_string(),
            )
            .create_async()
            .await;
        let _playtime = collection(
            &mut server,
            "players_stats",
            json!([{"id":"a","server":"s1","account_id":UUID,"playtime":72000,"deaths":0,
                "mob_kills":0,"player_kills":0,"blocks_mined":0,"blocks_placed":0,
                "total_distance":0.0,"distance_walked":0.0,"distance_elytra":0.0,
                "distance_fligth":0.0}]),
        )
        .await;
        let _servers =
            collection(&mut server, "servers", json!([{"id":"s1","name":"Monde"}])).await;

        let pb = PocketbaseClient::for_test(server.url(), "token");
        let profile = fetch_profile(&pb, UUID, "http://files/")
            .await
            .unwrap()
            .unwrap();
        party.assert_async().await;
        assert_eq!(profile.name, "Loutre");
        assert_eq!(
            profile.skin_url,
            "http://files/api/files/players/p1/skin.png"
        );
        assert_eq!(profile.pokemon[0].nickname, "Rem", "party first");
        let card = compose(&profile, &TrainerCardChoice::default());
        let values: Vec<_> = card.stats.iter().map(|stat| stat.value.as_str()).collect();
        assert_eq!(
            values,
            [
                "386 capturés, 570 vus",
                "116, dont 8 shiny",
                "540",
                "1h",
                "Monde"
            ]
        );
        assert_eq!(card.party.iter().flatten().count(), 1);
        assert_eq!(card.party.len(), PARTY_SIZE);
    }

    #[tokio::test]
    async fn players_without_cobblemon_data_have_no_card() {
        let mut server = Server::new_async().await;
        let _player = player(&mut server).await;
        let _stats = collection(&mut server, "cobblemon_stats", json!([])).await;
        let pb = PocketbaseClient::for_test(server.url(), "token");
        assert!(fetch_profile(&pb, UUID, "").await.unwrap().is_none());
    }

    fn profile() -> Profile {
        let pokemon = |id: &str, location: &str, slot| StoredPokemon {
            pokemon_uuid: id.into(),
            location: location.into(),
            slot,
            species: "cobblemon:luxray".into(),
            ..Default::default()
        };
        let stats = CobblemonStats {
            captures_by_type: Some([("dragon".into(), 3), ("bug".into(), 3)].into()),
            ..Default::default()
        };
        Profile {
            uuid: UUID.into(),
            name: "Loutre".into(),
            skin_url: String::new(),
            stats: printable_stats(&stats, "Monde", 0, 0),
            pokemon: vec![pokemon("a", "party", 2), pokemon("b", "pc", 1)],
        }
    }

    fn ids(trainer: &Trainer) -> Vec<Option<&str>> {
        let places = trainer.party.iter();
        places
            .map(|place| place.as_ref().map(|p| p.pokemon_uuid.as_str()))
            .collect()
    }

    #[test]
    fn a_choice_sets_the_places_the_order_of_stats_and_the_colour() {
        let profile = profile();
        let choice: TrainerCardChoice = serde_json::from_value(json!({
            "party": ["b", null, "a"], "stats": ["world", "favorite_type"], "color": "moustillon"
        }))
        .unwrap();
        check_choice(&profile, &choice).unwrap();
        let card = compose(&profile, &choice);
        assert_eq!(ids(&card), [Some("b"), None, Some("a")]);
        assert_eq!(card.stats[0].value, "Monde");
        assert_eq!(card.stats[1].value, "Insecte (3)");
        assert_eq!(card.color, "moustillon");
        // Without a choice the card follows the party in game.
        let card = compose(&profile, &TrainerCardChoice::default());
        assert_eq!(ids(&card), [None, Some("a"), None, None, None, None]);
    }

    #[test]
    fn new_choices_are_checked_and_saved_ones_survive_a_released_pokemon() {
        let profile = profile();
        for choice in [
            json!({"party": ["a", "a"]}),
            json!({"party": ["unknown"]}),
            json!({"party": [null, null, null, null, null, null, null]}),
            json!({"stats": ["unknown"]}),
            json!({"stats": ["world", "world"]}),
            json!({"stats": ["world", "pokedex", "captures", "trades", "deaths", "playtime"]}),
            json!({"color": "unknown"}),
        ] {
            let choice: TrainerCardChoice = serde_json::from_value(choice).unwrap();
            assert!(
                matches!(
                    check_choice(&profile, &choice),
                    Err(TrainerCardError::InvalidChoice(_))
                ),
                "{choice:?}"
            );
        }
        let saved = TrainerCardChoice {
            party: Some(vec![Some("released".into()), Some("b".into())]),
            ..Default::default()
        };
        assert_eq!(ids(&compose(&profile, &saved)), [None, Some("b")]);
        assert!(serde_json::from_value::<TrainerCardChoice>(json!({"name": "x"})).is_err());
    }
}
