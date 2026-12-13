//! Merchants and their shops, from the player's own game.
//!
//! A merchant is a character of a map layout whose talk script
//! ([`crate::esd`]) opens a shop: a range of `ShopLineupParam` rows (read
//! live from the game by the DLL, [`ShopRow`]). The character's part gives
//! the place and, through its `NpcParam` row, the name; the rows give the
//! wares: item, price, how many, the flag the game sets when they are sold
//! out and the flag that must be set before the row is offered.
//!
//! - A script that opens several shops from one menu (the Twin Maiden
//!   Husks' bell bearings) names each with the menu line that leads to it:
//!   its text, the flag the line waits for (the bell bearing was handed
//!   in) and, where the line counts an item, that item.
//! - A row is paid in runes, or in the goods its `costType` stands for
//!   ([`CURRENCIES`]), or with the goods of its material set (a
//!   remembrance).
//! - Characters with the same name that open the same shops are one
//!   merchant with several places (the same character at another step of
//!   its quest).
//! - Shops no placed character opens, and rows without an item name, are
//!   left out and counted.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::esd::{self, Arg, Esd};
use crate::{Item, Place, category};

/// A `ShopLineupParam` row.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopRow {
    /// `equipId` and `equipType` (0 weapon, 1 armour, 2 talisman, 3 goods,
    /// 4 Ash of War).
    pub item: i32,
    pub kind: u8,
    /// `value`: the price, in what `cost` says.
    pub price: i32,
    /// `costType`: 0 runes, else see [`CURRENCIES`].
    pub cost: u8,
    /// The goods of its material set (`mtrlId`): `(goods, how many)`.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub materials: Vec<(i32, u8)>,
    /// `eventFlag_forStock`: set when sold out.
    pub stock: u32,
    /// `eventFlag_forRelease`: the row is offered once it is set.
    pub release: u32,
    /// `sellQuantity`: how many are sold, -1 without limit.
    pub quantity: i16,
    /// `setNum`: how many one purchase gives.
    pub set: u16,
}

/// The goods a row's `costType` is paid in. The params only number them;
/// which item a number means is the game's menu code. Checked against the
/// rows of game 1.16.1: 1 the dragon communion altars, 2 Seluvis's puppets,
/// 4 the duplicated Ashes of War, 5 the Grand Altar's two incantations.
pub const CURRENCIES: [(u8, i32); 4] = [(1, 10060), (2, 1290), (4, 10070), (5, 2_008_011)];

/// The lot item type of a shop row's `equipType`.
pub fn lot_category(kind: u8) -> Option<i32> {
    Some(match kind {
        0 => category::LOT_WEAPON,
        1 => category::LOT_ARMOUR,
        2 => category::LOT_TALISMAN,
        3 => category::LOT_GOODS,
        4 => category::LOT_ASH_OF_WAR,
        _ => return None,
    })
}

// --- what a talk script does ------------------------------------------------------

/// A shop a talk script opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShopUse {
    /// The first and last `ShopLineupParam` row.
    pub first: i32,
    pub last: i32,
    /// The command that opens it ([`esd::SHOP`], ...).
    pub command: i32,
    /// The menu line that leads to it, when the script has several shops
    /// in one menu: its `EventTextForTalk` text.
    pub title: Option<i32>,
    /// The flag that line waits for.
    pub unlock: Option<u32>,
    /// The goods item that line counts (a bell bearing).
    pub bell: Option<i32>,
}

/// What the item build needs of a talk script.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Talk {
    /// The talk id: `t<id>.esd`, the id the characters' parts carry.
    pub id: i32,
    pub shops: Vec<ShopUse>,
    /// The event flags it sets.
    pub sets: BTreeSet<u32>,
    /// The `ItemLotParam_map` rows it hands out.
    pub lots: BTreeSet<i32>,
}

impl Talk {
    pub fn is_empty(&self) -> bool {
        self.shops.is_empty() && self.sets.is_empty() && self.lots.is_empty()
    }

    /// The character the script belongs to: talk ids are `CCCnnMMMM`, with
    /// the map in the last four digits (`326001600` and `326006000` are
    /// Bernahl at Volcano Manor and in the overworld).
    pub fn character(&self) -> i32 {
        self.id / 1_000_000
    }
}

