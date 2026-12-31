//! Year in review of a Discord member, laid out like the website of L'Antre des Loutres (dark
//! rounded cards, ringed avatars, credited screenshots) with the colours of Mateloutre and
//! Moustillon: blue cards, cream for the figures, light blue for the details.

use super::discord_activity::highlights;
use super::image_service::{
    FONT, card, draw_text_centered_rgba, draw_text_rgba, mark_current, persist_in_background,
    text_width, valid_discord_id,
};
use super::trainer_card::{fill_rounded, fit, fit_font};
use crate::models::discord_activity::YearActivity;
use crate::models::retrospective::{GangMember, RetrospectiveExtras, ScreenshotYear};
use crate::models::{DiscordUser, ImageResponse};
use crate::utils::formatters::{format_number, format_vocal_time};
use crate::utils::image_assets::{download, download_screenshot};
use crate::utils::paths;
use image::{GenericImageView, Rgba, RgbaImage, imageops, imageops::FilterType};
use rusttype::{Font, Scale};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::sync::LazyLock;
use std::time::SystemTime;

/// The year is written on the sign: another year needs its own artwork.
pub const YEAR: i32 = 2026;
const ARTWORK: &[u8] = include_bytes!("../../public/retrospective/2026.webp");
const LOGO_IMAGE: &[u8] = include_bytes!("../../public/retrospective/logo.webp");

/// Left, top, width and height.
type Area = (u32, u32, u32, u32);

// Rows of cards. The name closes the first one, and Mateloutre on strike the last one.
const WIDTH: u32 = 1680;
const MARGIN: u32 = 32;
const GAP: u32 = 20;
const RIGHT: u32 = 400;
const INSIDE: u32 = WIDTH - 2 * MARGIN;
/// Width left by the name and by Mateloutre.
const LEFT: u32 = INSIDE - GAP - RIGHT;

/// Height of the first row, and side of the avatar.
const FIRST_ROW: u32 = 290;
const GANG_ROW: u32 = 216;
/// Row with a single line of tiles.
const COUNTERS_ROW: u32 = 190;
const SCREENSHOTS_ROW: u32 = RIGHT;
/// Lowest card holding the name.
const NAME_ROW: u32 = 90;
const LOGO_ROW: u32 = 88;
const LOGO_HEIGHT: u32 = 60;
const RADIUS: f32 = 24.0;
/// Space between the edge of a panel and its content.
const PADDING: u32 = 24;
/// Height of the title of a panel, its padding included.
const HEADER: u32 = 70;
/// Narrowest tile.
const TILE_WIDTH: u32 = 170;
const TILE_HEIGHT: u32 = 94;
const TILE_GAP: u32 = 10;
const GANG_AVATAR_SIZE: u32 = 108;
/// Space shared by the screenshots, and the one between two of them.
const PHOTOS_WIDTH: u32 = LEFT - 2 * PADDING;
const PHOTO_HEIGHT: u32 = SCREENSHOTS_ROW - HEADER - PADDING;
const PHOTO_GAP: u32 = 14;
const PHOTO_RADIUS: f32 = 14.0;

// Colours of the two otters, as in `public/theme.css`.
const INK: Rgba<u8> = Rgba([22, 24, 23, 255]);
const EARS_DEEP: Rgba<u8> = Rgba([38, 52, 74, 255]);
const SKIRT_SHADE: Rgba<u8> = Rgba([52, 80, 122, 255]);
const WHISKERS: Rgba<u8> = Rgba([250, 251, 253, 255]);
const FUR: Rgba<u8> = Rgba([138, 205, 216, 255]);
const SHELL: Rgba<u8> = Rgba([248, 230, 167, 255]);
// What they are used for.
const PAGE: Rgba<u8> = Rgba([24, 31, 43, 255]);
const PANEL: Rgba<u8> = EARS_DEEP;
const TILE: Rgba<u8> = SKIRT_SHADE;
const FIGURE: Rgba<u8> = SHELL;
const DETAIL: Rgba<u8> = FUR;
const NAME: Rgba<u8> = FUR;

const WEEKDAYS: [&str; 7] = [
    "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
];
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

/// Artwork of Mateloutre without its transparent margins, resized to a height.
fn emote(bytes: &[u8], height: u32) -> RgbaImage {
    let emote = image::load_from_memory(bytes).expect("Invalid emote");
    let (mut left, mut top, mut right, mut bottom) = (u32::MAX, u32::MAX, 0, 0);
    for (x, y, pixel) in emote.pixels() {
        if pixel[3] > 8 {
            (left, top) = (left.min(x), top.min(y));
            (right, bottom) = (right.max(x + 1), bottom.max(y + 1));
        }
    }
    let emote = emote.crop_imm(left, top, right - left, bottom - top);
    emote.resize(WIDTH, height, FilterType::Lanczos3).to_rgba8()
}

/// Frightened by the statistics; cut at the waist, it stands against the bottom of its panel.
static PANIC: LazyLock<RgbaImage> = LazyLock::new(|| {
    let bytes = include_bytes!("../../public/retrospective/emotes/panique.webp");
    emote(bytes, 212)
});
/// Pointing at the members who said nothing; cut at the waist too.
static ACCUSING: LazyLock<RgbaImage> = LazyLock::new(|| {
    let bytes = include_bytes!("../../public/retrospective/emotes/accusation.webp");
    emote(bytes, 212)
});
/// Card of Mateloutre on strike, whose sign is the title. The sign and the legs are cut in the
/// artwork: it fills the card, so that its edges are the ones of the card.
static PROTEST: LazyLock<RgbaImage> = LazyLock::new(|| {
    let artwork = image::load_from_memory(ARTWORK).expect("Invalid retrospective artwork");
    let artwork = artwork.resize_exact(RIGHT, RIGHT, FilterType::Lanczos3);
    let mut card = RgbaImage::from_pixel(RIGHT, RIGHT, PANEL);
    imageops::overlay(&mut card, &artwork.to_rgba8(), 0, 0);
    card
});

/// Logo of L’Antre des Loutres, which closes the card.
static LOGO: LazyLock<RgbaImage> = LazyLock::new(|| {
    let logo = image::load_from_memory(LOGO_IMAGE).expect("Invalid logo");
    logo.resize(WIDTH, LOGO_HEIGHT, FilterType::Lanczos3)
        .to_rgba8()
});

