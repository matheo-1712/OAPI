//! Year in review of a Discord member: Mateloutre on strike with its sign, and the member's
//! statistics on planks of the same wood, above their games and one of their screenshots.

use super::image_service::{
    FONT, card, draw_text_centered_rgba, draw_text_rgba, mark_current, persist_in_background,
    text_width, valid_discord_id,
};
use super::trainer_card::{PARTY_HEIGHT, draw_party, fill_rounded, fill_shape, fit, sprite};
use crate::models::discord_activity::{ChannelTotal, YearActivity};
use crate::models::retrospective::{
    BadgePick, CobblemonYear, Connections, GangMember, GuessYear, MinecraftTotals,
    RetrospectiveExtras, ScreenshotPick, SilhouetteYear,
};
use crate::models::{DiscordUser, ImageResponse};
use crate::utils::formatters::{format_number, format_vocal_time};
use crate::utils::image_assets::{download, download_screenshot};
use crate::utils::paths;
use image::{DynamicImage, Rgba, RgbaImage, imageops, imageops::FilterType};
use rusttype::Scale;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::LazyLock;
use std::time::SystemTime;

/// The year is written on the sign: another year needs its own artwork.
pub const YEAR: i32 = 2026;
const ARTWORK: &[u8] = include_bytes!("../../public/retrospective/2026.webp");

const WIDTH: u32 = 1100;
/// Height of the artwork, and of the card of a member without any other panel.
const HEIGHT: u32 = 650;
const FULL_HEIGHT: u32 = 2304;
/// First panel below the artwork, whose cut bottom it hides.
const PANELS_TOP: u32 = 634;
const GAMES_HEIGHT: u32 = 226;
const COMMUNITY_HEIGHT: u32 = 160;
const MINECRAFT_HEIGHT: u32 = 84;
/// Added to the Minecraft part by the counters of the worlds.
const COUNTERS_HEIGHT: u32 = 124;
/// Cobblemon panel without the party, which adds its own height.
const COBBLEMON_HEIGHT: u32 = 194;
const PHOTO_HEIGHT: u32 = 476;
const BADGE_SIZE: u32 = 72;
/// Distance between two badges.
const BADGE_STEP: u32 = 80;
/// Size of the screenshot, in 16:9.
const PHOTO: (u32, u32) = (752, 423);
const AVATAR_SIZE: u32 = 60;
const GANG_AVATAR_SIZE: u32 = 76;

// Colours picked from the artwork.
const NAVY: Rgba<u8> = Rgba([52, 80, 122, 255]);
const NAVY_RAY: Rgba<u8> = Rgba([62, 93, 139, 255]);
const OUTLINE: Rgba<u8> = Rgba([20, 18, 18, 255]);
const WOOD: Rgba<u8> = Rgba([244, 221, 128, 255]);
const WOOD_SHADE: Rgba<u8> = Rgba([208, 146, 90, 255]);
const WOOD_LINE: Rgba<u8> = Rgba([214, 180, 98, 255]);
const BARK: Rgba<u8> = Rgba([98, 62, 24, 255]);
const VEST: Rgba<u8> = Rgba([248, 255, 88, 255]);
const VEST_SHADE: Rgba<u8> = Rgba([171, 179, 71, 255]);
const REFLECTIVE: Rgba<u8> = Rgba([222, 222, 222, 255]);
const VEST_LABEL: Rgba<u8> = Rgba([82, 87, 22, 255]);
const BERET: Rgba<u8> = Rgba([38, 37, 38, 255]);
const FUR: Rgba<u8> = Rgba([110, 201, 222, 255]);
const FUR_SHADE: Rgba<u8> = Rgba([74, 143, 176, 255]);
const FUR_LABEL: Rgba<u8> = Rgba([20, 58, 78, 255]);
const CHALK: Rgba<u8> = Rgba([236, 236, 236, 255]);

const MONTHS: [&str; 12] = [
    "janvier",
    "février",
    "mars",
    "avril",
    "mai",
    "juin",
    "juillet",
    "août",
    "septembre",
    "octobre",
    "novembre",
    "décembre",
];

/// Background and artwork, the same on every card. The sign and the legs are cut in the
/// artwork: it stands against the top and left edges, and a panel hides its bottom.
static SCENE: LazyLock<RgbaImage> = LazyLock::new(|| {
    let mut img = RgbaImage::from_pixel(WIDTH, FULL_HEIGHT, NAVY);
    let ray = std::f32::consts::TAU / 24.0;
    fill_shape(&mut img, (0, 0, WIDTH, FULL_HEIGHT), NAVY_RAY, |x, y| {
        ((y - 340.0).atan2(x - 380.0) / ray).rem_euclid(2.0) < 1.0
    });
    let artwork = image::load_from_memory(ARTWORK).expect("Invalid retrospective artwork");
    let artwork = artwork.resize_exact(HEIGHT, HEIGHT, FilterType::Lanczos3);
    imageops::overlay(&mut img, &artwork.to_rgba8(), 0, 0);
    img
});

/// Text without the characters missing from the font: channel names are full of emojis.
fn printable(text: &str) -> String {
    let known: String = text
        .chars()
        .filter(|c| *c == ' ' || FONT.glyph(*c).id().0 != 0)
        .collect();
    let known = known.trim_matches(|c: char| !c.is_alphanumeric() && !"()[]_.!?".contains(c));
    if known.is_empty() { "Sans nom" } else { known }.to_owned()
}

/// "14 juin" for "2026-06-14".
fn day_name(date: &str) -> String {
    let part = |range| date.get(range).and_then(|text: &str| text.parse().ok());
    match (part(8..10), part(5..7)) {
        (Some(day), Some(month @ 1..=12)) => {
            let ordinal = if day == 1 { "er" } else { "" };
            format!("{day}{ordinal} {}", MONTHS[month - 1])
        }
        _ => date.to_owned(),
    }
}

fn plural(count: i64, word: &str) -> String {
    let ending = if count > 1 { "s" } else { "" };
    format!("{} {word}{ending}", format_number(count))
}

/// Outlined plank, darker at the bottom like the sign.
fn plank(
    img: &mut RgbaImage,
    (x, y, w, h): (u32, u32, u32, u32),
    color: Rgba<u8>,
    shade: Rgba<u8>,
) {
    fill_rounded(img, (x, y, w, h), 9.0, OUTLINE);
    fill_rounded(img, (x + 3, y + 3, w - 6, h - 6), 6.0, shade);
    fill_rounded(img, (x + 3, y + 3, w - 6, h - 12), 6.0, color);
}

