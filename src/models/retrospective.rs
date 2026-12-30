//! Data of the retrospective card besides the Discord activity.

use super::cobblemon::StoredPokemon;
use serde::{Deserialize, Serialize};

/// Record of `player_screenshots`.
#[derive(Clone, Deserialize)]
pub struct StoredScreenshot {
    pub id: String,
    #[serde(rename = "collectionId", default)]
    pub collection_id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub server: String,
    /// File name in PocketBase.
    #[serde(default)]
    pub screenshot: String,
    #[serde(default)]
    pub created_at: String,
}

/// Record of `pokedeviner_stats`: one member on one Pokémon to guess.
#[derive(Clone, Deserialize)]
pub struct StoredGuess {
    /// Empty until the Pokémon is found.
    #[serde(default)]
    pub success_at: Option<String>,
    #[serde(default)]
    pub nb_try: Option<f64>,
    #[serde(default)]
    pub pokemon_name: Option<String>,
}

/// Record of `pokesilhouette_games`: a silhouette shown by its host.
#[derive(Clone, Deserialize)]
pub struct StoredSilhouette {
    #[serde(default)]
    pub pokemon_name: Option<String>,
    #[serde(default)]
    pub found: Option<bool>,
}

/// Record of `pokesilhouette_scores`: a member who found a silhouette.
#[derive(Clone, Deserialize)]
pub struct StoredScore {
    #[serde(default)]
    pub game: String,
    #[serde(default)]
    pub rank: Option<f64>,
    #[serde(default)]
    pub elapsed_ms: Option<f64>,
}

/// Screenshots a member posted during the year, and the one picked for their card.
#[derive(Clone, Serialize)]
pub struct ScreenshotPick {
    pub count: usize,
    pub url: String,
    pub name: String,
    pub server: String,
    pub date: String,
}

#[derive(Clone, Default, Serialize)]
pub struct GuessYear {
    pub played: usize,
    pub found: usize,
    /// Average number of tries of the Pokémon found.
    pub average_tries: Option<f64>,
    /// Pokémon found in the fewest tries, and how many.
    pub best: Option<(String, i64)>,
}

#[derive(Clone, Default, Serialize)]
pub struct SilhouetteYear {
    pub found: usize,
    /// Silhouettes found before everybody else.
    pub first_places: usize,
    pub average_ms: Option<f64>,
    /// Fastest answer: its game, then its Pokémon once known, and its time.
    pub best: Option<(String, f64)>,
    pub hosted: usize,
    pub hosted_found: usize,
}

/// Member often met in voice during the year.
#[derive(Clone, Serialize)]
pub struct GangMember {
    pub name: String,
    pub avatar_url: Option<String>,
    /// Days in voice together.
    pub days: u64,
}

/// Record of `badges_earned`.
#[derive(Clone, Deserialize)]
pub struct StoredBadge {
    #[serde(default)]
    pub badge: String,
    #[serde(default)]
    pub date_received: String,
}

/// Record of `player_connections_logs`.
#[derive(Clone, Deserialize)]
pub struct StoredConnection {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub logged_at: String,
}

/// Badge received during the year.
#[derive(Clone, Serialize)]
pub struct BadgePick {
    pub id: String,
    /// Empty when the badge has no image.
    pub url: String,
}

/// Connections of the linked Minecraft accounts to the servers.
#[derive(Clone, Default, Serialize)]
pub struct Connections {
    pub count: usize,
    /// Different days with a connection.
    pub days: usize,
    /// Different servers visited.
    pub servers: usize,
    /// Name of the most visited server.
    pub favorite: Option<String>,
}

/// Counters of the linked Minecraft accounts in all their worlds. Unlike the rest of the card
/// they are running totals, which PocketBase does not split by year.
#[derive(Clone, Default, Serialize)]
pub struct MinecraftTotals {
    /// Names, the most played first.
    pub worlds: Vec<String>,
    pub playtime_seconds: i64,
    pub blocks_mined: i64,
    pub blocks_placed: i64,
    pub mob_kills: i64,
    pub deaths: i64,
    pub distance_km: i64,
}

/// Progress of the linked Minecraft accounts in the Cobblemon worlds of the year.
#[derive(Clone, Default, Serialize)]
pub struct CobblemonYear {
    /// World with the most captures, the one of the party.
    pub world: String,
    pub captures: i64,
    pub shiny_captures: i64,
    pub battles_won: i64,
    pub evolutions: i64,
    pub trades: i64,
    /// Best Pokédex: worlds share the same species, so they do not add up.
    pub pokedex_caught: i64,
    /// Name of the most captured type, and how many.
    pub favorite_type: Option<(String, i64)>,
    /// Pokémon beaten, then players beaten.
    pub battles_won_wild: i64,
    pub battles_won_pvp: i64,
    /// The six places of the party; empty when nothing is stored.
    pub party: Vec<Option<StoredPokemon>>,
}

/// Everything the card shows below the Discord statistics.
#[derive(Clone, Default, Serialize)]
pub struct RetrospectiveExtras {
    /// The most regular first.
    pub gang: Vec<GangMember>,
    pub guess: GuessYear,
    pub silhouette: SilhouetteYear,
    /// Latest badge first.
    pub badges: Vec<BadgePick>,
    /// `None` without a linked Minecraft account.
    pub connections: Option<Connections>,
    pub minecraft: Option<MinecraftTotals>,
    pub cobblemon: Option<CobblemonYear>,
    pub screenshot: Option<ScreenshotPick>,
}

impl RetrospectiveExtras {
    pub fn has_games(&self) -> bool {
        self.guess.played > 0 || self.silhouette.found > 0 || self.silhouette.hosted > 0
    }

    pub fn is_empty(&self) -> bool {
        !self.has_games()
            && self.badges.is_empty()
            && self.connections.as_ref().is_none_or(|log| log.count == 0)
            // The Minecraft totals prove nothing about the year.
            && self.cobblemon.is_none()
            && self.screenshot.is_none()
    }
}
