//! The mod's own English names for the normal enemies the game gives no
//! name (stage 37; the owner chose a hand-written table). The game names
//! almost no normal enemy (`NpcName` is set for merchants, named NPCs and
//! invaders), so the kills are grouped by these names.
//!
//! **Key:** the character's model (`c4300` is 4300), and where one model is
//! shared by different enemies, a range of its `NpcParam` rows. The rows of
//! a model are numbered after it (`c4191` → `4191xxxx`), the fifth digit
//! being the variant (`4191 2 xxx`), so a range is usually one variant.
//! A range entry wins over the model's own entry.
//!
//! **Names** are the ones players know (the community wiki's spelling,
//! eldenring.wiki.gg), written here by hand; nothing else is taken from
//! anywhere. **`critter`** marks harmless animals: those that flee and
//! never attack (birds, deer, sheep, springhares, turtles, baby crabs,
//! scarabs). Animals that attack, even only when hit (rams, boars, bears,
//! dragonflies, rats, wolves), are enemies.
//!
//! **Checked** against the game's data for each entry: where the model's
//! rows are placed in the map layouts (the regions and dungeons the wiki
//! gives for that enemy), their hit points and runes beside related
//! models, the game's own names of the boss rows sharing the model, and
//! for the scarabs the items their rows carry. `// not sure:` marks an
//! entry the data does not settle; models left out stay `Unknown enemy`
//! (event dummies `c0100`–`c0130`, `c1000`; bosses and named NPCs, which
//! the game or the boss list names). Humans (`c0000`) need no entry: every
//! hostile human row the layouts place carries the game's own name.
//!
//! The coverage over the enemy rows of the map layouts is in
//! `tests/enemy_names.rs` (`cargo test -p codex-core --test enemy_names --
//! --nocapture` prints the report).

/// One entry of the name table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnemyName {
    /// The model (`c4300` is 4300).
    pub model: u32,
    /// The `NpcParam` rows (first, last) this entry is for; `None`: the
    /// whole model.
    pub params: Option<(i32, i32)>,
    pub name: &'static str,
    /// A harmless animal (shown apart, and left out when the logbook's
    /// `critters` setting is off).
    pub critter: bool,
}

const fn e(model: u32, name: &'static str) -> EnemyName {
    EnemyName {
        model,
        params: None,
        name,
        critter: false,
    }
}

const fn c(model: u32, name: &'static str) -> EnemyName {
    EnemyName {
        model,
        params: None,
        name,
        critter: true,
    }
}

/// Variants `from..=to` of a model (the fifth digit of its rows).
const fn v(model: u32, from: i32, to: i32, name: &'static str, critter: bool) -> EnemyName {
    let base = model as i32 * 10_000;
    EnemyName {
        model,
        params: Some((base + from * 1000, base + to * 1000 + 999)),
        name,
        critter,
    }
}

const ENEMY: bool = false;
const CRITTER: bool = true;