fn file_name(
    user: &DiscordUser,
    activity: &YearActivity,
    extras: &RetrospectiveExtras,
    complete: bool,
) -> Result<String, String> {
    // Version the drawing, so a new design replaces the cards already generated.
    let mut activity = activity.clone();
    activity.fetched_at.clear();
    let data = serde_json::to_vec(&(
        "retrospective-v5",
        &user.username,
        &user.avatar_url,
        activity,
        extras,
        complete,
    ))
    .map_err(|e| format!("Unable to hash retrospective: {e}"))?;
    Ok(format!("{:x}.png", Sha256::digest(data)))
}

/// Service for generating the retrospective card of a Discord member.
pub async fn generate_retrospective_card(
    user: &DiscordUser,
    activity: YearActivity,
    extras: RetrospectiveExtras,
) -> Result<ImageResponse, String> {
    if !valid_discord_id(&user.discord_id) {
        return Err("Invalid Discord ID in database".into());
    }
    let directory = Path::new(paths::RETROSPECTIVE_DIR).join(&user.discord_id);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|e| format!("Unable to create image directory: {e}"))?;
    let publish = |name: &str| {
        card(
            paths::RETROSPECTIVE_DIR,
            &user.discord_id,
            name,
            SystemTime::now(),
        )
    };
    let name = file_name(user, &activity, &extras, true)?;
    let path = directory.join(&name);
    // Same data as an existing card: it is up to date as of now.
    if tokio::fs::try_exists(&path).await.unwrap_or(false) {
        mark_current(path).await;
        return Ok(publish(&name));
    }
    let avatar = match user.avatar_url.as_deref().filter(|url| !url.is_empty()) {
        Some(url) => download_avatar(url, AVATAR_SIZE).await,
        None => None,
    };
    let screenshot = extras.screenshot.as_ref();
    let photo = match screenshot {
        Some(screenshot) => download_screenshot(&screenshot.url).await,
        None => None,
    };
    let downloads: Vec<_> = shown_badges(&extras)
        .iter()
        .map(|badge| {
            let url = badge.url.clone();
            tokio::spawn(async move {
                let badge = download(&url).await?;
                Some(
                    badge
                        .resize(BADGE_SIZE, BADGE_SIZE, FilterType::Lanczos3)
                        .to_rgba8(),
                )
            })
        })
        .collect();
    let mut badges = Vec::new();
    for download in downloads {
        badges.push(download.await.ok().flatten());
    }
    let downloads: Vec<_> = extras
        .gang
        .iter()
        .map(|member| {
            let url = member.avatar_url.clone();
            url.map(|url| {
                tokio::spawn(async move { download_avatar(&url, GANG_AVATAR_SIZE).await })
            })
        })
        .collect();
    let mut gang = Vec::new();
    // A member without an avatar misses nothing.
    let mut gang_found = true;
    for download in downloads {
        let avatar = match download {
            Some(download) => {
                let avatar = download.await.ok().flatten();
                gang_found &= avatar.is_some();
                avatar
            }
            None => None,
        };
        gang.push(avatar);
    }
    let party = extras.cobblemon.iter().flat_map(|year| &year.party);
    let downloads: Vec<_> = party
        .map(|place| place.clone().map(|pokemon| tokio::spawn(sprite(pokemon))))
        .collect();
    let mut sprites = Vec::new();
    // An empty place needs no sprite.
    let mut sprites_found = true;
    for download in downloads {
        let sprite = match download {
            Some(download) => {
                let sprite = download.await.ok().flatten();
                sprites_found &= sprite.is_some();
                sprite
            }
            None => None,
        };
        sprites.push(sprite);
    }
    if photo.is_none() && screenshot.is_some() {
        tracing::warn!("Screenshot unavailable for a retrospective card");
    }
    // A card missing an image gets another name: the next request tries again.
    let expected = user.avatar_url.as_ref().is_some_and(|url| !url.is_empty());
    let complete = (avatar.is_some() || !expected)
        && (photo.is_some() || screenshot.is_none())
        && badges.iter().all(Option::is_some)
        && sprites_found
        && gang_found;
    let name = file_name(user, &activity, &extras, complete)?;
    let username = user.username.clone();
    let img = tokio::task::spawn_blocking(move || {
        let pictures = Pictures {
            avatar,
            photo,
            badges,
            sprites,
            gang,
        };
        draw_card(&username, &activity, &extras, &pictures)
    })
    .await
    .map_err(|e| format!("Retrospective task failed: {e}"))?;
    persist_in_background(img, directory.join(&name)).await?;
    Ok(publish(&name))
}

/// Round avatar with an outline.
fn draw_avatar(img: &mut RgbaImage, avatar: &RgbaImage, x: u32, y: u32) {
    let size = avatar.width();
    let radius = size as f32 / 2.0;
    let disc = (x - 3, y - 3, size + 6, size + 6);
    fill_rounded(img, disc, radius + 3.0, OUTLINE);
    // The avatar covers the disc, whose smooth edge stays visible around it.
    for (ax, ay, pixel) in avatar.enumerate_pixels() {
        let distance = (ax as f32 + 0.5 - radius).hypot(ay as f32 + 0.5 - radius);
        let alpha = (radius - distance).clamp(0.0, 1.0) * f32::from(pixel[3]) / 255.0;
        let target = img.get_pixel_mut(x + ax, y + ay);
        for channel in 0..3 {
            target[channel] = (f32::from(target[channel]) * (1.0 - alpha)
                + f32::from(pixel[channel]) * alpha)
                .round() as u8;
        }
    }
}

/// Avatar resized for the card. Discord also serves animated avatars as a still PNG, far
/// lighter than the GIF.
async fn download_avatar(url: &str, size: u32) -> Option<RgbaImage> {
    let still = if url.starts_with("https://cdn.discordapp.com/") {
        url.replacen(".gif", ".png", 1)
    } else {
        url.to_owned()
    };
    let avatar = download(&still).await?;
    Some(
        avatar
            .resize_exact(size, size, FilterType::Lanczos3)
            .to_rgba8(),
    )
}