/// Which of the shops the placed talk scripts open each keeps.
///
/// A few scripts open another merchant's rows in a state the game never
/// reaches (Kalé's has two Nomadic Merchants' shops, Thiollier's in the
/// Stone Coffin Fissure has Patches'). A shop without a menu line of its
/// own goes to the character whose scripts open it most, a script counting
/// less the more shops it opens; the others lose it. `(talk id, first
/// row)` of what is kept.
pub fn owned_shops(talks: &[&Talk]) -> BTreeSet<(i32, i32)> {
    let mut score: BTreeMap<(i32, i32), f32> = BTreeMap::new();
    for t in talks {
        for s in t.shops.iter().filter(|s| s.title.is_none()) {
            *score.entry((s.first, t.character())).or_default() += 1.0 / t.shops.len() as f32;
        }
    }
    let mut out = BTreeSet::new();
    for t in talks {
        for s in &t.shops {
            let best = score
                .range((s.first, i32::MIN)..=(s.first, i32::MAX))
                .map(|(_, v)| *v)
                .fold(0.0, f32::max);
            let own = score.get(&(s.first, t.character())).copied().unwrap_or(0.0);
            if s.title.is_some() || own + 1e-3 >= best {
                out.insert((t.id, s.first));
            }
        }
    }
    out
}

const SHOP_COMMANDS: [i32; 6] = [
    esd::SHOP,
    esd::SHOP_REMEMBRANCE,
    esd::SHOP_DRAGON,
    esd::SHOP_DUPLICATE,
    esd::SHOP_PUPPETS,
    esd::SHOP_BOSS_ARMOUR,
];
/// The menu index of "Leave" and "Go back".
const MENU_LEAVE: i32 = 99;
/// `1:20` empties the talk's menu.
const MENU_CLEAR: i32 = 20;
/// Rows a shop can sensibly span.
const MAX_SHOP_ROWS: i32 = 1000;

/// A menu line: its index, text, the flag it waits for and the item it counts.
struct Line {
    index: i32,
    text: i32,
    flag: Option<u32>,
    goods: Option<i32>,
}

/// The lines of a menu and the shops opened after them belong together:
/// the script's states for the menu's answers follow in the order of the
/// lines' indexes. With as many shops as the highest index, a line's shop
/// is the one at its index; with as many shops as lines, they pair up in
/// order. A menu with one shop needs no title. A shop at an index no line
/// has is never offered (`unused` gets its first row).
fn title_shops(
    lines: &mut Vec<Line>,
    opened: &mut Vec<usize>,
    shops: &mut [ShopUse],
    unused: &mut Vec<i32>,
) {
    lines.retain(|l| l.index != MENU_LEAVE && l.index > 0);
    lines.sort_by_key(|l| l.index);
    lines.dedup_by_key(|l| l.index);
    if opened.len() >= 2 && !lines.is_empty() {
        let highest = lines.last().map_or(0, |l| l.index) as usize;
        let by_index = highest == opened.len();
        if by_index || lines.len() == opened.len() {
            let mut titled = vec![false; opened.len()];
            for (rank, l) in lines.iter().enumerate() {
                let slot = if by_index { l.index as usize - 1 } else { rank };
                let shop = &mut shops[opened[slot]];
                shop.title = Some(l.text);
                shop.unlock = l.flag;
                shop.bell = l.goods;
                titled[slot] = true;
            }
            for (slot, _) in titled.iter().enumerate().filter(|t| !t.1) {
                let shop = &shops[opened[slot]];
                if shop.title.is_none() {
                    unused.push(shop.first);
                }
            }
        }
    }
    lines.clear();
    opened.clear();
}

