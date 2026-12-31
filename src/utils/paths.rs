// ──────────────────────────────────────────────
//  System Paths
// ──────────────────────────────────────────────
pub const DISCORD_SUMMARY_DIR: &str = "generated_images/discord_summary";
pub const MINECRAFT_SUMMARY_DIR: &str = "generated_images/minecraft_summary";
pub const TRAINER_CARD_DIR: &str = "generated_images/trainer_card";
pub const RETROSPECTIVE_DIR: &str = "generated_images/retrospective";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_paths_defined() {
        assert_eq!(DISCORD_SUMMARY_DIR, "generated_images/discord_summary");
    }
}