fn draw(
    username: &str,
    avatar: Option<&RgbaImage>,
    activity: &YearActivity,
    gang: &[GangMember],
) -> RgbaImage {
    let font = &*FONT;
    let size = Scale::uniform;
    let mut img = SCENE.clone();

    // --- MEMBER ---
    plank(&mut img, (650, 30, 420, 92), WOOD, WOOD_SHADE);
    let mut left = 672;
    if let Some(avatar) = avatar {
        draw_avatar(&mut img, avatar, 668, 43);
        left = 746;
    }
    let name = fit(&printable(username), size(34.0), 1050 - left);
    draw_text_rgba(&mut img, font, &name, left, 42, size(34.0), OUTLINE);
    let days = if activity.active_days > 1 {
        "jours actifs"
    } else {
        "jour actif"
    };
    let days = format!("{} {days} en {}", activity.active_days, activity.year);
    draw_text_rgba(&mut img, font, &days, left, 80, size(20.0), BARK);

    // --- TOTALS, ON THE VEST ---
    plank(&mut img, (644, 132, 426, 108), VEST, VEST_SHADE);
    for y in 141..147 {
        for x in 647..1067 {
            img.put_pixel(x, y, REFLECTIVE);
        }
    }
    for y in 147..231 {
        for x in 854..860 {
            img.put_pixel(x, y, REFLECTIVE);
        }
    }
    for (center, label, value) in [
        (750, "MESSAGES", format_number(activity.total_messages)),
        (
            964,
            "EN VOCAL",
            format_vocal_time(activity.total_vocal_hours),
        ),
    ] {
        let value = fit(&value, size(36.0), 190);
        draw_text_centered_rgba(&mut img, font, &value, center, 158, size(36.0), OUTLINE);
        draw_text_centered_rgba(&mut img, font, label, center, 202, size(17.0), VEST_LABEL);
    }

    // --- FAVOURITES ---
    plank(&mut img, (650, 250, 420, 200), WOOD, WOOD_SHADE);
    let channel = |channel: &Option<ChannelTotal>| {
        channel
            .as_ref()
            .map_or_else(|| "Aucun".into(), |channel| printable(&channel.name))
    };
    let record = match (&activity.record_messages_day, &activity.record_vocal_day) {
        (Some(day), _) => format!(
            "{}, {}",
            day_name(&day.date),
            plural(day.message_count, "message")
        ),
        (None, Some(day)) => format!(
            "{}, {} en vocal",
            day_name(&day.date),
            format_vocal_time(day.vocal_hours)
        ),
        (None, None) => "Aucune".into(),
    };
    // The same name as in the gang panel.
    let companion = match (gang.first(), &activity.top_voice_companion) {
        (Some(friend), _) => printable(&friend.name),
        (None, Some(friend)) => printable(&friend.username),
        (None, None) => "Aucun".into(),
    };
    let rows = [
        ("Meilleur ami loutre", companion),
        ("Salon texte", channel(&activity.favorite_text_channel)),
        ("Salon vocal", channel(&activity.favorite_voice_channel)),
        ("Record", record),
    ];
    for (index, (label, value)) in rows.iter().enumerate() {
        let y = 257 + index as i32 * 46;
        if index > 0 {
            for x in 653..1067 {
                for line in 0..2 {
                    img.put_pixel(x, (y + line) as u32, WOOD_LINE);
                }
            }
        }
        draw_text_rgba(&mut img, font, label, 672, y + 14, size(19.0), BARK);
        let width = 1050 - 672 - text_width(font, label, size(19.0)) - 20;
        let value = fit(value, size(22.0), width);
        let x = 1050 - text_width(font, &value, size(22.0));
        draw_text_rgba(&mut img, font, &value, x, y + 12, size(22.0), OUTLINE);
    }

    // --- MONTHS ---
    plank(&mut img, (644, 460, 426, 160), BERET, OUTLINE);
    // Members who only talk get their hours, everybody else their messages.
    let written = activity.total_messages > 0;
    let title = if written {
        "Messages par mois"
    } else {
        "Heures en vocal par mois"
    };
    draw_text_rgba(&mut img, font, title, 666, 472, size(18.0), CHALK);
    let values: Vec<f64> = activity
        .months
        .iter()
        .map(|month| {
            if written {
                month.message_count as f64
            } else {
                month.vocal_hours
            }
        })
        .collect();
    let highest = values.iter().copied().fold(0.0, f64::max);
    let best = values.iter().position(|value| *value == highest);
    if let Some(best) = best.filter(|_| highest > 0.0) {
        let value = if written {
            format_number(highest as i64)
        } else {
            format_vocal_time(highest)
        };
        let text = format!("{} : {value}", MONTHS[best]);
        let x = 1050 - text_width(font, &text, size(18.0));
        draw_text_rgba(&mut img, font, &text, x, 472, size(18.0), FUR);
    }
    const BAR_HEIGHT: f64 = 76.0;
    for (month, value) in values.iter().enumerate() {
        let x = 666 + month as u32 * 32;
        let color = if Some(month) == best { FUR } else { VEST };
        // A quiet month keeps a visible foot, an empty one only the axis.
        if *value > 0.0 {
            let height = ((value / highest * BAR_HEIGHT).round() as u32).max(3);
            fill_rounded(
                &mut img,
                (x, 580 - height, 26, height),
                3.0_f32.min(height as f32 / 2.0),
                color,
            );
        }
        for dx in 0..26 {
            img.put_pixel(x + dx, 582, VEST_SHADE);
        }
        let initial: String = MONTHS[month]
            .chars()
            .take(1)
            .flat_map(char::to_uppercase)
            .collect();
        draw_text_centered_rgba(
            &mut img,
            font,
            &initial,
            x as i32 + 13,
            588,
            size(16.0),
            CHALK,
        );
    }
    img
}

/// Downloaded images; a missing one leaves its place empty.
#[derive(Default)]
struct Pictures {
    avatar: Option<RgbaImage>,
    photo: Option<DynamicImage>,
    /// In the order of [`shown_badges`].
    badges: Vec<Option<RgbaImage>>,
    /// In the order of the Cobblemon party.
    sprites: Vec<Option<RgbaImage>>,
    /// In the order of the gang.
    gang: Vec<Option<RgbaImage>>,
}

/// Badges with a place in the row, the last one being left to the count of the others.
fn shown_badges(extras: &RetrospectiveExtras) -> &[BadgePick] {
    const PLACES: usize = ((WIDTH - 100) / BADGE_STEP) as usize;
    let shown = if extras.badges.len() > PLACES {
        PLACES - 1
    } else {
        extras.badges.len()
    };
    &extras.badges[..shown]
}

