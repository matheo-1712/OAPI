//! HTTP request handlers for Minecraft-related endpoints.

use crate::actions::minecraft_actions;
use crate::models::ImageResponse;
use crate::models::JwtClaims;
use crate::models::LinkedMinecraftAccount;
use axum::{Extension, Json, extract::Path, http::StatusCode};
use tracing::{error, info};

/// Lists the Minecraft accounts linked to the connected Discord user.
#[utoipa::path(
    get,
    path = "/minecraft/accounts/me",
    responses(
        (status = 200, description = "Linked Minecraft accounts, possibly empty", body = [LinkedMinecraftAccount]),
        (status = 401, description = "Authentication required"),
        (status = 503, description = "Accounts unavailable")
    ),
    tag = "Minecraft"
)]
pub async fn my_accounts(
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<Vec<LinkedMinecraftAccount>>, (StatusCode, String)> {
    crate::actions::image_access::linked_minecraft_accounts(&claims.sub)
        .await
        .map(Json)
        .map_err(|error| {
            error!("Unable to list linked Minecraft accounts: {}", error);
            (
                StatusCode::SERVICE_UNAVAILABLE,
                "Comptes Minecraft indisponibles.".into(),
            )
        })
}

/// Generates a Minecraft summary image for a specific player.
#[utoipa::path(
    post,
    path = "/minecraft-summary/{uuid}",
    responses(
        (status = 200, description = "Minecraft summary image generated successfully", body = ImageResponse),
        (status = 400, description = "Invalid UUID or not a Minecraft player"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Player belongs to another account"),
        (status = 503, description = "Account verification unavailable"),
        (status = 500, description = "Internal server error")
    ),
    params(
        ("uuid" = String, Path, description = "Minecraft UUID of the player")
    ),
    tag = "Minecraft"
)]
pub async fn create_minecraft_summary_by_id(
    Path(uuid): Path<String>,
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<ImageResponse>, (StatusCode, String)> {
    info!(
        "Handler: Requesting minecraft summary via Action for UUID: {}",
        uuid
    );

    if !crate::services::image_service::valid_uuid(&uuid) {
        return Err((
            StatusCode::BAD_REQUEST,
            "Invalid Minecraft UUID format".to_string(),
        ));
    }

    match crate::actions::image_access::can_access_minecraft(&uuid, &claims).await {
        Ok(true) => {}
        Ok(false) => {
            return Err((
                StatusCode::FORBIDDEN,
                "Ce joueur ne vous appartient pas.".into(),
            ));
        }
        Err(error) => {
            error!("Unable to verify Minecraft ownership: {}", error);
            return Err((
                StatusCode::SERVICE_UNAVAILABLE,
                "Vérification du compte indisponible.".into(),
            ));
        }
    }
    // Delegation to the Action layer (which verifies existence in PocketBase)
    match minecraft_actions::get_minecraft_summary_action(&uuid).await {
        Ok(response) => Ok(Json(response)),
        Err(e) => {
            error!("Action failed: {}", e);
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Impossible de générer l’image.".into(),
            ))
        }
    }
}
