use crate::protocol::Point;

pub(crate) const DIRECTIONS: [(&str, Point); 10] = [
    ("up", [0, 1, 0]),
    ("down", [0, -1, 0]),
    ("north", [0, 0, -1]),
    ("south", [0, 0, 1]),
    ("east", [1, 0, 0]),
    ("west", [-1, 0, 0]),
    ("northeast", [1, 0, -1]),
    ("northwest", [-1, 0, -1]),
    ("southeast", [1, 0, 1]),
    ("southwest", [-1, 0, 1]),
];

pub(crate) const PRESETS: [(&str, &[&str]); 12] = [
    (
        "Gray-White",
        &[
            "andesite",
            "diorite",
            "stripped_pale_oak_wood",
            "calcite",
            "white_concrete",
        ],
    ),
    (
        "Black-White",
        &[
            "polished_blackstone_bricks",
            "stone_bricks",
            "light_gray_wool",
            "clay",
            "quartz_bricks",
        ],
    ),
    (
        "Red",
        &[
            "mangrove_planks",
            "stripped_mangrove_wood",
            "red_concrete",
            "red_mushroom_block",
            "cut_copper",
        ],
    ),
    (
        "Green",
        &[
            "lime_wool",
            "lime_concrete",
            "green_glazed_terracotta",
            "green_wool",
            "green_concrete",
        ],
    ),
    (
        "Yellow",
        &[
            "yellow_terracotta",
            "yellow_wool",
            "stripped_spruce_wood",
            "stripped_oak_wood",
            "oak_planks",
        ],
    ),
    (
        "Cyan",
        &[
            "stripped_warped_hyphae",
            "cyan_concrete",
            "warped_wart_block",
            "warped_planks",
            "dark_prismarine",
        ],
    ),
    (
        "Stronghold",
        &repeat("stone_bricks", "cracked_stone_bricks", "mossy_stone_bricks"),
    ),
    (
        "Bastion",
        &repeat(
            "polished_blackstone_bricks",
            "cracked_polished_blackstone_bricks",
            "blackstone",
        ),
    ),
    (
        "Ancient City",
        &repeat(
            "deepslate_bricks",
            "cracked_deepslate_bricks",
            "cobbled_deepslate",
        ),
    ),
    (
        "Rainbow Glass",
        &[
            "red_stained_glass",
            "orange_stained_glass",
            "yellow_stained_glass",
            "lime_stained_glass",
            "light_blue_stained_glass",
            "blue_stained_glass",
            "purple_stained_glass",
        ],
    ),
    (
        "Rainbow Wool",
        &[
            "red_wool",
            "orange_wool",
            "yellow_wool",
            "lime_wool",
            "light_blue_wool",
            "blue_wool",
            "purple_wool",
        ],
    ),
    (
        "Rainbow Concrete",
        &[
            "red_concrete",
            "orange_concrete",
            "yellow_concrete",
            "lime_concrete",
            "light_blue_concrete",
            "blue_concrete",
            "purple_concrete",
        ],
    ),
];

const fn repeat(a: &'static str, b: &'static str, c: &'static str) -> [&'static str; 9] {
    [a, a, b, a, b, a, a, b, c]
}