/// The table (see the module's notes). Sorted by model; range entries
/// before the model's own.
pub const ENEMY_NAMES: &[EnemyName] = &[
    // --- Lands Between ---------------------------------------------------------
    e(2040, "Juvenile Scholar"),
    e(2041, "Rot Larva"),
    e(2100, "Black Knife Assassin"),
    e(2140, "Omen"),
    e(2270, "Giant Crab"),
    c(2271, "Baby Crab"),
    e(2272, "Giant Crab"),
    c(2273, "Baby Crab"),
    e(2274, "Giant Crab"),
    // not sure: three larger rows in the academy (more hit points)
    v(2275, 1, 1, "Giant Crab", ENEMY),
    c(2275, "Baby Crab"),
    e(2276, "Giant Crab"),
    c(2277, "Baby Crab"),
    e(2500, "Crucible Knight"),
    e(3000, "Exile Soldier"),
    e(3010, "Banished Knight"),
    e(3020, "Exile Soldier"),
    e(3060, "Giant Skeleton"),
    e(3061, "Giant Beast Skeleton"),
    e(3070, "Dominula Dancer"),
    e(3080, "Imp"),
    e(3150, "Night's Cavalry"),
    e(3160, "Night's Cavalry's Steed"),
    e(3170, "Albinauric Archer"),
    e(3180, "Archer's Wolf"),
    e(3181, "Red Wolf"),
    e(3201, "Nomad"),
    e(3250, "Draconic Tree Sentinel"),
    e(3251, "Tree Sentinel"),
    // the boss rows: variant 1 is the Swordstress, 0 the Monk
    v(3300, 1, 1, "Nox Swordstress", ENEMY),
    e(3300, "Nox Monk"),
    e(3320, "Silver Tear"),
    // not sure: a larger silver tear (Dragonbarrow, Nokron)
    e(3330, "Silver Tear"),
    e(3350, "Crystalian"),
    e(3360, "Ancestral Follower Warrior"),
    e(3370, "Ancestral Follower Shaman"),
    e(3400, "Grave Warden Duelist"),
    e(3450, "Misbegotten"),
    e(3451, "Scaly Misbegotten"),
    e(3460, "Leonine Misbegotten"),
    e(3470, "Albinauric"),
    e(3471, "Albinauric"),
    e(3500, "Skeletal Militiaman"),
    e(3510, "Skeleton"),
    e(3550, "Sanguine Noble"),
    e(3570, "Godskin Noble"),
    // the boss rows: variant 1 is the Onyx Lord; not sure: variant 0 the
    // Alabaster Lord (the only other lord on this model)
    v(3600, 0, 0, "Alabaster Lord", ENEMY),
    v(3600, 1, 1, "Onyx Lord", ENEMY),
    e(3610, "Oracle Envoy"),
    e(3620, "Oracle Envoy"),
    e(3630, "Oracle Envoy"),
    e(3650, "Guardian"),
    e(3660, "Commoner"),
    // not sure: the layouts place it in many more places than the wiki
    // lists (Mohgwyn, the academy, the Haligtree)
    e(3661, "Putrid Corpse"),
    e(3662, "Putrid Corpse"),
    e(3664, "Cemetery Shade"),
    // not sure: shares a model with the albinauric NPCs (Pidia, Albus)
    e(3670, "Albinauric"),
    e(3700, "Depraved Perfumer"),
    e(3701, "Perfumer"),
    e(3702, "Glintstone Sorcerer"),
    e(3703, "Page"),
    e(3704, "Battlemage"),
    // not sure: Sellen's model; the graven mages' school
    e(3730, "School of Graven Mages"),
    e(3750, "Clayman"),
    e(3800, "Cleanrot Knight"),
    e(3810, "Kindred of Rot"),
    e(3850, "Marionette Soldier"),
    e(3860, "Avionette Soldier"),
    e(3900, "Fire Monk"),
    e(3901, "Blackflame Monk"),
    e(3910, "Fire Prelate"),
    e(3950, "Gelmir Man-Serpent"),
    e(3970, "Beastman of Farum Azula"),
    e(4000, "Revenant Follower"),
    e(4020, "Royal Revenant"),
    e(4040, "Slug"),
    e(4050, "Kaiden Sellsword"),
    e(4060, "Kaiden Steed"),
    e(4070, "Wolf"),
    e(4071, "White Wolf"),
    e(4080, "Giant Rat"),
    // not sure: the larger rats (more hit points)
    e(4090, "Giant Rat"),
    e(4100, "Demi-Human"),
    e(4101, "Demi-Human"),
    e(4110, "Small Demi-Human"),
    e(4120, "Demi-Human Chief"),
    e(4130, "Demi-Human Queen"),
    e(4140, "Spiritcaller Snail"),
    e(4150, "Basilisk"),
    e(4160, "Stray"),
    e(4161, "Stray"),
    e(4162, "Farum Azula's Stray"),
    e(4163, "Farum Azula's Stray"),
    e(4164, "Bloody Stray"),
    e(4165, "Bloody Stray"),
    e(4166, "Rotten Stray"),
    e(4167, "Rotten Stray"),
    // not sure: the small rotmounds (the wiki's "Rotmound")
    e(4170, "Rotmound"),
    e(4171, "Blood Rotmound"),
    e(4180, "Spirit Jellyfish"),
    // Scarabs: the variant is what the row carries (the item list's
    // one-time drops: 2 ashes of war, 3 sorceries, 4 incantations, 5 somber
    // smithing stones; 0 and 1 carry none: the tear scarabs, which of the
    // two is which the data does not tell). Only the variants the layouts
    // place; the model's own entry covers any other.
    v(4190, 0, 1, "Teardrop Scarab", CRITTER),
    v(4190, 2, 2, "Ash-of-War Scarab", CRITTER),
    v(4190, 5, 5, "Somber Scarab", CRITTER),
    c(4190, "Scarab"),
    v(4191, 0, 1, "Teardrop Scarab", CRITTER),
    v(4191, 2, 2, "Ash-of-War Scarab", CRITTER),
    v(4191, 3, 3, "Glintstone Scarab", CRITTER),
    v(4191, 4, 4, "Incantation Scarab", CRITTER),
    v(4191, 5, 5, "Somber Scarab", CRITTER),
    c(4191, "Scarab"),
    v(4192, 0, 1, "Teardrop Scarab", CRITTER),
    v(4192, 2, 2, "Ash-of-War Scarab", CRITTER),
    v(4192, 5, 5, "Somber Scarab", CRITTER),
    c(4192, "Scarab"),
    e(4200, "Man-Bat"),
    e(4201, "Operatic Bat"),
    e(4210, "Warhawk"),
    e(4220, "Land Octopus"),
    e(4230, "Larval Land Octopus"),
    e(4240, "Fingercreeper"),
    e(4241, "Fingercreeper"),
    e(4250, "Fingercreeper"),
    e(4260, "Erdtree Burial Watchdog"),
    e(4270, "Elder Lion"),
    e(4280, "Giant Ant"),
    e(4281, "Giant Ant"),
    e(4290, "Bloodhound Knight"),
    e(4300, "Wandering Noble"),
    e(4311, "Godrick Soldier"),
    e(4312, "Raya Lucaria Soldier"),
    e(4313, "Leyndell Soldier"),
    e(4314, "Radahn Soldier"),
    e(4315, "Mausoleum Soldier"),
    e(4316, "Haligtree Soldier"),
    e(4321, "Vulgar Militia"),
    e(4340, "Mad Pumpkin Head"),
    e(4351, "Godrick Knight"),
    e(4352, "Cuckoo Knight"),
    e(4353, "Leyndell Knight"),
    e(4354, "Redmane Knight"),
    e(4355, "Mausoleum Knight"),
    e(4356, "Haligtree Knight"),
    e(4361, "Godrick Knight's Steed"),
    e(4362, "Cuckoo Knight's Steed"),
    e(4363, "Leyndell Knight's Steed"),
    e(4364, "Redmane Knight's Steed"),
    e(4365, "Mausoleum Knight's Steed"),
    e(4371, "Godrick Foot Soldier"),
    e(4372, "Raya Lucaria Foot Soldier"),
    e(4373, "Leyndell Foot Soldier"),
    e(4374, "Radahn Foot Soldier"),
    e(4375, "Mausoleum Foot Soldier"),
    e(4376, "Haligtree Foot Soldier"),
    e(4377, "Highwayman"),
    e(4380, "Starcaller"),
    e(4381, "Guilty"),
    e(4382, "Miner"),
    e(4383, "Glintstone Miner"),
    // not sure: a larger glintstone miner
    e(4384, "Glintstone Miner"),
    // not sure: the swamp's mushroom casters
    e(4385, "Rot Disciple"),
    e(4420, "Giant Crayfish"),
    e(4430, "Sentry Stone"),
    e(4440, "Land Squirt"),
    e(4441, "Land Squirt"),
    e(4442, "Land Squirt"),
    e(4450, "Wandering Mausoleum"),
    e(4460, "Flame Chariot Gunner"),
    e(4470, "Abductor Virgin"),
    e(4480, "Miranda Blossom"),
    e(4481, "Miranda Sprout"),
    e(4482, "Miranda Blossom"),
    e(4483, "Miranda Sprout"),
    e(4490, "Living Jar"),
    e(4491, "Little Living Jar"),
    // not sure: the small dragons around Greyoll
    e(4505, "Flying Dragon"),
    e(4510, "Ancient Dragon"),
    e(4550, "Giant Dog"),
    e(4560, "Giant Crow"),
    e(4561, "Giant Crow"),
    e(4570, "Wormface"),
    e(4580, "Wormface"),
    e(4600, "Troll"),
    e(4601, "Troll Knight"),
    e(4602, "Troll"),
    e(4630, "Runebear"),
    e(4640, "Ulcerated Tree Spirit"),
    e(4650, "Dragonkin Soldier"),
    e(4660, "Guardian Golem"),
    e(4690, "Grafted Scion"),
    // not sure: Black Blade Kindred share the model
    e(4770, "Valiant Gargoyle"),
    e(4810, "Erdtree Avatar"),
    e(4811, "Putrid Avatar"),
    e(4820, "Omenkiller"),
    e(4910, "Magma Wyrm"),
    e(4950, "Tibia Mariner"),
    // not sure: the giant skeletons near the mariners
    e(4960, "Giant Skeleton"),
    // --- Realm of Shadow -------------------------------------------------------
    e(5011, "Hippopotamus"),
    e(5040, "Curseblade"),
    e(5060, "Lamprey"),
    e(5061, "Lamprey"),
    e(5080, "Bloodfiend"),
    e(5081, "Chief Bloodfiend"),
    e(5090, "Gravebird"),
    e(5110, "Spirit Eel"),
    e(5160, "Fire Knight"),
    e(5170, "Furnace Golem"),
    e(5190, "Spider Scorpion"),
    e(5192, "Spider Scorpion"),
    e(5193, "Spider Scorpion"),
    e(5240, "Shadow Undead"),
    e(5241, "Shadow Undead"),
    // not sure: Divine Beast and Divine Bird Warriors share the model
    e(5250, "Horned Warrior"),
    e(5260, "Golem Smith"),
    e(5270, "Jar Dweller"),
    e(5271, "Jar Dweller"),
    e(5280, "Aging Untouchable"),
    e(5311, "Inquisitor"),
    e(5320, "Inquisitor"),
    // not sure: the realm's skeletons (hit points as the militiamen's)
    e(5360, "Skeletal Militiaman"),
    e(5380, "Miranda Blossom"),
    e(5381, "Miranda Sprout"),
    e(5390, "Troll"),
    e(5391, "Troll Knight"),
    c(5401, "Eagle"),
    c(5410, "Deer"),
    e(5421, "Red Bear"),
    c(5430, "Owl"),
    e(5440, "Boar"),
    // sheep (fewer hit points) flee, rams charge when hit
    v(5450, 3, 4, "Ram", ENEMY),
    c(5450, "Sheep"),
    // not sure: a sea bird of the coasts
    c(5460, "Guillemot"),
    e(5470, "Great Dragonfly"),
    e(5471, "Great Dragonfly"),
    e(5472, "Great Dragonfly"),
    c(5480, "Turtle"),
    c(5490, "Springhare"),
    // not sure: the gaols' molten blobs
    e(5500, "Molten Tear"),
    e(5511, "Putrid Corpse"),
    e(5513, "Cemetery Shade"),
    e(5520, "Stray"),
    e(5521, "Stray"),
    e(5522, "Stray"),
    e(5523, "Stray"),
    e(5524, "Bloody Stray"),
    e(5525, "Bloody Stray"),
    e(5526, "Rotten Stray"),
    e(5527, "Rotten Stray"),
    // not sure: hit points as the man-bats'
    e(5530, "Man-Bat"),
    e(5540, "Wolf"),
    e(5541, "White Wolf"),
    e(5550, "Fingercreeper"),
    e(5551, "Fingercreeper"),
    e(5560, "Fingercreeper"),
    // not sure: hit points as the marionette soldiers'
    e(5570, "Marionette Soldier"),
    // not sure: the realm's rotmounds
    e(5590, "Rotmound"),
    e(5591, "Rotmound"),
    e(5600, "Skeleton"),
    e(5620, "Tibia Mariner"),
    e(5630, "Giant Crayfish"),
    e(5640, "Giant Crab"),
    c(5641, "Baby Crab"),
    e(5651, "Messmer Foot Soldier"),
    // not sure: the realm's counterpart of the vulgar militia
    e(5661, "Shadow Militia"),
    e(5680, "Ballista"),
    e(5690, "Flamespitter"),
    e(5700, "Demi-Human"),
    e(5701, "Demi-Human"),
    e(5710, "Small Demi-Human"),
    e(5720, "Demi-Human Chief"),
    e(5740, "Kindred of Rot"),
    e(5750, "Living Jar"),
    e(5751, "Little Living Jar"),
    e(5760, "Giant Rat"),
    e(5761, "Giant Rat"),
    e(5780, "Runebear"),
    e(5790, "Guardian Golem"),
    e(5830, "Messmer Soldier"),
    e(5840, "Black Knight"),
    // not sure: the large rams of Midra's Manse
    e(5850, "Greathorn Ram"),
    e(5870, "Imp"),
    e(5871, "Imp"),
    e(5872, "Imp"),
    e(5880, "Catacomb Conjurer"),
    e(5890, "Black Knight's Steed"),
    e(5900, "Man-Fly"),
    e(5920, "Magma Wyrm"),
    e(5930, "Giant Skeleton"),
    e(5931, "Giant Skeleton"),
    e(5940, "Sentry Stone"),
    e(5950, "Leonine Misbegotten"),
    e(5960, "Ulcerated Tree Spirit"),
    e(5970, "Abductor Virgin"),
    e(5980, "Omenkiller"),
    e(5990, "Basilisk"),
    // --- Lands Between: wildlife -----------------------------------------------
    c(6001, "Eagle"),
    c(6010, "Deer"),
    e(6031, "Bear"),
    c(6040, "Owl"),
    e(6050, "Boar"),
    // sheep (fewer hit points) flee, rams charge when hit
    v(6060, 2, 5, "Ram", ENEMY),
    c(6060, "Sheep"),
    c(6070, "Guillemot"),
    e(6080, "Great Dragonfly"),
    e(6081, "Great Dragonfly"),
    e(6082, "Great Dragonfly"),
    c(6090, "Turtle"),
    c(6100, "Springhare"),
    // --- Realm of Shadow: more -------------------------------------------------
    v(6201, 2, 2, "Ash-of-War Scarab", CRITTER),
    v(6201, 3, 3, "Glintstone Scarab", CRITTER),
    v(6201, 5, 5, "Somber Scarab", CRITTER),
    c(6201, "Scarab"),
    e(6210, "Albinauric Archer"),
    e(6220, "Archer's Wolf"),
    e(6231, "Perfumer"),
    e(6232, "Glintstone Sorcerer"),
    e(6233, "Page"),
    e(6270, "Royal Revenant"),
    e(6290, "Misbegotten"),
    e(6291, "Scaly Misbegotten"),
    // not sure: hit points as the spiritcaller snails'
    e(6300, "Spiritcaller Snail"),
    e(6320, "Wandering Noble"),
    e(7000, "Fallen Hawk Soldier"),
    e(7100, "Ancient Hero of Zamor"),
    e(8100, "Ballista"),
    e(8101, "Heavy Ballista"),
    e(8110, "Flamespitter"),
    e(8120, "Merciless Chariot"),
];

/// The table's entry for a character: its row's range first, then its
/// model's own entry.
pub fn lookup(model: u32, param: i32, table: &[EnemyName]) -> Option<&EnemyName> {
    table
        .iter()
        .find(|n| n.model == model && n.params.is_some_and(|(a, b)| (a..=b).contains(&param)))
        .or_else(|| {
            table
                .iter()
                .find(|n| n.model == model && n.params.is_none())
        })
}