/// `ratio` of `to` in `from`.
fn mix(from: Rgba<u8>, to: Rgba<u8>, ratio: f32) -> Rgba<u8> {
    let channel =
        |i: usize| (f32::from(from[i]) * (1.0 - ratio) + f32::from(to[i]) * ratio).round() as u8;
    Rgba([channel(0), channel(1), channel(2), 255])
}

/// Rounded face of the names, under the SIL Open Font License.
static NAME_FONT: LazyLock<Font<'static>> = LazyLock::new(|| {
    let bytes: &[u8] = include_bytes!("../../public/font/LilitaOne-Regular.ttf");
    Font::try_from_bytes(bytes).expect("Invalid name font")
});

/// Face of a name: the usual one when the rounded one lacks some of its characters.
fn name_font(name: &str) -> &'static Font<'static> {
    let known = |c| c == ' ' || NAME_FONT.glyph(c).id().0 != 0;
    if name.chars().all(known) {
        &NAME_FONT
    } else {
        &FONT
    }
}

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
        "retrospective-v31",
        &user.username,
        &user.avatar_url,
        // Not serialized with the activity.
        &activity.channels,
        &activity,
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

    let avatar_url = user.avatar_url.clone().filter(|url| !url.is_empty());
    let avatar = async |url: Option<String>, size| match url {
        Some(url) => download_avatar(&url, size).await,
        None => None,
    };
    let member = avatar(avatar_url.clone(), FIRST_ROW).await;
    let gang = download_all(extras.gang.iter().map(|member| {
        let url = member.avatar_url.clone();
        async move { download_avatar(&url?, GANG_AVATAR_SIZE).await }
    }))
    .await;
    // One at a time: a decoded 4K screenshot is large.
    let mut photos = Vec::new();
    if let Some(screenshots) = &extras.screenshots {
        let width = photo_width(screenshots.picks.len());
        for pick in &screenshots.picks {
            let photo = download_screenshot(&pick.url).await;
            if photo.is_none() {
                tracing::warn!("Screenshot unavailable for a retrospective card");
            }
            photos.push(photo.map(|photo| {
                photo
                    .resize_to_fill(width, PHOTO_HEIGHT, FilterType::Lanczos3)
                    .to_rgba8()
            }));
        }
    }

    // A card missing an image gets another name: the next request tries again. A member
    // without an avatar misses nothing.
    let complete = (member.is_some() || avatar_url.is_none())
        && photos.iter().all(Option::is_some)
        && (extras.gang.iter().zip(&gang))
            .all(|(member, avatar)| avatar.is_some() || member.avatar_url.is_none());
    let name = file_name(user, &activity, &extras, complete)?;
    let username = user.username.clone();
    let img = tokio::task::spawn_blocking(move || {
        let pictures = Pictures {
            avatar: member,
            gang,
            photos,
        };
        draw_card(&username, &activity, &extras, &pictures)
    })
    .await
    .map_err(|e| format!("Retrospective task failed: {e}"))?;
    persist_in_background(img, directory.join(&name)).await?;
    Ok(publish(&name))
}

/// Runs the downloads together and keeps their order.
async fn download_all<F>(downloads: impl Iterator<Item = F>) -> Vec<Option<RgbaImage>>
where
    F: Future<Output = Option<RgbaImage>> + Send + 'static,
{
    let tasks: Vec<_> = downloads.map(tokio::spawn).collect();
    let mut images = Vec::new();
    for task in tasks {
        images.push(task.await.ok().flatten());
    }
    images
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

/// Downloaded images, already at their size; a missing one leaves its place empty.
#[derive(Default)]
struct Pictures {
    avatar: Option<RgbaImage>,
    /// In the order of the gang.
    gang: Vec<Option<RgbaImage>>,
    /// In the order of the screenshots picked.
    photos: Vec<Option<RgbaImage>>,
}

/// Width of each screenshot when `count` of them share the row.
fn photo_width(count: usize) -> u32 {
    let count = count.max(1) as u32;
    (PHOTOS_WIDTH - (count - 1) * PHOTO_GAP) / count
}

fn panel(img: &mut RgbaImage, area: Area, color: Rgba<u8>) {
    fill_rounded(img, area, RADIUS, color);
}

/// Image with rounded corners; a radius of half its size makes it round.
fn draw_picture(img: &mut RgbaImage, picture: &RgbaImage, x: u32, y: u32, radius: f32) {
    let (w, h) = (picture.width() as f32, picture.height() as f32);
    for (px, py, pixel) in picture.enumerate_pixels() {
        let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
        let dx = (radius - cx).max(cx - (w - radius)).max(0.0);
        let dy = (radius - cy).max(cy - (h - radius)).max(0.0);
        let edge = (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0);
        let target = img.get_pixel_mut(x + px, y + py);
        *target = mix(*target, *pixel, edge * f32::from(pixel[3]) / 255.0);
    }
}

fn write(img: &mut RgbaImage, text: &str, x: u32, y: u32, height: f32, color: Rgba<u8>) {
    let size = Scale::uniform(height);
    draw_text_rgba(img, &FONT, text, x as i32, y as i32, size, color);
}

/// Card with its title, and a detail on the right.
fn draw_section(img: &mut RgbaImage, area: Area, title: &str, detail: &str) {
    panel(img, area, PANEL);
    let (x, y, w, _) = area;
    write(img, title, x + PADDING, y + 22, 30.0, WHISKERS);
    let width = text_width(&FONT, detail, Scale::uniform(19.0)) as u32;
    let left = x + w - PADDING - width;
    write(img, detail, left, y + 30, 19.0, DETAIL);
}

/// Largest of the `heights` at which the text fits in `width`; shortened at the last one.
fn sized(font: &Font, text: &str, heights: &[f32], width: i32) -> (String, f32) {
    let fits = |height: &f32| text_width(font, text, Scale::uniform(*height)) <= width;
    let height = heights.iter().copied().find(fits);
    let height = height.unwrap_or(heights[heights.len() - 1]);
    let text = fit_font(font, text, Scale::uniform(height), width);
    (text, height)
}

/// Label on a picture, from its bottom left corner like the credits of the website.
fn draw_label(img: &mut RgbaImage, text: &str, (x, y, w, h): Area, height: f32) {
    let size = Scale::uniform(height);
    let padding = (height * 0.5) as u32;
    let text = fit(text, size, (w - 20 - 2 * padding) as i32);
    let width = text_width(&FONT, &text, size) as u32 + 2 * padding;
    let label = (height * 1.6) as u32;
    let top = y + h - 10 - label;
    fill_rounded(img, (x + 10, top, width, label), 7.0, INK);
    let (x, y) = (
        (x + 10 + padding) as i32,
        top as i32 + (height * 0.3) as i32,
    );
    draw_text_rgba(img, &FONT, &text, x, y, size, WHISKERS);
}

/// Lines of a label and their height, a little smaller when the label would be shortened.
fn label_lines(label: &str, width: i32) -> ([String; 2], f32) {
    let lines = |height| two_lines(label, Scale::uniform(height), width);
    let shortened = lines(17.0)[1].ends_with('…');
    let height = if shortened { 16.0 } else { 17.0 };
    (lines(height), height)
}

/// Cuts a label in two lines at a space; the second one is shortened when needed.
fn two_lines(text: &str, size: Scale, width: i32) -> [String; 2] {
    if text_width(&FONT, text, size) <= width {
        return [text.to_owned(), String::new()];
    }
    let cut = text
        .match_indices(' ')
        .map(|(index, _)| index)
        .take_while(|index| text_width(&FONT, &text[..*index], size) <= width)
        .last();
    match cut {
        Some(cut) => [text[..cut].to_owned(), fit(&text[cut + 1..], size, width)],
        None => [fit(text, size, width), String::new()],
    }
}

/// Figure and what it counts.
struct Stat {
    value: String,
    label: String,
}

fn add(stats: &mut Vec<Stat>, shown: bool, value: String, label: String) {
    if shown {
        stats.push(Stat { value, label });
    }
}

fn ending(count: i64) -> &'static str {
    if count > 1 { "s" } else { "" }
}

