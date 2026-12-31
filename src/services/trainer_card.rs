//! Cobblemon trainer card: identity and progress, the player's skin in 3D, the party.

use super::image_service::{
    FONT, card, draw_text_centered_rgba, draw_text_rgba, mark_current, parse_hex_color,
    persist_in_background, text_width, valid_uuid,
};
use crate::models::ImageResponse;
use crate::models::cobblemon::{StoredPokemon, Trainer, TrainerCardChoice, TrainerColor};
use crate::services::skin_render::{encode_png, render_body};
use crate::utils::{image_assets::download, paths};
use image::{Rgba, RgbaImage, imageops};
use rusttype::{Font, Scale};
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::SystemTime;

const WIDTH: u32 = 1100;
const HEIGHT: u32 = 650;
/// Showdown hosts one sprite per species and form, in the style of the DS games.
const SPRITES_URL: &str = "https://play.pokemonshowdown.com/sprites";
const SPRITE_SIZE: u32 = 96;
/// Size of the player on the card.
const BODY_SIZE: (u32, u32) = (278, 312);
pub const PARTY_SIZE: usize = 6;
/// Lines available next to the player.
pub const MAX_STATS: usize = 5;
/// Choice of the player, next to their cards (never served, and ignored by the cleanup).
const CHOICE_FILE: &str = "choice.json";

// Colours of Mateloutre and Moustillon, as in public/theme.css.
const PAPER: Rgba<u8> = Rgba([250, 248, 245, 255]);
const LINE: Rgba<u8> = Rgba([214, 217, 221, 255]);
const INK: Rgba<u8> = Rgba([38, 52, 74, 255]);
const MUTED: Rgba<u8> = Rgba([84, 100, 125, 255]);
const SHELL: Rgba<u8> = Rgba([248, 230, 167, 255]);
const LIGHT: Rgba<u8> = Rgba([250, 251, 253, 255]);
const LIGHT_MUTED: Rgba<u8> = Rgba([188, 198, 214, 255]);

/// Card colours on offer: key, name, background, party places, player panel and its Poké Ball.
/// The first one is the default.
const COLORS: [[&str; 6]; 5] = [
    [
        "mateloutre",
        "Mateloutre",
        "#34507a",
        "#26344a",
        "#8acdd8",
        "#9ed9e2",
    ],
    [
        "moustillon",
        "Moustillon",
        "#28636f",
        "#1c4851",
        "#f8e6a7",
        "#fbefc7",
    ],
    ["nuit", "Nuit", "#232425", "#38393b", "#8a96a8", "#9da8b8"],
    ["rubis", "Rubis", "#8f2f2a", "#64201d", "#f3c9b4", "#f8dccf"],
    [
        "emeraude",
        "Émeraude",
        "#1f6349",
        "#154633",
        "#a9dbbf",
        "#c0e6d0",
    ],
];

pub fn colors() -> Vec<TrainerColor> {
    COLORS
        .iter()
        .map(|color| {
            let [key, label, background, slot, panel, mark] = color.map(str::to_owned);
            TrainerColor {
                key,
                label,
                background,
                slot,
                panel,
                mark,
            }
        })
        .collect()
}

pub fn is_color(key: &str) -> bool {
    COLORS.iter().any(|color| color[0] == key)
}

pub fn default_color() -> String {
    COLORS[0][0].to_owned()
}

/// Fills the pixels for which `inside` holds, with smooth edges.
pub(super) fn fill_shape(
    img: &mut RgbaImage,
    (x, y, w, h): (u32, u32, u32, u32),
    color: Rgba<u8>,
    inside: impl Fn(f32, f32) -> bool,
) {
    const SAMPLES: u32 = 4;
    for py in 0..h {
        for px in 0..w {
            let covered = (0..SAMPLES * SAMPLES)
                .filter(|sample| {
                    let at =
                        |pixel: u32, sub: u32| pixel as f32 + (sub as f32 + 0.5) / SAMPLES as f32;
                    inside(at(px, sample % SAMPLES), at(py, sample / SAMPLES))
                })
                .count() as f32;
            if covered == 0.0 || x + px >= img.width() || y + py >= img.height() {
                continue;
            }
            let ratio = covered / (SAMPLES * SAMPLES) as f32;
            let pixel = img.get_pixel_mut(x + px, y + py);
            for channel in 0..3 {
                pixel[channel] = (f32::from(pixel[channel]) * (1.0 - ratio)
                    + f32::from(color[channel]) * ratio)
                    .round() as u8;
            }
        }
    }
}

