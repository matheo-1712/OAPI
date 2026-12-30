//! Service for complex image generation and processing.
//!
//! This module handles the creation of dynamic Discord profile summary cards,
//! including data aggregation, font rendering, and local caching using hashes.

use crate::models::{DiscordUser, ImageResponse, MinecraftPlayer};
use crate::utils::constants::{
    LABEL_BLOCKS_MINED, LABEL_BLOCKS_PLACED, LABEL_COMPANION, LABEL_DEATHS, LABEL_MEMBER_SINCE,
    LABEL_MESSAGES, LABEL_MOB_KILLS, LABEL_PLAYTIME, LABEL_ROLES_TITLE, LABEL_TEXT_CHANNEL,
    LABEL_TOP_SERVERS, LABEL_TOTAL_DISTANCE, LABEL_VOCAL_TIME, LABEL_VOICE_CHANNEL,
};
use crate::utils::{formatters, paths};
use image::{Rgba, RgbaImage, imageops::FilterType};
use rusttype::{Font, Scale};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::time::SystemTime;

// --- Visual Configuration Constants ---
const CARD_WIDTH: u32 = 1100;
const CARD_HEIGHT: u32 = 650;
const SIDEBAR_WIDTH: u32 = 300;

const COLOR_BG_DEEP: [u8; 4] = [15, 15, 18, 255];
const COLOR_SIDEBAR_BG: [u8; 4] = [30, 31, 34, 255];
const COLOR_ACCENT_BLURPLE: [u8; 4] = [88, 101, 242, 255];
const COLOR_WHITE: [u8; 4] = [255, 255, 255, 255];
const COLOR_GRAY_LABEL: [u8; 4] = [150, 152, 157, 255];
const COLOR_CARD_BG: [u8; 4] = [43, 45, 49, 255];
const COLOR_INNER_BADGE: [u8; 4] = [30, 31, 34, 255];
const COLOR_SEPARATOR: [u8; 4] = [40, 41, 45, 255];

const FONT_DATA: &[u8] = include_bytes!("../../public/font/ARIAL.TTF");
/// Parsed once for every generated image.
pub(super) static FONT: std::sync::LazyLock<Font<'static>> =
    std::sync::LazyLock::new(|| Font::try_from_bytes(FONT_DATA).expect("Error loading FONT"));

struct Rect {
    x: u32,
    y: u32,
    w: u32,
    h: u32,
}

/// Helper to parse hex color strings like "#2ecc71"
pub(super) fn parse_hex_color(hex: &str) -> Rgba<u8> {
    let hex = hex.trim_start_matches('#');
    if hex.len() == 6 && hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        let r = u8::from_str_radix(&hex[0..2], 16).unwrap_or(88);
        let g = u8::from_str_radix(&hex[2..4], 16).unwrap_or(101);
        let b = u8::from_str_radix(&hex[4..6], 16).unwrap_or(242);
        Rgba([r, g, b, 255])
    } else {
        Rgba(COLOR_ACCENT_BLURPLE)
    }
}

/// Generate a unique SHA-256 hash for the user state to handle caching.
fn calculate_user_hash(user: &DiscordUser) -> String {
    let mut hasher = Sha256::new();

    hasher.update(user.username.as_bytes());
    hasher.update(user.discord_tag.as_bytes());
    if let Some(avatar) = &user.avatar_url {
        hasher.update(avatar.as_bytes());
    }

    for stat in &user.stats {
        hasher.update(stat.message_count.to_be_bytes());
        hasher.update(stat.vocal_time.as_bytes());

        if let Some(channels) = &stat.voice_channels {
            for ch in channels {
                hasher.update(ch.name.as_bytes());
            }
        }
        if let Some(channels) = &stat.text_channels {
            for ch in channels {
                hasher.update(ch.name.as_bytes());
            }
        }
        if let Some(vocal_with) = &stat.vocal_with {
            for comp in vocal_with {
                hasher.update(comp.username.as_bytes());
            }
        }

        if let Some(badges) = &stat.badges {
            for badge in badges {
                hasher.update(badge.id.as_bytes());
                hasher.update(badge.badge_info.image.as_bytes());
            }
        }
    }

    for role in &user.roles {
        hasher.update(role.name.as_bytes());
        hasher.update(role.color.as_bytes());
    }

    format!("{:x}", hasher.finalize())
}

/// Generate a unique SHA-256 hash for the Minecraft player state.
fn calculate_minecraft_hash(player: &MinecraftPlayer) -> Result<String, String> {
    let mut hasher = Sha256::new();
    let names: BTreeMap<_, _> = player.server_names.iter().collect();
    let colors: BTreeMap<_, _> = player.server_colors.iter().collect();
    // Version the rendering inputs and sort maps so insertion order cannot affect the key.
    let data = serde_json::to_vec(&(
        "minecraft-card-v3",
        &player.account_id,
        &player.head,
        &player.collection_id,
        &player.playername,
        &player.platform,
        &player.first_connected_at,
        &player.last_connected_at,
        &player.stats,
        &player.badges,
        names,
        colors,
    ))
    .map_err(|e| format!("Unable to hash Minecraft profile: {}", e))?;
    hasher.update(data);
    Ok(format!("{:x}", hasher.finalize()))
}

/// Avatar URL: the PocketBase `head` file when present, otherwise mc-heads.net.
pub fn minecraft_avatar_url(player: &MinecraftPlayer, pb_url: &str) -> String {
    if !player.head.is_empty() && !player.collection_id.is_empty() {
        format!(
            "{}/api/files/{}/{}/{}",
            pb_url.trim_end_matches('/'),
            player.collection_id,
            player.id,
            player.head
        )
    } else {
        mc_heads_url(&player.account_id)
    }
}

