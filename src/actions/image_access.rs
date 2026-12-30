use crate::models::{DiscordUser, JwtClaims, LinkedMinecraftAccount, MinecraftPlayer, Role};
use crate::services::image_service::{latest_card, valid_discord_id, valid_uuid};
use crate::utils::constants::{DISCORD_USERS_COLLECTION, MINECRAFT_PLAYERS_COLLECTION};
use crate::utils::paths;
use crate::utils::pocketbase::PocketbaseClient;
use crate::utils::pocketbase::quote;

pub async fn can_access_minecraft(uuid: &str, claims: &JwtClaims) -> Result<bool, String> {
    if !valid_uuid(uuid) {
        return Ok(false);
    }
    if claims.role == Role::Admin {
        return Ok(true);
    }
    if !valid_discord_id(&claims.sub) {
        return Ok(false);
    }
    let mut pb = PocketbaseClient::new();
    pb.login().await?;
    authorized_with_client(&pb, uuid, claims).await
}

/// Minecraft accounts whose card the connected user may generate, without typing a UUID.
pub async fn linked_minecraft_accounts(
    discord_id: &str,
) -> Result<Vec<LinkedMinecraftAccount>, String> {
    if !valid_discord_id(discord_id) {
        return Ok(Vec::new());
    }
    let mut pb = PocketbaseClient::new();
    pb.login().await?;
    let mut accounts = linked_with_client(&pb, discord_id).await?;
    for account in &mut accounts {
        account.card = latest_card(paths::MINECRAFT_SUMMARY_DIR, &account.uuid).await;
        account.trainer_card = latest_card(paths::TRAINER_CARD_DIR, &account.uuid).await;
    }
    Ok(accounts)
}

async fn linked_with_client(
    pb: &PocketbaseClient,
    discord_id: &str,
) -> Result<Vec<LinkedMinecraftAccount>, String> {
    let users: Vec<serde_json::Value> = pb
        .list_all_records(
            DISCORD_USERS_COLLECTION,
            &format!("discord_id = {}", quote(discord_id)),
        )
        .await?;
    // Accept a Discord snowflake or the related PocketBase user record ID.
    let mut filter = format!("discord_user = {}", quote(discord_id));
    for id in users.iter().filter_map(|user| user["id"].as_str()) {
        filter.push_str(&format!(" || discord_user = {}", quote(id)));
    }
    let players: Vec<serde_json::Value> = pb
        .list_all_records(MINECRAFT_PLAYERS_COLLECTION, &filter)
        .await?;
    // The collection also holds Steam players, which have no Minecraft card.
    Ok(players
        .iter()
        .filter_map(|player| {
            let uuid = player["account_id"].as_str().filter(|id| valid_uuid(id))?;
            Some(LinkedMinecraftAccount {
                uuid: uuid.to_owned(),
                playername: player["playername"].as_str().unwrap_or(uuid).to_owned(),
                card: None,
                trainer_card: None,
            })
        })
        .collect())
}

pub(crate) async fn authorized_with_client(
    pb: &PocketbaseClient,
    uuid: &str,
    claims: &JwtClaims,
) -> Result<bool, String> {
    let player: Option<MinecraftPlayer> = pb
        .first_record(
            MINECRAFT_PLAYERS_COLLECTION,
            &format!("account_id = {}", quote(uuid)),
        )
        .await?;
    let Some(player) = player else {
        return Ok(false);
    };
    // Accept a Discord snowflake or the related PocketBase user record ID.
    if player.discord_user == claims.sub {
        return Ok(true);
    }
    let users: Vec<DiscordUser> = pb
        .list_all_records(
            DISCORD_USERS_COLLECTION,
            &format!("discord_id = {}", quote(&claims.sub)),
        )
        .await?;
    Ok(users.iter().any(|user| user.id == player.discord_user))
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockito::{Matcher, Server};
    use serde_json::json;

    fn page(items: serde_json::Value) -> String {
        let count = items.as_array().unwrap().len();
        json!({"page":1,"perPage":500,"totalPages":1,"totalItems":count,"items":items}).to_string()
    }

    #[tokio::test]
    async fn linked_accounts_use_both_reference_forms_and_skip_steam_players() {
        let mut server = Server::new_async().await;
        let _users = server
            .mock("GET", "/api/collections/discord_users/records")
            .match_query(Matcher::UrlEncoded(
                "filter".into(),
                "discord_id = '123'".into(),
            ))
            .with_status(200)
            .with_body(page(json!([{"id":"record1"}])))
            .create_async()
            .await;
        let players = server
            .mock("GET", "/api/collections/players/records")
            .match_query(Matcher::UrlEncoded(
                "filter".into(),
                "discord_user = '123' || discord_user = 'record1'".into(),
            ))
            .with_status(200)
            .with_body(page(json!([
                {"account_id":"123456781234123412341234567890ab","playername":"Loutre"},
                {"account_id":"76561198000000000","playername":"Steam"}
            ])))
            .create_async()
            .await;
        let pb = PocketbaseClient::for_test(server.url(), "test-token");
        assert_eq!(
            linked_with_client(&pb, "123").await.unwrap(),
            vec![LinkedMinecraftAccount {
                uuid: "123456781234123412341234567890ab".into(),
                playername: "Loutre".into(),
                card: None,
                trainer_card: None,
            }]
        );
        players.assert_async().await;
    }
}