pub(super) fn fill_rounded(
    img: &mut RgbaImage,
    area: (u32, u32, u32, u32),
    radius: f32,
    color: Rgba<u8>,
) {
    let (w, h) = (area.2 as f32, area.3 as f32);
    fill_shape(img, area, color, |x, y| {
        let dx = (radius - x).max(x - (w - radius)).max(0.0);
        let dy = (radius - y).max(y - (h - radius)).max(0.0);
        dx * dx + dy * dy <= radius * radius
    });
}

/// Poké Ball outline: a ring, its middle band and its button.
fn fill_ball(img: &mut RgbaImage, x: u32, y: u32, size: u32, color: Rgba<u8>) {
    let radius = size as f32 / 2.0;
    let line = size as f32 / 11.0;
    fill_shape(img, (x, y, size, size), color, |px, py| {
        let (dx, dy) = (px - radius, py - radius);
        let distance = dx.hypot(dy);
        let button = radius * 0.3;
        let ring = distance <= radius && distance >= radius - line;
        let band = dy.abs() <= line / 2.0 && distance <= radius && distance >= button;
        ring || band || (distance <= button && distance >= button - line * 0.7)
    });
}

/// Five-pointed star marking shiny Pokémon.
fn fill_star(img: &mut RgbaImage, x: u32, y: u32, size: u32, color: Rgba<u8>) {
    let outer = size as f32 / 2.0;
    let points: Vec<(f32, f32)> = (0..10)
        .map(|index| {
            let radius = if index % 2 == 0 { outer } else { outer * 0.42 };
            let angle = (index as f32 * 36.0 - 90.0).to_radians();
            (outer + radius * angle.cos(), outer + radius * angle.sin())
        })
        .collect();
    fill_shape(img, (x, y, size, size), color, |px, py| {
        let mut inside = false;
        for (index, &(ax, ay)) in points.iter().enumerate() {
            let (bx, by) = points[(index + 1) % points.len()];
            if (ay > py) != (by > py) && px < (bx - ax) * (py - ay) / (by - ay) + ax {
                inside = !inside;
            }
        }
        inside
    });
}