fn mc_heads_url(account_id: &str) -> String {
    format!("https://mc-heads.net/avatar/{}/200", account_id)
}

/// Service for generating a Minecraft profile image summary.
pub async fn generate_minecraft_profile(player: MinecraftPlayer) -> Result<ImageResponse, String> {
    if !valid_uuid(&player.account_id) {
        return Err("Invalid player UUID in database".into());
    }
    let user_dir = Path::new(paths::MINECRAFT_SUMMARY_DIR).join(&player.account_id);
    tokio::fs::create_dir_all(&user_dir)
        .await
        .map_err(|e| format!("Unable to create image directory: {}", e))?;

    let player_hash = calculate_minecraft_hash(&player)?;
    let file_name = format!("{}.png", player_hash);
    let file_path = user_dir.join(&file_name);
    let owner = player.account_id.clone();

    // Same data as an existing card: it is up to date as of now.
    if tokio::fs::try_exists(&file_path).await.unwrap_or(false) {
        mark_current(file_path).await;
        return Ok(card(
            paths::MINECRAFT_SUMMARY_DIR,
            &owner,
            &file_name,
            SystemTime::now(),
        ));
    }

    let mut img = RgbaImage::new(CARD_WIDTH, CARD_HEIGHT);
    let bg_deep = Rgba(COLOR_BG_DEEP);
    let sidebar_bg = Rgba(COLOR_SIDEBAR_BG);
    let accent_blurple = Rgba([46, 204, 113, 255]); // Green for Minecraft
    let white = Rgba(COLOR_WHITE);
    let gray_label = Rgba(COLOR_GRAY_LABEL);

    for pixel in img.pixels_mut() {
        *pixel = bg_deep;
    }

    for x in 0..SIDEBAR_WIDTH {
        for y in 0..CARD_HEIGHT {
            img.put_pixel(x, y, sidebar_bg);
        }
    }
    for y in 0..CARD_HEIGHT {
        img.put_pixel(SIDEBAR_WIDTH, y, Rgba(COLOR_SEPARATOR));
    }
    for x in 0..SIDEBAR_WIDTH {
        for y in 0..6 {
            img.put_pixel(x, y, accent_blurple);
        }
    }

    let font: &Font = &FONT;

    // --- DRAW AVATAR (MINECRAFT HEAD) ---
    let avatar_url = minecraft_avatar_url(&player, &crate::config::Config::global().auth.pb_url);
    let mut avatar_result = crate::utils::image_assets::download(&avatar_url).await;
    let fallback_url = mc_heads_url(&player.account_id);
    if avatar_result.is_none() && avatar_url != fallback_url {
        avatar_result = crate::utils::image_assets::download(&fallback_url).await;
    }

    if let Some(avatar_img) = avatar_result {
        let avatar = avatar_img
            .resize_exact(200, 200, FilterType::Nearest)
            .to_rgba8();
        image::imageops::overlay(&mut img, &avatar, 50, 60);
    }

    let pseudo_truncated = formatters::truncate_text(&player.playername, 15);
    draw_text_centered_rgba(
        &mut img,
        font,
        &pseudo_truncated,
        150,
        280,
        Scale::uniform(38.0),
        white,
    );
    draw_text_centered_rgba(
        &mut img,
        font,
        &player.account_id,
        150,
        325,
        Scale::uniform(14.0),
        gray_label,
    );

    let formatted_join = formatters::format_discord_date(&player.first_connected_at);
    draw_text_centered_rgba(
        &mut img,
        font,
        LABEL_MEMBER_SINCE,
        150,
        380,
        Scale::uniform(14.0),
        gray_label,
    );
    draw_text_centered_rgba(
        &mut img,
        font,
        &formatted_join,
        150,
        405,
        Scale::uniform(18.0),
        white,
    );

    // --- DRAW BADGES ---
    if let Some(badges) = &player.badges {
        let badge_size = 64;
        let badge_margin = 12;
        let total_w =
            (badges.len() as i32 * badge_size) + ((badges.len() as i32 - 1) * badge_margin);
        let mut bx = 150 - (total_w / 2);
        let by = 495;

        for badge in badges {
            let img_url = if badge.badge_info.image.starts_with("http") {
                badge.badge_info.image.clone()
            } else {
                let collection = if badge.badge_info.collection_name.is_empty() {
                    crate::utils::constants::BADGES_COLLECTION
                } else {
                    &badge.badge_info.collection_name
                };
                format!(
                    "{}/api/files/{}/{}/{}",
                    crate::config::Config::global().auth.pb_url,
                    collection,
                    badge.badge_info.id,
                    badge.badge_info.image
                )
            };

            let badge_img_result = crate::utils::image_assets::download(&img_url).await;

            if let Some(badge_img) = badge_img_result {
                let badge_rgba = badge_img
                    .resize_exact(badge_size as u32, badge_size as u32, FilterType::Lanczos3)
                    .to_rgba8();
                image::imageops::overlay(&mut img, &badge_rgba, bx as i64, by as i64);
            }
            bx += badge_size + badge_margin;
        }
    }

    // --- DATA PROCESSING ---
    let total_playtime_ticks: i64 = player.stats.iter().map(|s| s.playtime).sum();
    let total_playtime_secs = total_playtime_ticks / 20;

    let total_blocks_mined: i64 = player.stats.iter().map(|s| s.blocks_mined).sum();
    let total_blocks_placed: i64 = player.stats.iter().map(|s| s.blocks_placed).sum();
    let total_mob_kills: i64 = player.stats.iter().map(|s| s.mob_kills).sum();
    let total_deaths: i64 = player.stats.iter().map(|s| s.deaths).sum();
    let total_distance: f64 = player.stats.iter().map(|s| s.total_distance).sum();

    let grid_x = 350;
    let grid_y = 60;
    let card_w = 340;
    let card_h = 120;

    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x,
            y: grid_y,
            w: card_w,
            h: card_h,
        },
        LABEL_PLAYTIME,
        &formatters::format_minecraft_playtime(total_playtime_secs),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x + 370,
            y: grid_y,
            w: card_w,
            h: card_h,
        },
        LABEL_TOTAL_DISTANCE,
        &formatters::format_minecraft_distance(total_distance),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x,
            y: grid_y + 150,
            w: card_w,
            h: card_h,
        },
        LABEL_BLOCKS_MINED,
        &format!("{ } blocs", formatters::format_number(total_blocks_mined)),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x + 370,
            y: grid_y + 150,
            w: card_w,
            h: card_h,
        },
        LABEL_BLOCKS_PLACED,
        &format!("{ } blocs", formatters::format_number(total_blocks_placed)),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x,
            y: grid_y + 300,
            w: card_w,
            h: card_h,
        },
        LABEL_MOB_KILLS,
        &formatters::format_number(total_mob_kills),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x + 370,
            y: grid_y + 300,
            w: card_w,
            h: card_h,
        },
        LABEL_DEATHS,
        &formatters::format_number(total_deaths),
        font,
    );

    // --- TOP SERVERS ---
    let mut server_playtimes = HashMap::new();
    for stat in &player.stats {
        *server_playtimes.entry(stat.server.clone()).or_insert(0) += stat.playtime;
    }

    let mut top_servers: Vec<_> = server_playtimes.into_iter().collect();
    top_servers.sort_by_key(|&(_, p)| std::cmp::Reverse(p));
    let top_3_servers = top_servers.into_iter().take(3);

    let servers_label_y = grid_y + 300 + card_h + 30;
    draw_text_rgba(
        &mut img,
        font,
        LABEL_TOP_SERVERS,
        grid_x as i32,
        servers_label_y as i32,
        Scale::uniform(18.0),
        gray_label,
    );

    let mut rx = grid_x as i32;
    let mut ry = servers_label_y as i32 + 35;
    for (server_id, playtime_ticks) in top_3_servers {
        let server_name = player
            .server_names
            .get(&server_id)
            .cloned()
            .unwrap_or_else(|| "Serveur inconnu".to_string());
        let playtime_secs = playtime_ticks / 20;
        let pill_text = format!(
            "{}({})",
            server_name,
            formatters::format_minecraft_playtime(playtime_secs)
        );

        let hex_color = player
            .server_colors
            .get(&server_id)
            .map(|s| s.as_str())
            .unwrap_or("#5865F2");
        let color = parse_hex_color(hex_color);

        // Calculate expected width (approximate: text length * factor + padding)
        let text_len = pill_text.chars().count() as i32 * 11;
        let pill_width = (text_len + 40).max(120);

        // Wrap if it exceeds the card width (grid_x + card_w*2 + margin)
        if rx + pill_width > CARD_WIDTH as i32 - 40 {
            rx = grid_x as i32;
            ry += 45;
        }

        let w = draw_pill_high_fidelity(&mut img, rx, ry, &pill_text, font, color);
        rx += w + 12;
    }

    persist_in_background(img, file_path).await?;
    Ok(card(
        paths::MINECRAFT_SUMMARY_DIR,
        &owner,
        &file_name,
        SystemTime::now(),
    ))
}