/// Up to six Discord statistics to smile at, the most telling first.
fn discord_stats(activity: &YearActivity) -> Vec<Stat> {
    let mut stats = Vec::new();
    let hours = activity.total_vocal_hours;
    let days = (hours / 24.0) as i64;
    let label = if days > 0 {
        format!(
            "dans un salon vocal, c’est l’équivalent de {}",
            plural(days, "jour")
        )
    } else {
        "en vocal".into()
    };
    add(&mut stats, hours > 0.0, duration(hours), label);

    let messages = activity.total_messages;
    let mut label = format!("message{}", ending(messages));
    if let Some(day) = &activity.record_messages_day
        && day.message_count < messages
    {
        let count = format_number(day.message_count);
        label += &format!(", dont {count} le {}", day_name(&day.date));
    }
    add(&mut stats, messages > 0, format_number(messages), label);
    if let Some(day) = &activity.record_vocal_day {
        let label = format!("en vocal le {}, le record", day_name(&day.date));
        let shown = day.vocal_hours > 0.0 && day.vocal_hours < hours;
        let value = format_vocal_time(day.vocal_hours);
        add(&mut stats, shown, value, label);
    }
    let days = activity.active_days as i64;
    let share = (days as f64 / 365.0 * 100.0).round();
    let mut label = format!("jour{0} actif{0}", ending(days));
    if share >= 1.0 {
        label += &format!(", soit {share} % de l’année");
    }
    add(&mut stats, days > 0, format_number(days), label);
    if let Some(channel) = &activity.favorite_text_channel {
        let count = channel.message_count;
        let label = format!("dans ton salon préféré\u{a0}: {}", printable(&channel.name));
        add(&mut stats, count > 0, format_number(count), label);
    }
    if let Some(channel) = &activity.favorite_voice_channel {
        let hours = channel.vocal_hours;
        let label = format!("dans le vocal {}", printable(&channel.name));
        add(&mut stats, hours > 0.0, duration(hours), label);
    }
    stats.truncate(6);
    keep_dates_together(&mut stats);
    stats
}

/// Time in voice channels; the minutes no longer matter after a whole day.
fn duration(hours: f64) -> String {
    if hours >= 24.0 {
        plural(hours as i64, "heure")
    } else {
        format_vocal_time(hours)
    }
}

/// A date stays on one line.
fn keep_dates_together(stats: &mut [Stat]) {
    for stat in stats {
        for month in MONTHS {
            let (split, joined) = (format!(" {month}"), format!("\u{a0}{month}"));
            stat.label = stat.label.replace(&split, &joined);
        }
    }
}

/// Messages and voice time in words, without the one that is missing.
fn amount(messages: i64, hours: f64) -> String {
    let messages = (messages > 0).then(|| plural(messages, "message"));
    let hours = (hours > 0.0).then(|| format!("{} en vocal", duration(hours)));
    let parts: Vec<_> = [messages, hours].into_iter().flatten().collect();
    parts.join(" et ")
}

/// Number of channels, then the three busiest ones.
fn channel_stats(activity: &YearActivity) -> Vec<Stat> {
    let channels = &activity.channels;
    let mut stats = Vec::new();
    let top = channels.len().min(3);
    if top < 2 {
        return stats;
    }
    let label = format!("fréquentés, voici ton top\u{a0}{top}");
    add(
        &mut stats,
        true,
        plural(channels.len() as i64, "salon"),
        label,
    );
    for (rank, channel) in (1..).zip(&channels[..top]) {
        let detail = amount(channel.message_count, channel.vocal_hours);
        let label = format!("n°\u{a0}{rank}\u{a0}: {detail}");
        add(&mut stats, true, printable(&channel.name), label);
    }
    stats
}

