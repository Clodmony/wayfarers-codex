//! The bosses' part of the details: the numbers of every health bar of a
//! fight, the game's text about the boss, and the best picture the game
//! has of it.
//!
//! - **The fight:** the item list names every health bar of a boss's
//!   fight ([`crate::fights`]); each gets its own `NpcParam` row's health,
//!   absorptions and resistances. A later bar on the same character (a new
//!   name, the same row) is listed without numbers of its own.
//! - **The text:** the game has no text "about a boss"; it tells of them
//!   in the descriptions of its items. In this order: the boss's
//!   remembrance; a reward whose description names it; else any item of
//!   the game whose name or description names it, by the whole name first
//!   and then by the rarest part of it ("Agheel" of "Flying Dragon
//!   Agheel", "Watchdog" of "Erdtree Burial Watchdog"): its spirit ashes
//!   before an item named after it before a mere mention.
//! - **The picture:** the game has no portraits. The remembrance's icon;
//!   else the icon of the reward that names it; else the icon of its
//!   spirit ashes or of an item named after it (when the item is in the
//!   list: only those have their icon cut); else its first reward's.

use std::collections::{BTreeMap, HashMap};

use crate::category::LOT_GOODS;
use crate::details::{BossFacts, DetailParams, MemberFacts, Stats, negation, scaled};
use crate::{EntrySource, GameParams, Item, ItemsFile, Names, text_key};

/// The part of a boss's name a description would use: "Margit" of
/// "Margit, the Fell Omen".
pub fn short_name(who: &str) -> &str {
    who.split([',', '(']).next().unwrap_or(who).trim()
}

/// A part of a name counts as the boss's own when at most this many of
/// the game's items use it: two words or more, and a single word.
const MAX_ITEMS_PHRASE: usize = 15;
const MAX_ITEMS_WORD: usize = 8;
/// So few items use a part of the name that it is the boss's own even
/// where it only stands in a description ("Onze" in the text of another
/// demi-human's ashes).
const MAX_ITEMS_OWN: usize = 3;
/// A single word must be this long to stand for the boss.
const MIN_WORD: usize = 5;

/// Whether `text` names `phrase` (both lower case): as whole words, a
/// plural or possessive ending allowed ("Crucible Knights", "Margit's").
pub fn mentions(text: &str, phrase: &str) -> usize {
    if phrase.is_empty() {
        return 0;
    }
    let mut n = 0;
    let mut from = 0;
    while let Some(at) = text[from..].find(phrase) {
        let start = from + at;
        let end = start + phrase.len();
        let before = text[..start].chars().next_back();
        let mut after = text[end..].chars();
        let ok_before = before.is_none_or(|c| !c.is_alphanumeric());
        let ok_after = match after.next() {
            None => true,
            Some('s') => after.next().is_none_or(|c| !c.is_alphanumeric()),
            Some(c) => !c.is_alphanumeric(),
        };
        n += usize::from(ok_before && ok_after);
        from = end;
    }
    n
}

/// An item the game describes.
struct Described {
    cat: i32,
    id: i32,
    name: String,
    lower_name: String,
    lower_text: String,
    text: String,
    /// In the item list: its text is there and its icon is cut.
    listed: bool,
    icon: u32,
    spirit: bool,
}

/// How an item tells of a boss.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Tells {
    Ashes,
    Named,
    Mention,
}

impl Tells {
    fn as_str(self) -> &'static str {
        match self {
            Tells::Ashes => "ashes",
            Tells::Named => "named",
            Tells::Mention => "mention",
        }
    }
}

struct Texts {
    items: Vec<Described>,
    /// Parts of a name that more than one boss has ("Chief", "Flying
    /// Dragon"): no boss's own.
    common: std::collections::HashSet<String>,
}

/// How many different descriptions: the upgrade levels of spirit ashes
/// and the affinities of a weapon share one.
fn different(found: &[&Described]) -> usize {
    let texts: std::collections::HashSet<&str> = found.iter().map(|d| d.text.as_str()).collect();
    texts.len()
}