/// Service for generating a Discord profile image summary.
pub async fn generate_discord_profile(
    user: DiscordUser,
    activity: &crate::models::discord_activity::DiscordActivity,
) -> Result<ImageResponse, String> {
    if !valid_discord_id(&user.discord_id) {
        return Err("Invalid Discord ID in database".into());
    }
    let user_dir = Path::new(paths::DISCORD_SUMMARY_DIR).join(&user.discord_id);
    tokio::fs::create_dir_all(&user_dir)
        .await
        .map_err(|e| format!("Unable to create image directory: {}", e))?;

    let mut hash_activity = activity.clone();
    hash_activity.fetched_at.clear();
    let user_hash = format!(
        "{:x}",
        Sha256::digest(
            [
                calculate_user_hash(&user).as_bytes(),
                serde_json::to_vec(&hash_activity)
                    .map_err(|e| e.to_string())?
                    .as_slice()
            ]
            .concat()
        )
    );
    let file_name = format!("{}.png", user_hash);
    let file_path = user_dir.join(&file_name);
    let owner = user.discord_id.clone();

    // Same data as an existing card: it is up to date as of now.
    if tokio::fs::try_exists(&file_path).await.unwrap_or(false) {
        mark_current(file_path).await;
        return Ok(card(
            paths::DISCORD_SUMMARY_DIR,
            &owner,
            &file_name,
            SystemTime::now(),
        ));
    }

    let mut img = RgbaImage::new(CARD_WIDTH, CARD_HEIGHT);
    let bg_deep = Rgba(COLOR_BG_DEEP);
    let sidebar_bg = Rgba(COLOR_SIDEBAR_BG);
    let accent_blurple = Rgba(COLOR_ACCENT_BLURPLE);
    let white = Rgba(COLOR_WHITE);
    let gray_label = Rgba(COLOR_GRAY_LABEL);

    for pixel in img.pixels_mut() {
        *pixel = bg_deep;
    }

    for x in 0..SIDEBAR_WIDTH {
        for y in 0..CARD_HEIGHT {
            img.put_pixel(x, y, sidebar_bg);
        }
    }
    for y in 0..CARD_HEIGHT {
        img.put_pixel(SIDEBAR_WIDTH, y, Rgba(COLOR_SEPARATOR));
    }
    for x in 0..SIDEBAR_WIDTH {
        for y in 0..6 {
            img.put_pixel(x, y, accent_blurple);
        }
    }

    let font: &Font = &FONT;

    if let Some(avatar_url) = user.avatar_url {
        let avatar_result = crate::utils::image_assets::download(&avatar_url).await;

        if let Some(avatar_img) = avatar_result {
            let mut avatar = avatar_img
                .resize_exact(200, 200, FilterType::Lanczos3)
                .to_rgba8();
            for ax in 0..200 {
                for ay in 0..200 {
                    let dist = ((ax as f32 - 100.0).powi(2) + (ay as f32 - 100.0).powi(2)).sqrt();
                    if dist > 100.0 {
                        avatar.get_pixel_mut(ax, ay).0[3] = 0;
                    } else if dist > 96.0 {
                        let p = avatar.get_pixel_mut(ax, ay);
                        p.0[0] = 255;
                        p.0[1] = 255;
                        p.0[2] = 255;
                        p.0[3] = 255;
                    }
                }
            }
            image::imageops::overlay(&mut img, &avatar, 50, 60);
        }
    }

    // --- DRAW BADGES ---
    let mut all_badges = Vec::new();
    for stat in &user.stats {
        if let Some(badges) = &stat.badges {
            all_badges.extend(badges.clone());
        }
    }
    all_badges.truncate(3);
    tracing::debug!("Image generator received {} badges", all_badges.len());

    if !all_badges.is_empty() {
        let badge_size = 64;
        let badge_margin = 12;
        let total_w =
            (all_badges.len() as i32 * badge_size) + ((all_badges.len() as i32 - 1) * badge_margin);
        let mut bx = 150 - (total_w / 2);

        // Vertical centering between "Member since" (y=405) and bottom (y=650)
        // Space available = 650 - 405 = 245. Middle is at 405 + 122 = 527.
        // We subtract half the badge size (32) to truly center it: 527 - 32 = 495.
        let by = 495;

        for badge in all_badges {
            let img_url = if badge.badge_info.image.starts_with("http") {
                badge.badge_info.image.clone()
            } else {
                let collection = if badge.badge_info.collection_name.is_empty() {
                    crate::utils::constants::BADGES_COLLECTION
                } else {
                    &badge.badge_info.collection_name
                };
                format!(
                    "{}/api/files/{}/{}/{}",
                    crate::config::Config::global().auth.pb_url,
                    collection,
                    badge.badge_info.id,
                    badge.badge_info.image
                )
            };

            let badge_img_result = crate::utils::image_assets::download(&img_url).await;

            if let Some(badge_img) = badge_img_result {
                tracing::debug!("Successfully loaded badge image: {}", img_url);
                let badge_rgba = badge_img
                    .resize_exact(badge_size as u32, badge_size as u32, FilterType::Lanczos3)
                    .to_rgba8();

                image::imageops::overlay(&mut img, &badge_rgba, bx as i64, by as i64);
            } else {
                tracing::warn!("Badge image could not be loaded: {}", img_url);
            }
            bx += badge_size + badge_margin;
        }
    }

    let pseudo_truncated = formatters::truncate_text(&user.username, 15);
    draw_text_centered_rgba(
        &mut img,
        font,
        &pseudo_truncated,
        150,
        280,
        Scale::uniform(38.0),
        white,
    );
    draw_text_centered_rgba(
        &mut img,
        font,
        &user.discord_tag,
        150,
        325,
        Scale::uniform(22.0),
        gray_label,
    );

    let formatted_join = formatters::format_discord_date(&user.joined_at);
    draw_text_centered_rgba(
        &mut img,
        font,
        LABEL_MEMBER_SINCE,
        150,
        380,
        Scale::uniform(14.0),
        gray_label,
    );
    draw_text_centered_rgba(
        &mut img,
        font,
        &formatted_join,
        150,
        405,
        Scale::uniform(18.0),
        white,
    );

    // --- DATA PROCESSING ---
    let total_messages = activity.total_messages;
    let total_vocal_decimal = activity.total_vocal_hours;
    let top_text = activity
        .favorite_text_channel
        .as_ref()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "Aucun".into());
    let top_voice = activity
        .favorite_voice_channel
        .as_ref()
        .map(|c| c.name.clone())
        .unwrap_or_else(|| "Aucun".into());
    let top_companion = activity
        .top_voice_companion
        .as_ref()
        .map(|companion| companion.username.clone())
        .unwrap_or_else(|| "Aucun".into());
    let filtered_roles: Vec<_> = user
        .roles
        .iter()
        .filter(|r| {
            r.name.to_lowercase().contains("loutre") || r.name.to_lowercase().contains("rôle")
        })
        .take(8)
        .collect();

    let grid_x = 350;
    let grid_y = 60;
    let card_w = 340;
    let card_h = 120;

    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x,
            y: grid_y,
            w: card_w,
            h: card_h,
        },
        LABEL_MESSAGES,
        &formatters::format_number(total_messages),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x + 370,
            y: grid_y,
            w: card_w,
            h: card_h,
        },
        LABEL_VOCAL_TIME,
        &formatters::format_vocal_time(total_vocal_decimal),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x,
            y: grid_y + 150,
            w: card_w,
            h: card_h,
        },
        LABEL_COMPANION,
        &formatters::truncate_text(&top_companion, 20),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x + 370,
            y: grid_y + 150,
            w: card_w,
            h: card_h,
        },
        LABEL_TEXT_CHANNEL,
        &formatters::truncate_text(&top_text, 15),
        font,
    );
    draw_stat_card(
        &mut img,
        Rect {
            x: grid_x,
            y: grid_y + 300,
            w: 710,
            h: card_h,
        },
        LABEL_VOICE_CHANNEL,
        &formatters::truncate_text(&top_voice, 40),
        font,
    );

    let roles_label_y = grid_y + 300 + card_h + 30;
    draw_text_rgba(
        &mut img,
        font,
        LABEL_ROLES_TITLE,
        grid_x as i32,
        roles_label_y as i32,
        Scale::uniform(18.0),
        gray_label,
    );

    let mut rx = grid_x as i32;
    let mut ry = roles_label_y as i32 + 35;
    for role in filtered_roles {
        let color = parse_hex_color(&role.color);
        let w = draw_pill_high_fidelity(&mut img, rx, ry, &role.name, font, color);
        rx += w + 12;
        if rx > CARD_WIDTH as i32 - 150 {
            rx = grid_x as i32;
            ry += 45;
        }
    }

    persist_in_background(img, file_path).await?;
    Ok(card(
        paths::DISCORD_SUMMARY_DIR,
        &owner,
        &file_name,
        SystemTime::now(),
    ))
}

