use crate::models::{
    JwtClaims,
    discord_activity::{DiscordActivity, GlobalDiscordActivity, YearActivity},
};
use axum::{Extension, Json, extract::Path, http::StatusCode};

async fn respond(id: Option<&str>) -> Result<Json<DiscordActivity>, (StatusCode, String)> {
    tokio::time::timeout(
        std::time::Duration::from_secs(15),
        crate::actions::discord_activity::snapshot(id),
    )
    .await
    .unwrap_or_else(|_| Err("Statistics timeout".into()))
    .map(|snapshot| Json(snapshot.activity.clone()))
    .map_err(unavailable)
}

fn unavailable(error: String) -> (StatusCode, String) {
    tracing::error!("Discord statistics unavailable: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        "Statistiques temporairement indisponibles.".into(),
    )
}

#[utoipa::path(get, path = "/discord/stats/me", tag = "Discord", responses(
    (status = 200, body = DiscordActivity, description = "All-time personal activity; auth_token session cookie required"),
    (status = 401, description = "Authentication required"),
    (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
    (status = 503, description = "Statistics unavailable")
))]
pub async fn personal(
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<DiscordActivity>, (StatusCode, String)> {
    respond(Some(&claims.sub)).await
}

/// Personal statistics of one calendar year.
#[utoipa::path(get, path = "/discord/stats/me/{year}", tag = "Discord",
    params(("year" = i32, Path, description = "Calendar year, for example 2026")),
    responses(
        (status = 200, body = YearActivity, description = "Personal activity of that year, with its twelve months; zero totals without activity. `available_years` lists the years with activity"),
        (status = 400, description = "Invalid year"),
        (status = 401, description = "Authentication required"),
        (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
        (status = 503, description = "Statistics unavailable")
    )
)]
pub async fn personal_year(
    Path(year): Path<String>,
    Extension(claims): Extension<JwtClaims>,
) -> Result<Json<YearActivity>, (StatusCode, String)> {
    let year = parse_year(&year).ok_or((StatusCode::BAD_REQUEST, "Année invalide.".into()))?;
    crate::actions::discord_actions::get_year_activity_action(&claims.sub, year)
        .await
        .map(Json)
        .map_err(unavailable)
}

/// Four digits, from the first year of Discord.
fn parse_year(text: &str) -> Option<i32> {
    let digits = text.len() == 4 && text.bytes().all(|byte| byte.is_ascii_digit());
    digits
        .then(|| text.parse().ok())
        .flatten()
        .filter(|year| *year >= 2015)
}

#[utoipa::path(get, path = "/admin/discord/stats", tag = "Discord", responses(
    (status = 200, body = GlobalDiscordActivity, description = "All-time global totals and complete statistics per player; Admin auth_token session required"),
    (status = 401, description = "Authentication required"),
    (status = 403, description = "Admin required"),
    (status = 429, description = "Route quota exceeded (10 requests per minute); Retry-After in seconds"),
    (status = 503, description = "Statistics unavailable")
))]
pub async fn global() -> Result<Json<GlobalDiscordActivity>, (StatusCode, String)> {
    tokio::time::timeout(
        std::time::Duration::from_secs(15),
        crate::actions::discord_activity::snapshot(None),
    )
    .await
    .unwrap_or_else(|_| Err("Statistics timeout".into()))
    .map(|snapshot| {
        Json(GlobalDiscordActivity {
            totals: snapshot.activity.clone(),
            players: snapshot.players.clone(),
        })
    })
    .map_err(unavailable)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_plausible_years_are_accepted() {
        assert_eq!(parse_year("2026"), Some(2026));
        for invalid in ["", "26", "2014", "+026", "20260", "2026-01", "année"] {
            assert_eq!(parse_year(invalid), None, "{invalid}");
        }
        let claims = JwtClaims {
            sub: "123".into(),
            username: "test".into(),
            role: crate::models::Role::Normal,
            exp: usize::MAX,
            iat: 0,
            profile: None,
        };
        // Rejected before any PocketBase request.
        let response = personal_year(Path("abc".into()), Extension(claims)).await;
        assert_eq!(response.err().unwrap().0, StatusCode::BAD_REQUEST);
    }
}
