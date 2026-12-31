//! French names of the Minecraft creatures and items that players meet, craft and break the
//! most. An unknown identifier, from a mod for instance, keeps its own words.

/// Name of a creature, such as `minecraft:zombie`.
pub fn mob_name(id: &str) -> String {
    let id = short(id);
    let name = match id {
        "axolotl" => "axolotl",
        "bat" => "chauve-souris",
        "bee" => "abeille",
        "blaze" => "blaze",
        "cat" => "chat",
        "cave_spider" => "araignée bleue",
        "chicken" => "poule",
        "cod" => "morue",
        "cow" => "vache",
        "creeper" => "creeper",
        "dolphin" => "dauphin",
        "donkey" => "âne",
        "drowned" => "noyé",
        "elder_guardian" => "grand gardien",
        "ender_dragon" => "dragon de l’Ender",
        "enderman" => "enderman",
        "endermite" => "endermite",
        "evoker" => "évocateur",
        "fox" => "renard",
        "ghast" => "ghast",
        "glow_squid" => "poulpe luisant",
        "goat" => "chèvre",
        "guardian" => "gardien",
        "hoglin" => "hoglin",
        "horse" => "cheval",
        "husk" => "zombie momifié",
        "iron_golem" => "golem de fer",
        "llama" => "lama",
        "magma_cube" => "cube de magma",
        "mooshroom" => "champimeuh",
        "parrot" => "perroquet",
        "phantom" => "phantom",
        "pig" => "cochon",
        "piglin" => "piglin",
        "piglin_brute" => "piglin barbare",
        "pillager" => "pillard",
        "player" => "joueur",
        "pokemon" => "Pokémon",
        "polar_bear" => "ours polaire",
        "pufferfish" => "poisson-globe",
        "rabbit" => "lapin",
        "ravager" => "ravageur",
        "salmon" => "saumon",
        "sheep" => "mouton",
        "shulker" => "shulker",
        "silverfish" => "poisson d’argent",
        "skeleton" => "squelette",
        "slime" => "slime",
        "snow_golem" => "golem de neige",
        "spider" => "araignée",
        "squid" => "poulpe",
        "stray" => "vagabond",
        "tropical_fish" => "poisson tropical",
        "turtle" => "tortue",
        "vex" => "vex",
        "villager" => "villageois",
        "vindicator" => "vindicateur",
        "warden" => "warden",
        "witch" => "sorcière",
        "wither" => "wither",
        "wither_skeleton" => "wither squelette",
        "wolf" => "loup",
        "zoglin" => "zoglin",
        "zombie" => "zombie",
        "zombie_villager" => "zombie-villageois",
        "zombified_piglin" => "piglin zombifié",
        _ => return words(id),
    };
    name.to_owned()
}

/// Name of an item, such as `minecraft:oak_planks`.
pub fn item_name(id: &str) -> String {
    let id = short(id);
    if let Some(name) = simple_item(id) {
        return name.to_owned();
    }
    if let Some(wood) = id.strip_suffix("_planks").and_then(wood) {
        let of = if wood.starts_with('a') { "d’" } else { "de " };
        return format!("planches {of}{wood}");
    }
    let made = SHAPES.iter().find_map(|(suffix, shape)| {
        let base = id.strip_suffix(suffix)?;
        let material = wood(base).or_else(|| metal(base)).or_else(|| stone(base))?;
        Some(format!("{shape} en {material}"))
    });
    made.unwrap_or_else(|| words(id))
}

/// Whether a broken item was worn or carried rather than used as a tool.
pub fn is_armor(id: &str) -> bool {
    let id = short(id);
    let worn = ["_helmet", "_chestplate", "_leggings", "_boots"];
    worn.iter().any(|suffix| id.ends_with(suffix)) || matches!(id, "elytra" | "shield")
}

/// Identifier without the name of its mod.
fn short(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}

fn words(id: &str) -> String {
    id.replace('_', " ")
}