pub fn valid_discord_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 20 && id.bytes().all(|c| c.is_ascii_digit())
}

pub fn valid_uuid(uuid: &str) -> bool {
    let clean = uuid.replace('-', "");
    clean.len() == 32
        && clean.bytes().all(|c| c.is_ascii_hexdigit())
        && (uuid.len() == 32
            || (uuid.len() == 36
                && [8, 13, 18, 23]
                    .iter()
                    .all(|&index| uuid.as_bytes()[index] == b'-')))
}

pub(super) fn card(
    directory: &str,
    owner: &str,
    file_name: &str,
    date: SystemTime,
) -> ImageResponse {
    ImageResponse {
        url: format!("/{directory}/{owner}/{file_name}"),
        generated_at: chrono::DateTime::<chrono::Utc>::from(date).to_rfc3339(),
    }
}

/// The modification date of a card is its generation date, and the cleanup keeps the newest.
pub(super) async fn mark_current(file_path: std::path::PathBuf) {
    let touched = tokio::task::spawn_blocking(move || {
        fs::File::options()
            .write(true)
            .open(file_path)?
            .set_modified(SystemTime::now())
    })
    .await;
    if !matches!(touched, Ok(Ok(()))) {
        tracing::warn!("Unable to update the date of a generated card");
    }
}