/// Moments to remember, messages and voice time together.
fn iconic_stats(activity: &YearActivity) -> Vec<Stat> {
    let moments = highlights(activity);
    let mut stats = Vec::new();
    if let Some(day) = moments.busiest_day {
        let detail = amount(day.message_count, day.vocal_hours);
        let label = format!("ta journée la plus active\u{a0}: {detail}");
        add(&mut stats, true, day_name(&day.date), label);
    }
    if let Some(streak) = moments.longest_streak {
        let (from, to) = (day_name(&streak.from), day_name(&streak.to));
        let label = format!("d’affilée sur le Discord, du {from} au {to}");
        add(&mut stats, true, plural(streak.days, "jour"), label);
    }
    if let Some(favorite) = moments.favorite_weekday {
        let share = (favorite.share * 100.0).round();
        let label = format!("ton jour préféré, {share} % de ton activité");
        let name = WEEKDAYS[favorite.weekday].to_owned();
        add(&mut stats, true, name, label);
    }
    if let Some(month) = moments.busiest_month {
        let detail = amount(month.message_count, month.vocal_hours);
        let label = format!("ton mois le plus actif\u{a0}: {detail}");
        let name = MONTHS[(month.month.clamp(1, 12) - 1) as usize];
        let name = name[..1].to_uppercase() + &name[1..];
        add(&mut stats, true, name, label);
    }
    keep_dates_together(&mut stats);
    stats
}

/// PokéDeviner and PokéSilhouette, the games of Mateloutre.
fn game_stats(extras: &RetrospectiveExtras) -> Vec<Stat> {
    let mut stats = Vec::new();
    let (guess, silhouette) = (&extras.guess, &extras.silhouette);
    let found = guess.found as i64;
    let label = format!("Pokémon trouvé{} au PokéDeviner", ending(found));
    add(&mut stats, found > 0, format_number(found), label);
    let found = silhouette.found as i64;
    let label = format!("silhouette{0} trouvée{0}", ending(found));
    add(&mut stats, found > 0, format_number(found), label);
    if let Some((name, time)) = &silhouette.best {
        let label = format!("{} reconnu au PokéSilhouette", pokemon(name));
        add(&mut stats, true, seconds(*time), label);
    }
    if let Some(tries) = guess.average_tries {
        let ending = if tries >= 2.0 { "s" } else { "" };
        let label = format!("essai{ending} en moyenne au PokéDeviner");
        add(&mut stats, true, decimal(tries), label);
    }
    let won = silhouette.first_places as i64;
    let label = format!("victoire{} au PokéSilhouette", ending(won));
    add(&mut stats, won > 0, format_number(won), label);
    let hosted = silhouette.hosted as i64;
    let label = format!("silhouette{0} proposée{0}", ending(hosted));
    add(&mut stats, hosted > 0, format_number(hosted), label);
    let played = guess.played as i64;
    let label = format!("partie{} de PokéDeviner", ending(played));
    add(&mut stats, played > 0, format_number(played), label);
    // One line when the games have the whole width.
    stats.truncate(6);
    stats
}

/// Counters of the Minecraft worlds, Cobblemon included.
fn minecraft_stats(extras: &RetrospectiveExtras) -> Vec<Stat> {
    const EARTH_KM: f64 = 40_075.0;
    let mut stats = Vec::new();
    let minecraft = extras.minecraft.clone().unwrap_or_default();
    let hours = minecraft.playtime_seconds / 3600;
    let value = format!("{} h", format_number(hours));
    add(
        &mut stats,
        hours > 0,
        value,
        "de jeu sur nos serveurs".into(),
    );
    let deaths = minecraft.deaths;
    let label = format!("mort{}, paix à son âme", ending(deaths));
    add(&mut stats, deaths > 0, format_number(deaths), label);
    // Two decimals for the careful ones.
    let rate = deaths as f64 / hours.max(1) as f64;
    let value = if rate >= 0.1 {
        decimal(rate)
    } else {
        format!("{rate:.2}").replace('.', ",")
    };
    let label = format!(
        "mort{} par heure de jeu",
        if rate >= 2.0 { "s" } else { "" }
    );
    add(&mut stats, hours > 0 && rate >= 0.01, value, label);
    for (title, top) in [
        ("mob le plus tué", &minecraft.top_mob),
        ("objet le plus fabriqué", &minecraft.top_crafted),
        ("outil le plus cassé", &minecraft.top_tool),
    ] {
        if let Some((name, count)) = top {
            let label = format!("{title}\u{a0}: {}", printable(name));
            add(&mut stats, true, format_number(*count), label);
        }
    }
    let distance = minecraft.distance_km;
    let laps = distance as f64 / EARTH_KM;
    let label = if laps >= 0.1 {
        let ending = if laps >= 2.0 { "s" } else { "" };
        format!("soit {} tour{ending} de la Terre", decimal(laps))
    } else {
        format!("parcouru{}", ending(distance))
    };
    let value = format!("{} km", format_number(distance));
    add(&mut stats, distance > 0, value, label);
    if let Some(year) = &extras.cobblemon {
        let shiny = year.shiny_captures;
        let (count, what) = if shiny > 0 {
            (shiny, "shiny")
        } else {
            (year.captures, "Pokémon")
        };
        let label = format!("{what} capturé{} sur Cobblemon", ending(count));
        add(&mut stats, count > 0, format_number(count), label);
    }
    let kills = minecraft.mob_kills;
    let label = format!("mob{0} tué{0}", ending(kills));
    add(&mut stats, kills > 0, format_number(kills), label);
    let mined = minecraft.blocks_mined;
    let label = format!("bloc{0} miné{0}", ending(mined));
    add(&mut stats, mined > 0, format_number(mined), label);
    let connections = extras.connections.as_ref().map_or(0, |log| log.count) as i64;
    let label = format!("connexion{} à nos serveurs", ending(connections));
    add(
        &mut stats,
        connections > 0,
        format_number(connections),
        label,
    );
    stats
}

/// Rows under the first one. A row without anything to show is left out.
enum Row {
    Iconic,
    Gang,
    Counters,
    Screenshots,
    /// The name, when Mateloutre takes its place in the first row.
    Name,
}