/// Whole card: the panels without anything to show are left out, and the card is shorter.
fn draw_card(
    username: &str,
    activity: &YearActivity,
    extras: &RetrospectiveExtras,
    pictures: &Pictures,
) -> RgbaImage {
    let mut img = draw(username, pictures.avatar.as_ref(), activity, &extras.gang);
    let mut top = PANELS_TOP;
    if !extras.gang.is_empty() {
        draw_gang(&mut img, top, &extras.gang, &pictures.gang);
        top += COMMUNITY_HEIGHT + 10;
    }
    if extras.has_games() {
        draw_guess(&mut img, top, &extras.guess);
        draw_silhouette(&mut img, top, &extras.silhouette);
        top += GAMES_HEIGHT + 10;
    }
    if !extras.badges.is_empty() {
        draw_badges(&mut img, top, extras, &pictures.badges);
        top += COMMUNITY_HEIGHT + 10;
    }
    let (connections, minecraft) = (extras.connections.as_ref(), extras.minecraft.as_ref());
    if connections.is_some() || minecraft.is_some() || extras.cobblemon.is_some() {
        top += draw_minecraft(&mut img, top, connections, minecraft) + 10;
    }
    if let Some(cobblemon) = &extras.cobblemon {
        top += draw_cobblemon(&mut img, top, cobblemon, &pictures.sprites) + 10;
    }
    if let Some(screenshot) = &extras.screenshot {
        draw_screenshot(
            &mut img,
            top,
            screenshot,
            pictures.photo.as_ref(),
            activity.year,
        );
        top += PHOTO_HEIGHT + 10;
    }
    let height = if top == PANELS_TOP { HEIGHT } else { top + 20 };
    imageops::crop_imm(&img, 0, 0, WIDTH, height).to_image()
}

/// "4,2" for 4.2: one decimal, none when it is zero.
fn decimal(value: f64) -> String {
    let text = format!("{value:.1}").replace('.', ",");
    text.strip_suffix(",0").map(str::to_owned).unwrap_or(text)
}

fn seconds(milliseconds: f64) -> String {
    let seconds = milliseconds / 1000.0;
    if seconds < 60.0 {
        format!("{} s", decimal(seconds))
    } else {
        format_vocal_time(seconds / 3600.0)
    }
}