/// Latest card already published for `owner` in `directory` (see [`paths`]), if any.
pub async fn latest_card(directory: &str, owner: &str) -> Option<ImageResponse> {
    // The owner becomes a path segment.
    if !valid_discord_id(owner) && !valid_uuid(owner) {
        return None;
    }
    let mut entries = tokio::fs::read_dir(Path::new(directory).join(owner))
        .await
        .ok()?;
    let mut latest: Option<(SystemTime, String)> = None;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        // Same names as the download route: never a temporary file.
        let published = name.strip_suffix(".png").is_some_and(|hash| {
            hash.len() == 64 && hash.bytes().all(|byte| byte.is_ascii_hexdigit())
        });
        let Ok(modified) = entry.metadata().await.and_then(|data| data.modified()) else {
            continue;
        };
        if published && latest.as_ref().is_none_or(|(date, _)| modified > *date) {
            latest = Some((modified, name));
        }
    }
    latest.map(|(date, name)| card(directory, owner, &name, date))
}

/// PNG encoding and the fsync are CPU and disk bound: run them off the async workers.
pub(super) async fn persist_in_background(
    img: RgbaImage,
    file_path: std::path::PathBuf,
) -> Result<(), String> {
    tokio::task::spawn_blocking(move || persist_image(&img, &file_path))
        .await
        .map_err(|e| format!("Image publication task failed: {}", e))?
}

/// Publish only complete PNGs. Keep earlier versions available for existing links.
fn persist_image(img: &RgbaImage, file_path: &Path) -> Result<(), String> {
    let nonce = oauth2::CsrfToken::new_random();
    let temporary = file_path.with_extension(format!("{}.tmp", nonce.secret()));
    let result = (|| {
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| format!("Unable to create temporary image: {}", e))?;
        img.write_to(&mut file, image::ImageFormat::Png)
            .map_err(|e| format!("Unable to encode PNG: {}", e))?;
        file.sync_all()
            .map_err(|e| format!("Unable to flush PNG: {}", e))?;
        drop(file);
        if let Err(error) = fs::rename(&temporary, file_path) {
            // Concurrent requests may have published the same complete cache entry on Windows.
            if !file_path.is_file() {
                return Err(format!("Unable to publish PNG: {}", error));
            }
        }
        Ok(())
    })();
    if temporary.exists()
        && let Err(error) = fs::remove_file(&temporary)
    {
        tracing::warn!("Unable to remove temporary image: {}", error);
    }
    result
}

fn draw_stat_card(img: &mut RgbaImage, rect: Rect, label: &str, val: &str, font: &Font) {
    let card_bg = Rgba(COLOR_CARD_BG);
    let gray_label = Rgba(COLOR_GRAY_LABEL);
    let white = Rgba(COLOR_WHITE);
    for bx in rect.x..(rect.x + rect.w) {
        for by in rect.y..(rect.y + rect.h) {
            if bx < img.width() && by < img.height() {
                img.put_pixel(bx, by, card_bg);
            }
        }
    }
    for bx in rect.x..(rect.x + rect.w) {
        img.put_pixel(bx, rect.y + rect.h - 1, Rgba([88, 101, 242, 100]));
    }
    draw_text_rgba(
        img,
        font,
        label,
        (rect.x + 25) as i32,
        (rect.y + 25) as i32,
        Scale::uniform(15.0),
        gray_label,
    );
    draw_text_rgba(
        img,
        font,
        val,
        (rect.x + 25) as i32,
        (rect.y + 55) as i32,
        Scale::uniform(36.0),
        white,
    );
}