impl Texts {
    fn new(params: &GameParams, names: &Names, list: &ItemsFile) -> Texts {
        let icons: HashMap<(i32, i32), u32> = list
            .entries
            .iter()
            .flat_map(|e| &e.items)
            .map(|i| ((i.lot_category, i.id), i.icon))
            .collect();
        let mut items: Vec<Described> = names
            .described()
            .map(|(cat, id, name, text)| Described {
                cat,
                id,
                name: name.to_string(),
                lower_name: name.to_lowercase(),
                lower_text: text.to_lowercase(),
                text: text.to_string(),
                listed: list.texts.contains_key(&text_key(cat, id)),
                icon: icons.get(&(cat, id)).copied().unwrap_or(0),
                spirit: cat == LOT_GOODS
                    && params
                        .goods
                        .get(&id)
                        .is_some_and(|g| matches!(g.goods_type, 7 | 8)),
            })
            .collect();
        items.sort_by_key(|d| (d.cat, d.id));
        let bosses: std::collections::BTreeSet<&str> = list
            .entries
            .iter()
            .filter(|e| e.source == EntrySource::Boss)
            .filter_map(|e| e.who.as_deref())
            .map(short_name)
            .collect();
        let mut seen: HashMap<String, usize> = HashMap::new();
        for b in bosses {
            let words: Vec<String> = b.split_whitespace().map(str::to_lowercase).collect();
            let mut parts = std::collections::BTreeSet::new();
            for n in 1..words.len().max(1) {
                parts.extend(words.windows(n).map(|w| w.join(" ")));
            }
            if words.len() == 1 {
                parts.insert(words[0].clone());
            }
            for w in parts {
                *seen.entry(w).or_default() += 1;
            }
        }
        let common = seen
            .into_iter()
            .filter(|(_, n)| *n > 1)
            .map(|(w, _)| w)
            .collect();
        Texts { items, common }
    }

    /// The items that name `phrase` (lower case).
    fn naming(&self, phrase: &str) -> Vec<&Described> {
        self.items
            .iter()
            .filter(|d| mentions(&d.lower_name, phrase) > 0 || mentions(&d.lower_text, phrase) > 0)
            .collect()
    }

    /// The item that tells of the boss called `who`, beyond its rewards.
    fn about(&self, who: &str) -> Option<(&Described, Tells)> {
        let short = short_name(who);
        let words: Vec<&str> = short.split_whitespace().collect();
        for n in (1..=words.len()).rev() {
            let mut best: Option<(usize, String, Vec<&Described>)> = None;
            for w in words.windows(n) {
                // A phrase does not start or end with "of" or "the".
                let small = |s: &str| s.chars().count() <= 3;
                if n < words.len() && (small(w[0]) || small(w[n - 1])) {
                    continue;
                }
                let whole = n == words.len();
                let phrase = w.join(" ");
                // "Fia" of "Fia's Champion".
                let phrase = phrase.strip_suffix("'s").unwrap_or(&phrase);
                if n == 1
                    && !whole
                    && (phrase.chars().count() < MIN_WORD
                        || !phrase.chars().next().is_some_and(char::is_uppercase))
                {
                    continue;
                }
                let phrase = phrase.to_lowercase();
                // A word several bosses share stands for this one only
                // as the last of its name: "Avatar" of "Putrid Avatar",
                // not "Putrid".
                let last = std::ptr::eq(&w[n - 1], &words[words.len() - 1]);
                if n == 1 && !whole && !last && self.common.contains(&phrase) {
                    continue;
                }
                // The whole name may stand in a description; a part of it
                // ("Flying Dragon" of "Flying Dragon Greyll") tells of
                // this boss only as an item's name ("Greyll's Roar").
                let all = self.naming(&phrase);
                let most = match n {
                    _ if whole => usize::MAX,
                    1 => MAX_ITEMS_WORD,
                    _ => MAX_ITEMS_PHRASE,
                };
                // Rare in all the game's texts: the boss's own word.
                let used = different(&all);
                let own = used <= MAX_ITEMS_OWN && !self.common.contains(&phrase);
                let found: Vec<&Described> = all
                    .into_iter()
                    .filter(|d| whole || own || mentions(&d.lower_name, &phrase) > 0)
                    .collect();
                if found.is_empty() || used > most {
                    continue;
                }
                if best.as_ref().is_none_or(|b| used < b.0) {
                    best = Some((used, phrase, found));
                }
            }
            let Some((_, phrase, found)) = best else {
                continue;
            };
            let full = short.to_lowercase();
            return found
                .into_iter()
                .map(|d| {
                    let named = mentions(&d.lower_name, &phrase) > 0;
                    // A single word of the name on an item ("Zamor Ice
                    // Storm") names the item's kin, not the boss itself.
                    let tells = match (named && (n > 1 || n == words.len()), d.spirit) {
                        (true, true) => Tells::Ashes,
                        (true, false) => Tells::Named,
                        _ => Tells::Mention,
                    };
                    (d, tells)
                })
                .min_by_key(|(d, tells)| {
                    (
                        *tells,
                        mentions(&d.lower_text, &full) == 0,
                        !d.listed,
                        usize::MAX - mentions(&d.lower_text, &phrase),
                        // The item itself before its upgrade levels.
                        d.name.len(),
                        d.cat,
                        d.id,
                    )
                });
        }
        None
    }
}

/// The numbers of one row.
fn member(detail: &DetailParams, m: &crate::FightMember, seen: &[i32]) -> MemberFacts {
    let row = detail.npcs.get(&m.npc);
    let (hp, res) = row.map_or((0, [None; 6]), |n| scaled(n, &detail.scales));
    MemberFacts {
        name: m.name.clone(),
        npc: m.npc,
        hp,
        neg: row.map_or([0.0; 8], |n| n.cut.map(negation)),
        res,
        ph: m.phase,
        shares: m.shares,
        same: row.is_none() || seen.contains(&m.npc),
    }
}