const SHAPES: [(&str, &str); 22] = [
    ("_pickaxe", "pioche"),
    ("_axe", "hache"),
    ("_shovel", "pelle"),
    ("_hoe", "houe"),
    ("_sword", "épée"),
    ("_hammer", "marteau"),
    ("_helmet", "casque"),
    ("_chestplate", "plastron"),
    ("_leggings", "jambières"),
    ("_boots", "bottes"),
    ("_slab", "dalle"),
    ("_stairs", "escalier"),
    ("_wall", "muret"),
    ("_fence_gate", "portillon"),
    ("_fence", "barrière"),
    ("_trapdoor", "trappe"),
    ("_door", "porte"),
    ("_pressure_plate", "plaque de pression"),
    ("_button", "bouton"),
    ("_sign", "panneau"),
    ("_boat", "bateau"),
    ("_wood", "bois"),
];

fn wood(id: &str) -> Option<&'static str> {
    Some(match id {
        "oak" => "chêne",
        "spruce" => "sapin",
        "birch" => "bouleau",
        "jungle" => "acajou",
        "acacia" => "acacia",
        "dark_oak" => "chêne noir",
        "pale_oak" => "chêne pâle",
        "mangrove" => "palétuvier",
        "cherry" => "cerisier",
        "bamboo" => "bambou",
        "crimson" => "bois carmin",
        "warped" => "bois biscornu",
        _ => return None,
    })
}

fn metal(id: &str) -> Option<&'static str> {
    Some(match id {
        "wooden" => "bois",
        "copper" => "cuivre",
        "iron" => "fer",
        "golden" => "or",
        "diamond" => "diamant",
        "netherite" => "netherite",
        "leather" => "cuir",
        "chainmail" => "mailles",
        _ => return None,
    })
}

fn stone(id: &str) -> Option<&'static str> {
    Some(match id {
        "stone" => "pierre",
        "cobblestone" => "pierres",
        "mossy_cobblestone" => "pierres moussues",
        "smooth_stone" => "pierre lisse",
        "stone_brick" => "pierre taillée",
        "brick" => "briques",
        "sandstone" => "grès",
        "red_sandstone" => "grès rouge",
        "andesite" => "andésite",
        "polished_andesite" => "andésite polie",
        "diorite" => "diorite",
        "polished_diorite" => "diorite polie",
        "granite" => "granite",
        "polished_granite" => "granite poli",
        "cobbled_deepslate" | "deepslate" => "ardoise",
        "polished_deepslate" => "ardoise polie",
        "deepslate_brick" => "ardoise taillée",
        "deepslate_tile" => "ardoise carrelée",
        "blackstone" => "roche noire",
        "polished_blackstone" => "roche noire polie",
        "nether_brick" => "briques du Nether",
        "quartz" | "smooth_quartz" => "quartz",
        "prismarine" => "prismarine",
        "purpur" => "purpur",
        _ => return None,
    })
}

