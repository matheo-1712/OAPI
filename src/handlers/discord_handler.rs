//! HTTP request handlers for Discord-related endpoints.
//!
//! This module acts as the entry point for HTTP requests, extracting parameters
//! and delegating the business logic to the action layer.

use crate::actions::discord_actions;
use crate::models::ImageResponse;
use crate::models::{JwtClaims, Role};
use axum::{
    Extension, Json,
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use tracing::{error, info};

/// Generate the connected user's Discord image without supplying an ID.
#[utoipa::path(
    post,
    path = "/discord-summary/me",
    tag = "Discord",
    responses(
        (status = 200, description = "Personal image generated; URL requires the owner's or administrator's session", body = ImageResponse),
        (status = 400, description = "Invalid session Discord ID"),
        (status = 401, description = "Authentication required"),
        (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
        (status = 500, description = "Image generation unavailable")
    )
)]
pub async fn create_my_discord_summary(
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<ImageResponse>, (StatusCode, String)> {
    create_discord_summary_by_id(Path(claims.sub.clone()), Extension(claims)).await
}

/// Latest Discord image already generated for the connected user, without generating one.
#[utoipa::path(
    get,
    path = "/discord-summary/me",
    tag = "Discord",
    responses(
        (status = 200, description = "Latest personal image; URL requires the owner's or administrator's session", body = ImageResponse),
        (status = 204, description = "No image generated yet"),
        (status = 401, description = "Authentication required")
    )
)]
pub async fn my_latest_discord_summary(Extension(claims): Extension<JwtClaims>) -> Response {
    let directory = crate::utils::paths::DISCORD_SUMMARY_DIR;
    match crate::services::image_service::latest_card(directory, &claims.sub).await {
        Some(card) => Json(card).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Generates a Discord summary image for a specific user.
///
/// This endpoint fetches user data and statistics from external APIs and
/// generates a high-fidelity profile summary card as a PNG image.
#[utoipa::path(
    post,
    path = "/discord-summary/{id}",
    responses(
        (status = 200, description = "Discord summary image generated successfully", body = ImageResponse),
        (status = 400, description = "Invalid Discord ID"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "User belongs to another account"),
        (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
        (status = 500, description = "Internal server error")
    ),
    params(
        ("id" = String, Path, description = "Discord Snowflake ID of the user")
    ),
    tag = "Discord"
)]
pub async fn create_discord_summary_by_id(
    Path(id): Path<String>,
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<ImageResponse>, (StatusCode, String)> {
    if !crate::services::image_service::valid_discord_id(&id) {
        return Err((StatusCode::BAD_REQUEST, "Invalid Discord ID".into()));
    }
    if claims.sub != id && claims.role != Role::Admin {
        error!(
            "User {} (ID: {}) attempted to generate Discord summary for another user (ID: {})",
            claims.username, claims.sub, id
        );
        return Err((
            StatusCode::FORBIDDEN,
            "Vous ne pouvez générer l'image que pour votre propre compte Discord.".to_string(),
        ));
    }

    info!(
        "Handler: Requesting discord summary via Action for ID: {}",
        id
    );

    // Delegation to the Action layer
    match discord_actions::get_discord_summary_action(&id).await {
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

/// Generate the connected user's 2026 retrospective card.
#[utoipa::path(
    post,
    path = "/discord/retrospective/me",
    tag = "Discord",
    responses(
        (status = 200, description = "Personal retrospective card; URL requires the owner's or administrator's session", body = ImageResponse),
        (status = 400, description = "Invalid session Discord ID"),
        (status = 401, description = "Authentication required"),
        (status = 404, description = "Nothing recorded in 2026: no activity, game, badge, connection or screenshot"),
        (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
        (status = 500, description = "Image generation unavailable")
    )
)]
pub async fn create_my_retrospective(
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<ImageResponse>, (StatusCode, String)> {
    create_retrospective_by_id(Path(claims.sub.clone()), Extension(claims)).await
}

/// A retrospective is open to its member and to administrators, the service key included.
fn check_retrospective_access(id: &str, claims: &JwtClaims) -> Result<(), (StatusCode, String)> {
    if !crate::services::image_service::valid_discord_id(id) {
        return Err((StatusCode::BAD_REQUEST, "Invalid Discord ID".into()));
    }
    if claims.sub != id && claims.role != Role::Admin {
        return Err((
            StatusCode::FORBIDDEN,
            "Vous ne pouvez générer l'image que pour votre propre compte Discord.".into(),
        ));
    }
    Ok(())
}

/// Image of a member's 2026 retrospective, for a Discord bot to post with a single request.
/// Generated on the first request only: the next ones get the same card back.
#[utoipa::path(
    post,
    path = "/discord/retrospective/{id}/image",
    tag = "Discord",
    params(("id" = String, Path, description = "Discord Snowflake ID of the user")),
    responses(
        (status = 200, description = "Retrospective card, generated on the first request then reused", content_type = "image/png", body = Vec<u8>),
        (status = 400, description = "Invalid Discord ID"),
        (status = 401, description = "Service key or session required"),
        (status = 403, description = "User belongs to another account"),
        (status = 404, description = "Nothing recorded in 2026: no activity, game, badge, connection or screenshot"),
        (status = 429, description = "Route quota exceeded (20 requests per minute); Retry-After in seconds"),
        (status = 500, description = "Image generation unavailable")
    )
)]
pub async fn create_retrospective_image(
    Path(id): Path<String>,
    Extension(claims): Extension<JwtClaims>,
) -> Response {
    if let Err(error) = check_retrospective_access(&id, &claims) {
        return error.into_response();
    }
    // A second request sent during the generation waits for its card.
    let _guard = crate::utils::keyed_lock::lock(&format!("retrospective:{id}")).await;
    let directory = crate::utils::paths::RETROSPECTIVE_DIR;
    if let Some(card) = crate::services::image_service::latest_card(directory, &id).await {
        return card_image(&card).await;
    }
    match create_retrospective_by_id(Path(id), Extension(claims)).await {
        Ok(Json(card)) => card_image(&card).await,
        Err(error) => error.into_response(),
    }
}

async fn card_image(card: &ImageResponse) -> Response {
    match tokio::fs::read(card.url.trim_start_matches('/')).await {
        Ok(png) => (
            [
                (header::CONTENT_TYPE, "image/png"),
                (
                    header::CONTENT_DISPOSITION,
                    "inline; filename=\"retrospective-2026.png\"",
                ),
            ],
            png,
        )
            .into_response(),
        Err(error) => {
            error!("Unable to read a generated retrospective: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Impossible d’afficher l’image.",
            )
                .into_response()
        }
    }
}

/// Latest retrospective card already generated for the connected user.
#[utoipa::path(
    get,
    path = "/discord/retrospective/me",
    tag = "Discord",
    responses(
        (status = 200, description = "Latest retrospective card; URL requires the owner's or administrator's session", body = ImageResponse),
        (status = 204, description = "No card generated yet"),
        (status = 401, description = "Authentication required")
    )
)]
pub async fn my_latest_retrospective(Extension(claims): Extension<JwtClaims>) -> Response {
    let directory = crate::utils::paths::RETROSPECTIVE_DIR;
    match crate::services::image_service::latest_card(directory, &claims.sub).await {
        Some(card) => Json(card).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// Generate the 2026 retrospective card of a member, as that member or an administrator.
#[utoipa::path(
    post,
    path = "/discord/retrospective/{id}",
    tag = "Discord",
    params(("id" = String, Path, description = "Discord Snowflake ID of the user")),
    responses(
        (status = 200, description = "Retrospective card generated", body = ImageResponse),
        (status = 400, description = "Invalid Discord ID"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "User belongs to another account"),
        (status = 404, description = "Nothing recorded in 2026: no activity, game, badge, connection or screenshot"),
        (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
        (status = 500, description = "Image generation unavailable")
    )
)]
pub async fn create_retrospective_by_id(
    Path(id): Path<String>,
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<ImageResponse>, (StatusCode, String)> {
    check_retrospective_access(&id, &claims)?;
    match crate::actions::retrospective_actions::get_retrospective_action(&id).await {
        Ok(Some(card)) => Ok(Json(card)),
        Ok(None) => Err((StatusCode::NOT_FOUND, "Rien d’enregistré en 2026.".into())),
        Err(e) => {
            error!("Retrospective failed: {e}");
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Impossible de générer l’image.".into(),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{body::Body, http::Request};
    use tower::ServiceExt;

    #[tokio::test]
    async fn the_bot_image_requires_a_valid_key() {
        crate::config::init();
        for key in [None, Some("Bearer forged")] {
            let mut request = Request::builder()
                .method("POST")
                .uri("/discord/retrospective/123/image");
            if let Some(key) = key {
                request = request.header("authorization", key);
            }
            let response = crate::routes::api_routes()
                .oneshot(request.body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        }
    }

    #[tokio::test]
    async fn a_generated_card_is_sent_as_an_image() {
        let owner = format!("test-{:x}", rand::random::<u64>());
        let directory = std::path::Path::new(crate::utils::paths::RETROSPECTIVE_DIR).join(&owner);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join("a.png"), b"png").unwrap();
        let card = |name: &str| ImageResponse {
            url: format!("/{}/{owner}/{name}", crate::utils::paths::RETROSPECTIVE_DIR),
            generated_at: String::new(),
        };
        let found = card_image(&card("a.png")).await;
        let missing = card_image(&card("b.png")).await;
        std::fs::remove_dir_all(directory).unwrap();
        assert_eq!(found.status(), StatusCode::OK);
        assert_eq!(found.headers()["content-type"], "image/png");
        let body = axum::body::to_bytes(found.into_body(), 16).await.unwrap();
        assert_eq!(&body[..], b"png");
        assert_eq!(missing.status(), StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn the_bot_gets_the_existing_card_back_without_a_new_generation() {
        crate::config::init();
        let id = rand::random::<u64>().to_string();
        let directory = std::path::Path::new(crate::utils::paths::RETROSPECTIVE_DIR).join(&id);
        std::fs::create_dir_all(&directory).unwrap();
        std::fs::write(directory.join(format!("{}.png", "a".repeat(64))), b"png").unwrap();
        let ask = |sub: &str, role| {
            let claims = JwtClaims {
                sub: sub.into(),
                username: "test".into(),
                role,
                exp: usize::MAX,
                iat: 0,
                profile: None,
            };
            create_retrospective_image(Path(id.clone()), Extension(claims))
        };
        // This account exists nowhere: only the stored file can answer.
        let bot = ask(crate::handlers::middleware::SERVICE_SUBJECT, Role::Admin).await;
        let stranger = ask("456", Role::Normal).await;
        let files = std::fs::read_dir(&directory).unwrap().count();
        std::fs::remove_dir_all(directory).unwrap();
        assert_eq!(bot.status(), StatusCode::OK);
        let body = axum::body::to_bytes(bot.into_body(), 16).await.unwrap();
        assert_eq!(&body[..], b"png");
        assert_eq!(files, 1);
        assert_eq!(stranger.status(), StatusCode::FORBIDDEN);
    }

    #[tokio::test]
    async fn the_retrospective_of_another_member_is_refused() {
        let claims = JwtClaims {
            sub: "123".into(),
            username: "test".into(),
            role: Role::Normal,
            exp: usize::MAX,
            iat: 0,
            profile: None,
        };
        for (id, status) in [
            ("456", StatusCode::FORBIDDEN),
            ("../123", StatusCode::BAD_REQUEST),
        ] {
            let response =
                create_retrospective_by_id(Path(id.into()), Extension(claims.clone())).await;
            assert_eq!(response.err().unwrap().0, status);
            let image =
                create_retrospective_image(Path(id.into()), Extension(claims.clone())).await;
            assert_eq!(image.status(), status);
        }
    }

    #[tokio::test]
    async fn personal_image_requires_a_valid_session() {
        crate::config::init();
        let path = crate::config::Config::global()
            .server
            .routes
            .discord_summary
            .replace(":id", "me");
        for cookie in ["", "auth_token=forged"] {
            let response = crate::routes::api_routes()
                .oneshot(
                    Request::builder()
                        .method("POST")
                        .uri(&path)
                        .header("cookie", cookie)
                        .body(Body::empty())
                        .unwrap(),
                )
                .await
                .unwrap();
            assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
            assert_eq!(response.headers()["cache-control"], "no-store");
        }
    }
}