/// Builds the facts of every boss reward's boss, by the reward's flag.
pub fn build(
    params: &GameParams,
    detail: &DetailParams,
    names: &Names,
    items: &ItemsFile,
    stats: &mut Stats,
) -> BTreeMap<u32, BossFacts> {
    let texts = Texts::new(params, names, items);
    let mut bosses = BTreeMap::new();
    // Per boss name: how its text was found ("" for none).
    let mut found: BTreeMap<String, String> = BTreeMap::new();
    let mut other: HashMap<String, Option<(usize, Tells)>> = HashMap::new();
    let mut with_fight: BTreeMap<String, usize> = BTreeMap::new();
    for e in &items.entries {
        let (EntrySource::Boss, Some(who)) = (e.source, &e.who) else {
            continue;
        };
        // All the rewards of this boss, this entry's first.
        let rewards: Vec<&Item> = e
            .items
            .iter()
            .chain(
                items
                    .entries
                    .iter()
                    .filter(|o| o.flag != e.flag && o.who.as_ref() == Some(who))
                    .flat_map(|o| &o.items),
            )
            .collect();
        let is_remembrance = |i: &Item| {
            i.lot_category == LOT_GOODS
                && params.goods.get(&i.id).is_some_and(|g| g.goods_type == 3)
        };
        let short = short_name(who).to_lowercase();
        let speaks = |i: &Item| {
            items
                .texts
                .get(&text_key(i.lot_category, i.id))
                .and_then(|t| t.caption.as_ref())
                .is_some_and(|c| mentions(&c.to_lowercase(), &short) > 0)
        };
        let remembrance = rewards.iter().find(|i| is_remembrance(i));
        let reward = remembrance.or_else(|| rewards.iter().find(|i| speaks(i)));
        let mut f = BossFacts::default();
        if let Some(i) = reward {
            f.about = Some(text_key(i.lot_category, i.id));
            f.from = Some(i.name.clone());
            f.how = if remembrance.is_some() {
                "remembrance"
            } else {
                "reward"
            }
            .into();
            (f.pic, f.pic_of, f.pic_name) = (i.icon, f.how.clone(), Some(i.name.clone()));
        } else {
            let hit = *other.entry(who.clone()).or_insert_with(|| {
                texts.about(who).map(|(d, tells)| {
                    let at = texts.items.iter().position(|x| std::ptr::eq(x, d));
                    (at.unwrap_or(0), tells)
                })
            });
            if let Some((at, tells)) = hit {
                let d = &texts.items[at];
                f.from = Some(d.name.clone());
                f.how = tells.as_str().into();
                if d.listed {
                    f.about = Some(text_key(d.cat, d.id));
                } else {
                    f.text = Some(d.text.clone());
                }
                // Its ashes show it, an item named after it is its own;
                // an item that only mentions it shows something else.
                if tells != Tells::Mention && d.listed && d.icon != 0 {
                    (f.pic, f.pic_of, f.pic_name) = (d.icon, f.how.clone(), Some(d.name.clone()));
                }
            }
            if f.pic == 0
                && let Some(i) = rewards.first()
            {
                (f.pic, f.pic_of, f.pic_name) = (i.icon, "reward".into(), Some(i.name.clone()));
            }
        }
        found
            .entry(who.clone())
            .and_modify(|h| {
                if h.is_empty() {
                    h.clone_from(&f.how);
                }
            })
            .or_insert_with(|| f.how.clone());
        let npc = e.npc.and_then(|n| Some((n, detail.npcs.get(&n)?)));
        if npc.is_none() {
            stats.bosses_without_row += 1;
        }
        (f.hp, f.res) = npc.map_or((0, [None; 6]), |(_, n)| scaled(n, &detail.scales));
        f.npc = npc.map_or(0, |(n, _)| n);
        f.neg = npc.map_or([0.0; 8], |(_, n)| n.cut.map(negation));
        let mut seen: Vec<i32> = Vec::new();
        for m in &e.fight {
            f.fight.push(member(detail, m, &seen));
            seen.push(m.npc);
        }
        if !f.fight.is_empty() {
            with_fight.insert(who.clone(), f.fight.len());
        }
        bosses.insert(e.flag, f);
    }
    for (who, how) in found {
        if how.is_empty() {
            stats.bosses_without_text.push(who);
        } else {
            *stats.texts_by.entry(how).or_default() += 1;
            stats.bosses_with_text.push(who);
        }
    }
    for f in bosses.values() {
        if !f.pic_of.is_empty() {
            *stats.pictures_by.entry(f.pic_of.clone()).or_default() += 1;
        }
    }
    stats.fights = with_fight
        .into_iter()
        .map(|(who, n)| format!("{who}: {n}"))
        .collect();
    stats.bosses = bosses.len();
    bosses
}

#[cfg(test)]
mod tests;
