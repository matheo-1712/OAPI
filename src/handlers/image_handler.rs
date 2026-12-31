use crate::models::{JwtClaims, Role};
use crate::services::image_service::{valid_discord_id, valid_uuid};
use crate::utils::paths;
use axum::{
    Extension,
    body::Body,
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};

/// Download a generated image as its owner or an administrator.
#[utoipa::path(
    get,
    path = "/generated_images/{kind}/{owner}/{filename}",
    tag = "Images",
    params(
        ("kind" = String, Path, description = "discord_summary, retrospective, minecraft_summary or trainer_card"),
        ("owner" = String, Path, description = "Discord ID or Minecraft UUID"),
        ("filename" = String, Path, description = "64-character hexadecimal hash followed by .png")
    ),
    responses(
        (status = 200, description = "Generated PNG image", content_type = "image/png", body = Vec<u8>),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Owner or administrator required"),
        (status = 404, description = "Invalid image path or image not found"),
        (status = 500, description = "Image read failed"),
        (status = 503, description = "Ownership verification unavailable")
    )
)]
pub async fn get_image(
    Path((kind, owner, filename)): Path<(String, String, String)>,
    Extension(claims): Extension<JwtClaims>,
) -> Response {
    let Some(hash) = filename.strip_suffix(".png") else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let root = match kind.as_str() {
        "discord_summary" | "retrospective" if valid_discord_id(&owner) => {
            if claims.role != Role::Admin && claims.sub != owner {
                return StatusCode::FORBIDDEN.into_response();
            }
            if kind == "retrospective" {
                paths::RETROSPECTIVE_DIR
            } else {
                paths::DISCORD_SUMMARY_DIR
            }
        }
        "minecraft_summary" | "trainer_card" if valid_uuid(&owner) => {
            match crate::actions::image_access::can_access_minecraft(&owner, &claims).await {
                Ok(true) => {}
                Ok(false) => return StatusCode::FORBIDDEN.into_response(),
                Err(error) => {
                    tracing::error!("Unable to authorize image download: {}", error);
                    return StatusCode::SERVICE_UNAVAILABLE.into_response();
                }
            }
            if kind == "trainer_card" {
                paths::TRAINER_CARD_DIR
            } else {
                paths::MINECRAFT_SUMMARY_DIR
            }
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let path = std::path::Path::new(root).join(owner).join(filename);
    match tokio::fs::read(path).await {
        Ok(bytes) => ([(header::CONTENT_TYPE, "image/png")], Body::from(bytes)).into_response(),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            StatusCode::NOT_FOUND.into_response()
        }
        Err(error) => {
            tracing::error!("Unable to read generated image: {}", error);
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn another_users_image_is_forbidden_even_with_a_valid_session() {
        let claims = JwtClaims {
            sub: "123".into(),
            username: "test".into(),
            role: Role::Normal,
            exp: usize::MAX,
            iat: 0,
            profile: None,
        };
        for kind in ["discord_summary", "retrospective"] {
            let response = get_image(
                Path((kind.into(), "456".into(), format!("{}.png", "a".repeat(64)))),
                Extension(claims.clone()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::FORBIDDEN);
        }
    }

    #[tokio::test]
    async fn invalid_image_paths_are_never_read() {
        let claims = JwtClaims {
            sub: "123".into(),
            username: "test".into(),
            role: Role::Admin,
            exp: usize::MAX,
            iat: 0,
            profile: None,
        };
        for (kind, owner, file) in [
            ("discord_summary", "..", format!("{}.png", "a".repeat(64))),
            ("discord_summary", "123", "../secret.png".into()),
            ("unknown", "123", format!("{}.png", "a".repeat(64))),
        ] {
            let response = get_image(
                Path((kind.into(), owner.into(), file)),
                Extension(claims.clone()),
            )
            .await;
            assert_eq!(response.status(), StatusCode::NOT_FOUND);
        }
    }
}