/// Reads what a talk script does.
pub fn read_talk(id: i32, esd: &Esd) -> Talk {
    let mut talk = Talk {
        id,
        ..Talk::default()
    };
    let mut lines: Vec<Line> = Vec::new();
    let mut opened: Vec<usize> = Vec::new();
    let mut unused: Vec<i32> = Vec::new();
    for call in &esd.calls {
        if call.bank != esd::BANK_COMMAND {
            continue;
        }
        match call.id {
            esd::SET_FLAG => {
                // Set, not cleared.
                if esd.values(call, 1).contains(&1) {
                    talk.sets
                        .extend(esd.values(call, 0).into_iter().map(|f| f as u32));
                }
            }
            esd::AWARD_LOT => talk.lots.extend(esd.values(call, 0)),
            esd::MENU_LINE | esd::MENU_LINE_ITEM => {
                if !opened.is_empty() {
                    title_shops(&mut lines, &mut opened, &mut talk.shops, &mut unused);
                }
                let (Some(index), Some(text)) = (esd.value(call, 0), esd.value(call, 1)) else {
                    continue;
                };
                let flags = call.condition.as_deref().map(esd::flags_in);
                lines.push(Line {
                    index,
                    text,
                    // A line that waits for one flag.
                    flag: flags.filter(|f| f.len() == 1).map(|f| f[0]),
                    goods: match call.args.get(3) {
                        Some(Arg::Expr(e)) => esd::goods_in(e),
                        _ => None,
                    },
                });
            }
            MENU_CLEAR => title_shops(&mut lines, &mut opened, &mut talk.shops, &mut unused),
            c if SHOP_COMMANDS.contains(&c) => {
                let (Some(first), Some(last)) = (esd.value(call, 0), esd.value(call, 1)) else {
                    continue;
                };
                if first <= 0 || last < first || last - first > MAX_SHOP_ROWS {
                    continue;
                }
                // A shop opened in two states of the script is one shop.
                let at = match talk.shops.iter().position(|s| s.first == first) {
                    Some(at) => at,
                    None => {
                        talk.shops.push(ShopUse {
                            first,
                            last,
                            command: c,
                            title: None,
                            unlock: None,
                            bell: None,
                        });
                        talk.shops.len() - 1
                    }
                };
                if !opened.contains(&at) {
                    opened.push(at);
                }
            }
            _ => {}
        }
    }
    title_shops(&mut lines, &mut opened, &mut talk.shops, &mut unused);
    talk.shops.retain(|s| !unused.contains(&s.first));
    talk.sets.remove(&0);
    talk.lots.retain(|&l| l > 0);
    talk
}

// --- the list -----------------------------------------------------------------------

/// What a ware costs besides runes: so many of an item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pay {
    pub name: String,
    pub id: i32,
    pub n: u32,
    #[serde(rename = "ic", skip_serializing_if = "crate::is_zero", default)]
    pub icon: u32,
}

/// One row of a shop.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Ware {
    /// The `ShopLineupParam` row.
    pub row: i32,
    /// What is sold; its count is what one purchase gives.
    #[serde(flatten)]
    pub item: Item,
    /// The price in runes (0: none).
    #[serde(skip_serializing_if = "crate::is_zero", default)]
    pub runes: u32,
    /// What it costs besides: a remembrance, dragon hearts.
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub pay: Vec<Pay>,
    /// How many are sold; none: without limit.
    #[serde(rename = "q", skip_serializing_if = "Option::is_none", default)]
    pub quantity: Option<u16>,
    /// The flag set when it is sold out (rows with a limit).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub stock: Option<u32>,
    /// The flag that must be set before it is offered.
    #[serde(rename = "rel", skip_serializing_if = "Option::is_none", default)]
    pub release: Option<u32>,
}

/// A shop: a range of rows a talk script opens.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shop {
    /// Its first row.
    pub id: i32,
    pub wares: Vec<Ware>,
}

/// A shop of a merchant.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sells {
    /// [`Shop::id`].
    pub shop: i32,
    /// The menu line that leads to it (a bell bearing's name), when the
    /// merchant has several.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub title: Option<String>,
    /// The flag that opens it (the bell bearing was handed in).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub unlock: Option<u32>,
    /// The item that opens it: the bell bearing.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub bell: Option<Item>,
}

/// A merchant: who, where, and the shops.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Merchant {
    /// `t<talk id>` of its (first) talk script.
    pub id: String,
    /// The character's name in the game's language, if it has one.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub name: Option<String>,
    /// Where it stands (the first is the main place; more for a character
    /// that moves with its quest).
    pub places: Vec<Place>,
    pub sells: Vec<Sells>,
}