fn draw_card(
    username: &str,
    activity: &YearActivity,
    extras: &RetrospectiveExtras,
    pictures: &Pictures,
) -> RgbaImage {
    let name = printable(username);
    let (games, minecraft) = (game_stats(extras), minecraft_stats(extras));
    let mut iconic = vec![iconic_stats(activity), channel_stats(activity)];
    iconic.retain(|stats| !stats.is_empty());
    let mut rows = Vec::new();
    if !iconic.is_empty() {
        rows.push((Row::Iconic, tiles_row(iconic.len())));
    }
    if !extras.gang.is_empty() {
        rows.push((Row::Gang, GANG_ROW));
    }
    // Without the screenshots, Mateloutre stands next to all the rows, below the name.
    let wide = extras.screenshots.is_some();
    let width = if wide { INSIDE } else { LEFT };
    if !(games.is_empty() && minecraft.is_empty()) {
        let (_, _, lines) = counters_grid(width, &games, &minecraft);
        rows.push((Row::Counters, tiles_row(lines)));
    }
    if extras.screenshots.is_some() {
        rows.push((Row::Screenshots, SCREENSHOTS_ROW));
    }
    let alone = rows.is_empty();
    if alone {
        rows.push((Row::Name, NAME_ROW));
    }
    let content = FIRST_ROW + rows.iter().map(|(_, height)| GAP + height).sum::<u32>();
    let mut img = RgbaImage::from_pixel(WIDTH, content + GAP + LOGO_ROW + 2 * MARGIN, PAGE);
    let bottom = MARGIN + content + GAP;
    panel(&mut img, (MARGIN, bottom, INSIDE, LOGO_ROW), PANEL);
    let logo = (
        (WIDTH - LOGO.width()) / 2,
        bottom + (LOGO_ROW - LOGO_HEIGHT) / 2,
    );
    imageops::overlay(&mut img, &*LOGO, i64::from(logo.0), i64::from(logo.1));
    let left = MARGIN + LEFT + GAP;
    draw_picture(&mut img, &PROTEST, left, MARGIN + content - RIGHT, RADIUS);

    draw_avatar(&mut img, &name, pictures.avatar.as_ref());
    draw_discord(&mut img, &discord_stats(activity), activity.year);
    let mut top = MARGIN + FIRST_ROW + GAP;
    for (row, height) in rows {
        let area = (MARGIN, top, width, height);
        match row {
            Row::Iconic => draw_iconic(&mut img, area, &iconic),
            Row::Gang => draw_gang(&mut img, area, &extras.gang, &pictures.gang),
            Row::Counters => draw_counters(&mut img, area, &games, &minecraft),
            Row::Screenshots => {
                if let Some(screenshots) = &extras.screenshots {
                    let area = (MARGIN, top, LEFT, height);
                    draw_screenshots(&mut img, area, screenshots, &pictures.photos, activity.year);
                }
            }
            Row::Name => draw_name(&mut img, area, &name),
        }
        top += height + GAP;
    }
    if !alone {
        let height = if wide {
            FIRST_ROW
        } else {
            content - SCREENSHOTS_ROW - GAP
        };
        let area = (MARGIN + LEFT + GAP, MARGIN, RIGHT, height);
        draw_name(&mut img, area, &name);
    }
    img
}

fn draw_initial(img: &mut RgbaImage, name: &str, (x, y, w, h): Area) {
    let initial: String = name.chars().take(1).flat_map(char::to_uppercase).collect();
    let height = h as f32 * 0.5;
    let top = (y + h / 2) as i32 - (height * 0.5) as i32;
    let (center, size) = ((x + w / 2) as i32, Scale::uniform(height));
    let font = name_font(&initial);
    draw_text_centered_rgba(img, font, &initial, center, top, size, NAME);
}

fn draw_avatar(img: &mut RgbaImage, name: &str, avatar: Option<&RgbaImage>) {
    match avatar {
        Some(avatar) => draw_picture(img, avatar, MARGIN, MARGIN, RADIUS),
        None => {
            let area = (MARGIN, MARGIN, FIRST_ROW, FIRST_ROW);
            panel(img, area, TILE);
            draw_initial(img, name, area);
        }
    }
}

fn draw_name(img: &mut RgbaImage, area: Area, name: &str) {
    let (x, y, w, h) = area;
    panel(img, area, PANEL);
    let (font, width) = (name_font(name), (w - 2 * PADDING) as i32);
    let (name, height) = sized(font, name, &[84.0, 70.0, 58.0, 48.0, 40.0], width);
    let (center, middle) = ((x + w / 2) as i32, (y + h / 2) as i32);
    let (top, size) = (middle - (height / 2.0) as i32, Scale::uniform(height));
    draw_text_centered_rgba(img, font, &name, center, top, size, NAME);
}

/// Figures side by side, `columns` in a row, from the left and top of `area` over its width.
fn draw_tiles(img: &mut RgbaImage, (x, y, w, _): Area, stats: &[Stat], columns: u32) {
    let width = (w - (columns - 1) * TILE_GAP) / columns;
    for (index, stat) in stats.iter().enumerate() {
        let (column, row) = (index as u32 % columns, index as u32 / columns);
        let left = x + column * (width + TILE_GAP);
        let top = y + row * (TILE_HEIGHT + TILE_GAP);
        fill_rounded(img, (left, top, width, TILE_HEIGHT), PHOTO_RADIUS, TILE);
        let (left, inside) = (left + 14, width as i32 - 24);
        let (value, height) = sized(&FONT, &stat.value, &[34.0, 29.0, 24.0], inside);
        let drop = ((34.0 - height) / 2.0) as u32;
        write(img, &value, left, top + 8 + drop, height, FIGURE);
        let (lines, height) = label_lines(&stat.label, inside);
        for (line, text) in (0..).zip(lines) {
            write(img, &text, left, top + 46 + line * 20, height, WHISKERS);
        }
    }
}

fn draw_discord(img: &mut RgbaImage, stats: &[Stat], year: i32) {
    let left = MARGIN + FIRST_ROW + GAP;
    let area = (left, MARGIN, MARGIN + LEFT - left, FIRST_ROW);
    let (x, y, w, h) = area;
    draw_section(img, area, "Stats marquantes de l’année", "");
    let emote = if stats.is_empty() { &ACCUSING } else { &PANIC };
    let left = x + w - 14 - emote.width();
    let top = y + h - emote.height();
    imageops::overlay(img, &**emote, i64::from(left), i64::from(top));
    if stats.is_empty() {
        let text = "Viens discuter, on t’attend !";
        write(img, text, x + PADDING, y + 120, 38.0, FIGURE);
        let text = format!("Rien sur Discord en {year}.");
        write(img, &text, x + PADDING, y + 172, 22.0, WHISKERS);
        return;
    }
    let tiles = (x + PADDING, y + HEADER, w - PADDING - 224, h);
    draw_tiles(img, tiles, stats, 3);
}