fn draw_pill_high_fidelity(
    img: &mut RgbaImage,
    x: i32,
    y: i32,
    text: &str,
    font: &Font,
    color: Rgba<u8>,
) -> i32 {
    let inner_bg = Rgba(COLOR_INNER_BADGE);
    let text_len = text.chars().count() as i32 * 11;
    let width = (text_len + 40).max(120);
    let height = 34;
    let radius = 17.0;
    let border_width = 2.0;

    for dx in 0..width {
        for dy in 0..height {
            let px = x + dx;
            let py = y + dy;
            if px < 0 || px >= img.width() as i32 || py < 0 || py >= img.height() as i32 {
                continue;
            }
            let cx = if dx < radius as i32 {
                radius
            } else if dx >= width - radius as i32 {
                width as f32 - radius
            } else {
                dx as f32
            };
            let cy = radius;
            let dist = ((dx as f32 - cx).powi(2) + (dy as f32 - cy).powi(2)).sqrt();
            if dist <= radius {
                let current_pixel = img.get_pixel(px as u32, py as u32);
                let mut target_color = inner_bg;
                if dist > radius - border_width {
                    let alpha = (radius - dist).clamp(0.0, 1.0);
                    let inv_alpha = 1.0 - alpha;
                    target_color = Rgba([
                        (color.0[0] as f32 * alpha + inner_bg.0[0] as f32 * inv_alpha) as u8,
                        (color.0[1] as f32 * alpha + inner_bg.0[1] as f32 * inv_alpha) as u8,
                        (color.0[2] as f32 * alpha + inner_bg.0[2] as f32 * inv_alpha) as u8,
                        255,
                    ]);
                }
                if dist > radius - 1.0 {
                    let edge_alpha = (radius - dist).clamp(0.0, 1.0);
                    let inv_edge_alpha = 1.0 - edge_alpha;
                    let fr = (target_color.0[0] as f32 * edge_alpha
                        + current_pixel.0[0] as f32 * inv_edge_alpha)
                        as u8;
                    let fg = (target_color.0[1] as f32 * edge_alpha
                        + current_pixel.0[1] as f32 * inv_edge_alpha)
                        as u8;
                    let fb = (target_color.0[2] as f32 * edge_alpha
                        + current_pixel.0[2] as f32 * inv_edge_alpha)
                        as u8;
                    img.put_pixel(px as u32, py as u32, Rgba([fr, fg, fb, 255]));
                } else {
                    img.put_pixel(px as u32, py as u32, target_color);
                }
            }
        }
    }
    draw_text_rgba(
        img,
        font,
        text,
        x + 20,
        y + 8,
        Scale::uniform(16.0),
        Rgba(COLOR_WHITE),
    );
    width
}

pub(super) fn draw_text_rgba(
    img: &mut RgbaImage,
    font: &Font,
    text: &str,
    x: i32,
    y: i32,
    scale: Scale,
    color: Rgba<u8>,
) {
    let v_metrics = font.v_metrics(scale);
    let offset = rusttype::point(x as f32, y as f32 + v_metrics.ascent);
    for glyph in font.layout(text, scale, offset) {
        if let Some(bb) = glyph.pixel_bounding_box() {
            glyph.draw(|gx, gy, gv| {
                let px = bb.min.x + gx as i32;
                let py = bb.min.y + gy as i32;
                if px >= 0 && px < img.width() as i32 && py >= 0 && py < img.height() as i32 {
                    let pixel = img.get_pixel_mut(px as u32, py as u32);
                    if gv > 0.05 {
                        let alpha = gv;
                        let inv_alpha = 1.0 - alpha;
                        pixel.0[0] =
                            (pixel.0[0] as f32 * inv_alpha + color.0[0] as f32 * alpha) as u8;
                        pixel.0[1] =
                            (pixel.0[1] as f32 * inv_alpha + color.0[1] as f32 * alpha) as u8;
                        pixel.0[2] =
                            (pixel.0[2] as f32 * inv_alpha + color.0[2] as f32 * alpha) as u8;
                        pixel.0[3] = 255;
                    }
                }
            });
        }
    }
}

/// Width in pixels of a line of text.
pub(super) fn text_width(font: &Font, text: &str, scale: Scale) -> i32 {
    font.layout(text, scale, rusttype::point(0.0, 0.0))
        .filter_map(|glyph| glyph.pixel_bounding_box().map(|b| b.max.x))
        .last()
        .unwrap_or(0)
}

