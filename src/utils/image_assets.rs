//! Bounded downloads for profile assets. Stored URLs are not arbitrary fetch targets.
use image::{DynamicImage, ImageReader, Limits};
use std::{io::Cursor, time::Duration};

fn permitted(url: &reqwest::Url, pocketbase: &str) -> bool {
    if !url.username().is_empty() || url.password().is_some() || url.fragment().is_some() {
        return false;
    }
    if let Ok(pb) = reqwest::Url::parse(pocketbase)
        && matches!(url.scheme(), "http" | "https")
        && url.origin() == pb.origin()
    {
        return url.path().starts_with("/api/files/");
    }
    if url.scheme() != "https" || url.port().is_some() {
        return false;
    }
    // Pokémon sprites of the trainer cards.
    if url.host_str() == Some("play.pokemonshowdown.com") {
        return url.path().starts_with("/sprites/");
    }
    matches!(
        url.host_str(),
        Some(
            "cdn.discordapp.com"
                | "media.discordapp.net"
                | "mc-heads.net"
                | "textures.minecraft.net"
        )
    )
}

const MIB: usize = 1024 * 1024;

/// Avatars, badges, skins and sprites.
pub async fn download(url: &str) -> Option<DynamicImage> {
    fetch(url, 4 * MIB, 4096, 32 * MIB as u64, Duration::from_secs(5)).await
}

/// Screenshots of the members: a 4K PNG exceeds the limits of the small images.
pub async fn download_screenshot(url: &str) -> Option<DynamicImage> {
    fetch(
        url,
        32 * MIB,
        8192,
        160 * MIB as u64,
        Duration::from_secs(15),
    )
    .await
}

async fn fetch(
    url: &str,
    max_bytes: usize,
    max_side: u32,
    max_alloc: u64,
    timeout: Duration,
) -> Option<DynamicImage> {
    let url = reqwest::Url::parse(url).ok()?;
    if !permitted(&url, &crate::config::Config::global().auth.pb_url) {
        return None;
    }
    let mut response = crate::utils::http::no_redirect()
        .get(url)
        .timeout(timeout)
        .send()
        .await
        .ok()?
        .error_for_status()
        .ok()?;
    if response
        .content_length()
        .is_some_and(|length| length > max_bytes as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.ok()? {
        if bytes.len().checked_add(chunk.len())? > max_bytes {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    // Decoding a large screenshot is CPU bound: keep it off the async workers.
    tokio::task::spawn_blocking(move || {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        let mut limits = Limits::default();
        limits.max_image_width = Some(max_side);
        limits.max_image_height = Some(max_side);
        limits.max_alloc = Some(max_alloc);
        reader.limits(limits);
        reader.decode().ok()
    })
    .await
    .ok()?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn asset_urls_reject_untrusted_origins_credentials_and_internal_targets() {
        let pb = "http://127.0.0.1:8090";
        for url in [
            "http://127.0.0.1:8090/api/files/badges/a/icon.png",
            "https://cdn.discordapp.com/avatars/a.png",
            "https://mc-heads.net/avatar/a/200",
            "https://textures.minecraft.net/texture/abc",
            "https://play.pokemonshowdown.com/sprites/gen5/luxray.png",
        ] {
            assert!(permitted(&reqwest::Url::parse(url).unwrap(), pb), "{url}");
        }
        for url in [
            "http://169.254.169.254/latest/meta-data/",
            "https://cdn.discordapp.com.attacker.example/a",
            "https://user:pass@cdn.discordapp.com/a",
            "http://127.0.0.1:8090/api/collections/users",
            "https://127.0.0.1/api/files/a",
            "https://cdn.discordapp.com:8443/a",
            "http://cdn.discordapp.com/a",
            "http://textures.minecraft.net/texture/abc",
            "https://play.pokemonshowdown.com/data/pokedex.json",
            "https://play.pokemonshowdown.com/sprites/../data/pokedex.json",
        ] {
            assert!(!permitted(&reqwest::Url::parse(url).unwrap(), pb), "{url}");
        }
    }
}