/// Showdown identifier: lowercase letters and digits only, without the namespace.
fn sprite_id(name: &str) -> String {
    let name = name.rsplit(':').next().unwrap_or_default();
    name.chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Sprite addresses to try: the exact form first, then the species.
pub fn sprite_urls(pokemon: &StoredPokemon) -> Vec<String> {
    let species = sprite_id(&pokemon.species);
    if species.is_empty() {
        return Vec::new();
    }
    let directory = if pokemon.is_shiny {
        "gen5-shiny"
    } else {
        "gen5"
    };
    let form = sprite_id(&pokemon.form);
    let mut urls = Vec::new();
    if !form.is_empty() && form != "normal" {
        urls.push(format!("{SPRITES_URL}/{directory}/{species}-{form}.png"));
    }
    urls.push(format!("{SPRITES_URL}/{directory}/{species}.png"));
    urls
}

pub(super) async fn sprite(pokemon: StoredPokemon) -> Option<RgbaImage> {
    for url in sprite_urls(&pokemon) {
        if let Some(sprite) = download(&url).await {
            return Some(sprite.to_rgba8());
        }
    }
    None
}

/// Skin of the player as stored in PocketBase, otherwise from mc-heads.net.
async fn skin(trainer: &Trainer) -> Option<RgbaImage> {
    let fallback = format!("https://mc-heads.net/skin/{}", trainer.uuid);
    for url in [trainer.skin_url.as_str(), fallback.as_str()] {
        if let Some(texture) = download(url).await {
            return Some(texture.to_rgba8());
        }
    }
    None
}

/// Five-digit trainer number, always the same for a player.
pub fn trainer_number(uuid: &str) -> String {
    let number = u16::from_str_radix(uuid.get(..4).unwrap_or_default(), 16).unwrap_or_default();
    format!("{number:05}")
}

pub fn display_name(pokemon: &StoredPokemon) -> String {
    let nickname = pokemon.nickname.trim();
    if !nickname.is_empty() {
        return nickname.to_owned();
    }
    species_name(pokemon)
}

pub fn species_name(pokemon: &StoredPokemon) -> String {
    let species = pokemon.species.rsplit(':').next().unwrap_or_default();
    let mut letters = species.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// Shortens `text` until it fits in `width` pixels.
pub(super) fn fit(text: &str, scale: Scale, width: i32) -> String {
    fit_font(&FONT, text, scale, width)
}

pub(super) fn fit_font(font: &Font, text: &str, scale: Scale, width: i32) -> String {
    let mut length = text.chars().count();
    let mut fitted = text.to_owned();
    while text_width(font, &fitted, scale) > width && length > 1 {
        length -= 1;
        let start: String = text.chars().take(length).collect();
        fitted = format!("{}…", start.trim_end());
    }
    fitted
}

fn file_name(trainer: &Trainer, complete: bool) -> Result<String, String> {
    // Version the drawing, so a new design replaces the cards already generated.
    let data = serde_json::to_vec(&("trainer-card-v2", trainer, complete))
        .map_err(|e| format!("Unable to hash trainer: {e}"))?;
    Ok(format!("{:x}.png", Sha256::digest(data)))
}

fn choice_path(uuid: &str) -> Option<std::path::PathBuf> {
    // The UUID becomes a path segment.
    valid_uuid(uuid).then(|| {
        Path::new(paths::TRAINER_CARD_DIR)
            .join(uuid)
            .join(CHOICE_FILE)
    })
}

/// Last choice of the player, or the default one.
pub async fn read_choice(uuid: &str) -> TrainerCardChoice {
    let Some(path) = choice_path(uuid) else {
        return TrainerCardChoice::default();
    };
    match tokio::fs::read(path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_else(|error| {
            tracing::warn!("Unreadable trainer card choice: {error}");
            TrainerCardChoice::default()
        }),
        Err(_) => TrainerCardChoice::default(),
    }
}

/// Keeps the choice for the next cards. The directory exists once a card was generated.
pub async fn save_choice(uuid: &str, choice: &TrainerCardChoice) -> Result<(), String> {
    let path = choice_path(uuid).ok_or("Invalid player UUID")?;
    let data = serde_json::to_vec(choice).map_err(|e| format!("Unable to save choice: {e}"))?;
    let nonce = oauth2::CsrfToken::new_random();
    let temporary = path.with_extension(format!("{}.tmp", nonce.secret()));
    let saved = async {
        tokio::fs::write(&temporary, data).await?;
        tokio::fs::rename(&temporary, &path).await
    };
    saved
        .await
        .map_err(|e| format!("Unable to save choice: {e}"))
}

/// Render of the player for the composition page.
pub async fn skin_data_url(trainer: &Trainer) -> Option<String> {
    use base64::Engine;
    let texture = skin(trainer).await?;
    let png = tokio::task::spawn_blocking(move || {
        let (width, height) = BODY_SIZE;
        encode_png(&render_body(&texture, width, height)?)
    })
    .await;
    match png {
        Ok(Ok(png)) => {
            let data = base64::engine::general_purpose::STANDARD.encode(png);
            Some(format!("data:image/png;base64,{data}"))
        }
        _ => None,
    }
}

/// Service for generating a Cobblemon trainer card.
pub async fn generate_trainer_card(trainer: Trainer) -> Result<ImageResponse, String> {
    if !valid_uuid(&trainer.uuid) {
        return Err("Invalid player UUID in database".into());
    }
    let directory = Path::new(paths::TRAINER_CARD_DIR).join(&trainer.uuid);
    tokio::fs::create_dir_all(&directory)
        .await
        .map_err(|e| format!("Unable to create image directory: {e}"))?;
    let publish = |name: &str| {
        card(
            paths::TRAINER_CARD_DIR,
            &trainer.uuid,
            name,
            SystemTime::now(),
        )
    };
    let name = file_name(&trainer, true)?;
    let path = directory.join(&name);
    // Same data as an existing card: it is up to date as of now.
    if tokio::fs::try_exists(&path).await.unwrap_or(false) {
        mark_current(path).await;
        return Ok(publish(&name));
    }

    let sprites: Vec<_> = trainer
        .party
        .iter()
        .map(|place| {
            let place = place.clone();
            tokio::spawn(async move { sprite(place?).await })
        })
        .collect();
    let skin = skin(&trainer).await;
    let mut images = Vec::new();
    for sprite in sprites {
        images.push(sprite.await.ok().flatten());
    }
    // An incomplete card gets another name: the next request tries the images again.
    let complete = skin.is_some()
        && images
            .iter()
            .zip(&trainer.party)
            .all(|(image, place)| image.is_some() || place.is_none());
    let name = file_name(&trainer, complete)?;
    let drawn = trainer.clone();
    let img = tokio::task::spawn_blocking(move || draw(&drawn, skin.as_ref(), &images))
        .await
        .map_err(|e| format!("Trainer card task failed: {e}"))?;
    persist_in_background(img, directory.join(&name)).await?;
    Ok(publish(&name))
}

/// Height of the places of a party.
pub(super) const PARTY_HEIGHT: u32 = 154;

/// Six places side by side over `width`: sprite, name and level of each Pokémon.
pub(super) fn draw_party(
    img: &mut RgbaImage,
    (left, y, width): (u32, u32, u32),
    party: &[Option<StoredPokemon>],
    sprites: &[Option<RgbaImage>],
    [slot_color, empty]: [Rgba<u8>; 2],
) {
    let font = &*FONT;
    let size = Scale::uniform;
    let step = (width + 10) / PARTY_SIZE as u32;
    let w = step - 10;
    let text_y = y as i32;
    for slot in 0..PARTY_SIZE {
        let x = left + slot as u32 * step;
        let center = (x + w / 2) as i32;
        fill_rounded(img, (x, y, w, PARTY_HEIGHT), 10.0, slot_color);
        let Some(pokemon) = party.get(slot).and_then(Option::as_ref) else {
            fill_ball(img, x + (w - 50).div_ceil(2), y + 52, 50, empty);
            continue;
        };
        if let Some(sprite) = sprites.get(slot).and_then(Option::as_ref) {
            let sprite = if sprite.dimensions() == (SPRITE_SIZE, SPRITE_SIZE) {
                sprite.clone()
            } else {
                imageops::thumbnail(sprite, SPRITE_SIZE, SPRITE_SIZE)
            };
            let sprite_x = i64::from(x) + (i64::from(w) - i64::from(SPRITE_SIZE)) / 2;
            imageops::overlay(img, &sprite, sprite_x, i64::from(y) + 4);
        } else {
            // Species added by the server have no public sprite.
            fill_ball(img, x + (w - 60) / 2, y + 24, 60, LIGHT_MUTED);
        }
        if pokemon.is_shiny {
            fill_star(img, x + 12, y + 10, 20, SHELL);
        }
        let name = fit(&display_name(pokemon), size(20.0), w as i32 - 16);
        draw_text_centered_rgba(img, font, &name, center, text_y + 103, size(20.0), LIGHT);
        let gender = match pokemon.gender.as_str() {
            "MALE" => " ♂",
            "FEMALE" => " ♀",
            _ => "",
        };
        let level = format!("Niv. {}{gender}", pokemon.level);
        let level_y = text_y + 127;
        draw_text_centered_rgba(img, font, &level, center, level_y, size(17.0), LIGHT_MUTED);
    }
}

fn draw(trainer: &Trainer, skin: Option<&RgbaImage>, sprites: &[Option<RgbaImage>]) -> RgbaImage {
    let font = &*FONT;
    let size = Scale::uniform;
    let palette = COLORS
        .iter()
        .find(|color| color[0] == trainer.color)
        .unwrap_or(&COLORS[0]);
    let [background, slot_color, panel, mark] = [2, 3, 4, 5].map(|i| parse_hex_color(palette[i]));
    let mut img = RgbaImage::from_pixel(WIDTH, HEIGHT, background);

    // --- HEADER ---
    fill_ball(&mut img, 32, 22, 38, LIGHT);
    draw_text_rgba(
        &mut img,
        font,
        "CARTE DE DRESSEUR",
        86,
        24,
        size(34.0),
        LIGHT,
    );
    let number = format!("N° {}", trainer_number(&trainer.uuid));
    let number_x = WIDTH as i32 - 32 - text_width(font, &number, size(28.0));
    draw_text_rgba(&mut img, font, &number, number_x, 28, size(28.0), SHELL);

    // --- IDENTITY ---
    fill_rounded(&mut img, (30, 80, 1040, 372), 14.0, PAPER);
    let (left, right) = (60, 726);
    draw_text_rgba(&mut img, font, "NOM", left, 104, size(17.0), MUTED);
    let name = fit(&trainer.name, size(46.0), right - left);
    draw_text_rgba(&mut img, font, &name, left, 122, size(46.0), INK);
    for (index, stat) in trainer.stats.iter().take(MAX_STATS).enumerate() {
        let y = 182 + index as i32 * 52;
        for x in left..right {
            img.put_pixel(x as u32, y as u32, LINE);
        }
        draw_text_rgba(&mut img, font, &stat.label, left, y + 15, size(22.0), MUTED);
        let label_width = text_width(font, &stat.label, size(22.0));
        let value = fit(&stat.value, size(26.0), right - left - label_width - 30);
        let value_x = right - text_width(font, &value, size(26.0));
        draw_text_rgba(&mut img, font, &value, value_x, y + 12, size(26.0), INK);
    }

    // --- PLAYER ---
    fill_rounded(&mut img, (756, 96, 298, 340), 10.0, panel);
    fill_ball(&mut img, 785, 146, 240, mark);
    match skin.map(|texture| render_body(texture, BODY_SIZE.0, BODY_SIZE.1)) {
        Some(Ok(body)) => imageops::overlay(&mut img, &body, 766, 110),
        Some(Err(error)) => tracing::warn!("Unable to render a player skin: {error}"),
        None => tracing::warn!("Player skin unavailable for a trainer card"),
    }

    // --- PARTY ---
    let colors = [slot_color, background];
    draw_party(&mut img, (30, 470, 1040), &trainer.party, sprites, colors);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pokemon(species: &str, form: &str, shiny: bool) -> StoredPokemon {
        StoredPokemon {
            slot: 1,
            species: species.into(),
            form: form.into(),
            is_shiny: shiny,
            ..Default::default()
        }
    }

    /// Rewrites the example card shown on the website, with invented data:
    /// `cargo test regenerate_trainer_example -- --ignored`
    #[tokio::test]
    #[ignore = "writes public/examples and downloads a default skin and six sprites"]
    async fn regenerate_trainer_example() {
        crate::config::init();
        let member = |species: &str, nickname: &str, level, gender: &str, is_shiny| {
            Some(StoredPokemon {
                species: species.into(),
                nickname: nickname.into(),
                level,
                gender: gender.into(),
                is_shiny,
                ..Default::default()
            })
        };
        let trainer = Trainer {
            // MHF_Steve, Mojang's reserved profile for the default skin.
            uuid: "c06f89064c8a49119c29ea1dbd1aab82".into(),
            name: "Loutre".into(),
            stats: [
                ("Pokédex", "182 capturés, 260 vus"),
                ("Captures", "214, dont 3 shiny"),
                ("Combats gagnés", "327"),
                ("Temps de jeu", "44h 26min"),
                ("Monde", "Monde des loutres"),
            ]
            .map(|(label, value)| crate::models::cobblemon::TrainerStat {
                key: String::new(),
                label: label.into(),
                value: value.into(),
            })
            .to_vec(),
            party: vec![
                member("samurott", "", 62, "MALE", false),
                member("floatzel", "Bouée", 58, "FEMALE", false),
                member("bibarel", "", 47, "MALE", true),
                member("luxray", "", 55, "FEMALE", false),
                member("togekiss", "Nuage", 51, "FEMALE", false),
            ],
            ..Default::default()
        };
        let skin = skin(&trainer).await;
        let mut sprites = Vec::new();
        for pokemon in trainer.party.iter().flatten() {
            sprites.push(sprite(pokemon.clone()).await);
        }
        assert!(skin.is_some() && sprites.iter().all(Option::is_some));
        draw(&trainer, skin.as_ref(), &sprites)
            .save("public/examples/trainer.png")
            .unwrap();
    }

    #[test]
    fn sprites_try_the_form_then_the_species_and_stay_in_their_directory() {
        assert_eq!(
            sprite_urls(&pokemon("cobblemon:samurott", "hisui", false)),
            [
                format!("{SPRITES_URL}/gen5/samurott-hisui.png"),
                format!("{SPRITES_URL}/gen5/samurott.png")
            ]
        );
        assert_eq!(
            sprite_urls(&pokemon("cobblemon:mr_mime", "normal", true)),
            [format!("{SPRITES_URL}/gen5-shiny/mrmime.png")]
        );
        assert_eq!(
            sprite_urls(&pokemon("x:../../a?b#c", "", false)),
            [format!("{SPRITES_URL}/gen5/abc.png")]
        );
        assert!(sprite_urls(&pokemon("cobblemon:", "", false)).is_empty());
    }

    #[test]
    fn names_and_numbers_are_readable() {
        let mut member = pokemon("cobblemon:luxray", "", false);
        assert_eq!(display_name(&member), "Luxray");
        member.nickname = "Rem".into();
        assert_eq!(display_name(&member), "Rem");
        assert_eq!(
            trainer_number("00ff0000-0000-0000-0000-000000000000"),
            "00255"
        );
        let scale = Scale::uniform(20.0);
        let fitted = fit(&"Loutre ".repeat(20), scale, 149);
        assert!(fitted.ends_with('…') && text_width(&FONT, &fitted, scale) <= 149);
    }

    #[test]
    fn every_colour_is_valid() {
        assert!(is_color(&default_color()));
        for color in colors() {
            for hex in [color.background, color.slot, color.panel, color.mark] {
                assert!(hex.len() == 7 && hex.starts_with('#'));
                assert!(u32::from_str_radix(&hex[1..], 16).is_ok(), "{hex}");
            }
        }
    }

    #[tokio::test]
    async fn a_saved_choice_is_read_again() {
        let uuid = format!("{:032x}", rand::random::<u128>());
        assert_eq!(read_choice(&uuid).await, TrainerCardChoice::default());
        let choice = TrainerCardChoice {
            party: Some(vec![None, Some("a".into())]),
            color: Some("nuit".into()),
            ..Default::default()
        };
        assert!(save_choice("../x", &choice).await.is_err());
        let directory = Path::new(paths::TRAINER_CARD_DIR).join(&uuid);
        std::fs::create_dir_all(&directory).unwrap();
        save_choice(&uuid, &choice).await.unwrap();
        save_choice(&uuid, &choice).await.unwrap();
        assert_eq!(read_choice(&uuid).await, choice);
        assert_eq!(std::fs::read_dir(&directory).unwrap().count(), 1);
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn a_card_is_drawn_without_any_image_and_with_an_empty_party() {
        let trainer = Trainer {
            uuid: "1".repeat(32),
            party: vec![None, Some(pokemon("cobblemon:luxray", "", true))],
            ..Default::default()
        };
        let card = draw(&trainer, None, &[None, None]);
        assert_eq!(card.dimensions(), (WIDTH, HEIGHT));
        assert_ne!(
            file_name(&trainer, true).unwrap(),
            file_name(&trainer, false).unwrap()
        );
        draw(&Trainer::default(), None, &[]);
    }
}