pub(super) fn draw_text_centered_rgba(
    img: &mut RgbaImage,
    font: &Font,
    text: &str,
    center_x: i32,
    y: i32,
    scale: Scale,
    color: Rgba<u8>,
) {
    let start_x = center_x - (text_width(font, text, scale) / 2);
    draw_text_rgba(img, font, text, start_x, y, scale, color);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{DiscordRole, DiscordStats, DiscordUser};

    #[test]
    fn test_parse_hex_color() {
        for invalid in ["€€", "aéabc", "GGGGGG"] {
            assert_eq!(parse_hex_color(invalid), Rgba(COLOR_ACCENT_BLURPLE));
        }
        assert_eq!(parse_hex_color("#FF0000"), Rgba([255, 0, 0, 255]));
        assert_eq!(parse_hex_color("#00FF00"), Rgba([0, 255, 0, 255]));
        assert_eq!(parse_hex_color("#0000FF"), Rgba([0, 0, 255, 255]));
        // Default color for invalid hex
        assert_eq!(parse_hex_color("invalid"), Rgba(COLOR_ACCENT_BLURPLE));
    }

    #[test]
    fn test_calculate_user_hash() {
        let user1 = DiscordUser {
            id: "fsf".to_string(),
            discord_id: "123".to_string(),
            username: "User1".to_string(),
            discord_tag: "1234".to_string(),
            avatar_url: Some("http://example.com/avatar.png".to_string()),
            joined_at: "2023-01-01T00:00:00Z".to_string(),
            first_active_at: None,
            last_active_at: None,
            delete_at: None,
            is_verified: false,
            is_admin: false,
            roles: vec![DiscordRole {
                id: "1".to_string(),
                name: "Admin".to_string(),
                color: "#FF0000".to_string(),
            }],
            stats: vec![DiscordStats {
                id: "1".to_string(),
                discord_user: "123".to_string(),
                message_count: 10,
                vocal_time: "10.5".to_string(),
                date_stats: "2023-01-01".to_string(),
                voice_channels: None,
                text_channels: None,
                vocal_with: None,
                badges: None,
            }],
        };
        let user2 = user1.clone();
        assert_eq!(calculate_user_hash(&user1), calculate_user_hash(&user2));
    }

    fn minecraft_fixture() -> MinecraftPlayer {
        serde_json::from_value(serde_json::json!({
            "id": "player-record", "discord_user": "123", "platform": "java",
            "account_id": "123456781234123412341234567890ab", "playername": "Test",
            "first_connected_at": "2025-01-01", "last_connected_at": "2026-01-01"
        }))
        .unwrap()
    }

    #[test]
    fn avatar_uses_pocketbase_head_when_present() {
        let mut p = minecraft_fixture();
        p.head = "head_x1.png".into();
        p.collection_id = "col".into();
        p.id = "p1".into();
        assert_eq!(
            minecraft_avatar_url(&p, "http://pb"),
            "http://pb/api/files/col/p1/head_x1.png"
        );
    }

    #[test]
    fn avatar_falls_back_to_mc_heads() {
        let mut p = minecraft_fixture();
        p.head = String::new();
        assert_eq!(
            minecraft_avatar_url(&p, "http://pb"),
            "https://mc-heads.net/avatar/123456781234123412341234567890ab/200"
        );
    }

    #[test]
    fn minecraft_cache_includes_badges_server_metadata_and_dates() {
        let baseline = minecraft_fixture();
        let baseline_hash = calculate_minecraft_hash(&baseline).unwrap();
        let mut changed = baseline.clone();
        changed
            .server_names
            .insert("server".into(), "New name".into());
        assert_ne!(baseline_hash, calculate_minecraft_hash(&changed).unwrap());
        let mut changed = baseline.clone();
        changed
            .server_colors
            .insert("server".into(), "#ff0000".into());
        assert_ne!(baseline_hash, calculate_minecraft_hash(&changed).unwrap());
        let mut changed = baseline.clone();
        changed.first_connected_at = "2024-01-01".into();
        assert_ne!(baseline_hash, calculate_minecraft_hash(&changed).unwrap());
        let mut changed = baseline.clone();
        changed.head = "head_new.png".into();
        assert_ne!(baseline_hash, calculate_minecraft_hash(&changed).unwrap());
        let mut changed = baseline.clone();
        changed.collection_id = "other_col".into();
        assert_ne!(baseline_hash, calculate_minecraft_hash(&changed).unwrap());
        let mut changed = baseline.clone();
        changed.badges = Some(vec![
            serde_json::from_value(serde_json::json!({
                "id": "earned", "player": "player-record", "badge": "badge",
                "badge_info": {"id": "badge", "name": "Badge", "image": "badge.png"}
            }))
            .unwrap(),
        ]);
        let badge_hash = calculate_minecraft_hash(&changed).unwrap();
        assert_ne!(baseline_hash, badge_hash);
        changed.badges.as_mut().unwrap()[0].badge_info.image = "updated.png".into();
        assert_ne!(badge_hash, calculate_minecraft_hash(&changed).unwrap());
    }

    #[test]
    fn minecraft_cache_is_independent_of_map_insertion_order() {
        let mut first = minecraft_fixture();
        first.server_names.insert("a".into(), "A".into());
        first.server_names.insert("b".into(), "B".into());
        let mut second = minecraft_fixture();
        second.server_names.insert("b".into(), "B".into());
        second.server_names.insert("a".into(), "A".into());
        assert_eq!(
            calculate_minecraft_hash(&first).unwrap(),
            calculate_minecraft_hash(&second).unwrap()
        );
    }

    #[test]
    fn image_publish_is_complete_and_write_failures_preserve_previous_files() {
        let nonce = oauth2::CsrfToken::new_random();
        let directory = std::env::temp_dir().join(format!("oapi-image-test-{}", nonce.secret()));
        fs::create_dir(&directory).unwrap();
        let target = directory.join("image.png");
        let img = RgbaImage::new(2, 2);
        persist_image(&img, &target).unwrap();
        assert!(image::open(&target).is_ok());
        let previous = fs::read(&target).unwrap();
        assert!(persist_image(&img, &directory.join("missing/image.png")).is_err());
        assert_eq!(fs::read(&target).unwrap(), previous);
        assert_eq!(fs::read_dir(&directory).unwrap().count(), 1);
        fs::remove_file(target).unwrap();
        fs::remove_dir(directory).unwrap();
    }

    #[tokio::test]
    async fn latest_card_is_the_newest_published_image_of_its_owner() {
        let nonce = oauth2::CsrfToken::new_random();
        let root = std::env::temp_dir().join(format!("oapi-latest-{}", nonce.secret()));
        let owner = root.join("123");
        fs::create_dir_all(&owner).unwrap();
        let old = SystemTime::now() - std::time::Duration::from_secs(3600);
        let names = ["a", "b"].map(|digit| format!("{}.png", digit.repeat(64)));
        for name in &names {
            fs::write(owner.join(name), b"png").unwrap();
        }
        let first = owner.join(&names[0]);
        fs::File::options()
            .write(true)
            .open(&first)
            .unwrap()
            .set_modified(old)
            .unwrap();
        // Unpublished files are ignored, even when newer.
        fs::write(owner.join("b.tmp"), b"tmp").unwrap();
        fs::write(owner.join("other.png"), b"png").unwrap();
        let directory = root.to_str().unwrap();
        let latest = latest_card(directory, "123").await.unwrap();
        assert!(latest.url.ends_with(&format!("/123/{}", names[1])));
        // Asking again for unchanged data makes that card the latest one.
        fs::File::options()
            .write(true)
            .open(owner.join(&names[1]))
            .unwrap()
            .set_modified(old)
            .unwrap();
        mark_current(first).await;
        let latest = latest_card(directory, "123").await.unwrap();
        assert!(latest.url.ends_with(&format!("/123/{}", names[0])));
        assert!(chrono::DateTime::parse_from_rfc3339(&latest.generated_at).is_ok());
        assert!(latest_card(directory, "456").await.is_none());
        assert!(latest_card(directory, "..").await.is_none());
        fs::remove_dir_all(root).unwrap();
    }

    /// Rewrites the example cards shown on the website, with invented data:
    /// `cargo test regenerate_public_examples -- --ignored`
    #[tokio::test]
    #[ignore = "writes public/examples and downloads two default avatars"]
    async fn regenerate_public_examples() {
        crate::config::init();
        fs::create_dir_all("public/examples").unwrap();
        let publish = |card: ImageResponse, directory: &str, name: &str| {
            let generated = card.url.trim_start_matches('/').to_owned();
            fs::copy(generated, format!("public/examples/{name}")).unwrap();
            fs::remove_dir_all(directory).unwrap();
        };

        let user: DiscordUser = serde_json::from_value(serde_json::json!({
            "id": "example", "discord_id": "1", "username": "Loutre", "discord_tag": "loutre.exemple",
            "avatar_url": "https://cdn.discordapp.com/embed/avatars/0.png",
            "joined_at": "2024-03-12T00:00:00Z",
            "roles": [
                {"id": "1", "name": "Loutre", "color": "#8acdd8"},
                {"id": "2", "name": "Loutre Bavarde", "color": "#f1e3aa"}
            ]
        }))
        .unwrap();
        let channel = |name: &str| crate::models::discord_activity::ChannelTotal {
            id: "1".into(),
            name: name.into(),
            message_count: 0,
            vocal_hours: 0.0,
        };
        let activity = crate::models::discord_activity::DiscordActivity {
            total_messages: 4210,
            total_vocal_hours: 186.5,
            undated_records: 0,
            undated_messages: 0,
            undated_vocal_hours: 0.0,
            daily_complete: true,
            record_messages_day: None,
            record_vocal_day: None,
            records_since: "2026-05-24".into(),
            favorite_text_channel: Some(channel("général")),
            favorite_voice_channel: Some(channel("La rivière")),
            top_voice_companion: Some(crate::models::discord_activity::VoiceCompanion {
                id: "2".into(),
                username: "Castor".into(),
                records_together: 1,
            }),
            channel_counters_complete: true,
            daily: Vec::new(),
            fetched_at: String::new(),
        };
        let card = generate_discord_profile(user, &activity).await.unwrap();
        publish(card, "generated_images/discord_summary/1", "discord.png");

        // MHF_Steve, Mojang's reserved profile for the default skin.
        let uuid = "c06f89064c8a49119c29ea1dbd1aab82";
        let directory = format!("{}/{uuid}", paths::MINECRAFT_SUMMARY_DIR);
        assert!(!Path::new(&directory).exists());
        let stats = |server: &str, playtime: i64| {
            serde_json::json!({
                "id": server, "server": server, "account_id": uuid, "playtime": playtime,
                "deaths": 21, "mob_kills": 1840, "player_kills": 0, "blocks_mined": 48210,
                "blocks_placed": 31675, "total_distance": 412_300.0, "distance_walked": 0.0,
                "distance_elytra": 0.0, "distance_fligth": 0.0
            })
        };
        let player: MinecraftPlayer = serde_json::from_value(serde_json::json!({
            "id": "example", "discord_user": "1", "platform": "java", "account_id": uuid,
            "playername": "Loutre", "first_connected_at": "2024-03-15T00:00:00Z",
            "last_connected_at": "2026-01-01T00:00:00Z",
            "stats": [stats("a", 9_000_000), stats("b", 3_200_000)],
            "server_names": {"a": "La Vanilla", "b": "Cobblemon"},
            "server_colors": {"a": "#2ecc71", "b": "#e67e22"}
        }))
        .unwrap();
        let card = generate_minecraft_profile(player).await.unwrap();
        publish(card, &directory, "minecraft.png");
    }

    #[test]
    fn identifiers_reject_traversal_and_malformed_uuids() {
        assert!(valid_uuid("12345678-1234-1234-1234-1234567890ab"));
        assert!(valid_uuid("123456781234123412341234567890ab"));
        for invalid in ["../secret", "123456781234123412341234567890ab----", ""] {
            assert!(!valid_uuid(invalid));
            assert!(!valid_discord_id(invalid));
        }
        assert!(valid_discord_id("123456789012345678"));
    }
}
