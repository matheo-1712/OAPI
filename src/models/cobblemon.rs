use super::ImageResponse;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::ToSchema;

/// Collection : cobblemon_stats (only the fields a trainer card can show).
#[derive(Deserialize, Clone, Debug, Default)]
pub struct CobblemonStats {
    pub server: String,
    #[serde(default)]
    pub updated: String,
    #[serde(default)]
    pub captures: i64,
    #[serde(default)]
    pub shiny_captures: i64,
    #[serde(default)]
    pub alpha_captures: i64,
    #[serde(default)]
    pub evolutions: i64,
    #[serde(default)]
    pub trades: i64,
    #[serde(default)]
    pub eggs_hatched: i64,
    #[serde(default)]
    pub tms_learned: i64,
    #[serde(default)]
    pub battles_won: i64,
    #[serde(default)]
    pub battles_won_wild: i64,
    #[serde(default)]
    pub battles_won_npc: i64,
    #[serde(default)]
    pub battles_won_pvp: i64,
    #[serde(default)]
    pub pokedex_caught: i64,
    #[serde(default)]
    pub pokedex_seen: i64,
    /// Number of captures by type identifier; null until the first capture.
    #[serde(default)]
    pub captures_by_type: Option<BTreeMap<String, i64>>,
}

/// Collection : cobblemon_pokemon.
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct StoredPokemon {
    /// Identifier given by the game, unlike the record ID it survives a new import.
    pub pokemon_uuid: String,
    /// `party` or `pc`.
    #[serde(default)]
    pub location: String,
    #[serde(default, rename = "box")]
    pub box_number: i64,
    /// Position in the party (from 1 to 6) or in the box.
    #[serde(default)]
    pub slot: i64,
    /// Namespaced species, such as `cobblemon:samurott`.
    pub species: String,
    #[serde(default)]
    pub form: String,
    #[serde(default)]
    pub nickname: String,
    #[serde(default)]
    pub level: i64,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub is_shiny: bool,
}

/// What a player chose to show on their trainer card. Omitted fields keep the default.
#[derive(Serialize, Deserialize, ToSchema, Clone, Debug, Default, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct TrainerCardChoice {
    /// Pokémon of each of the six places, null for an empty one. Omitted: the party in game.
    #[serde(default)]
    pub party: Option<Vec<Option<String>>>,
    /// Keys of the statistics to print, in order, five at most.
    #[serde(default)]
    pub stats: Option<Vec<String>>,
    /// Key of the card colour.
    #[serde(default)]
    pub color: Option<String>,
}

/// One printable statistic, already formatted.
#[derive(Serialize, ToSchema, Clone, Debug, PartialEq)]
pub struct TrainerStat {
    pub key: String,
    pub label: String,
    pub value: String,
}

/// Colours of a card, as CSS hexadecimal values.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct TrainerColor {
    pub key: String,
    pub label: String,
    pub background: String,
    pub slot: String,
    pub panel: String,
    pub mark: String,
}

/// One Pokémon the player can put on the card.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct TrainerPokemon {
    pub id: String,
    /// Nickname, otherwise the species.
    pub name: String,
    pub species: String,
    pub level: i64,
    /// `MALE`, `FEMALE` or `GENDERLESS`.
    pub gender: String,
    pub is_shiny: bool,
    /// Place in the party, from 1 to 6; null for a Pokémon in the PC.
    pub party_slot: Option<i64>,
    /// Sprite addresses, to try in order. All of them can be missing.
    pub sprites: Vec<String>,
}

/// Everything needed to compose a trainer card.
#[derive(Serialize, ToSchema, Clone, Debug)]
pub struct TrainerCardOptions {
    pub name: String,
    pub number: String,
    /// Render of the player's skin, as a PNG data URL.
    pub skin: Option<String>,
    pub stats: Vec<TrainerStat>,
    pub max_stats: usize,
    pub colors: Vec<TrainerColor>,
    pub pokemon: Vec<TrainerPokemon>,
    /// Saved choice; its `party` is null while the card follows the party in game.
    pub choice: TrainerCardChoice,
    /// Latest card already generated.
    pub card: Option<ImageResponse>,
}

/// Everything printed on a trainer card.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Trainer {
    pub uuid: String,
    pub name: String,
    /// PocketBase URL of the skin texture; empty when it was never stored.
    pub skin_url: String,
    pub color: String,
    pub stats: Vec<TrainerStat>,
    /// At most six places, some possibly empty.
    pub party: Vec<Option<StoredPokemon>>,
}
