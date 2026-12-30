use serde::{Deserialize, Serialize};

/// Collection : cobblemon_stats (only the fields printed on the trainer card).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct CobblemonStats {
    pub server: String,
    #[serde(default)]
    pub captures: i64,
    #[serde(default)]
    pub shiny_captures: i64,
    #[serde(default)]
    pub battles_won: i64,
    #[serde(default)]
    pub pokedex_caught: i64,
    #[serde(default)]
    pub pokedex_seen: i64,
}

/// Collection : cobblemon_pokemon (one member of the party).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct PartyPokemon {
    /// Position in the party, from 1 to 6.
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

/// Everything printed on a trainer card, for one player on one Cobblemon world.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Trainer {
    pub uuid: String,
    pub name: String,
    pub world: String,
    pub playtime_seconds: i64,
    /// PocketBase URL of the skin texture; empty when it was never stored.
    pub skin_url: String,
    pub stats: CobblemonStats,
    pub party: Vec<PartyPokemon>,
}