/// What the merchants' build found and left out.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub talk_binders: usize,
    pub talk_binders_unreadable: usize,
    pub talk_scripts: usize,
    pub talk_scripts_unreadable: usize,
    /// Talk scripts that open a shop, and those of them no character of
    /// a map layout carries (left out).
    pub talks_with_shops: usize,
    pub talks_without_character: usize,
    /// Characters with a shop whose place is on no map (left out).
    pub characters_unmapped: usize,
    pub merchants: usize,
    pub merchants_unnamed: usize,
    pub shops: usize,
    pub wares: usize,
    /// Shops opened whose rows the game does not have.
    pub shops_without_rows: usize,
    /// Rows whose item has no name, or whose kind is unknown.
    pub rows_without_item: usize,
    /// Rows paid in a `costType` this build does not know.
    pub rows_unknown_cost: usize,
    pub by_map: BTreeMap<String, usize>,
}

impl Merchant {
    /// Every flag of the merchant's own: what opens its shops.
    pub fn flags(&self) -> impl Iterator<Item = u32> + '_ {
        self.sells.iter().filter_map(|s| s.unlock)
    }
}

impl Shop {
    /// Every flag of its rows: sold out, offered.
    pub fn flags(&self) -> impl Iterator<Item = u32> + '_ {
        self.wares
            .iter()
            .flat_map(|w| [w.stock, w.release])
            .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::esd::tests::{A, build, flag_is_set, holds_goods, merchant};
    use crate::esd::{BANK_COMMAND, BANK_CONDITIONAL, BANK_GROUP, parse};

    #[test]
    fn a_merchants_script_gives_its_shop_flags_and_lots() {
        let t = read_talk(800_026_000, &parse(&merchant(100_525, 100_549)).unwrap());
        assert_eq!(t.id, 800_026_000);
        assert_eq!(
            t.shops,
            [ShopUse {
                first: 100_525,
                last: 100_549,
                command: esd::SHOP,
                title: None,
                unlock: None,
                bell: None
            }]
        );
        assert_eq!(t.sets.iter().copied().collect::<Vec<_>>(), [1_042_369_416]);
        assert_eq!(t.lots.iter().copied().collect::<Vec<_>>(), [100_330]);
        assert!(!t.is_empty());
    }

    /// A menu line, as the Twin Maiden Husks' script has them.
    fn line(index: i32, text: i32, flag: u32, goods: Option<i32>) -> (i32, i32, Vec<A>) {
        let mut args = vec![
            A::Expr(flag_is_set(flag)),
            A::Int(index),
            A::Int(text),
            A::Int(-1),
        ];
        match goods {
            Some(g) => {
                args.extend([A::Expr(holds_goods(g)), A::Int(0)]);
                (BANK_CONDITIONAL, esd::MENU_LINE_ITEM, args)
            }
            None => (BANK_CONDITIONAL, esd::MENU_LINE, args),
        }
    }

    fn shop(first: i32) -> (i32, i32, Vec<A>) {
        (
            BANK_COMMAND,
            esd::SHOP,
            vec![A::Int(first), A::Int(first + 24)],
        )
    }

    #[test]
    fn menu_lines_name_the_shops_after_them() {
        let clear = || (BANK_COMMAND, MENU_CLEAR, vec![]);
        let leave = || {
            (
                BANK_COMMAND,
                esd::MENU_LINE,
                vec![A::Int(99), A::Int(26_000_004), A::Int(-1)],
            )
        };
        let b = build(&[(
            1,
            vec![
                // The top menu: one shop, no title.
                (
                    BANK_COMMAND,
                    esd::MENU_LINE,
                    vec![A::Int(1), A::Int(26_000_010), A::Int(-1)],
                ),
                shop(101_800),
                // Opened in a second state: still one shop.
                shop(101_800),
                clear(),
                // Lines 1 and 3 of three shops: by index.
                line(1, 26_000_020, 11_109_713, None),
                line(3, 26_000_022, 11_109_715, None),
                leave(),
                shop(100_050),
                shop(100_300),
                shop(100_275),
                clear(),
                // Lines 5 and 6 of two shops: in order; with the bell bearing.
                line(6, 26_002_011, 11_109_931, Some(2_008_921)),
                line(5, 26_002_010, 11_109_930, Some(2_008_920)),
                leave(),
                shop(102_250),
                shop(102_300),
            ],
        )]);
        let t = read_talk(600_001_110, &parse(&b).unwrap());
        let of = |first: i32| t.shops.iter().find(|s| s.first == first).unwrap();
        assert_eq!(t.shops.len(), 5);
        assert_eq!(t.shops[0].first, 101_800);
        assert_eq!((of(101_800).title, of(101_800).unlock), (None, None));
        assert_eq!(
            (of(100_050).title, of(100_050).unlock),
            (Some(26_000_020), Some(11_109_713))
        );
        // The shop at index 2 has no line: never offered.
        assert!(t.shops.iter().all(|s| s.first != 100_300));
        assert_eq!(of(100_275).title, Some(26_000_022));
        assert_eq!(
            (of(102_250).title, of(102_250).bell),
            (Some(26_002_010), Some(2_008_920))
        );
        assert_eq!(
            (of(102_300).title, of(102_300).unlock, of(102_300).bell),
            (Some(26_002_011), Some(11_109_931), Some(2_008_921))
        );
    }

