//! Cobblemon trainer card: identity and progress, the player's skin in 3D, the party.

use super::image_service::{
    FONT, card, draw_text_centered_rgba, draw_text_rgba, mark_current, persist_in_background,
    text_width, valid_uuid,
};
use crate::models::ImageResponse;
use crate::models::cobblemon::{PartyPokemon, Trainer};
use crate::services::skin_render::render_body;
use crate::utils::{formatters, image_assets::download, paths};
use image::{Rgba, RgbaImage, imageops};
use rusttype::Scale;
use sha2::{Digest, Sha256};
use std::path::Path;
use std::time::SystemTime;

const WIDTH: u32 = 1100;
const HEIGHT: u32 = 650;
/// Showdown hosts one sprite per species and form, in the style of the DS games.
const SPRITES_URL: &str = "https://play.pokemonshowdown.com/sprites";
const SPRITE_SIZE: u32 = 96;
const PARTY_SIZE: usize = 6;

// Colours of Mateloutre and Moustillon, as in public/theme.css.
const BACKGROUND: Rgba<u8> = Rgba([52, 80, 122, 255]);
const SLOT: Rgba<u8> = Rgba([38, 52, 74, 255]);
const PAPER: Rgba<u8> = Rgba([250, 248, 245, 255]);
const LINE: Rgba<u8> = Rgba([214, 217, 221, 255]);
const INK: Rgba<u8> = Rgba([38, 52, 74, 255]);
const MUTED: Rgba<u8> = Rgba([84, 100, 125, 255]);
const SKY: Rgba<u8> = Rgba([138, 205, 216, 255]);
const SKY_MARK: Rgba<u8> = Rgba([158, 217, 226, 255]);
const SHELL: Rgba<u8> = Rgba([248, 230, 167, 255]);
const LIGHT: Rgba<u8> = Rgba([250, 251, 253, 255]);
const LIGHT_MUTED: Rgba<u8> = Rgba([188, 198, 214, 255]);