fn draw_iconic(img: &mut RgbaImage, area: Area, lines: &[Vec<Stat>]) {
    let (x, y, w, h) = area;
    let detail = "messages et vocal cumulés";
    draw_section(img, area, "Moment Loutrement iconique", detail);
    // The same columns for every line.
    let columns = lines.iter().map(Vec::len).max().unwrap_or(1) as u32;
    for (line, stats) in (0..).zip(lines) {
        let top = y + HEADER + line * (TILE_HEIGHT + TILE_GAP);
        draw_tiles(img, (x + PADDING, top, w - 2 * PADDING, h), stats, columns);
    }
}

/// Height of a row with some lines of tiles.
fn tiles_row(lines: usize) -> u32 {
    COUNTERS_ROW + (lines as u32 - 1) * (TILE_HEIGHT + TILE_GAP)
}

/// Width of the cards sharing the row, tiles that fit side by side in one of them, and lines
/// of tiles: a second one when a card has more.
fn counters_grid(width: u32, games: &[Stat], minecraft: &[Stat]) -> (u32, usize, usize) {
    let both = !games.is_empty() && !minecraft.is_empty();
    let width = if both { (width - GAP) / 2 } else { width };
    let places = ((width - 2 * PADDING + TILE_GAP) / (TILE_WIDTH + TILE_GAP)) as usize;
    let lines = if games.len().max(minecraft.len()) > places {
        2
    } else {
        1
    };
    (width, places, lines)
}

/// Games and Minecraft share the row; alone, one takes it all.
fn draw_counters(img: &mut RgbaImage, area: Area, games: &[Stat], minecraft: &[Stat]) {
    let sections = [
        ("Jeux Mateloutre", "", games),
        ("Minecraft", "depuis l’ouverture des mondes", minecraft),
    ];
    let shown = sections.iter().filter(|(_, _, stats)| !stats.is_empty());
    let (x, y, w, h) = area;
    let (width, places, lines) = counters_grid(w, games, minecraft);
    for (index, (title, detail, stats)) in (0..).zip(shown) {
        let x = x + index * (width + GAP);
        draw_section(img, (x, y, width, h), title, detail);
        // Full lines, without the least telling ones.
        let columns = (stats.len() / lines).clamp(1, places);
        let stats = &stats[..stats.len().min(columns * lines)];
        let tiles = (x + PADDING, y + HEADER, width - 2 * PADDING, h);
        draw_tiles(img, tiles, stats, columns as u32);
    }
}

/// The members most often met in voice, side by side.
fn draw_gang(img: &mut RgbaImage, area: Area, gang: &[GangMember], avatars: &[Option<RgbaImage>]) {
    const DISC: u32 = GANG_AVATAR_SIZE;
    let column = (area.2 - 2 * PADDING) / 4;
    let detail = "le plus souvent en vocal ensemble";
    draw_section(img, area, "Gang des loutres", detail);
    for (index, member) in gang.iter().enumerate() {
        let x = area.0 + PADDING + 4 + index as u32 * column;
        let y = area.1 + HEADER + 10;
        let radius = DISC as f32 / 2.0;
        let disc = |edge: u32| {
            let side = DISC + 2 * edge;
            (x - edge, y - edge, side, side)
        };
        fill_rounded(img, disc(4), radius + 4.0, DETAIL);
        let name = printable(&member.name);
        match avatars.get(index).and_then(Option::as_ref) {
            Some(avatar) => draw_picture(img, avatar, x, y, radius),
            None => {
                fill_rounded(img, disc(0), radius, TILE);
                draw_initial(img, &name, disc(0));
            }
        }
        let left = x + DISC + 18;
        let (font, width) = (name_font(&name), (column - DISC - 26) as i32);
        let (name, height) = sized(font, &name, &[32.0, 27.0, 23.0], width);
        let (at, size) = ((left as i32, y as i32 + 20), Scale::uniform(height));
        draw_text_rgba(img, font, &name, at.0, at.1, size, NAME);
        let days = plural(member.days as i64, "jour");
        write(img, &days, left, y + 57, 22.0, FIGURE);
    }
}