fn simple_item(id: &str) -> Option<&'static str> {
    Some(match id {
        "arrow" => "flèche",
        "baked_potato" => "pomme de terre cuite",
        "bone_meal" => "poudre d’os",
        "bookshelf" => "bibliothèque",
        "bow" => "arc",
        "bread" => "pain",
        "bricks" => "briques",
        "bucket" => "seau",
        "calcite" => "calcite",
        "charcoal" => "charbon de bois",
        "chest" => "coffre",
        "coal" => "charbon",
        "coal_block" => "bloc de charbon",
        "cobbled_deepslate" => "pierres des abîmes",
        "cobblestone" => "pierres",
        "cooked_beef" => "steak",
        "cooked_chicken" => "poulet cuit",
        "cooked_mutton" => "mouton cuit",
        "cooked_porkchop" => "côtelette de porc cuite",
        "copper_block" => "bloc de cuivre",
        "copper_ingot" => "lingot de cuivre",
        "crafting_table" => "établi",
        "crossbow" => "arbalète",
        "deepslate" => "ardoise des abîmes",
        "deepslate_bricks" => "ardoise taillée",
        "deepslate_tiles" => "ardoise carrelée",
        "diamond" => "diamant",
        "diamond_block" => "bloc de diamant",
        "diorite" => "diorite",
        "andesite" => "andésite",
        "granite" => "granite",
        "dried_kelp" => "algue séchée",
        "emerald" => "émeraude",
        "emerald_block" => "bloc d’émeraude",
        "firework_rocket" => "fusée d’artifice",
        "fishing_rod" => "canne à pêche",
        "flint_and_steel" => "briquet",
        "furnace" => "four",
        "glass" => "verre",
        "glass_bottle" => "fiole",
        "glass_pane" => "vitre",
        "gold_block" => "bloc d’or",
        "gold_ingot" => "lingot d’or",
        "gold_nugget" => "pépite d’or",
        "golden_carrot" => "carotte dorée",
        "gunpowder" => "poudre à canon",
        "hay_block" => "botte de foin",
        "hopper" => "entonnoir",
        "iron_bars" => "barreaux de fer",
        "iron_block" => "bloc de fer",
        "iron_ingot" => "lingot de fer",
        "iron_nugget" => "pépite de fer",
        "item_frame" => "cadre",
        "ladder" => "échelle",
        "lantern" => "lanterne",
        "lapis_lazuli" => "lapis-lazuli",
        "lapis_block" => "bloc de lapis-lazuli",
        "leather" => "cuir",
        "mace" => "masse",
        "minecart" => "wagonnet",
        "nether_brick" => "brique du Nether",
        "nether_bricks" => "briques du Nether",
        "netherite_ingot" => "lingot de netherite",
        "paper" => "papier",
        "polished_andesite" => "andésite polie",
        "polished_deepslate" => "ardoise polie",
        "polished_diorite" => "diorite polie",
        "polished_granite" => "granite poli",
        "quartz_block" => "bloc de quartz",
        "rail" => "rail",
        "raw_iron" => "fer brut",
        "redstone" => "poudre de redstone",
        "redstone_block" => "bloc de redstone",
        "sand_paper" => "papier de verre",
        "sandstone" => "grès",
        "scaffolding" => "échafaudage",
        "shears" => "cisailles",
        "slime_ball" => "boule de slime",
        "slime_block" => "bloc de slime",
        "smooth_stone" => "pierre lisse",
        "stick" => "bâton",
        "stone" => "pierre",
        "stone_bricks" => "pierre taillée",
        "sugar" => "sucre",
        "torch" => "torche",
        "trident" => "trident",
        "wheat" => "blé",
        "white_carpet" => "tapis blanc",
        "white_wool" => "laine blanche",
        "yellow_dye" => "colorant jaune",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identifiers_are_written_in_french() {
        assert_eq!(mob_name("minecraft:enderman"), "enderman");
        assert_eq!(mob_name("silverfish"), "poisson d’argent");
        assert_eq!(mob_name("cobblemon:pokemon"), "Pokémon");
        for (id, name) in [
            ("minecraft:oak_planks", "planches de chêne"),
            ("minecraft:acacia_planks", "planches d’acacia"),
            ("minecraft:crimson_planks", "planches de bois carmin"),
            ("minecraft:dark_oak_fence_gate", "portillon en chêne noir"),
            ("minecraft:spruce_trapdoor", "trappe en sapin"),
            ("minecraft:cobblestone_stairs", "escalier en pierres"),
            ("minecraft:stone_pickaxe", "pioche en pierre"),
            ("minecraft:diamond_axe", "hache en diamant"),
            ("minecraft:iron_ingot", "lingot de fer"),
            // From mods.
            ("ae2:certus_quartz_axe", "certus quartz axe"),
            ("biomeswevegone:palm_planks", "palm planks"),
        ] {
            assert_eq!(item_name(id), name);
        }
    }

    #[test]
    fn armor_is_not_a_tool() {
        assert!(is_armor("minecraft:diamond_boots") && is_armor("minecraft:elytra"));
        assert!(!is_armor("minecraft:iron_pickaxe") && !is_armor("minecraft:shears"));
    }
}