/// Fills the pixels for which `inside` holds, with smooth edges.
fn fill_shape(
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

fn fill_rounded(img: &mut RgbaImage, area: (u32, u32, u32, u32), radius: f32, color: Rgba<u8>) {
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
fn sprite_urls(pokemon: &PartyPokemon) -> Vec<String> {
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

async fn sprite(pokemon: PartyPokemon) -> Option<RgbaImage> {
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
fn trainer_number(uuid: &str) -> String {
    let number = u16::from_str_radix(uuid.get(..4).unwrap_or_default(), 16).unwrap_or_default();
    format!("{number:05}")
}

fn display_name(pokemon: &PartyPokemon) -> String {
    let nickname = pokemon.nickname.trim();
    if !nickname.is_empty() {
        return nickname.to_owned();
    }
    let species = pokemon.species.rsplit(':').next().unwrap_or_default();
    let mut letters = species.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// Shortens `text` until it fits in `width` pixels.
fn fit(text: &str, scale: Scale, width: i32) -> String {
    let mut length = text.chars().count();
    let mut fitted = text.to_owned();
    while text_width(&FONT, &fitted, scale) > width && length > 1 {
        length -= 1;
        let start: String = text.chars().take(length).collect();
        fitted = format!("{}…", start.trim_end());
    }
    fitted
}

fn file_name(trainer: &Trainer, complete: bool) -> Result<String, String> {
    // Version the drawing, so a new design replaces the cards already generated.
    let data = serde_json::to_vec(&("trainer-card-v1", trainer, complete))
        .map_err(|e| format!("Unable to hash trainer: {e}"))?;
    Ok(format!("{:x}.png", Sha256::digest(data)))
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
        .map(|pokemon| tokio::spawn(sprite(pokemon.clone())))
        .collect();
    let skin = skin(&trainer).await;
    let mut images = Vec::new();
    for sprite in sprites {
        images.push(sprite.await.ok().flatten());
    }
    // An incomplete card gets another name: the next request tries the images again.
    let complete = skin.is_some() && images.iter().all(Option::is_some);
    let name = file_name(&trainer, complete)?;
    let drawn = trainer.clone();
    let img = tokio::task::spawn_blocking(move || draw(&drawn, skin.as_ref(), &images))
        .await
        .map_err(|e| format!("Trainer card task failed: {e}"))?;
    persist_in_background(img, directory.join(&name)).await?;
    Ok(publish(&name))
}

fn draw(trainer: &Trainer, skin: Option<&RgbaImage>, sprites: &[Option<RgbaImage>]) -> RgbaImage {
    let font = &*FONT;
    let size = Scale::uniform;
    let mut img = RgbaImage::from_pixel(WIDTH, HEIGHT, BACKGROUND);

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
    let stats = &trainer.stats;
    let number = formatters::format_number;
    let shiny = match stats.shiny_captures {
        0 => String::new(),
        count => format!(", dont {} shiny", number(count)),
    };
    let rows = [
        (
            "Pokédex",
            format!(
                "{} capturés, {} vus",
                number(stats.pokedex_caught),
                number(stats.pokedex_seen)
            ),
        ),
        ("Captures", format!("{}{shiny}", number(stats.captures))),
        ("Combats gagnés", number(stats.battles_won)),
        (
            "Temps de jeu",
            formatters::format_minecraft_playtime(trainer.playtime_seconds),
        ),
        ("Monde", trainer.world.clone()),
    ];
    for (index, (label, value)) in rows.iter().enumerate() {
        let y = 182 + index as i32 * 52;
        for x in left..right {
            img.put_pixel(x as u32, y as u32, LINE);
        }
        draw_text_rgba(&mut img, font, label, left, y + 15, size(22.0), MUTED);
        let value = fit(value, size(26.0), right - left - 190);
        let value_x = right - text_width(font, &value, size(26.0));
        draw_text_rgba(&mut img, font, &value, value_x, y + 12, size(26.0), INK);
    }

    // --- PLAYER ---
    fill_rounded(&mut img, (756, 96, 298, 340), 10.0, SKY);
    fill_ball(&mut img, 785, 146, 240, SKY_MARK);
    match skin.map(|texture| render_body(texture, 278, 312)) {
        Some(Ok(body)) => imageops::overlay(&mut img, &body, 766, 110),
        Some(Err(error)) => tracing::warn!("Unable to render a player skin: {error}"),
        None => tracing::warn!("Player skin unavailable for a trainer card"),
    }

    // --- PARTY ---
    for slot in 0..PARTY_SIZE {
        let x = 30 + slot as u32 * 175;
        let center = x as i32 + 82;
        fill_rounded(&mut img, (x, 470, 165, 154), 10.0, SLOT);
        let member = trainer
            .party
            .iter()
            .position(|pokemon| pokemon.slot == slot as i64 + 1);
        let Some(index) = member else {
            fill_ball(&mut img, x + 58, 522, 50, BACKGROUND);
            continue;
        };
        let pokemon = &trainer.party[index];
        if let Some(sprite) = sprites.get(index).and_then(Option::as_ref) {
            let sprite = if sprite.dimensions() == (SPRITE_SIZE, SPRITE_SIZE) {
                sprite.clone()
            } else {
                imageops::thumbnail(sprite, SPRITE_SIZE, SPRITE_SIZE)
            };
            let sprite_x = i64::from(x) + (165 - i64::from(SPRITE_SIZE)) / 2;
            imageops::overlay(&mut img, &sprite, sprite_x, 474);
        } else {
            // Species added by the server have no public sprite.
            fill_ball(&mut img, x + 52, 494, 60, LIGHT_MUTED);
        }
        if pokemon.is_shiny {
            fill_star(&mut img, x + 12, 480, 20, SHELL);
        }
        let name = fit(&display_name(pokemon), size(20.0), 149);
        draw_text_centered_rgba(&mut img, font, &name, center, 573, size(20.0), LIGHT);
        let gender = match pokemon.gender.as_str() {
            "MALE" => " ♂",
            "FEMALE" => " ♀",
            _ => "",
        };
        let level = format!("Niv. {}{gender}", pokemon.level);
        draw_text_centered_rgba(&mut img, font, &level, center, 597, size(17.0), LIGHT_MUTED);
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pokemon(species: &str, form: &str, shiny: bool) -> PartyPokemon {
        PartyPokemon {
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
        let member =
            |slot, species: &str, nickname: &str, level, gender: &str, is_shiny| PartyPokemon {
                slot,
                species: species.into(),
                nickname: nickname.into(),
                level,
                gender: gender.into(),
                is_shiny,
                ..Default::default()
            };
        let trainer = Trainer {
            // MHF_Steve, Mojang's reserved profile for the default skin.
            uuid: "c06f89064c8a49119c29ea1dbd1aab82".into(),
            name: "Loutre".into(),
            world: "Monde des loutres".into(),
            playtime_seconds: 160_000,
            stats: crate::models::cobblemon::CobblemonStats {
                captures: 214,
                shiny_captures: 3,
                battles_won: 327,
                pokedex_caught: 182,
                pokedex_seen: 260,
                ..Default::default()
            },
            party: vec![
                member(1, "samurott", "", 62, "MALE", false),
                member(2, "floatzel", "Bouée", 58, "FEMALE", false),
                member(3, "bibarel", "", 47, "MALE", true),
                member(4, "luxray", "", 55, "FEMALE", false),
                member(5, "togekiss", "Nuage", 51, "FEMALE", false),
            ],
            ..Default::default()
        };
        let skin = skin(&trainer).await;
        let mut sprites = Vec::new();
        for pokemon in &trainer.party {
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
    fn a_card_is_drawn_without_any_image_and_with_an_empty_party() {
        let trainer = Trainer {
            uuid: "1".repeat(32),
            party: vec![pokemon("cobblemon:luxray", "", true)],
            ..Default::default()
        };
        let card = draw(&trainer, None, &[None]);
        assert_eq!(card.dimensions(), (WIDTH, HEIGHT));
        assert_ne!(
            file_name(&trainer, true).unwrap(),
            file_name(&trainer, false).unwrap()
        );
        draw(&Trainer::default(), None, &[]);
    }
}