fn draw_screenshots(
    img: &mut RgbaImage,
    area: Area,
    screenshots: &ScreenshotYear,
    photos: &[Option<RgbaImage>],
    year: i32,
) {
    let count = screenshots.count as i64;
    let posted = if count > 1 { "postés" } else { "posté" };
    let detail = format!("{} {posted} sur le site en {year}", format_number(count));
    draw_section(img, area, "Screenshots", &detail);

    let width = photo_width(screenshots.picks.len());
    let y = area.1 + HEADER;
    for (index, pick) in screenshots.picks.iter().enumerate() {
        let left = area.0 + PADDING + index as u32 * (width + PHOTO_GAP);
        let place = (left, y, width, PHOTO_HEIGHT);
        fill_rounded(img, place, PHOTO_RADIUS, TILE);
        match photos.get(index).and_then(Option::as_ref) {
            // Transparent screenshots stay on the frame.
            Some(photo) => draw_picture(img, photo, left, y, PHOTO_RADIUS),
            None => {
                let center = (left + width / 2) as i32;
                let y = (y + PHOTO_HEIGHT / 2) as i32 - 12;
                let (text, size) = ("Image indisponible", Scale::uniform(20.0));
                draw_text_centered_rgba(img, &FONT, text, center, y, size, WHISKERS);
            }
        }
        // The website names the screenshots without a title after their author, already shown.
        let titled = pick.server.is_empty() || !pick.name.starts_with("Screenshot de ");
        let credit: Vec<_> = [titled.then_some(&pick.name), Some(&pick.server)]
            .into_iter()
            .flatten()
            .filter(|text| !text.trim().is_empty())
            .map(|text| printable(text))
            .collect();
        if !credit.is_empty() {
            draw_label(img, &credit.join(" sur "), place, 17.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::DiscordStats;
    use crate::models::retrospective::{
        CobblemonYear, Connections, GuessYear, MinecraftTotals, ScreenshotPick, SilhouetteYear,
    };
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

    fn screenshots(count: usize) -> ScreenshotYear {
        let shot = |(name, server): (&str, &str)| ScreenshotPick {
            url: "https://example.test/api/files/col/id/a.png".into(),
            name: name.into(),
            server: server.into(),
            date: "2026-06-14 10:00:00.000Z".into(),
        };
        ScreenshotYear {
            count,
            picks: [
                ("Le lac au matin", "La Vanilla"),
                ("Fin de chantier", "Prominence II"),
                ("Le barrage", "Minecolonies"),
            ]
            .map(shot)
            .into_iter()
            .take(count)
            .collect(),
        }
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
            party: Vec::new(),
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
                top_mob: Some(("enderman".into(), 4_310)),
                top_crafted: Some(("planches de chêne noir".into(), 12_480)),
                top_tool: Some(("pioche en pierre".into(), 27)),
            }),
            cobblemon: Some(cobblemon()),
            screenshots: Some(screenshots(42)),
        }
    }

    /// Invented screenshot: a lake between blocky hills, another one for each `variant`.
    fn landscape(variant: u32) -> RgbaImage {
        let shift = variant * 31;
        let blocks = RgbaImage::from_fn(96, 54, |x, y| {
            let noise = ((x * 7 + y * 13) % 5) as u8 * 3;
            let wave =
                |period: f32, depth: f32| (((x + shift) as f32 / period).sin() * depth) as i32;
            let (far, near) = (24 + wave(9.0, 5.0), 36 + wave(17.0, 7.0));
            let y = y as i32;
            let sky = [[140, 190, 240], [244, 178, 140], [52, 66, 110]][variant as usize % 3];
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
                sky
            };
            Rgba([r, g, b, 255 - noise].map(|c: u8| c.saturating_add(noise)))
        });
        let photo = imageops::resize(&blocks, 1920, 1080, FilterType::Nearest);
        image::DynamicImage::from(photo)
            .resize_to_fill(photo_width(3), PHOTO_HEIGHT, FilterType::Lanczos3)
            .to_rgba8()
    }

    /// Rewrites the example card shown on the website, with invented data:
    /// `cargo test regenerate_retrospective_example -- --ignored`
    #[tokio::test]
    #[ignore = "writes public/examples and downloads the default avatars"]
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
        for stat in stats.iter_mut().step_by(3) {
            for channel in stat.text_channels.iter_mut().flatten() {
                (channel.id, channel.name) = ("j".into(), "jeux-mateloutre".into());
            }
        }
        stats.push(stat("2026-06-14", 182, 3.0));
        let activity = aggregate_year(&stats, YEAR).unwrap();
        let default_avatar = |index: usize, size| async move {
            let url = format!("https://cdn.discordapp.com/embed/avatars/{index}.png");
            download_avatar(&url, size).await.unwrap()
        };
        let avatar = default_avatar(0, FIRST_ROW).await;
        let mut friends = Vec::new();
        for index in 1..=gang().len() {
            friends.push(Some(default_avatar(index, GANG_AVATAR_SIZE).await));
        }
        let pictures = Pictures {
            avatar: Some(avatar),
            gang: friends,
            photos: (0..3).map(|variant| Some(landscape(variant))).collect(),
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
    fn names_use_the_rounded_font_when_it_has_their_characters() {
        let rounded = |name| std::ptr::eq(name_font(name), &*NAME_FONT);
        assert!(rounded("CocoW") && rounded("maybe_azertor 42") && rounded("Mathéo…"));
        assert!(!rounded("Лютра"));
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
    fn rows_without_data_make_the_card_shorter() {
        let quiet = aggregate_year(&[], YEAR).unwrap();
        let height = |extras: &RetrospectiveExtras| {
            let card = draw_card("Loutre", &quiet, extras, &Pictures::default());
            card.height() - 2 * MARGIN - GAP - LOGO_ROW
        };
        let (full, none) = (extras(), RetrospectiveExtras::default);
        let rows = GANG_ROW + tiles_row(2) + SCREENSHOTS_ROW + 3 * GAP;
        assert_eq!(height(&full), FIRST_ROW + rows);
        // Alone, the first row leaves its place to the name next to Mateloutre.
        assert_eq!(height(&none()), RIGHT);
        let one = FIRST_ROW + GAP;
        let days = [stat("2026-06-14", 5, 1.0), stat("2026-06-15", 5, 1.0)];
        let active = aggregate_year(&days, YEAR).unwrap();
        let card = draw_card("Loutre", &active, &none(), &Pictures::default());
        let around = 2 * MARGIN + GAP + LOGO_ROW;
        assert_eq!(card.height() - around, one + tiles_row(2));
        let gang = RetrospectiveExtras {
            gang: full.gang.clone(),
            ..none()
        };
        assert_eq!(height(&gang), one + GANG_ROW);
        let games = RetrospectiveExtras {
            guess: full.guess.clone(),
            ..none()
        };
        assert_eq!(height(&games), one + tiles_row(1));
        let minecraft = RetrospectiveExtras {
            minecraft: full.minecraft.clone(),
            ..none()
        };
        // Too many figures for a line without the width of the screenshots.
        assert_eq!(height(&minecraft), one + tiles_row(2));
        let screenshots = RetrospectiveExtras {
            screenshots: full.screenshots,
            ..none()
        };
        assert_eq!(height(&screenshots), one + SCREENSHOTS_ROW);
    }

    #[test]
    fn long_names_and_numbers_stay_in_their_card() {
        let writer = aggregate_year(&[stat("2026-01-05", 1_234_567, 5.0)], YEAR).unwrap();
        let mut crowded = extras();
        crowded.gang[0].name = "Loutre".repeat(12);
        crowded.minecraft.as_mut().unwrap().deaths = 1_234_567_890;
        crowded.screenshots = Some(screenshots(12_345));
        for extras in [RetrospectiveExtras::default(), crowded] {
            let name = "Loutre".repeat(12);
            let img = draw_card(&name, &writer, &extras, &Pictures::default());
            // Above the logo.
            let bottom = img.height() - MARGIN - LOGO_ROW - GAP;
            for y in 0..bottom {
                let rows = MARGIN + FIRST_ROW..bottom - SCREENSHOTS_ROW;
                let beside = !rows.contains(&y);
                let gap = beside.then_some(MARGIN + LEFT + GAP / 2);
                for x in [Some(5), gap, Some(WIDTH - 5)].into_iter().flatten() {
                    assert_eq!(*img.get_pixel(x, y), PAGE, "{x} {y}");
                }
            }
        }
    }

    #[test]
    fn screenshots_share_their_row_and_may_be_missing() {
        let red = Rgba([255, 0, 0, 255]);
        let area = (MARGIN, 0, LEFT, SCREENSHOTS_ROW);
        let blank = RgbaImage::from_pixel(WIDTH, SCREENSHOTS_ROW, PAGE);
        for count in 1..=3 {
            let width = photo_width(count);
            let photo = RgbaImage::from_pixel(width, PHOTO_HEIGHT, red);
            let year = screenshots(count);
            let mut img = blank.clone();
            draw_screenshots(&mut img, area, &year, &vec![Some(photo); count], YEAR);
            let middle = HEADER + 60;
            for index in 0..count as u32 {
                let left = MARGIN + PADDING + index * (width + PHOTO_GAP);
                assert_eq!(*img.get_pixel(left + 1, middle), red);
                assert_eq!(*img.get_pixel(left + width - 2, middle), red);
                assert_eq!(*img.get_pixel(left + width + 2, middle), PANEL);
            }
            let mut missing = blank.clone();
            draw_screenshots(&mut missing, area, &year, &[], YEAR);
            assert_eq!(*missing.get_pixel(MARGIN + PADDING + 1, middle), TILE);
        }
    }

    #[test]
    fn each_card_has_its_own_statistics() {
        let labels = |stats: Vec<Stat>| -> Vec<String> {
            stats
                .into_iter()
                .map(|stat| format!("{} {}", stat.value, stat.label).replace('\u{a0}', " "))
                .collect()
        };
        let year = |rows: &[DiscordStats]| aggregate_year(rows, YEAR).unwrap();
        let rows = [stat("2026-06-14", 182, 23.0), stat("2026-06-15", 18, 9.5)];
        assert_eq!(
            labels(discord_stats(&year(&rows))),
            [
                "32 heures dans un salon vocal, c’est l’équivalent de 1 jour",
                "200 messages, dont 182 le 14 juin",
                "23h en vocal le 14 juin, le record",
                "2 jours actifs, soit 1 % de l’année",
                "200 dans ton salon préféré : général",
                "32 heures dans le vocal La rivière",
            ]
        );
        let writer = [stat("2026-03-14", 40, 0.0), stat("2026-08-15", 60, 0.0)];
        assert_eq!(
            labels(iconic_stats(&year(&rows))),
            [
                "14 juin ta journée la plus active : 182 messages et 23h en vocal",
                "2 jours d’affilée sur le Discord, du 14 juin au 15 juin",
            ]
        );
        assert_eq!(
            labels(channel_stats(&year(&rows))),
            [
                "2 salons fréquentés, voici ton top 2",
                "La rivière n° 1 : 32 heures en vocal",
                "général n° 2 : 200 messages",
            ]
        );
        // A single channel is no ranking.
        assert!(channel_stats(&year(&writer)).is_empty());
        assert_eq!(
            labels(iconic_stats(&year(&writer))),
            [
                "15 août ta journée la plus active : 60 messages",
                "Août ton mois le plus actif : 60 messages",
            ]
        );
        assert!(discord_stats(&year(&[])).is_empty() && iconic_stats(&year(&[])).is_empty());

        let mut full = extras();
        assert_eq!(
            labels(game_stats(&full))[..4],
            [
                "121 Pokémon trouvés au PokéDeviner",
                "86 silhouettes trouvées",
                "1,8 s Mateloutre reconnu au PokéSilhouette",
                "4,2 essais en moyenne au PokéDeviner",
            ]
        );
        assert_eq!(
            labels(minecraft_stats(&full))[..8],
            [
                "268 h de jeu sur nos serveurs",
                "73 morts, paix à son âme",
                "0,3 mort par heure de jeu",
                "4 310 mob le plus tué : enderman",
                "12 480 objet le plus fabriqué : planches de chêne noir",
                "27 outil le plus cassé : pioche en pierre",
                "1 208 km parcourus",
                "3 shiny capturés sur Cobblemon",
            ]
        );
        full.minecraft.as_mut().unwrap().distance_km = 27_572;
        assert_eq!(
            labels(minecraft_stats(&full))[6],
            "27 572 km soit 0,7 tour de la Terre"
        );
        full.minecraft.as_mut().unwrap().deaths = 10;
        let rate = &labels(minecraft_stats(&full))[2];
        assert_eq!(rate, "0,04 mort par heure de jeu");
        let none = RetrospectiveExtras::default();
        assert!(game_stats(&none).is_empty() && minecraft_stats(&none).is_empty());
    }

    #[test]
    fn the_days_in_voice_channels_are_never_shortened() {
        for (days, expected) in [(1, 17.0), (43, 17.0), (365, 17.0)] {
            let activity = aggregate_year(&[stat("2026-06-14", 1, days as f64 * 24.0)], YEAR);
            let label = &discord_stats(&activity.unwrap())[0].label;
            let (lines, height) = label_lines(label, 182);
            assert_eq!((lines.join(" "), height), (label.clone(), expected));
        }
    }

    #[test]
    fn labels_are_cut_at_a_space() {
        let size = Scale::uniform(17.0);
        assert_eq!(two_lines("en vocal", size, 180), ["en vocal", ""]);
        let [first, second] = two_lines("en vocal, soit 27 jours sans dormir", size, 180);
        assert_eq!(
            format!("{first} {second}"),
            "en vocal, soit 27 jours sans dormir"
        );
        let [first, second] = two_lines(&"loutre ".repeat(20), size, 180);
        assert!(text_width(&FONT, &first, size) <= 180);
        assert!(second.ends_with('…') && text_width(&FONT, &second, size) <= 180);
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