/// Name of a Pokémon, as stored but starting with a capital letter.
fn pokemon(name: &str) -> String {
    let name = printable(name);
    let mut letters = name.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// Colours of the text of a game panel: title, numbers, then labels and lines.
type GameColors = [Rgba<u8>; 3];

/// Title, three numbers with their label, then two lines.
fn draw_game(
    img: &mut RgbaImage,
    (x, top, w): (u32, u32, u32),
    title: &str,
    numbers: [(String, &str); 3],
    lines: [String; 2],
    [title_color, number_color, label_color]: GameColors,
) {
    let font = &*FONT;
    let size = Scale::uniform;
    let (x, top, w) = (x as i32, top as i32, w as i32);
    draw_text_rgba(img, font, title, x + 24, top + 16, size(27.0), title_color);
    let column = w / 3;
    for (index, (value, label)) in (0..).zip(&numbers) {
        let center = x + column / 2 + index * column;
        let value = fit(value, size(46.0), column - 16);
        draw_text_centered_rgba(
            img,
            font,
            &value,
            center,
            top + 58,
            size(46.0),
            number_color,
        );
        draw_text_centered_rgba(img, font, label, center, top + 107, size(18.0), label_color);
    }
    for (index, line) in (0..).zip(&lines) {
        let line = fit(line, size(20.0), w - 48);
        let y = top + 148 + index * 30;
        draw_text_rgba(img, font, &line, x + 24, y, size(20.0), label_color);
    }
}

fn draw_guess(img: &mut RgbaImage, top: u32, guess: &GuessYear) {
    let (x, w) = (30, 518);
    plank(img, (x, top, w, GAMES_HEIGHT), WOOD, WOOD_SHADE);
    let best = match &guess.best {
        Some((name, tries)) => format!(
            "Meilleure partie : {} en {}",
            pokemon(name),
            plural(*tries, "essai")
        ),
        None => "Aucun Pokémon trouvé cette année".into(),
    };
    let rate = if guess.played > 0 {
        let rate = guess.found as f64 * 100.0 / guess.played as f64;
        format!("Taux de réussite : {} %", rate.round())
    } else {
        String::new()
    };
    draw_game(
        img,
        (x, top, w),
        "PokéDeviner",
        [
            (
                format_number(guess.played as i64),
                if guess.played > 1 {
                    "parties"
                } else {
                    "partie"
                },
            ),
            (
                format_number(guess.found as i64),
                if guess.found > 1 {
                    "trouvés"
                } else {
                    "trouvé"
                },
            ),
            (
                guess.average_tries.map_or_else(|| "–".into(), decimal),
                "essais en moyenne",
            ),
        ],
        [best, rate],
        [OUTLINE, OUTLINE, BARK],
    );
}

fn draw_silhouette(img: &mut RgbaImage, top: u32, silhouette: &SilhouetteYear) {
    let (x, w) = (558, 512);
    plank(img, (x, top, w, GAMES_HEIGHT), BERET, OUTLINE);
    let best = match &silhouette.best {
        Some((name, time)) if name.trim().is_empty() => format!("Record : {}", seconds(*time)),
        Some((name, time)) => format!("Record : {} sur {}", seconds(*time), pokemon(name)),
        None => "Aucune silhouette trouvée cette année".into(),
    };
    let hosted = match silhouette.hosted {
        0 => "Aucune partie lancée".into(),
        hosted => format!(
            "{} lancée{}, dont {} trouvée{}",
            plural(hosted as i64, "partie"),
            if hosted > 1 { "s" } else { "" },
            format_number(silhouette.hosted_found as i64),
            if silhouette.hosted_found > 1 { "s" } else { "" },
        ),
    };
    draw_game(
        img,
        (x, top, w),
        "PokéSilhouette",
        [
            (
                format_number(silhouette.found as i64),
                if silhouette.found > 1 {
                    "trouvées"
                } else {
                    "trouvée"
                },
            ),
            (
                format_number(silhouette.first_places as i64),
                if silhouette.first_places > 1 {
                    "victoires"
                } else {
                    "victoire"
                },
            ),
            (
                silhouette.average_ms.map_or_else(|| "–".into(), seconds),
                "en moyenne",
            ),
        ],
        [best, hosted],
        [CHALK, VEST, CHALK],
    );
}

/// The members most often met in voice, side by side.
fn draw_gang(img: &mut RgbaImage, top: u32, gang: &[GangMember], avatars: &[Option<RgbaImage>]) {
    let (font, size) = (&*FONT, Scale::uniform);
    plank(img, (30, top, 1040, COMMUNITY_HEIGHT), FUR, FUR_SHADE);
    let (text_top, y) = (top as i32, top + 58);
    draw_text_rgba(
        img,
        font,
        "Gang de loutres",
        54,
        text_top + 14,
        size(27.0),
        OUTLINE,
    );
    let hint = "le plus souvent en vocal ensemble";
    let x = 1046 - text_width(font, hint, size(19.0));
    draw_text_rgba(img, font, hint, x, text_top + 19, size(19.0), FUR_LABEL);
    for (index, member) in gang.iter().enumerate() {
        let x = 57 + index as u32 * 250;
        let name = printable(&member.name);
        match avatars.get(index).and_then(Option::as_ref) {
            Some(avatar) => draw_avatar(img, avatar, x, y),
            None => {
                let blank = RgbaImage::from_pixel(GANG_AVATAR_SIZE, GANG_AVATAR_SIZE, NAVY);
                draw_avatar(img, &blank, x, y);
                let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
                let center = (x + GANG_AVATAR_SIZE / 2) as i32;
                let middle = y as i32 + 18;
                draw_text_centered_rgba(img, font, &initial, center, middle, size(40.0), CHALK);
            }
        }
        let left = (x + GANG_AVATAR_SIZE) as i32 + 14;
        let name = fit(&name, size(24.0), 146);
        draw_text_rgba(img, font, &name, left, y as i32 + 13, size(24.0), OUTLINE);
        let days = plural(member.days as i64, "jour");
        draw_text_rgba(img, font, &days, left, y as i32 + 42, size(19.0), FUR_LABEL);
    }
}

fn draw_badges(
    img: &mut RgbaImage,
    top: u32,
    extras: &RetrospectiveExtras,
    pictures: &[Option<RgbaImage>],
) {
    let font = &*FONT;
    let size = Scale::uniform;
    plank(img, (30, top, 1040, COMMUNITY_HEIGHT), VEST, VEST_SHADE);
    let count = extras.badges.len();
    let earned = if count > 1 { "obtenus" } else { "obtenu" };
    let title = format!("{} {earned}", plural(count as i64, "badge"));
    draw_text_rgba(img, font, &title, 54, top as i32 + 14, size(27.0), OUTLINE);
    let (mut x, y) = (54, top + 60);
    let shown = shown_badges(extras).len();
    for index in 0..shown {
        match pictures.get(index).and_then(Option::as_ref) {
            Some(badge) => {
                // Centred: a badge may not be square.
                let left = x + (BADGE_SIZE - badge.width().min(BADGE_SIZE)) / 2;
                let above = y + (BADGE_SIZE - badge.height().min(BADGE_SIZE)) / 2;
                imageops::overlay(img, badge, i64::from(left), i64::from(above));
            }
            None => fill_rounded(img, (x, y, BADGE_SIZE, BADGE_SIZE), 12.0, VEST_SHADE),
        }
        x += BADGE_STEP;
    }
    if count > shown {
        let others = format!("+{}", count - shown);
        let center = (x + BADGE_SIZE / 2) as i32;
        draw_text_centered_rgba(
            img,
            font,
            &others,
            center,
            y as i32 + 20,
            size(32.0),
            VEST_LABEL,
        );
    }
}

/// Six numbers with their label, side by side over the whole panel.
fn draw_numbers(
    img: &mut RgbaImage,
    y: i32,
    numbers: [(String, &str); 6],
    [number_color, label_color]: [Rgba<u8>; 2],
) {
    let (font, size) = (&*FONT, Scale::uniform);
    for (index, (value, label)) in (0..).zip(&numbers) {
        let center = 30 + 86 + index * 173;
        // Millions are written smaller rather than cut.
        let mut height = 44.0;
        while height > 20.0 && text_width(font, value, size(height)) > 136 {
            height -= 1.0;
        }
        let lower = ((44.0 - height) * 0.7) as i32;
        draw_text_centered_rgba(
            img,
            font,
            value,
            center,
            y + lower,
            size(height),
            number_color,
        );
        draw_text_centered_rgba(img, font, label, center, y + 48, size(18.0), label_color);
    }
}

/// The three most played worlds, then how many others: "A, B, C et 2 autres".
fn world_list(names: &[String]) -> String {
    let shown = names.len().min(3);
    let list = names[..shown].join(", ");
    match names.len() - shown {
        0 => list,
        1 => format!("{list} et 1 autre"),
        others => format!("{list} et {others} autres"),
    }
}

/// Title of the Minecraft part, with the connections to the servers and the counters of all
/// the worlds; returns the height of the panel.
fn draw_minecraft(
    img: &mut RgbaImage,
    top: u32,
    connections: Option<&Connections>,
    minecraft: Option<&MinecraftTotals>,
) -> u32 {
    let (font, size) = (&*FONT, Scale::uniform);
    let height = MINECRAFT_HEIGHT + minecraft.map_or(0, |_| COUNTERS_HEIGHT);
    plank(img, (30, top, 1040, height), FUR, FUR_SHADE);
    let top = top as i32;
    draw_text_rgba(img, font, "Minecraft", 54, top + 20, size(40.0), OUTLINE);
    if let Some(connections) = connections {
        let mut line = |text: &str, y: i32, height: f32, color| {
            let text = fit(text, size(height), 720);
            let x = 1046 - text_width(font, &text, size(height));
            draw_text_rgba(img, font, &text, x, top + y, size(height), color);
        };
        let count = plural(connections.count as i64, "connexion");
        match &connections.favorite {
            Some(server) => {
                let days = plural(connections.days as i64, "jour");
                line(&format!("{count} sur {days}"), 12, 27.0, OUTLINE);
                let visited = plural(connections.servers as i64, "serveur");
                let ending = if connections.servers > 1 { "s" } else { "" };
                let favorite = printable(server);
                let servers = format!("{visited} visité{ending}, surtout {favorite}");
                line(&servers, 45, 20.0, FUR_LABEL);
            }
            None => line(&format!("{count} à nos serveurs"), 26, 27.0, OUTLINE),
        }
    }
    if let Some(minecraft) = minecraft {
        let number = |value: i64| format_number(value);
        let deaths = if minecraft.deaths > 1 {
            "morts"
        } else {
            "mort"
        };
        let numbers = [
            // Whole hours: the minutes would not fit beside hundreds of hours.
            (
                format!("{} h", number(minecraft.playtime_seconds / 3600)),
                "de jeu",
            ),
            (number(minecraft.blocks_mined), "blocs minés"),
            (number(minecraft.blocks_placed), "blocs posés"),
            (number(minecraft.mob_kills), "mobs tués"),
            (number(minecraft.deaths), deaths),
            (format!("{} km", number(minecraft.distance_km)), "parcourus"),
        ];
        draw_numbers(img, top + 82, numbers, [OUTLINE, FUR_LABEL]);
        let names: Vec<_> = minecraft
            .worlds
            .iter()
            .map(|name| printable(name))
            .collect();
        let text = format!("Depuis l’ouverture des mondes : {}", world_list(&names));
        let text = fit(&text, size(19.0), 992);
        draw_text_rgba(img, font, &text, 54, top + 168, size(19.0), FUR_LABEL);
    }
    height
}

/// Cobblemon progress above the party; returns the height of the panel.
fn draw_cobblemon(
    img: &mut RgbaImage,
    top: u32,
    cobblemon: &CobblemonYear,
    sprites: &[Option<RgbaImage>],
) -> u32 {
    let (font, size) = (&*FONT, Scale::uniform);
    let has_party = cobblemon.party.iter().any(Option::is_some);
    let height = COBBLEMON_HEIGHT + if has_party { PARTY_HEIGHT + 12 } else { 0 };
    plank(img, (30, top, 1040, height), BERET, OUTLINE);
    let y = top as i32;
    draw_text_rgba(img, font, "Cobblemon", 54, y + 16, size(27.0), CHALK);
    if !cobblemon.world.is_empty() {
        let world = fit(&printable(&cobblemon.world), size(20.0), 700);
        let x = 1046 - text_width(font, &world, size(20.0));
        draw_text_rgba(img, font, &world, x, y + 20, size(20.0), FUR);
    }
    let numbers = [
        (cobblemon.captures, "capture", "captures"),
        (cobblemon.shiny_captures, "shiny capturé", "shiny capturés"),
        (cobblemon.pokedex_caught, "au Pokédex", "au Pokédex"),
        (cobblemon.battles_won, "combat gagné", "combats gagnés"),
        (cobblemon.evolutions, "évolution", "évolutions"),
        (cobblemon.trades, "échange", "échanges"),
    ]
    .map(|(count, one, more)| (format_number(count), if count > 1 { more } else { one }));
    draw_numbers(img, y + 58, numbers, [VEST, CHALK]);
    if let Some((name, count)) = &cobblemon.favorite_type {
        let text = format!("Type le plus capturé : {name} ({})", format_number(*count));
        draw_text_rgba(img, font, &text, 54, y + 146, size(20.0), CHALK);
    }
    let battles = format!(
        "Victoires : {} contre des sauvages, {} contre des joueurs",
        format_number(cobblemon.battles_won_wild),
        format_number(cobblemon.battles_won_pvp)
    );
    let x = 1046 - text_width(font, &battles, size(20.0));
    draw_text_rgba(img, font, &battles, x, y + 146, size(20.0), CHALK);
    if has_party {
        let area = (54, top + 182, 992);
        draw_party(img, area, &cobblemon.party, sprites, [NAVY, NAVY_RAY]);
    }
    height
}

/// How many screenshots the member posted, and the one drawn at random.
fn draw_screenshot(
    img: &mut RgbaImage,
    top: u32,
    screenshot: &ScreenshotPick,
    photo: Option<&DynamicImage>,
    year: i32,
) {
    let font = &*FONT;
    let size = Scale::uniform;
    plank(img, (30, top, 1040, PHOTO_HEIGHT), WOOD, WOOD_SHADE);
    let (w, h) = PHOTO;
    let (x, y) = (54, top + 24);
    fill_rounded(img, (x - 4, y - 4, w + 8, h + 8), 6.0, OUTLINE);
    match photo {
        Some(photo) => {
            // Transparent screenshots stay on the dark frame.
            let photo = photo.resize_to_fill(w, h, FilterType::Lanczos3).to_rgba8();
            imageops::overlay(img, &photo, i64::from(x), i64::from(y));
        }
        None => draw_text_centered_rgba(
            img,
            font,
            "Image indisponible",
            (x + w / 2) as i32,
            (y + h / 2) as i32 - 12,
            size(24.0),
            CHALK,
        ),
    }

    const CENTER: i32 = 936;
    let mut line = |text: &str, y: i32, height: f32, color| {
        let y = y + top as i32;
        let text = fit(text, size(height), 226);
        draw_text_centered_rgba(img, font, &text, CENTER, y, size(height), color);
    };
    let plural = screenshot.count > 1;
    line(&format_number(screenshot.count as i64), 38, 92.0, OUTLINE);
    line(
        if plural { "screenshots" } else { "screenshot" },
        134,
        30.0,
        OUTLINE,
    );
    let posted = if plural { "postés" } else { "posté" };
    line(&format!("{posted} sur le site en {year}"), 172, 19.0, BARK);

    line("Tiré au hasard", 302, 19.0, BARK);
    let mut y = 328;
    let name = screenshot.name.trim();
    if !name.is_empty() {
        line(&printable(name), y, 26.0, OUTLINE);
        y += 36;
    }
    if !screenshot.server.is_empty() {
        line(&printable(&screenshot.server), y, 21.0, OUTLINE);
        y += 32;
    }
    line(&day_name(&screenshot.date), y, 19.0, BARK);
    for x in 846..1026 {
        for y in top + 282..top + 284 {
            img.put_pixel(x, y, WOOD_LINE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DiscordStats;
    use crate::models::cobblemon::StoredPokemon;
    use crate::services::discord_activity::aggregate_year;

    fn stat(date: &str, messages: i64, hours: f64) -> DiscordStats {
        serde_json::from_value(serde_json::json!({
            "id": "row", "discord_user": "1", "date_stats": date,
            "message_count": messages, "vocal_time": hours.to_string(),
            "text_channels": [{"id": "t", "name": "💬・général", "nb_message": messages}],
            "voice_channels": [{"id": "v", "name": "🌊 La rivière", "vocal_time": hours}],
            "vocal_with": [{"id": "2", "username": "Castor"}]
        }))
        .unwrap()
    }

    fn member(avatar_url: Option<&str>) -> DiscordUser {
        serde_json::from_value(serde_json::json!({
            "id": "example", "discord_id": "1", "username": "Loutre",
            "discord_tag": "loutre.exemple", "avatar_url": avatar_url,
            "joined_at": "2024-03-12T00:00:00Z"
        }))
        .unwrap()
    }

    fn screenshot() -> ScreenshotPick {
        ScreenshotPick {
            count: 42,
            url: "https://example.test/api/files/col/id/a.png".into(),
            name: "Le lac au matin".into(),
            server: "La Vanilla".into(),
            date: "2026-06-14 10:00:00.000Z".into(),
        }
    }

    fn badges(count: usize) -> Vec<BadgePick> {
        let badge = |index| BadgePick {
            id: format!("badge{index}"),
            url: String::new(),
        };
        (0..count).map(badge).collect()
    }

    fn gang() -> Vec<GangMember> {
        [
            ("Castor", 96),
            ("Ragondin", 71),
            ("Vison", 44),
            ("Belette", 1),
        ]
        .map(|(name, days)| GangMember {
            name: name.into(),
            avatar_url: None,
            days,
        })
        .to_vec()
    }

    fn cobblemon() -> CobblemonYear {
        let place = |(species, level): (&str, i64)| {
            Some(StoredPokemon {
                species: format!("cobblemon:{species}"),
                level,
                gender: if level % 2 == 0 { "MALE" } else { "FEMALE" }.into(),
                is_shiny: species == "luxray",
                ..Default::default()
            })
        };
        CobblemonYear {
            world: "Cobblemon Loutre Monde".into(),
            captures: 248,
            shiny_captures: 3,
            battles_won: 1_312,
            evolutions: 57,
            trades: 14,
            pokedex_caught: 186,
            favorite_type: Some(("Eau".into(), 61)),
            battles_won_wild: 1_290,
            battles_won_pvp: 22,
            party: [
                ("samurott", 72),
                ("luxray", 65),
                ("gardevoir", 61),
                ("floatzel", 58),
                ("arcanine", 64),
                ("dragonite", 70),
            ]
            .map(place)
            .to_vec(),
        }
    }

    fn extras() -> RetrospectiveExtras {
        RetrospectiveExtras {
            gang: gang(),
            guess: GuessYear {
                played: 148,
                found: 121,
                average_tries: Some(4.23),
                best: Some(("moustillon".into(), 1)),
            },
            silhouette: SilhouetteYear {
                found: 86,
                first_places: 31,
                average_ms: Some(6420.0),
                best: Some(("Mateloutre".into(), 1830.0)),
                hosted: 54,
                hosted_found: 47,
            },
            badges: badges(12),
            connections: Some(Connections {
                count: 312,
                days: 143,
                servers: 4,
                favorite: Some("La Vanilla".into()),
            }),
            minecraft: Some(MinecraftTotals {
                worlds: vec!["Prominence II".into(), "Minecolonies".into()],
                playtime_seconds: 268 * 3600,
                blocks_mined: 84_210,
                blocks_placed: 51_874,
                mob_kills: 9_642,
                deaths: 73,
                distance_km: 1_208,
            }),
            cobblemon: Some(cobblemon()),
            screenshot: Some(screenshot()),
        }
    }

    /// Invented screenshot: a lake between blocky hills.
    fn landscape() -> DynamicImage {
        let blocks = RgbaImage::from_fn(96, 54, |x, y| {
            let noise = ((x * 7 + y * 13) % 5) as u8 * 3;
            let wave = |period: f32, depth: f32| ((x as f32 / period).sin() * depth) as i32;
            let (far, near) = (24 + wave(9.0, 5.0), 36 + wave(17.0, 7.0));
            let y = y as i32;
            let [r, g, b] = if y >= near {
                let grass = y < near + 2;
                if grass { [96, 160, 66] } else { [122, 86, 58] }
            } else if y >= 34 {
                [58, 118, 190]
            } else if y >= far {
                [70, 122, 84]
            } else if (70..78).contains(&x) && (6..14).contains(&y) {
                [255, 236, 150]
            } else {
                [140, 190, 240]
            };
            Rgba([r, g, b, 255 - noise].map(|c: u8| c.saturating_add(noise)))
        });
        DynamicImage::from(imageops::resize(&blocks, 1920, 1080, FilterType::Nearest))
    }

    /// Rewrites the example card shown on the website, with invented data:
    /// `cargo test regenerate_retrospective_example -- --ignored`
    #[tokio::test]
    #[ignore = "writes public/examples and downloads a default avatar and sprites"]
    async fn regenerate_retrospective_example() {
        crate::config::init();
        let weights = [6, 9, 14, 11, 17, 24, 13, 8, 16, 19, 21, 27];
        let mut stats = Vec::new();
        for (month, weight) in (1..).zip(weights) {
            for day in (1..=28).filter(|day| (day * weight) % 5 != 0) {
                let messages = weight * (day % 4 + 1) / 3;
                let hours = f64::from((day * weight) % 7) / 4.0;
                stats.push(stat(
                    &format!("{YEAR}-{month:02}-{day:02}"),
                    i64::from(messages),
                    hours,
                ));
            }
        }
        stats.push(stat("2026-06-14", 182, 3.0));
        let activity = aggregate_year(&stats, YEAR).unwrap();
        let default_avatar = |index: usize, size| async move {
            let url = format!("https://cdn.discordapp.com/embed/avatars/{index}.png");
            download_avatar(&url, size).await.unwrap()
        };
        let avatar = default_avatar(0, AVATAR_SIZE).await;
        let mut friends = Vec::new();
        for index in 1..=gang().len() {
            friends.push(Some(default_avatar(index, GANG_AVATAR_SIZE).await));
        }
        let colors = [FUR, WOOD_SHADE, BERET, NAVY, REFLECTIVE];
        let badge = |index: usize| {
            let mut badge = RgbaImage::from_fn(BADGE_SIZE, BADGE_SIZE, |x, y| {
                let distance = (x as f32 - 35.5).hypot(y as f32 - 35.5);
                Rgba([20, 18, 18, if distance < 36.0 { 255 } else { 0 }])
            });
            fill_rounded(
                &mut badge,
                (4, 4, 64, 64),
                32.0,
                colors[index % colors.len()],
            );
            let sides = 3 + index % 4;
            fill_shape(&mut badge, (18, 18, 36, 36), CHALK, |x, y| {
                let (x, y) = (x - 18.0, y - 18.0);
                let turn = std::f32::consts::TAU / sides as f32;
                let angle = (x.atan2(-y) + turn / 2.0).rem_euclid(turn) - turn / 2.0;
                x.hypot(y) * (turn / 2.0 - angle.abs()).cos() < 15.0
            });
            Some(badge)
        };
        let mut sprites = Vec::new();
        for pokemon in cobblemon().party.into_iter().flatten() {
            sprites.push(sprite(pokemon).await);
        }
        assert!(sprites.iter().all(Option::is_some));
        let pictures = Pictures {
            avatar: Some(avatar),
            sprites,
            gang: friends,
            photo: Some(landscape()),
            badges: (0..shown_badges(&extras()).len()).map(badge).collect(),
        };
        draw_card("Loutre", &activity, &extras(), &pictures)
            .save("public/examples/retrospective.png")
            .unwrap();
    }

    #[test]
    fn names_lose_the_characters_missing_from_the_font() {
        assert_eq!(printable("💬・général"), "général");
        assert_eq!(printable("🌊 La rivière 🌊"), "La rivière");
        assert_eq!(printable("mateloutre_"), "mateloutre_");
        assert_eq!(printable("🦦🦦"), "Sans nom");
    }

    #[test]
    fn days_and_counts_are_written_in_french() {
        assert_eq!(day_name("2026-08-01"), "1er août");
        assert_eq!(day_name("2026-12-24"), "24 décembre");
        assert_eq!(day_name("2026-13-24"), "2026-13-24");
        assert_eq!(plural(1, "message"), "1 message");
        assert_eq!(plural(1200, "message"), "1 200 messages");
    }

    #[test]
    fn cards_are_drawn_for_talkers_writers_and_long_names() {
        let talker = aggregate_year(&[stat("2026-10-01", 0, 5.0)], YEAR);
        let writer = aggregate_year(&[stat("2026-01-05", 1_234_567, 0.0)], YEAR);
        for activity in [talker, writer] {
            let activity = activity.unwrap();
            let img = draw(&"Loutre".repeat(12), None, &activity, &[]);
            assert_eq!(img.dimensions(), (WIDTH, FULL_HEIGHT));
            // Nothing spills over the right margin.
            assert!(
                (0..HEIGHT).all(|y| {
                    (1070..WIDTH).all(|x| img.get_pixel(x, y) == SCENE.get_pixel(x, y))
                })
            );
        }
    }

    #[test]
    fn screenshots_of_any_shape_fill_their_frame_and_may_be_missing() {
        let activity = aggregate_year(&[], YEAR).unwrap();
        let scene = draw("Loutre", None, &activity, &[]);
        let ((x, y), (w, h)) = ((54, PANELS_TOP + 24), PHOTO);
        let red = Rgba([255, 0, 0, 255]);
        for (width, height) in [(40, 400), (400, 40), (1, 1)] {
            let photo = DynamicImage::from(RgbaImage::from_pixel(width, height, red));
            let mut img = scene.clone();
            draw_screenshot(&mut img, PANELS_TOP, &screenshot(), Some(&photo), YEAR);
            assert_eq!(*img.get_pixel(x, y), red);
            assert_eq!(*img.get_pixel(x + w - 1, y + h - 1), red);
            assert_ne!(*img.get_pixel(x + w, y + h), red);
        }
        let mut long = screenshot();
        long.count = 1;
        long.name = "Très long nom de screenshot ".repeat(5);
        let mut img = scene.clone();
        draw_screenshot(&mut img, PANELS_TOP, &long, None, YEAR);
        assert_eq!(*img.get_pixel(x, y), OUTLINE);
    }

    #[test]
    fn panels_without_data_make_the_card_shorter() {
        let activity = aggregate_year(&[], YEAR).unwrap();
        let height = |extras: &RetrospectiveExtras| {
            draw_card("Loutre", &activity, extras, &Pictures::default()).height()
        };
        let full = extras();
        assert_eq!(height(&full), FULL_HEIGHT);
        assert_eq!(height(&RetrospectiveExtras::default()), HEIGHT);
        let games = RetrospectiveExtras {
            guess: full.guess.clone(),
            silhouette: full.silhouette.clone(),
            ..Default::default()
        };
        let screenshot = RetrospectiveExtras {
            screenshot: full.screenshot,
            ..Default::default()
        };
        assert_eq!(height(&games), PANELS_TOP + GAMES_HEIGHT + 30);
        assert_eq!(height(&screenshot), PANELS_TOP + PHOTO_HEIGHT + 30);
        let friends = RetrospectiveExtras {
            gang: gang(),
            ..Default::default()
        };
        assert_eq!(height(&friends), PANELS_TOP + COMMUNITY_HEIGHT + 30);
        // The badges have their own row, the Minecraft part follows.
        let mut row = RetrospectiveExtras {
            badges: badges(1),
            ..Default::default()
        };
        assert_eq!(height(&row), PANELS_TOP + COMMUNITY_HEIGHT + 30);
        row.badges.clear();
        row.connections = Some(Connections::default());
        assert_eq!(height(&row), PANELS_TOP + MINECRAFT_HEIGHT + 30);
        row.minecraft = Some(MinecraftTotals::default());
        assert_eq!(
            height(&row),
            PANELS_TOP + MINECRAFT_HEIGHT + COUNTERS_HEIGHT + 30
        );
        row.minecraft = None;
        // Without a stored party, Cobblemon only shows its numbers.
        row.cobblemon = Some(CobblemonYear::default());
        let minecraft = PANELS_TOP + MINECRAFT_HEIGHT + 10 + COBBLEMON_HEIGHT + 30;
        assert_eq!(height(&row), minecraft);
        row.cobblemon = full.cobblemon;
        assert_eq!(height(&row), minecraft + PARTY_HEIGHT + 12);
        // Only hosting silhouettes is enough to show the games.
        let mut host = RetrospectiveExtras::default();
        host.silhouette.hosted = 1;
        assert_eq!(height(&host), height(&games));
    }

    #[test]
    fn only_three_worlds_are_named() {
        let names = ["A", "B", "C", "D", "E"].map(str::to_owned);
        assert_eq!(world_list(&names[..1]), "A");
        assert_eq!(world_list(&names[..3]), "A, B, C");
        assert_eq!(world_list(&names[..4]), "A, B, C et 1 autre");
        assert_eq!(world_list(&names), "A, B, C et 2 autres");
    }

    #[test]
    fn badges_without_a_place_are_counted() {
        let mut extras = RetrospectiveExtras::default();
        for (count, shown) in [(1, 1), (12, 12), (13, 11), (30, 11)] {
            extras.badges = badges(count);
            assert_eq!(shown_badges(&extras).len(), shown);
        }
    }

    #[test]
    fn game_results_are_written_in_french() {
        assert_eq!(decimal(4.23), "4,2");
        assert_eq!(decimal(3.0), "3");
        assert_eq!(seconds(1830.0), "1,8 s");
        assert_eq!(seconds(90_000.0), "1min 30s");
        assert_eq!(pokemon("moustillon"), "Moustillon");
    }

    #[test]
    fn a_card_changes_with_its_data_and_when_its_avatar_is_missing() {
        let year = |messages| aggregate_year(&[stat("2026-10-01", messages, 1.0)], YEAR).unwrap();
        let none = RetrospectiveExtras::default();
        let user = member(Some("https://cdn.discordapp.com/embed/avatars/0.png"));
        let name = file_name(&user, &year(1), &none, true).unwrap();
        assert_eq!(name, file_name(&user, &year(1), &none, true).unwrap());
        assert_ne!(name, file_name(&user, &year(2), &none, true).unwrap());
        assert_ne!(name, file_name(&user, &year(1), &none, false).unwrap());
        assert_ne!(
            name,
            file_name(&member(None), &year(1), &none, true).unwrap()
        );
        // Another screenshot drawn at random is another card.
        let picked = extras();
        assert_ne!(name, file_name(&user, &year(1), &picked, true).unwrap());
    }
}
