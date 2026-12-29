//! Actions related to Cobblemon data.

use crate::models::cobblemon::{CobblemonStats, PartyPokemon, Trainer};
use crate::models::{ImageResponse, MinecraftPlayer, MinecraftStats};
use crate::services::trainer_card::generate_trainer_card;
use crate::utils::constants::{
    COBBLEMON_POKEMON_COLLECTION, COBBLEMON_STATS_COLLECTION, MINECRAFT_PLAYERS_COLLECTION,
    MINECRAFT_SERVERS_COLLECTION, MINECRAFT_STATS_COLLECTION,
};
use crate::utils::pocketbase::{PocketbaseClient, quote};
use serde_json::Value;

/// Generates the trainer card of a player; `None` when they never played Cobblemon.
pub async fn trainer_card(uuid: &str) -> Result<Option<ImageResponse>, String> {
    let mut pb = PocketbaseClient::new();
    pb.login().await?;
    let files = &crate::config::Config::global().auth.pb_url;
    match fetch_trainer(&pb, uuid, files).await? {
        Some(trainer) => generate_trainer_card(trainer).await.map(Some),
        None => Ok(None),
    }
}

/// Gathers the player's latest Cobblemon world: progress, party and playtime.
async fn fetch_trainer(
    pb: &PocketbaseClient,
    uuid: &str,
    files_url: &str,
) -> Result<Option<Trainer>, String> {
    let player: Option<MinecraftPlayer> = pb
        .first_record(
            MINECRAFT_PLAYERS_COLLECTION,
            &format!("account_id = {}", quote(uuid)),
        )
        .await?;
    let Some(player) = player else {
        return Ok(None);
    };
    // The large JSON columns (Pokédex, counters) are not needed.
    let stats: Vec<CobblemonStats> = pb
        .list_records_with_params(
            COBBLEMON_STATS_COLLECTION,
            [
                ("filter", format!("player = {}", quote(&player.id))),
                ("sort", "-updated".into()),
                ("perPage", "1".into()),
                (
                    "fields",
                    "server,captures,shiny_captures,battles_won,pokedex_caught,pokedex_seen".into(),
                ),
            ],
        )
        .await?
        .items;
    let Some(stats) = stats.into_iter().next() else {
        return Ok(None);
    };

    let party: Vec<PartyPokemon> = pb
        .list_records_with_params(
            COBBLEMON_POKEMON_COLLECTION,
            [
                (
                    "filter",
                    format!(
                        "player = {} && server = {} && location = 'party'",
                        quote(&player.id),
                        quote(&stats.server)
                    ),
                ),
                ("sort", "slot".into()),
                ("perPage", "6".into()),
                (
                    "fields",
                    "slot,species,form,nickname,level,gender,is_shiny".into(),
                ),
            ],
        )
        .await?
        .items;
    let playtime: Vec<MinecraftStats> = pb
        .list_all_records(
            MINECRAFT_STATS_COLLECTION,
            &format!(
                "server = {} && (account_id = {} || account_id = {})",
                quote(&stats.server),
                quote(&player.id),
                quote(&player.account_id)
            ),
        )
        .await?;
    let server: Option<Value> = pb
        .first_record(
            MINECRAFT_SERVERS_COLLECTION,
            &format!("id = {}", quote(&stats.server)),
        )
        .await?;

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
    Ok(Some(Trainer {
        uuid: player.account_id,
        name: player.playername,
        world: server
            .as_ref()
            .and_then(|server| server["name"].as_str())
            .unwrap_or("Monde inconnu")
            .to_owned(),
        // Minecraft counts playtime in ticks, 20 per second.
        playtime_seconds: playtime.iter().map(|stat| stat.playtime).sum::<i64>() / 20,
        skin_url,
        stats,
        party,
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
                "player = 'p1' && server = 's1' && location = 'party'".into(),
            ))
            .with_body(
                json!({"page":1,"perPage":6,"totalPages":1,"totalItems":1,"items":[
                    {"slot":1,"species":"cobblemon:luxray","form":"normal","nickname":"Rem",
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
        let trainer = fetch_trainer(&pb, UUID, "http://files/")
            .await
            .unwrap()
            .unwrap();
        party.assert_async().await;
        assert_eq!(trainer.name, "Loutre");
        assert_eq!(trainer.world, "Monde");
        assert_eq!(trainer.playtime_seconds, 3600);
        assert_eq!(
            trainer.skin_url,
            "http://files/api/files/players/p1/skin.png"
        );
        assert_eq!(trainer.stats.pokedex_caught, 386);
        assert_eq!(trainer.party[0].nickname, "Rem");
    }

    #[tokio::test]
    async fn players_without_cobblemon_data_have_no_card() {
        let mut server = Server::new_async().await;
        let _player = player(&mut server).await;
        let _stats = collection(&mut server, "cobblemon_stats", json!([])).await;
        let pb = PocketbaseClient::for_test(server.url(), "token");
        assert!(fetch_trainer(&pb, UUID, "").await.unwrap().is_none());
    }
}