    #[test]
    fn shops_without_a_single_range_and_cleared_flags_are_left_out() {
        let b = build(&[
            (
                1,
                vec![
                    (BANK_GROUP, 2, vec![A::Int(100_000), A::Int(100_024)]),
                    (BANK_GROUP, 2, vec![A::Int(100_100), A::Int(100_124)]),
                    (BANK_COMMAND, esd::SET_FLAG, vec![A::Int(77), A::Int(0)]),
                    (BANK_COMMAND, esd::SHOP, vec![A::Int(-1), A::Int(-1)]),
                    (BANK_COMMAND, esd::SHOP, vec![A::Int(5), A::Int(5000)]),
                ],
            ),
            (2, vec![shop_from_arguments()]),
        ]);
        let t = read_talk(1, &parse(&b).unwrap());
        assert!(t.is_empty(), "{t:?}");
    }

    fn shop_from_arguments() -> (i32, i32, Vec<A>) {
        (BANK_COMMAND, esd::SHOP, vec![A::Group(0), A::Group(1)])
    }

    fn talk(id: i32, shops: &[(i32, Option<i32>)]) -> Talk {
        Talk {
            id,
            shops: shops
                .iter()
                .map(|&(first, title)| ShopUse {
                    first,
                    last: first + 24,
                    command: esd::SHOP,
                    title,
                    unlock: None,
                    bell: None,
                })
                .collect(),
            ..Talk::default()
        }
    }

    #[test]
    fn a_shop_goes_to_the_character_that_opens_it_most() {
        let kale = talk(800_006_000, &[(100_500, None), (100_625, None)]);
        let nomad = talk(801_156_000, &[(100_625, None)]);
        let patches = [
            talk(309_001_600, &[(100_100, None)]),
            talk(309_006_000, &[(100_100, None)]),
        ];
        let thiollier = talk(419_002_200, &[(100_100, None)]);
        let seluvis = [
            talk(307_006_000, &[(100_275, None), (100_300, None)]),
            talk(307_036_000, &[(100_300, None)]),
        ];
        let husks = talk(600_001_110, &[(101_800, None), (100_100, Some(26_000_042))]);
        let all = [
            &kale,
            &nomad,
            &patches[0],
            &patches[1],
            &thiollier,
            &seluvis[0],
            &seluvis[1],
            &husks,
        ];
        let owned = owned_shops(&all);
        let has = |id: i32, first: i32| owned.contains(&(id, first));
        assert!(has(800_006_000, 100_500) && !has(800_006_000, 100_625));
        assert!(has(801_156_000, 100_625));
        assert!(has(309_001_600, 100_100) && has(309_006_000, 100_100));
        assert!(!has(419_002_200, 100_100));
        assert!(has(307_006_000, 100_275) && has(307_006_000, 100_300));
        assert!(has(307_036_000, 100_300));
        // A shop behind a menu line stays whoever else opens it.
        assert!(has(600_001_110, 100_100) && has(600_001_110, 101_800));
        assert_eq!(kale.character(), 800);
    }

    #[test]
    fn shop_kinds_map_to_lot_item_types() {
        assert_eq!(lot_category(0), Some(category::LOT_WEAPON));
        assert_eq!(lot_category(3), Some(category::LOT_GOODS));
        assert_eq!(lot_category(4), Some(category::LOT_ASH_OF_WAR));
        assert_eq!(lot_category(9), None);
    }
}
