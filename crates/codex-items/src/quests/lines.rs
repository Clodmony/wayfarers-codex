//! The questlines, written by hand: the order of the steps, their wording
//! (our own words) and the numbers of the game's flags that say a step is
//! done. Everything else comes from the player's game at build time: the
//! NPCs' places, the flags that show them, and every name in braces.
//!
//! - `{g:8159|Fingerslayer Blade}` is the game's name of goods 8159 in the
//!   player's language (`w` weapon, `p` armour, `a` talisman, `s` ash of
//!   war, `n` NPC, `l` place); the English name after the bar is used
//!   when the game has none.
//! - A step's place is an entity of a map layout ([`At::Entity`]: an NPC's
//!   character, a boss), a Site of Grace ([`At::Grace`]: its
//!   `BonfireWarpParam` row), a mark of the game's map ([`At::Point`]: its
//!   `WorldMapPointParam` row), or the NPC wherever it stands now
//!   ([`At::Npc`]).
//! - A step is done when one of its lists of flags holds in full (a
//!   negative number: the flag is off), or when a later step is done. The
//!   flags are of three kinds: an item's pickup flag (the item list has
//!   them), a boss's reward flag, and the flags the NPCs' talk and event
//!   scripts set (read from the scripts with the dialogue next to them).
//! - `sure` says what is not certain about a line; a step's `note` says it
//!   for the step.

use super::{EndKind, StepKind};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum At {
    None,
    /// The NPC (its `NpcName` id), wherever it stands now.
    Npc(i32),
    /// An entity of a map layout.
    Entity(u32),
    /// A Site of Grace (`BonfireWarpParam` row).
    Grace(u32),
    /// A mark of the game's map (`WorldMapPointParam` row).
    Point(u32),
}

/// One of these lists holds in full; a negative flag must be off.
pub type When = &'static [&'static [i64]];

#[derive(Clone, Copy, Debug)]
pub struct Step {
    pub text: &'static str,
    pub at: At,
    pub done: When,
    pub kind: StepKind,
    pub note: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct End {
    pub text: &'static str,
    pub kind: EndKind,
    pub when: When,
    /// The line's NPC dies at this end (stage 72): what lies on its body
    /// exists only from then on ([`super::rewards`]). Set by hand, only
    /// where that is known.
    pub dies: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Line {
    pub id: &'static str,
    /// The NPC's English name, when the game has none for `npcs[0]`.
    pub name: &'static str,
    /// The `NpcName` ids the NPC goes by; the first names the line.
    pub npcs: &'static [i32],
    /// The title of the NPC's page on the wiki.
    pub wiki: &'static str,
    pub dlc: bool,
    pub met: When,
    /// The NPC is dead when one of these is on.
    pub dead: &'static [u32],
    pub steps: &'static [Step],
    pub ends: &'static [End],
    pub sure: &'static str,
}

/// A step of the line.
pub(crate) const fn s(text: &'static str, at: At, done: When) -> Step {
    Step {
        text,
        at,
        done,
        kind: StepKind::Step,
        note: "",
    }
}

/// A step that can be left out.
pub(crate) const fn opt(text: &'static str, at: At, done: When) -> Step {
    Step {
        text,
        at,
        done,
        kind: StepKind::Optional,
        note: "",
    }
}

/// A choice or deed with no way back.
pub(crate) const fn nr(text: &'static str, at: At, done: When) -> Step {
    Step {
        text,
        at,
        done,
        kind: StepKind::NoReturn,
        note: "",
    }
}

impl Step {
    const fn note(mut self, note: &'static str) -> Step {
        self.note = note;
        self
    }
}

pub(crate) const fn end(kind: EndKind, text: &'static str, when: When) -> End {
    End {
        text,
        kind,
        when,
        dies: false,
    }
}

impl End {
    /// The line's NPC dies at this end.
    pub(crate) const fn dies(mut self) -> End {
        self.dies = true;
        self
    }
}

use At::{Entity as E, Grace as G, Npc as N, Point as P};
use EndKind::{Done, Failed, Locked};

/// Changes with the lines: part of the file's fingerprint.
pub fn stamp() -> String {
    crate::short_hash(&format!("{LINES:?}{ONLY_WHEN:?}{DISGUISED:?}"))
}

/// NPCs that wait in another shape, which the game's scripts show only
/// once the player finds them: the flag that shows them does not count,
/// so the map shows where they wait.
pub const DISGUISED: &[(u32, u32)] = &[
    // Boc is the small tree by the road south-east of Agheel Lake North
    // until it is hit (1043379357).
    (1043370750, 1043379357),
];

/// Characters the game keeps in the world while the NPC is somewhere
/// else: each counts as the NPC's place only when these flags hold as
/// well.
pub const ONLY_WHEN: &[(u32, When)] = &[
    // Sellen's real body hangs in the Witchbane Ruins from the start, and
    // the body she moves into lies by the Three Sisters: she counts as
    // there once her glintstone is taken (3466), and once it is in the
    // new body.
    (1041330700, &[&[3466, -1034509256]]),
    (1041330701, &[&[3466, -1034509256]]),
    (1034500705, &[&[1034509256]]),
    // Leda in Enir-Ilim: only once she has gone there.
    (20010770, &[&[4448]]),
    // Count Ymir as the Mother of Fingers: only once he has turned.
    (2051450720, &[&[4506]]),
];

pub const LINES: &[Line] = &[
    Line {
        id: "ranni",
        name: "Ranni the Witch",
        npcs: &[110600, 110610],
        wiki: "Ranni the Witch",
        dlc: false,
        met: &[&[1042369407], &[1034509413], &[1034509411]],
        dead: &[3743],
        steps: &[
            opt(
                "After you have {g:130|Spectral Steed Whistle}, come to the Site of Grace in the Church of Elleh: {n:110610|Renna the Witch} sits on the wall. She gives the {g:8158|Spirit Calling Bell} and the {g:232000|Lone Wolf Ashes}.",
                E(1042360730),
                &[&[1042369407]],
            )
            .note("She is gone after the talk, and also once a Site of Grace in Liurnia is lit or you have stood before Ranni in her tower; the bell and the ashes are then sold in the Roundtable Hold."),
            nr(
                "Go through Caria Manor to the Three Sisters and climb {l:620043|Ranni's Rise}. Talk to Ranni and agree to serve her.",
                E(1034500710),
                &[&[1034509413], &[1034509410]],
            )
            .note("Rogier's line: once Ranni offers you her service the ordinary way, or you serve her, Rogier only says farewell and falls asleep, so finish his errand first. If Rogier has sent you here, Ranni turns you away until Rogier has advised you to serve her. While the Radahn Festival runs she is not in her tower."),
            s(
                "Talk to the three downstairs (Blaidd, Iji and Seluvis; Blaidd is away if Radahn has already fallen), then to Ranni again.",
                E(1034500710),
                &[&[1034509416]],
            ),
            s(
                "After General Radahn falls, a star opens the way into Nokron. Take the {g:8159|Fingerslayer Blade} from the chest below {l:120208|Night's Sacred Ground}.",
                G(120208),
                &[&[12027080]],
            )
            .note("Needs Starscourge Radahn defeated."),
            nr(
                "Bring the blade to Ranni at her tower: she gives the {g:8111|Carian Inverted Statue} and leaves.",
                E(1034500710),
                &[&[1034509421]],
            )
            .note("Seluvis dies when the blade is handed over: finish his line first if you want it. Rogier falls asleep as well."),
            opt(
                "Use the statue in the {l:34110|Carian Study Hall}, cross the turned hall to the Divine Tower of Liurnia and take the {g:8191|Cursemark of Death}.",
                P(341100),
                &[&[34117500]],
            )
            .note("Not needed for Ranni's own line: Fia's line needs the cursemark."),
            s(
                "{l:6201704|Renna's Rise} is open now (the {p:1010000|Snow Witch Hat} and its set lie in the chest there): take its gate to the Ainsel River and pick up {g:8146|Miniature Ranni}.",
                P(62345100),
                &[&[400394]],
            ),
            s(
                "Rest at {l:12010|Ainsel River Main} and talk to the doll until it answers (it takes several tries). Then go on to Nokstella and defeat the Baleful Shadow just past the Nokstella Waterfall Basin grace: {g:8199|Discarded Palace Key}.",
                G(120104),
                &[&[400159]],
            ),
            s(
                "Open the chest beside Rennala in the {l:140000|Raya Lucaria Grand Library} with the key: {g:8121|Dark Moon Ring}.",
                G(140000),
                &[&[114]],
            ),
            s(
                "Cross the Lake of Rot, lie in the coffin behind the {l:120108|Grand Cloister} and defeat {n:904620001|Astel, Naturalborn of the Void}.",
                G(120108),
                &[&[510080, 114]],
            )
            .note("Astel can be defeated before the ring is found, but the lift behind it moves only with the ring: the step is ticked once both are done."),
            s(
                "Go up to the Moonlight Altar. At the {l:621001|Cathedral of Manus Celes} drop into the hole and put the ring on Ranni's finger: {w:3090000|Dark Moon Greatsword}.",
                E(1035420706),
                &[&[1034509406]],
            ),
        ],
        ends: &[
            end(
                Done,
                "You wear her ring. Her blue sign after the last boss gives the Age of the Stars ending.",
                &[&[1034509406]],
            ),
            end(
                Failed,
                "Ranni has turned on you: the Amber Draught was tried on her (which also kills Seluvis), or she was attacked. The guides say atoning at the Church of Vows undoes it.",
                &[&[3741]],
            ),
        ],
        sure: "Flags from her talk scripts and the items' pickup flags. The talk with the doll has no flag here: its step is ticked by the key.",
    },
    Line {
        id: "blaidd",
        name: "Blaidd the Half-Wolf",
        npcs: &[121600],
        wiki: "Blaidd the Half-Wolf",
        dlc: false,
        met: &[&[1045379205], &[1044349255], &[3610]],
        dead: &[3603],
        steps: &[
            opt(
                "A howl sounds over the Mistwood. Learn the {g:9030|Finger Snap} gesture from Merchant Kalé at the Church of Elleh and use it below the ruin Blaidd howls from; talk to him.",
                E(1045370700),
                &[&[1045379205]],
            ),
            opt(
                "Defeat Bloodhound Knight Darriwil in the Forlorn Hound Evergaol and talk to Blaidd outside: {g:10161|Somber Smithing Stone [2]}. Talk once more for his tip to tell Iji that Blaidd sent you.",
                E(1044340710),
                &[&[1044349255]],
            )
            .note("He waits outside the evergaol only until he moves on (to Ranni's Rise, or past Radahn's fall)."),
            s(
                "Enter Ranni's service and speak with Blaidd at the foot of Ranni's Rise.",
                E(1034500740),
                &[&[3610]],
            )
            .note("Skipped by the game if Radahn has already fallen, as is the meeting in Siofra."),
            s(
                "Meet him in Siofra River, at the cliff east of the Siofra River Bank grace. He looks for a way into Nokron and sends you to Seluvis.",
                E(12020720),
                &[&[12029155], &[12029157], &[3611], &[3612], &[3613]],
            ),
            opt(
                "Seluvis sends you on to Sellen with {g:8143|Seluvis's Introduction}. Tell Blaidd what Sellen (or Iji) said about Radahn: he leaves for Redmane Castle.",
                E(12020720),
                &[&[12029157]],
            ),
            s(
                "Join the Radahn Festival at Redmane Castle (Blaidd waits in the plaza and can be called into the fight) and defeat Starscourge Radahn.",
                N(121600),
                &[&[3613], &[3614], &[3615], &[3616], &[1052389306]],
            ),
            opt(
                "Speak with Blaidd on the battlefield: he tells you where the star fell.",
                E(1052380726),
                &[&[1052389306]],
            )
            .note("He stays on the battlefield until you speak to him, hear the same from Iji, or take the Fingerslayer Blade."),
            opt(
                "Iji has locked Blaidd in the Forlorn Hound Evergaol: go in and free him.",
                E(1044350700),
                &[&[1044359256]],
            )
            .note("He is there only if Darriwil was defeated and you serve Ranni; the choice changes nothing at his end."),
            s(
                "When Ranni has left with her ring (the Dark Moon Ring taken and Astel defeated), Blaidd stands in front of Ranni's Rise, out of his mind. Put him to rest: {w:4060000|Royal Greatsword} and his armour.",
                E(1034500741),
                &[&[3617, 3603]],
            ),
        ],
        ends: &[end(Done, "Blaidd is dead by Ranni's Rise.", &[&[3617, 3603]])],
        sure: "The places and their order come from his stage flags, the talks from his talk script.",
    },
    Line {
        id: "iji",
        name: "War Counselor Iji",
        npcs: &[122401, 122400],
        wiki: "War Counselor Iji",
        dlc: false,
        met: &[&[1034499205], &[1034509355]],
        dead: &[3763],
        steps: &[
            opt(
                "Meet the giant smith on the road to Caria Manor, north of the Kingsrealm Ruins.",
                E(1034490700),
                &[&[1034499205]],
            ),
            opt(
                "If Blaidd gave you his tip after Darriwil, tell Iji that Blaidd sent you: the {a:6020|Carian Filigreed Crest} joins his shop.",
                E(1034490700),
                &[&[1034499212]],
            ),
            s(
                "Enter Ranni's service and speak with Iji's likeness in Ranni's Rise.",
                E(1034500720),
                &[&[1034509355]],
            ),
            opt(
                "After Radahn falls, talk to Iji on the road: he sends you to Nokron.",
                E(1034490700),
                &[&[1034499238]],
            )
            .note("This talk also moves Blaidd on from the battlefield."),
            opt(
                "Once you have seen Blaidd locked in the Forlorn Hound Evergaol, ask Iji why.",
                E(1034490700),
                &[&[1034499241]],
            ),
            s(
                "When Ranni has left with her ring and Blaidd lies dead by Ranni's Rise, tell Iji of Blaidd's death.",
                E(1034490700),
                &[&[1034499242]],
            )
            .note("He speaks of it only once Blaidd is dead."),
            s(
                "Leave and come back: Iji lies dead among Black Knife assassins. Take {g:8940|Iji's Bell Bearing} and {p:1301000|Iji's Mirrorhelm} from the anvil.",
                E(1034490700),
                &[&[400241], &[400240]],
            ),
        ],
        ends: &[end(
            Done,
            "Iji died at his anvil, his duty done.",
            &[&[3768], &[400241], &[400240]],
        )],
        sure: "Stage flags and the flags of his talk script, each with its line of dialogue.",
    },
    Line {
        id: "seluvis",
        name: "Preceptor Seluvis",
        npcs: &[130700],
        wiki: "Preceptor Seluvis",
        dlc: false,
        met: &[&[1034509305], &[1034509310], &[1034509312]],
        dead: &[3563],
        steps: &[
            s(
                "Enter Ranni's service and speak with Seluvis in Ranni's Rise.",
                E(1034500700),
                &[&[1034509305]],
            ),
            s(
                "Visit him in Seluvis's Rise and accept his task: he hands you {g:8164|Seluvis's Potion} for Nepheli.",
                E(1034500701),
                &[&[400140]],
            ),
            nr(
                "Decide who gets the potion, then tell Seluvis. Nepheli drinks it and becomes a puppet (her line ends); or Gideon takes it off your hands (nobody is harmed); or the Dung Eater drinks it once he sits bound in the sewers (his line ends, he becomes a puppet).",
                E(1034500701),
                &[&[1034509313], &[1034509332], &[1034509314]],
            )
            .note("Seluvis answers the same whichever way was taken, and his sorcery lessons open after it. The guides: Nepheli takes it only once she sits downstairs in the Roundtable Hold, the Dung Eater only once he is back in his cell after his invasion."),
            s(
                "Find his hidden cellar under the ruin between the rises (a false floor) and examine the message there.",
                E(1034500705),
                &[&[400146], &[1034509328]],
            ),
            s(
                "Ask Seluvis about his chambers: he lets you choose one puppet for free.",
                E(1034500701),
                &[&[1034509328]],
            ),
            s(
                "Ask him for another puppet and buy one with {g:1290|Starlight Shards}.",
                E(1034500701),
                &[&[1034509338]],
            )
            .note("He offers the second puppet only after a few reloads of the area, and speaks of his scheme only after one more is bought and a further reload or two."),
            s(
                "Ask about his scheme and say you are interested.",
                E(1034500701),
                &[&[1034509333]],
            ),
            s(
                "Bring him the {g:8142|Amber Starlight} from the hollow north-east of the Altus Highway Junction grace: {a:2000|Magic Scorpion Charm}.",
                E(1034500701),
                &[&[1034509335]],
            ),
            s(
                "Wait for him to brew it: {g:8166|Amber Draught}.",
                E(1034500701),
                &[&[400145]],
            )
            .note("Giving the draught to Ranni makes her your enemy and kills Seluvis; it is safe to keep. Once Ranni has the Fingerslayer Blade the draught can no longer be had."),
        ],
        ends: &[
            end(
                Done,
                "You hold the Amber Draught. Seluvis still dies once Ranni has the blade; his bell bearing and attire then lie in his rise.",
                &[&[400145]],
            ),
            end(
                Locked,
                "Seluvis is dead: he dies when Ranni is given the Fingerslayer Blade (or the Amber Draught). {g:8911|Seluvis's Bell Bearing} and his attire lie in his rise.",
                &[&[3569]],
            ),
        ],
        sure: "Flags from his talk script, each with its line of dialogue; the cellar's message is the pickup flag of an empty lot (400146).",
    },
    Line {
        id: "millicent",
        name: "Millicent",
        npcs: &[134800],
        wiki: "Millicent",
        dlc: false,
        met: &[&[1050389255], &[1050389227]],
        dead: &[4183],
        steps: &[
            s(
                "Sage Gowry in his shack in Caelid asks for the {g:8196|Unalloyed Gold Needle}: defeat Commander O'Neil in the Swamp of Aeonia, let Gowry mend the needle (it takes a reload), then give it to Millicent in the Church of the Plague.",
                E(1050380705),
                &[&[1050389255]],
            ),
            s(
                "Rest and talk to her again in the church: {a:1070|Prosthesis-Wearer Heirloom}.",
                E(1050380710),
                &[&[1050389257]],
            ),
            s("She has moved to Gowry's Shack: talk to her there.", E(1050380706), &[&[1050389266]]),
            s(
                "Take the {g:8977|Valkyrie's Prosthesis} from the chest in the Shaded Castle. Millicent stands at the cliff north of the Erdtree-Gazing Hill grace in the Altus Plateau: talk to her and give it to her.",
                E(1038510705),
                &[&[1038519257]],
            ),
            s(
                "Defeat the Godskin Apostle at the top of the Windmill Village. After a reload Millicent stands beside the Site of Grace there: talk to her until she has no more to say.",
                E(1042550700),
                &[&[1042559205]],
            ),
            s(
                "Talk to her at the Ancient Snow Valley Ruins, past the Grand Lift of Rold.",
                E(1051560705),
                &[&[1051569256]],
            ),
            s(
                "In Miquella's Haligtree she waits at the Prayer Room. Talk to her, then defeat the {n:904640300|Putrid Tree Spirit} in the rot pool below the Drainage Channel.",
                E(15000700),
                &[&[4193], &[4191], &[4194]],
            ),
            nr(
                "Come back to the pool: two signs lie there. Gold: help Millicent against her sisters ({a:2081|Rotten Winged Sword Insignia}). Red: turn on her and kill her for {a:1250|Millicent's Prosthesis}, which ends her line and gives no needle.",
                E(15000703),
                &[&[7610], &[7611]],
            ),
            s(
                "After helping her, reload and talk to her by the pool until she dies; take the {g:8196|Unalloyed Gold Needle} from where she lay.",
                E(15000703),
                &[&[400321]],
            )
            .note("After Malenia is defeated, the needle used on the flower in her arena becomes {g:2190|Miquella's Needle}, with a Somber Ancient Dragon Smithing Stone beside it."),
        ],
        ends: &[
            end(Done, "You stood by Millicent to the end.", &[&[4192]]),
            end(Done, "You killed Millicent as her challenger.", &[&[4194]]),
        ],
        sure: "Stage flags and her talk flags.",
    },
    Line {
        id: "fia",
        name: "Fia, Deathbed Companion",
        npcs: &[132200],
        wiki: "Fia",
        dlc: false,
        met: &[&[400331], &[4126], &[4127]],
        dead: &[4123],
        steps: &[
            s(
                "In the Roundtable Hold let Fia hold you and talk to her. Once the Radahn Festival has begun or a Site of Grace on the Altus Plateau is lit, she asks you to return a {g:8980|Weathered Dagger} to its owner.",
                E(11100740),
                &[&[400331]],
            ),
            nr(
                "Give the dagger to D, Hunter of the Dead, in the Roundtable Hold. Fia then kills him: D's own line ends here.",
                N(131900),
                &[&[11109625]],
            )
            .note("Once the Erdtree burns, Fia leaves for the Deeproot Depths by herself and D lies dead in the back room: the dagger can then no longer be given."),
            s(
                "Come back to the Roundtable Hold: Fia stands over D's body in the room behind the smith. Talk to her; she is gone after the next reload.",
                E(11100741),
                &[&[11109015], &[4127]],
            ),
            s(
                "In the Deeproot Depths defeat Fia's Champions at the {l:120300|Prince of Death's Throne}.",
                G(120300),
                &[&[12030800], &[4128], &[4129]],
            ),
            s(
                "Rest and talk to Fia: say you want to be held ({g:3361|Radiant Baldachin's Blessing}), talk in secret and give her the {g:8191|Cursemark of Death} (Ranni's line, Divine Tower of Liurnia).",
                E(12030702),
                &[&[12039161], &[12039157]],
            )
            .note("Killing her here ends the line without the rune."),
            s(
                "Reload and talk until she says goodbye, then reload again: she sleeps. Touch her to enter the dream and defeat Lichdragon Fortissax.",
                E(12030700),
                &[&[12030850]],
            ),
            s(
                "Take the {g:8183|Mending Rune of the Death-Prince} from her side.",
                E(12030700),
                &[&[9502]],
            ),
        ],
        ends: &[end(
            Done,
            "You hold the Mending Rune of the Death-Prince: the Age of the Duskborn ending is open.",
            &[&[9502]],
        )],
        sure: "Stage flags and talk flags.",
    },
    Line {
        id: "d",
        name: "D, Hunter of the Dead",
        npcs: &[131900],
        wiki: "D, Hunter of the Dead",
        dlc: false,
        met: &[&[1044399206], &[1045399206], &[4047]],
        dead: &[4043],
        steps: &[
            opt(
                "Meet D on the road by Summonwater Village in eastern Limgrave.",
                N(131900),
                &[&[1044399206], &[1045399206]],
            ),
            opt(
                "Defeat the Tibia Mariner in Summonwater Village and talk to D at the village's edge: he marks the gate to the Bestial Sanctum on your map.",
                N(131900),
                &[&[1045399206]],
            ),
            s(
                "D moves to the Roundtable Hold: after the Mariner and his map mark, or once a Site of Grace in Caelid or on the Altus Plateau is lit, or once you have met Gurranq. Talk to him there.",
                E(11100735),
                &[&[4047]],
            )
            .note("He sells his incantations only after you have met Gurranq."),
            nr(
                "Fia's {g:8980|Weathered Dagger} is his: handing it over gets D killed by Fia. Keeping it keeps him alive only until the Erdtree burns: then he lies dead in the back room all the same.",
                E(11100735),
                &[&[11109625]],
            ),
        ],
        ends: &[end(
            Done,
            "D lies dead in the Roundtable Hold. His body holds {g:8915|D's Bell Bearing} and the {p:600100|Twinned Armor}, which is for his brother in Nokron.",
            &[&[4048]],
        )],
        sure: "Stage flags and talk flags; his death by Fia, or when the Erdtree burns, is the line's end.",
    },
    Line {
        id: "d-brother",
        name: "D, Beholder of Death",
        npcs: &[131910],
        wiki: "D, Beholder of Death",
        dlc: false,
        met: &[&[12029016]],
        dead: &[4063],
        steps: &[
            s(
                "Take the {p:600100|Twinned Armor} from D's body in the Roundtable Hold, once Fia has killed him (Fia's line).",
                E(11100736),
                &[&[400349]],
            )
            .note("Killing D yourself also gives the armour, but then his brother turns on you after a rest and the line ends there: he drops the Twinned set and the Inseparable Sword."),
            s(
                "Give the armour to D's brother, who sits slumped on a ledge just outside the Valiant Gargoyles' arena in the Siofra Aqueduct, before the fight (on the way from the Aqueduct-Facing Cliffs).",
                E(12020710),
                &[&[12029016]],
            )
            .note("He teaches the Inner Order gesture for it. With the armour given and a rest, his gold summon sign lies on the way to the gargoyles."),
            s(
                "Finish Fia's line and take the {g:8183|Mending Rune of the Death-Prince}; after a rest he stands over Fia at the throne in the Deeproot Depths. Hear him out.",
                E(12030710),
                &[&[12039005]],
            ),
            opt(
                "After one more rest the {w:2090000|Inseparable Sword} and the Twinned set lie where he stood.",
                E(12030710),
                &[&[400348]],
            ),
        ],
        ends: &[end(Done, "D's brother has his revenge.", &[&[4067]])],
        sure: "Stage, talk and item flags, checked against the game's scripts (stage 29).",
    },
    Line {
        id: "rogier",
        name: "Sorcerer Rogier",
        npcs: &[132500],
        wiki: "Sorcerer Rogier",
        dlc: false,
        met: &[&[3906], &[3907], &[3908], &[10009605], &[10009606]],
        dead: &[3903],
        steps: &[
            opt(
                "Meet Rogier in the chapel of Stormveil Castle.",
                E(10000715),
                &[&[10009605], &[10009606]],
            ),
            s(
                "After Godrick falls, find him on the balcony of the Roundtable Hold and tell him of it: {w:5030000|Rogier's Rapier}.",
                E(11100755),
                &[&[11109520], &[400358]],
            ),
            s(
                "Defeat the {n:904640000|Ulcerated Tree Spirit} under Stormveil Castle (below the cellar's great face) and look at the bloodstain there. Then ask Rogier about the corpse under Stormveil.",
                E(10000291),
                &[&[11109521]],
            )
            .note("His question appears only once the Tree Spirit is defeated. Do not enter Ranni's service before his errand is done: he would only say farewell and fall asleep. Coming near the stain before Godrick falls makes Rogier leave the chapel."),
            s(
                "Take the {g:8172|Black Knifeprint} from the Black Knife Assassin behind the hidden wall in the {l:300500|Black Knife Catacombs} (Fia, asked in secret while she holds you, gives the {g:8190|Knifeprint Clue} to it) and give it to Rogier.",
                G(300500),
                &[&[11109527]],
            ),
            s(
                "Reload the Roundtable Hold: Rogier gives the knifeprint back and names Ranni. Ask him where she is.",
                E(11100755),
                &[&[11109506]],
            ),
            s(
                "Go to Ranni in her tower (Ranni's line): she turns you away. Tell Rogier that Ranni cast off her cursemark and hear his proposition.",
                E(11100755),
                &[&[11109518]],
            ),
            s(
                "Enter Ranni's service (she takes you now), then talk to Rogier once more: he feels a deep sleep coming.",
                E(11100755),
                &[&[11109532], &[3908]],
            ),
            s(
                "Reload: he sleeps and does not answer. Once you have seen him asleep and reloaded again he is dead: {g:8223|Rogier's Letter}, {g:8941|Rogier's Bell Bearing} and his attire lie on his chair.",
                E(11100755),
                &[&[3909], &[400356], &[400359]],
            ),
        ],
        ends: &[
            end(
                Locked,
                "Rogier's errand is closed before it was done: you took Ranni's offer of service or gave her the blade first, or the Erdtree burned. He says farewell and falls asleep; his letter, bell bearing and attire are still left on his chair.",
                &[
                    &[3908, -11109518],
                    &[3909, -11109518],
                    &[1034509410, -11109518],
                    &[1034509431, -11109518],
                ],
            ),
            end(Done, "Rogier sleeps his last sleep.", &[&[3909]]),
        ],
        sure: "Stage flags and the flags of his talk script, each with its line of dialogue.",
    },
    Line {
        id: "sellen",
        name: "Sorceress Sellen",
        npcs: &[131600, 111100, 111000],
        wiki: "Sorceress Sellen",
        dlc: false,
        met: &[&[1044369202], &[1044369234], &[1044369206]],
        dead: &[3463],
        steps: &[
            s(
                "Talk to Sellen in the cellar of the Waypoint Ruins in Limgrave and become her apprentice ({g:9017|Nod In Thought} gesture).",
                E(1044360700),
                &[&[60817]],
            ),
            s(
                "Find {n:111100|Primeval Sorcerer Azur} on Mt. Gelmir, north of the Hermit Village: {g:4200|Comet Azur}.",
                E(1037530700),
                &[&[400440]],
            ),
            s(
                "Show Comet Azur to Sellen, ask for her story, agree to journey with her and take her request to find Lusat: {g:8169|Sellian Sealbreaker}.",
                E(1044360700),
                &[&[1044369227]],
            ),
            opt(
                "With the Sealbreaker, open the hidden Sellia Hideaway in Caelid and find {n:111000|Primeval Sorcerer Lusat}: {g:4220|Stars of Ruin}.",
                E(31110700),
                &[&[400430]],
            )
            .note("Can wait until the very end, but Sellen's last change needs it."),
            opt(
                "Tell Sellen where Lusat is ({g:1290|Starlight Shards}): in the Waypoint Ruins, or later in her new body.",
                N(131600),
                &[&[1044369228], &[14009263]],
            )
            .note("Needed for her last change in the library."),
            s(
                "After Starscourge Radahn falls, talk to Sellen in the Waypoint Ruins again: she tells you where her real body is.",
                E(1044360700),
                &[&[1044369222]],
            )
            .note("She speaks of it only if she has given you her request to find Lusat."),
            s(
                "Go to the Witchbane Ruins on the Weeping Peninsula: Sellen's real body hangs in the cellar. Take {g:8144|Sellen's Primal Glintstone}.",
                E(1041330700),
                &[&[400100]],
            ),
            s(
                "Carry the glintstone to her new body in the hidden cellar of the ruin between Ranni's Rise and Seluvis's Rise (a false floor, then a hidden wall).",
                E(1034500705),
                &[&[1034509256]],
            ),
            nr(
                "After Rennala is defeated, two signs lie before the Grand Library of Raya Lucaria. Gold: fight for Sellen against Jerren ({p:940000|Eccentric's Hood} and its set). Red: fight for Jerren, which kills Sellen ({p:834000|Witch's Glintstone Crown}, {g:8913|Sellen's Bell Bearing}).",
                G(140000),
                &[&[7608], &[7609]],
            )
            .note("Jerren's death by any other means (he can be killed at the Witchbane Ruins) brings Sellen to the library as well, without the fight."),
            s(
                "If you stood by Sellen, talk to her in the library: {w:1070000|Glintstone Kris}.",
                E(14000710),
                &[&[400101], &[3469]],
            ),
            s(
                "Once she knows where Lusat is, reload: she has changed. Her {p:834000|Witch's Glintstone Crown} lies in the bookshelf room, and Azur's and Lusat's attire where the masters sat.",
                E(14000711),
                &[&[3469]],
            )
            .note("If she does not change, Lusat has not been found and reported yet (the two optional steps)."),
        ],
        ends: &[
            end(Done, "Sellen sits in Rennala's place, a ball of scholars' heads.", &[&[3469]]),
            end(Done, "You fought for Jerren: Sellen is dead.", &[&[7608]]),
        ],
        sure: "Item flags, stage flags and the flags of her talk scripts; the apprenticeship is the gesture's own flag.",
    },
    Line {
        id: "jerren",
        name: "Castellan Jerren",
        npcs: &[131200, 131201],
        wiki: "Castellan Jerren",
        dlc: false,
        met: &[&[1051369235], &[1051369204], &[3368], &[1051369205]],
        dead: &[3363],
        steps: &[
            opt(
                "Before the festival, meet Jerren in Redmane Castle. If you serve Ranni, ask him about Iji and then Iji about Jerren: that starts the festival.",
                N(131200),
                &[&[1051369205], &[1051369210]],
            ),
            s(
                "Jerren announces the Radahn Festival in Redmane Castle ({g:9021|Heartening Cry} gesture). Defeat Starscourge Radahn.",
                N(131200),
                &[&[3367], &[3368], &[3369], &[3370]],
            ),
            s(
                "Talk to him in the castle afterwards until he says he is leaving.",
                N(131200),
                &[&[1051369235], &[1051369204], &[3368], &[3369], &[3370]],
            )
            .note("Without this talk he leaves only when another great boss has fallen; he must have left before he can turn up at the Witchbane Ruins."),
            opt(
                "Once {g:8144|Sellen's Primal Glintstone} has been taken at the Witchbane Ruins, Jerren stands there: talk to him.",
                E(1041330710),
                &[&[1041339255]],
            ),
            nr(
                "Once the glintstone is in Sellen's new body and Rennala is defeated, two signs lie before the Grand Library of Raya Lucaria: the red sign fights for Jerren (Sellen dies), the gold sign for Sellen (Jerren dies and leaves his attire).",
                G(140000),
                &[&[7608], &[7609]],
            ),
            opt(
                "If you fought for him, talk to Jerren at the library: {g:10140|Ancient Dragon Smithing Stone}.",
                E(14000717),
                &[&[400400], &[14009356]],
            ),
        ],
        ends: &[
            end(
                Done,
                "You fought for Jerren: he waits at the Grand Library until you have spoken to him, then goes his way.",
                &[&[7608]],
            ),
            end(Done, "You fought for Sellen: Jerren is dead.", &[&[7609]]),
        ],
        sure: "Stage flags and talk flags; shares the fight at the library with Sellen's line.",
    },
    Line {
        id: "thops",
        name: "Sorcerer Thops",
        npcs: &[133300],
        wiki: "Thops",
        dlc: false,
        met: &[&[1039399206], &[1039399205], &[1039399207]],
        // 3803 also comes on when he moves to the academy: no dead flag,
        // the death in the church is an end of its own.
        dead: &[],
        steps: &[
            s(
                "Talk to Thops in the Church of Irith in Liurnia and give him the 10 runes he asks for: he opens his shop and tells of the {g:8109|Academy Glintstone Key} he longs for.",
                E(1039390700),
                &[&[1039399206]],
            ),
            s(
                "Take the second {g:8174|Academy Glintstone Key} from the chandelier of the Church of the Cuckoo in Raya Lucaria (reached over the rooftops) and give it to him: he teaches the {g:9045|Erudition} gesture.",
                E(1039390700),
                &[&[1039399220]],
            )
            .note("He does not take the key found by the dragon at the academy's gate: with only that one he sends you on to the academy."),
            s(
                "After the next rest or reload, find him at a desk outside the Schoolhouse Classroom in the academy: {g:8919|Thops's Bell Bearing}, his staff and {g:4630|Thops's Barrier}.",
                E(14000740),
                &[&[400362]],
            ),
            opt(
                "Once he has left the Church of Irith, a scarab there drops the {s:31000|Ash of War: Thops's Barrier}.",
                E(1039390700),
                &[&[540206]],
            ),
        ],
        // He dies at either end: his bell bearing lies on his body.
        ends: &[
            end(Done, "Thops reached the academy and died at his studies.", &[&[400362]]).dies(),
            end(
                Failed,
                "Thops was killed in the Church of Irith: he never reaches the academy.",
                &[&[3803, 3805]],
            )
            .dies(),
        ],
        sure: "Read from his talk script and stage event: the gift of runes, the second key (the first is refused) and the move at the next reload. Not sure: what a Thops killed in the church leaves behind.",
    },
    Line {
        id: "latenna",
        name: "Latenna the Albinauric",
        npcs: &[122800, 121900],
        wiki: "Latenna the Albinauric",
        dlc: false,
        met: &[&[1036419209], &[1036419205]],
        dead: &[4103],
        steps: &[
            s(
                "In the Village of the Albinaurics, go up the slope past the village's Site of Grace and strike the large pot beside the perfumer: it is {n:121900|Old Albus}. Talk to him: he gives the {g:8176|Haligtree Secret Medallion (Right)}.",
                E(1035420700),
                &[&[400130]],
            ),
            s(
                "Go through the Lakeside Crystal Cave to the Slumbering Wolf's Shack, show Latenna the medallion and agree to hear her request: she joins you as {g:204000|Latenna the Albinauric}.",
                E(1036410700),
                &[&[1036419209]],
            )
            .note("Do this before taking the {g:8175|Haligtree Secret Medallion (Left)} in Castle Sol: with that half picked up first she is gone from the shack, only her ashes lie there, and her line cannot be finished."),
            s(
                "Take the left half of the medallion in Castle Sol (after Commander Niall), ride the Grand Lift of Rold with the secret medallion to the Consecrated Snowfield, and at the Apostate Derelict call Latenna beside the great Albinauric woman and talk to her: {g:10168|Somber Ancient Dragon Smithing Stone}.",
                E(1047580705),
                &[&[1047589205]],
            ),
        ],
        ends: &[
            end(Done, "Latenna has reached her kin.", &[&[1047589205]]),
            end(
                Locked,
                "The left half of the medallion was taken before Latenna joined you: her ashes lie in the shack, but she can no longer be brought to her kin.",
                &[&[1036419215], &[1051587800, -1036419209]],
            ),
            end(Failed, "Latenna was killed: no ashes, and the stone at the end is lost.", &[&[4103]]),
        ],
        sure: "Flags from her talk script, her shack's event and her two places. Her dead flag does not come on when she becomes ashes.",
    },
    Line {
        id: "alexander",
        name: "Alexander, Warrior Jar",
        npcs: &[122000],
        wiki: "Iron Fist Alexander",
        dlc: false,
        met: &[
            &[1043399311],
            &[1043399307],
            &[1043399313],
            &[32009205],
            &[1051369255],
            &[1051369265],
        ],
        dead: &[3663],
        steps: &[
            s(
                "A voice calls for help south-west of the Saintsbridge grace in Limgrave: Alexander is stuck in a hole. Agree to help, hit him from behind with something heavy and talk to him: the {g:9028|Triumphant Delight} gesture and {g:1210|Exalted Flesh}.",
                E(1043390710),
                &[&[1043399307]],
            )
            .note("Can be left out: the Radahn Festival moves him on either way, and he introduces himself there."),
            opt(
                "He rests in the Gael Tunnel, by its rear entrance on the Limgrave side, behind a door that opens only from inside the tunnel (entered from Caelid): talk to him.",
                E(32070700),
                &[&[32009205], &[32009206]],
            ),
            opt(
                "At the Radahn Festival he waits in the plaza of Redmane Castle; talk to him there, and call him to the fight.",
                E(1051360705),
                &[&[1051369255]],
            ),
            s(
                "After Radahn falls, talk to him twice just south of the Starscourge Radahn grace, among the wreckage of the battlefield.",
                E(1052380706),
                &[&[1051369266]],
            ),
            opt(
                "He is stuck again on the cliff above Jarburg, south of the Carian Study Hall. Throw an {g:380|Oil Pot} at him, hit him from behind and talk to him: three {g:1210|Exalted Flesh}.",
                E(1039440700),
                &[&[1039449209]],
            )
            .note("Can be left out: he moves to Mt. Gelmir as soon as you come near his lava pool there."),
            s(
                "He bathes in the lava south of Fort Laiedd on Mt. Gelmir: talk to him for the {p:1120000|Jar} helmet.",
                E(1035530700),
                &[&[1035539205]],
            ),
            s(
                "After the Fire Giant (he can be called to that fight), he waits on a floating platform in Crumbling Farum Azula, past the Dragon Temple Lift. Accept the duel: {a:1231|Shard of Alexander} and {g:8222|Alexander's Innards}.",
                E(13000700),
                &[&[400174]],
            ),
        ],
        ends: &[
            end(Done, "Alexander fell as the warrior he wished to be.", &[&[400174]]),
            end(
                Failed,
                "Alexander was killed before his last duel: only a {a:1230|Warrior Jar Shard} is left.",
                &[&[3663]],
            ),
        ],
        sure: "Stage flags and talk flags from his scripts: the talk after Radahn and the talk on Mt. Gelmir move him on; the hole in Limgrave, the Gael Tunnel, the plaza and Jarburg can be left out.",
    },
    Line {
        id: "jar-bairn",
        name: "Jar-Bairn",
        npcs: &[122600],
        wiki: "Jar-Bairn",
        dlc: false,
        met: &[&[1039449258], &[3826], &[3827]],
        dead: &[3823],
        steps: &[
            s(
                "Talk to the little jar on the steps of Jarburg, below the Carian Study Hall, until it has nothing new to say (rest in between).",
                N(122600),
                &[&[1039449258]],
            )
            .note("Its later talks need Alexander: talk to him once, wherever he is."),
            s(
                "Once you have talked to Alexander and Diallos has reached the Volcano Manor, Jar-Bairn speaks of poachers: hear it out. Only this talk brings Diallos to Jarburg.",
                N(122600),
                &[&[1039449263]],
            ),
            s(
                "With Diallos in Jarburg as its potentate, come back to the village five times (every arrival or rest there counts): the poachers raid it.",
                N(122600),
                &[&[1039449278], &[3827]],
            ),
            s(
                "After the raid and Diallos's death, talk to Jar-Bairn.",
                N(122600),
                &[&[1039449270], &[3828]],
            ),
            s(
                "After Alexander's duel, give Jar-Bairn {g:8222|Alexander's Innards} and hear him out: he sets out, and after a rest the {a:2210|Companion Jar} lies on his steps.",
                N(122600),
                &[&[1039449291], &[3829]],
            )
            .note("He takes the innards whenever Diallos is dead or gone, also without the raid. Not sure the Companion Jar is left then too (the guides say so)."),
        ],
        ends: &[
            end(Done, "Jar-Bairn left Jarburg to become a warrior.", &[&[3829]]),
            end(Failed, "Jarburg has turned on you: a living jar or Diallos was killed there.", &[&[3822]]),
        ],
        sure: "Stage and talk flags read from the game's scripts (stage 29); needs Alexander's and Diallos's lines. Not sure how many jars must be harmed before the village turns.",
    },
    Line {
        id: "boc",
        name: "Boc the Seamster",
        npcs: &[122310, 122300],
        wiki: "Boc the Seamster",
        dlc: false,
        met: &[&[1043379356], &[3946], &[3947]],
        dead: &[3943],
        steps: &[
            s(
                "A small tree calls out beside the road south-east of the Agheel Lake North grace: hit it. It is Boc; hear him out for ten {g:20760|Mushroom}.",
                E(1043370750),
                &[&[1043379356]],
            ),
            s(
                "Defeat the Demi-Human Chiefs in the Coastal Cave for the {g:8163|Tailoring Tools} and the {g:8161|Sewing Needle}; Boc lies beside the grace just inside the cave. Give him his needle.",
                E(31150700),
                &[&[31159206]],
            ),
            s(
                "Rest at the Lake-Facing Cliffs: Boc sews there. He follows to the East Raya Lucaria Gate, the Altus Highway Junction and the East Capital Rampart, each time once you rest at that grace.",
                N(122310),
                &[&[1039409264], &[1036489213], &[1039519209], &[11109819]],
            )
            .note("In the Ashen Capital the East Capital Rampart is a new grace: light it and rest there to see him again."),
            s(
                "With a piece of a demigod's armour in your inventory, hear his worry and bring him the {g:8162|Gold Sewing Needle} from the chest in the Church of Vows. He takes it at any of his graces but the Lake-Facing Cliffs.",
                N(122310),
                &[&[1036489208]],
            ),
            opt(
                "At the Altus Highway Junction or the East Capital Rampart, once he has the gold needle, let him call you lord: the {g:9005|My Lord} gesture.",
                N(122310),
                &[&[1039519206]],
            ),
            nr(
                "At the East Capital Rampart, with Rennala defeated and the gold needle given, he asks about being born again. A {g:8185|Larval Tear} has him reborn at Rennala's, where he dies; telling him what you really think sends him off to die outside the Grand Library. Use the prattling pate \"You're Beautiful\" (Hermit Village) beside him instead and he stays as he is.",
                E(11000710),
                &[&[1039409260], &[3948], &[3949]],
            )
            .note("The pate works at any of his graces, and after the tear only until the area is loaded again."),
        ],
        ends: &[
            end(Done, "Boc is content to be himself.", &[&[1039409260]]),
            end(Failed, "Boc was reborn at Rennala's and did not live.", &[&[3948]]),
            end(
                Failed,
                "Boc went to be reborn on his own and died outside the Grand Library.",
                &[&[3949]],
            ),
        ],
        sure: "Stage flags, talk flags and the events of his four graces. Not checked: his free alterations and Melina's words about him.",
    },
    Line {
        id: "patches",
        name: "Patches",
        npcs: &[130900],
        wiki: "Patches",
        dlc: false,
        met: &[&[31009206], &[3686], &[3687], &[3689]],
        dead: &[3683],
        steps: &[
            s(
                "In the Murkwater Cave, open the chest: Patches attacks. Stop hitting him when he yields and forgive him: the {g:9019|Grovel For Mercy} gesture, and his shop from then on.",
                E(31000800),
                &[&[31009206]],
            )
            .note("Killing him ends the line; he then leaves only his bell bearing."),
            opt(
                "Unless you join the Volcano Manor first, he turns up along the way: at the Scenic Isle once you are in Liurnia, then at a cliff's edge on Mt. Gelmir once you are on the Altus Plateau, where he kicks you down. Ask him about the trapped chest in his cave for the {g:9016|Calm Down!} gesture.",
                N(130900),
                &[&[1037549210]],
            ),
            s(
                "Join the Volcano Manor before Rykard is defeated: Patches then lounges in its hall.",
                E(16000710),
                &[&[3689]],
            )
            .note("If Rykard falls while Patches is not in the manor, he is gone for good."),
            opt(
                "Once a first request for Tanith is done he has one of his own: take the {g:8167|Letter to Patches}, defeat Great Horned Tragoth at the Ruin-Strewn Precipice, report to Patches, and after a reload ask for your reward: {w:20030000|Magma Whip Candlestick}.",
                E(16000710),
                &[&[400182]],
            )
            .note("Report before Rykard is defeated: after that the request is closed and Patches is about to leave the manor."),
            s(
                "After Rykard is defeated, talk to Patches in the manor once more. After a reload he sits wounded in the Shaded Castle, outside the boss's hall: he hands you the {g:8168|Dancer's Castanets} for Tanith.",
                E(1039540700),
                &[&[400181]],
            )
            .note("Not sure: the guides say any hit kills him here."),
            s(
                "After another reload, go back to the Murkwater Cave: Patches jumps you once more. Spare him again: the {g:9032|Patches' Crouch} gesture, and his shop is back.",
                E(31000850),
                &[&[31009256]],
            )
            .note("Tanith turns the castanets down; offering them is not needed for his return."),
        ],
        ends: &[
            end(Done, "Patches is back in his cave, selling as ever.", &[&[3692]]),
            end(
                Failed,
                "Patches is dead or gone: killed, or not in the Volcano Manor when Rykard fell.",
                &[&[3683]],
            ),
        ],
        sure: "Stage flags, talk flags and item flags. Not sure: which of his talks gives the first two gestures, and where his things lie when he is gone.",
    },
    Line {
        id: "irina",
        name: "Irina of Morne",
        npcs: &[131000, 131100, 131101],
        wiki: "Irina",
        dlc: false,
        met: &[&[1045349205], &[1045349207], &[1043319206]],
        dead: &[],
        steps: &[
            s(
                "Talk to Irina by the road south of the Bridge of Sacrifice and agree to deliver {g:8131|Irina's Letter}.",
                E(1045340700),
                &[&[1045349207]],
            ),
            s(
                "Give the letter to her father, {n:131100|Castellan Edgar}, on the ramparts of Castle Morne; he also has a {a:6070|Sacrificial Twig} for you.",
                E(1043310705),
                &[&[1043319206]],
            ),
            s(
                "Defeat the Leonine Misbegotten at the foot of the castle (before or after the letter) and tell Edgar.",
                E(1043310705),
                &[&[1043319207]],
            ),
            s(
                "Go back to where Irina sat: Edgar kneels by her body. Talk to him.",
                E(1045340705),
                &[&[1045349255], &[3409]],
            ),
            s(
                "Edgar invades at the Revenger's Shack in western Liurnia. Defeat him: {g:1240|Shabriri Grape}, his halberd and five {g:1235|Raw Meat Dumpling}.",
                E(1033440700),
                &[&[1033440180]],
            ),
        ],
        ends: &[
            end(Done, "Irina and Edgar are both gone.", &[&[1033440180]]),
            end(
                Failed,
                "Irina died by your hand: Edgar turns on you, and Hyetta never appears.",
                &[&[3383, 3385]],
            ),
        ],
        sure: "Stage flags of both. Irina dies once you hold her letter and one of these is true: the letter is delivered, Edgar is dead, a Site of Grace in Liurnia is lit, or Godrick is defeated. Not sure: what an Edgar killed early leaves.",
    },
    Line {
        id: "hyetta",
        name: "Lightseeker Hyetta",
        npcs: &[131010, 131011],
        wiki: "Hyetta",
        dlc: false,
        met: &[&[1039409205], &[1039409206], &[3388]],
        dead: &[],
        steps: &[
            s(
                "After Irina's death (see her line), Hyetta sits at the Lake-Facing Cliffs past Stormveil. Give her a {g:1240|Shabriri Grape} (one lies in Stormveil Castle): she teaches the {g:9010|As You Wish} gesture.",
                E(1039400701),
                &[&[1039409206]],
            ),
            s(
                "At the Purified Ruins in Liurnia, give her a second grape (in the ruins' cellar).",
                E(1038410710),
                &[&[1038419205]],
            ),
            s(
                "At the Gate Town Bridge, give her the third grape (from Edgar the Revenger) and tell her that the grapes are human eyes. Then load the area again (a rest will do) and talk to her once more in the same spot: only then does she move on.",
                E(1038430700),
                &[&[1038439209]],
            ),
            s(
                "At the Bellum Church, give her the {g:8126|Fingerprint Grape}, taken from Festering Fingerprint Vyke who invades by the Church of Inhibition.",
                E(1036490700),
                &[&[1036499207]],
            ),
            nr(
                "Below the capital's sewers, behind the Frenzied Flame Proscription's door (it opens only to bare skin), accept the Frenzied Flame, then talk to Hyetta there: {w:34090000|Frenzied Flame Seal}.",
                E(35000700),
                &[&[35009209]],
            )
            .note("Taking the Frenzied Flame closes every other ending unless Miquella's Needle is used later (Millicent's line)."),
        ],
        ends: &[
            end(Done, "Hyetta served as your finger maiden and burned.", &[&[3393]]),
            end(
                Locked,
                "Irina died by your hand before Hyetta could take her place.",
                &[&[3383, 3385]],
            ),
            end(Failed, "Hyetta was killed.", &[&[3383, -3385]]),
        ],
        sure: "Stage flags and talk flags. Her scripts ask for no boss to be defeated before the last step (a guide names Morgott). Not sure: the Frenzyflame Stones the guides list with the seal.",
    },
    Line {
        id: "nepheli",
        name: "Nepheli Loux, Warrior",
        npcs: &[133400],
        wiki: "Nepheli Loux",
        dlc: false,
        met: &[&[10009705], &[11109906], &[1034429205], &[10009714], &[10009715]],
        dead: &[4223],
        steps: &[
            opt(
                "Meet Nepheli in Stormveil Castle, in the room before the Secluded Cell, and hear her out twice: her sign for the fight with Godrick appears. Call her to that fight and she has a gift for you later.",
                E(10000730),
                &[&[10009705]],
            ),
            s(
                "After Godrick falls, and once Gideon has gone to his study, she stands in the Roundtable Hold: talk to her until she leaves for Liurnia. If she fought Godrick beside you: {a:1030|Arsenal Charm}.",
                E(11100780),
                &[&[11109909], &[4227]],
            ),
            s(
                "Find her under the bridge on the way up to the Village of the Albinaurics in Liurnia, talk to her, and defeat the Omenkiller of the village (she can be called to the fight).",
                E(1034420700),
                &[&[1034429205, 1035420800], &[4228]],
            )
            .note("Do this before the Erdtree is set alight at the Forge of the Giants: she vanishes if she is not back in the Hold by then."),
            s(
                "Back in the Roundtable Hold she sits downstairs, shaken. Talk to her, ask Gideon about her despair, then tell her what you heard.",
                E(11100781),
                &[&[11109916]],
            ),
            nr(
                "Give her {g:8194|The Stormhawk King} (from the Chapel of Anticipation, reached by the Four Belfries); she takes it only once Roderika is a spirit tuner. Seluvis's Potion instead makes her his puppet and ends her line.",
                E(11100781),
                &[&[11109921], &[11109919], &[4229], &[4230]],
            )
            .note("Give it before Maliketh is defeated: after that she is gone from the Hold."),
            s(
                "After Morgott is defeated, visit Stormveil Castle a few times (rest at the Godrick the Grafted grace or load the area again) until Nepheli stands in Godrick's throne room: {g:10140|Ancient Dragon Smithing Stone}. Kenneth Haight joins her if his own line reached Fort Haight.",
                E(10000732),
                &[&[400422], &[10009715]],
            ),
        ],
        ends: &[
            end(Failed, "Nepheli drank Seluvis's Potion and is his puppet.", &[&[4230]]),
            end(Done, "Nepheli rules Limgrave from Stormveil.", &[&[400422], &[10009715]]),
            end(
                Failed,
                "Nepheli is gone: the Erdtree was set alight before she was back in the Hold, or Maliketh fell before she had the Stormhawk King.",
                &[&[4223]],
            ),
        ],
        sure: "Stage flags, talk flags and her stage event. Neither Kenneth nor Gostoc is asked for by her scripts. Not sure: which talk in the Hold hands over the charm.",
    },
    Line {
        id: "kenneth",
        name: "Kenneth Haight, Limgrave Heir",
        npcs: &[132100],
        wiki: "Kenneth Haight",
        dlc: false,
        met: &[&[1045389205], &[1045389207], &[3586]],
        dead: &[3583],
        steps: &[
            s(
                "Kenneth calls from the top of a ruin north of the Mistwood Outskirts: he wants Fort Haight taken back.",
                E(1045380700),
                &[&[1045389205], &[1045389207]],
            ),
            s(
                "Defeat the knight commander on the roof of Fort Haight and report to Kenneth: {w:1150000|Erdsteel Dagger}.",
                E(1045380700),
                &[&[400221], &[1045389222]],
            ),
            s(
                "Talk to him again and pledge your service when he asks: after a rest or reload he has moved into the fort.",
                E(1045380700),
                &[&[1045389222]],
            ),
            s(
                "Visit him in Fort Haight and hear his disappointment.",
                E(1046360700),
                &[&[1046369205]],
            )
            .note("Needed for the last step: without this talk he does not come to Stormveil."),
            s(
                "Once Nepheli stands in Godrick's throne room in Stormveil (see her line), Kenneth serves her there.",
                E(10000725),
                &[&[3587]],
            ),
        ],
        ends: &[
            end(Done, "Kenneth has found a lord worth serving.", &[&[3587]]),
            end(Failed, "Kenneth was killed; he leaves a {g:10010|Golden Seed}.", &[&[3583]]),
        ],
        sure: "Stage flags and talk flags.",
    },
    Line {
        id: "gideon",
        name: "Sir Gideon Ofnir, the All-Knowing",
        npcs: &[132400, 133900],
        wiki: "Sir Gideon Ofnir, the All-Knowing",
        dlc: false,
        met: &[&[11109658], &[11109661], &[11109660], &[11109662]],
        dead: &[3963],
        steps: &[
            opt(
                "On an early visit to the Roundtable Hold, Gideon sits at the table beside the Table of Lost Grace: hear him out twice and he withdraws to his study.",
                E(11100750),
                &[&[11109659]],
            ),
            s(
                "After a shardbearer is defeated and you have had your audience with the Two Fingers, talk to him in his study until he welcomes you and speaks of the Great Runes: from then on he tells of each demigod.",
                E(11100751),
                &[&[11109664]],
            ),
            opt(
                "Once you hold either half of the Haligtree medallion, {n:133900|Ensha of the Royal Remains} attacks on your next visit to the Hold; afterwards Gideon speaks of him and of the medallions.",
                E(11100751),
                &[&[11109656]],
            ),
            opt(
                "Tell him what you find: {g:9421|Fevor's Cookbook [3]} for Mohgwyn Palace, {g:6260|Black Flame's Protection} for the Haligtree, {g:6760|Law of Causality} for Mohg, {g:6490|Lord's Divine Fortification} for Malenia.",
                E(11100751),
                &[&[68210, 400282, 400285, 400283]],
            )
            .note("His talks close when Maliketh is defeated: he leaves the Hold then."),
            s(
                "When the capital lies in ash, Gideon bars the way to the Erdtree in the Erdtree Sanctuary of Leyndell. Defeat him.",
                E(11050850),
                &[&[510060]],
            ),
        ],
        ends: &[end(Done, "Gideon is defeated.", &[&[510060]])],
        sure: "Talk flags from his script and his stage event. Not sure: which report earns which of the four gifts (taken from the guides; the gifts themselves are in his script).",
    },
    Line {
        id: "rya",
        name: "Rya the Scout",
        npcs: &[131300, 131310],
        wiki: "Rya the Scout",
        dlc: false,
        met: &[&[1037429205], &[1037429210], &[3426], &[3427]],
        dead: &[3423],
        steps: &[
            s(
                "Rya stands in a pavilion by the lake in Liurnia, north of the Laskyar Ruins. Accept her request, get {g:8136|Rya's Necklace} back from the Blackguard in the Boilprawn Shack (buy it: killing him ends his line) and give it to her: {g:8137|Volcano Manor Invitation}.",
                E(1037420700),
                &[&[1037429210]],
            )
            .note("Can be skipped: she is in the manor's drawing room once you join. But joining the Volcano Manor before you have accepted her request here closes the Blackguard's shop and line for good."),
            s(
                "Meet her again on the Altus Plateau (at the top of the Grand Lift of Dectus, or by the Lux Ruins at the Erdtree-Gazing Hill, by the way you came) and let her take you to the Volcano Manor.",
                N(131300),
                &[&[1038519205], &[3427]],
            )
            .note("Can be skipped: walking to the manor and joining does the same."),
            s(
                "After the manor's first hunt, talk to her in the drawing room until she asks about noises behind the walls. Rest: she is in the room across the corridor in her serpent form. Talk to her there.",
                E(16000720),
                &[&[16009306], &[3428]],
            )
            .note("Do this and the next two steps before Rykard is defeated: with Rykard dead before she has the Serpent's Amnion she is gone for good."),
            s(
                "After the second hunt she is troubled. Take the hidden way behind an illusory wall of the manor's guest rooms down to the Prison Town Church, come back and tell her what the manor hides.",
                G(160003),
                &[&[16009318]],
            ),
            s(
                "Bring her the {g:8129|Serpent's Amnion} from the Temple of Eiglay, past the Godskin Noble.",
                E(16000720),
                &[&[16009319], &[3429]],
            ),
            nr(
                "She hides in a room high in the manor, reached from the Temple of Eiglay's balcony. Hear her out twice: she asks you to kill her. Kill her, refuse, or give her the {g:8128|Tonic of Forgetfulness}: Tanith hands it over when you tell her that Rya is gone, as long as the manor's third hunt is not done.",
                E(16000722),
                &[&[16009327], &[16009328], &[3423, 3429], &[3430], &[3431, 16009319]],
            )
            .note("A refusal counts once you have talked to her again after Rykard's death. After Rykard the tonic lies on Tanith's chair in the manor."),
            s(
                "{a:6060|Daedicar's Woe}: killed, she drops it. Spared, talk to her in the hidden room after Rykard's death and rest: it lies there with her letter. With the tonic she is back in the drawing room after Rykard, once the other guests have left it: talk to her, rest, and it lies where she stood.",
                At::None,
                &[&[400091]],
            ),
        ],
        ends: &[
            end(Failed, "Rykard died before Rya had the Serpent's Amnion: she is gone.", &[&[3431, -16009319]]),
            end(Done, "Rya drank the tonic and forgot; she stays at the manor.", &[&[3431, 16009327], &[400091, 16009327]]),
            end(Done, "You spared Rya and she left the manor on her own.", &[&[3431, 16009328]]),
            end(Done, "You killed Rya as she asked.", &[&[3423, 3429]]),
            end(Done, "Rya's story at the Volcano Manor is over.", &[&[400091]]),
        ],
        sure: "Stage, talk and event flags read from the game's scripts (stage 29); the three outcomes are told apart by the tonic's and the refusal's talk flags.",
    },
    Line {
        id: "tanith",
        name: "Tanith and the Volcano Manor's hunts",
        npcs: &[130000],
        wiki: "Tanith, Volcano Manor Proprietress",
        dlc: false,
        met: &[&[16009255], &[16009206], &[3106]],
        dead: &[3103],
        steps: &[
            nr(
                "Join the Volcano Manor: accept Tanith's offer and take the {g:8134|Drawing-Room Key}. The first {g:8127|Letter from Volcano Manor} lies on the drawing room's table, with the {g:112|Recusant Finger}.",
                E(16000700),
                &[&[400073]],
            )
            .note("All the manor's requests must be done before Rykard is defeated, whether by Tanith's audience or on foot through the dungeon: his death closes the manor."),
            s(
                "First hunt: invade and defeat Old Knight Istvan at the red mark by the colosseum on Stormhill in Limgrave, north of the Warmaster's Shack. Report to Tanith: {g:4800|Magma Shot}, and the second letter appears.",
                E(1042390700),
                &[&[400076]],
            ),
            s(
                "Second hunt: Rileigh the Idle on the Altus Plateau, at the bottom of the gorge that leads to the Shaded Castle. Report to Tanith: {w:9080000|Serpentbone Blade}.",
                E(1039530700),
                &[&[400077]],
            ),
            opt(
                "Bernahl's letter (Vargram and Wilhelm in Leyndell) and Patches' letter (Great Horned Tragoth) are their own lines.",
                At::None,
                &[&[400291]],
            ),
            s(
                "The red letter: Juno Hoslow at the Mountaintops of the Giants, by the Shack of the Lofty: {w:20050000|Hoslow's Petal Whip} and his armour. Report to Tanith: {a:5030|Taker's Cameo}, then the audience with the lord.",
                E(1050560700),
                &[&[400078]],
            )
            .note("Once Juno Hoslow is dead Tanith no longer talks about Rya: get the Tonic of Forgetfulness from her first if you want it (Rya's line)."),
            nr(
                "Defeat {n:904710001|Rykard, Lord of Blasphemy}: take Tanith's audience, or walk to him through the manor's dungeon. The manor empties.",
                G(160000),
                &[&[510220]],
            )
            .note("A hunt's reward you had not collected lies on the letters' table afterwards."),
            opt(
                "Go back to Tanith in the manor and hear her out: only then does she leave for Rykard's hall.",
                E(16000700),
                &[&[16009246], &[3109], &[3110], &[3111]],
            ),
            opt(
                "Tanith now sits in Rykard's hall, eating. Give her the {g:8168|Dancer's Castanets} from Patches. Killing her brings out her Crucible Knight: {g:7520|Aspects of the Crucible: Breath}; the Consort's set lies on her seat.",
                E(16000701),
                &[&[3110], &[3111]],
            ),
        ],
        ends: &[end(Done, "Rykard is dead and the Volcano Manor stands empty.", &[&[510220]])],
        sure: "Item flags of the letters and rewards; each hunt's place is the target's own character in the game's layout (stage 29).",
    },
    Line {
        id: "diallos",
        name: "Knight Diallos",
        npcs: &[131400, 131401],
        wiki: "Knight Diallos",
        dlc: false,
        met: &[&[11109406], &[1037449205], &[3447], &[3448]],
        dead: &[3443],
        steps: &[
            opt("Diallos stands in the Roundtable Hold's hall, asking after his servant Lanya.", E(11100725), &[&[11109406]]),
            s(
                "Find him over Lanya's body in the north of the Academy Gate Town in Liurnia and talk to him.",
                E(1037440700),
                &[&[1037449205]],
            )
            .note("Do this and the next step before Rykard is defeated: if Rykard dies before Diallos has reached the Volcano Manor, he is gone for good."),
            s("Talk to him again in the Roundtable Hold.", E(11100726), &[&[11109430], &[3448]]),
            s(
                "He has joined the Volcano Manor: talk to him in its drawing room, again after the first hunt, and after the second hunt until he speaks of his brother's words. He then leaves the manor.",
                E(16000730),
                &[&[16009416], &[3456]],
            )
            .note("He also leaves once Rykard is dead, if you talked to him in the manor before."),
            s(
                "He comes to Jarburg, in Liurnia below the Carian Study Hall, only once Jar-Bairn has told you of the poachers (Jar-Bairn's line). Talk to him there.",
                E(1039440710),
                &[&[1039449305], &[3451]],
            ),
            s(
                "Come back to Jarburg five times (every arrival or rest there counts): the poachers raid it and he lies dying among the broken jars. Talk to him, whatever you answer; after a rest he leaves {w:20050000|Hoslow's Petal Whip}, {p:651000|Diallos's Mask} and a {g:2913|Numen's Rune}.",
                E(1039440711),
                &[&[1039449315]],
            ),
        ],
        ends: &[
            end(Done, "Diallos died defending the jars.", &[&[1039449315]]),
            end(Failed, "Rykard died before Diallos reached the Volcano Manor: he is gone.", &[&[3457]]),
            end(Failed, "Jarburg has turned on you, and Diallos with it.", &[&[3442]]),
        ],
        sure: "Stage and talk flags read from the game's scripts (stage 29): what moves him, the five visits before the raid and the failure are the game's own conditions.",
    },
    Line {
        id: "yura",
        name: "Yura, Hunter of Bloody Fingers",
        npcs: &[131800, 131801],
        wiki: "Bloody Finger Hunter Yura",
        dlc: false,
        met: &[&[1043359255], &[1043359252], &[1043379255], &[1044389208], &[3625], &[3627]],
        dead: &[],
        steps: &[
            opt(
                "Yura camps under a ruined arch south of Agheel Lake, near the Seaside Ruins: talk to him. Afterwards his gold sign lies by the lake for the fight with the dragon Agheel.",
                E(1043350710),
                &[&[1043359255], &[1043359252], &[1043359256], &[1043359257]],
            ),
            s(
                "Walk up the Murkwater ravine north of Agheel Lake: Bloody Finger Nerijus invades and Yura comes to help. Then talk to Yura a little further north, on the Murkwater Coast.",
                E(1044380710),
                &[&[1044389206], &[1044389208]],
            )
            .note("The meetings in Limgrave can be skipped; they no longer happen once the fight at Raya Lucaria is won."),
            s(
                "At the Main Academy Gate of Raya Lucaria, on the bridge towards its broken end, use his red sign and help him against the Ravenmount Assassin ({s:80200|Ash of War: Raptor of the Mists}). Talk to him afterwards: a Smithing Stone [5].",
                E(1035460710),
                &[&[1035469207], &[3630]],
            ),
            s(
                "At the Second Church of Marika on the Altus Plateau Yura lies dying: talk to him and take the {w:9010000|Nagakiba}.",
                E(1039520701),
                &[&[1039529205]],
            ),
            s(
                "Defeat Eleonora, Violet Bloody Finger, who invades at the church: {w:10050000|Eleonora's Poleblade} and the {g:11027|Purifying Crystal Tear}.",
                E(1039520710),
                &[&[1039520180]],
            ),
            opt(
                "{n:131801|Shabriri} wears his body at the Zamor Ruins on the Mountaintops of the Giants: hear him out. Killing him, or taking the Frenzied Flame, leaves the Ronin's set.",
                E(1049530700),
                &[&[1049539205], &[1049539206]],
            ),
        ],
        ends: &[
            end(Done, "Yura is dead and Eleonora defeated; Shabriri has taken his body.", &[&[1039529205, 1039520180]]),
            end(
                Locked,
                "You reached the Mountaintops of the Giants (or killed Yura) before his line was done: he is gone and Shabriri wears his body. The Nagakiba lies where Yura last stood.",
                &[&[1049539210, -1039529205]],
            ),
        ],
        sure: "Stage, talk and event flags read from the game's scripts (stage 29); the lock is the event that runs when the Zamor Ruins' area loads.",
    },
    Line {
        id: "bernahl",
        name: "Knight Bernahl",
        npcs: &[132600, 132601],
        wiki: "Knight Bernahl",
        dlc: false,
        met: &[&[1042382711], &[1042382710], &[16009455], &[3886]],
        dead: &[3883],
        steps: &[
            opt(
                "Bernahl teaches battle arts in the Warmaster's Shack on Stormhill.",
                E(1042380710),
                &[&[1042382711], &[1042382710]],
            ),
            s(
                "Once you have joined the Volcano Manor he sits in its drawing room. After the manor's second hunt (Rileigh) he hands you the {g:8173|Letter to Bernahl}.",
                E(16000750),
                &[&[400290]],
            )
            .note("Before Rykard is defeated and before Leyndell turns to ash (Farum Azula done): otherwise the request is lost."),
            s(
                "Invade and defeat Vargram the Raging Wolf and Errant Sorcerer Wilhelm in Leyndell (the red mark, at the Fortified Manor): the Raging Wolf set. Report to Bernahl: {g:4810|Gelmir's Fury}.",
                E(16000750),
                &[&[400291]],
            )
            .note("With the request done his gold sign lies by the stairs from the Dragon Temple Transept grace in Farum Azula, for the Godskin Duo."),
            opt(
                "After Rykard's death, talk to him in the manor once more: he leaves, and the sword left on his chair keeps selling his battle arts.",
                E(16000750),
                &[&[16009460], &[3887]],
            ),
            nr(
                "In Crumbling Farum Azula he invades you past the Beside the Great Bridge grace: defeat him for the {g:2080|Blasphemous Claw}, {w:12200000|Devourer's Scepter} and the Beast Champion set.",
                E(13000710),
                &[&[400292]],
            ),
        ],
        ends: &[
            end(Done, "Bernahl fell in Farum Azula.", &[&[400292]]),
            end(
                Locked,
                "Rykard died before you joined the Volcano Manor: Bernahl and his request are gone from it. He still invades in Farum Azula.",
                &[&[3888]],
            ),
        ],
        sure: "Item, talk and stage flags, checked against the game's scripts (stage 29).",
    },
    Line {
        id: "varre",
        name: "White Mask Varré",
        npcs: &[130100],
        wiki: "White-Faced Varré",
        dlc: false,
        met: &[&[1042369206], &[1042369207], &[1035449205], &[3188]],
        dead: &[3183],
        steps: &[
            opt("Varré greets you at The First Step in Limgrave.", E(1042360700), &[&[1042369206], &[1042369207]]),
            s(
                "After your first audience with the Two Fingers (a shardbearer defeated), he waits at the Rose Church in Liurnia. Tell him the Fingers did not seem right: {g:111|Festering Bloody Finger}.",
                E(1053440700),
                &[&[1035449207], &[3189]],
            ),
            opt(
                "Offline: use the red sign of Magnus the Beast Claw in the Writheblood Ruins on the Altus Plateau and defeat him. It counts in place of the three invasions.",
                E(1040530700),
                &[&[7612]],
            ),
            s(
                "Invade other worlds three times with the fingers (won or lost), or defeat Magnus, then talk to Varré and let him anoint you: {g:8154|Lord of Blood's Favor}.",
                E(1053440700),
                &[&[400033]],
            ),
            s(
                "Soak the cloth in a maiden's blood (the dead maiden in the Church of Inhibition, or in the Chapel of Anticipation) and bring it back: the {g:102|Bloody Finger}, and when you talk to him again the {g:2160|Pureblood Knight's Medal}, the way to the Mohgwyn Palace.",
                E(1053440700),
                &[&[1035449226]],
            )
            .note("Killing Hyetta soaks the cloth as well and ends her line (the guides say Irina's death does too)."),
            opt(
                "In the Mohgwyn Palace, his red sign lies in the passage just before the Dynasty Mausoleum Midpoint grace. Invade and defeat him, then talk to him as he dies: {w:11060000|Varré's Bouquet}.",
                E(12050702),
                &[&[12059166]],
            )
            .note("Killed anywhere else, he leaves no bouquet."),
        ],
        ends: &[
            end(Done, "Varré is dead in the Mohgwyn Palace.", &[&[12059166]]),
            end(Done, "You are a knight of the Mohgwyn Dynasty; Varré has left the Rose Church.", &[&[1035449226]]),
        ],
        sure: "Stage, talk and item flags, checked against the game's scripts (stage 29).",
    },
    Line {
        id: "dung-eater",
        name: "Dung Eater",
        npcs: &[132300],
        wiki: "Dung Eater",
        dlc: false,
        met: &[&[11109955], &[11109957], &[4246]],
        dead: &[4243],
        steps: &[
            s(
                "Once you have reached the Altus Plateau, a red figure sits in a room off the Roundtable Hold's corridor. Bring a {g:8193|Seedbed Curse} (one is in Leyndell, on a corpse in a chair high above the Fortified Manor's street) and talk to him: {g:8197|Sewer-Gaol Key}.",
                E(11100745),
                &[&[400380], &[11109957]],
            ),
            s(
                "In the Subterranean Shunning-Grounds under Leyndell, open his cell and set him free.",
                E(35000715),
                &[&[35009306]],
            )
            .note("Once he is free his gold sign lies before Morgott and before Mohg, the Omen. Killing him in the cell ends the line (his armour and sword drop)."),
            opt(
                "If you befriended the {n:133100|Blackguard} (the necklace and a prawn bought), he sits in the capital's outer moat once you have rested on the Altus Plateau. With the Dung Eater free, talk to him until he warns you of the killer, rest, and talk to him as he dies: a {g:8193|Seedbed Curse} lies on his body.",
                E(1044520700),
                &[&[400308]],
            )
            .note("Do this before the next step: while the Blackguard sits in the moat the Dung Eater does not come, and once the Dung Eater has been fought there is no curse to find here."),
            s(
                "Read his message in the Roundtable Hold, then walk into the outer moat of the capital: he invades you there. Defeat him: {w:3160000|Sword of Milos}.",
                E(1045520705),
                &[&[1045520180]],
            ),
            s("Talk to him once more in the Roundtable Hold: he goes back to his cell.", E(11100746), &[&[11109959]]),
            nr(
                "In his cell, give him five Seedbed Curses in all: {g:8184|Mending Rune of the Fell Curse}, and his armour after a rest. Seluvis's Potion instead makes him a puppet: no rune, and the Blessing of Despair ending is closed.",
                E(35000716),
                &[&[9504]],
            )
            .note("With the potion, kill him once he has fallen silent and the Omen set still drops."),
        ],
        ends: &[
            end(
                Done,
                "You hold the Mending Rune of the Fell Curse: the Blessing of Despair ending is open.",
                &[&[9504]],
            ),
            end(Locked, "The Dung Eater drank Seluvis's Potion and is a puppet: his rune is lost.", &[&[4251]]),
        ],
        sure: "Stage, talk, event and item flags, checked against the game's scripts (stage 29).",
    },
    Line {
        id: "goldmask",
        name: "Goldmask and Brother Corhyn",
        npcs: &[111200, 135100, 135101],
        wiki: "Goldmask",
        dlc: false,
        met: &[&[11109856], &[11109855], &[4206], &[4207]],
        dead: &[],
        steps: &[
            opt("Brother Corhyn teaches incantations in the Roundtable Hold.", E(11100770), &[&[11109856], &[11109855]]),
            s(
                "After you reach the Altus Plateau, talk to Corhyn in the Hold: he leaves. Find him by the road north of the Altus Highway Junction. He seeks {n:111200|The Noble Goldmask}.",
                E(1040520705),
                &[&[1040529256], &[4207]],
            ),
            s(
                "Goldmask stands at the end of the broken bridge north of the Forest-Spanning Greatbridge. Tell Corhyn where he is, and talk to Corhyn again at the bridge.",
                E(1040540700),
                &[&[4207], &[4208]],
            ),
            s(
                "In Leyndell both stand near the Colosseum. The {g:8862|Golden Order Principia} is on a body in a chair hung above the Erdtree Sanctuary's hall, reached over the roof; buy the Law of Regression with it (37 Intelligence), cast it before the statue's message below the sanctuary, and tell Goldmask, then Corhyn.",
                E(11000715),
                &[&[11009555], &[4209]],
            )
            .note("Do this before the Erdtree burns: Goldmask's line fails otherwise."),
            s(
                "On the Mountaintops of the Giants they stand by the bridge near the Stargazers' Ruins: talk to Corhyn.",
                E(1051560720),
                &[&[1051569355], &[4210], &[4211]],
            ),
            opt(
                "There you can give Corhyn the {g:8128|Tonic of Forgetfulness}: he then stays at the bridge to the end.",
                E(1051560720),
                &[&[1051569361]],
            ),
            s(
                "In Leyndell, Ashen Capital, Goldmask lies dead in the ash near the Colosseum: take the {g:8182|Mending Rune of Perfect Order} from him.",
                E(11050705),
                &[&[9500]],
            )
            .note("After a rest his clothes can be taken from the body."),
            opt(
                "Corhyn's end: after Farum Azula he sits near Goldmask in the Ashen Capital (with the tonic, still at the bridge). Talk to him and rest: his bell bearing, flail and robe lie there.",
                N(135101),
                &[&[11059207], &[1051569362]],
            ),
        ],
        ends: &[
            end(Done, "You hold the Mending Rune of Perfect Order: the Age of Order ending is open.", &[&[9500]]),
            end(Failed, "The Erdtree burned before Goldmask found his answer.", &[&[4217]]),
        ],
        sure: "Stage and talk flags read from the game's scripts (stage 29): the riddle is Goldmask's talk flag 11009555.",
    },
    Line {
        id: "roderika",
        name: "Roderika",
        npcs: &[132000, 132001, 132002],
        wiki: "Roderika, Spirit Tuner",
        dlc: false,
        met: &[&[1041389409], &[1041389406], &[3707]],
        dead: &[3703],
        steps: &[
            s(
                "Talk to the maiden in the Stormhill Shack until she gives the {g:236000|Spirit Jellyfish Ashes}.",
                E(1041380720),
                &[&[400190]],
            )
            .note("Missed here, she hands them over in the Roundtable Hold."),
            s(
                "Bring her the {g:8171|Chrysalids' Memento} from the pile of grafted bodies in Stormveil Castle: she moves to the Roundtable Hold. She also goes on her own once you reach a Site of Grace in Liurnia.",
                E(1041380720),
                &[&[3707], &[3708]],
            )
            .note("With the memento she gives a Golden Seed in the Hold; otherwise it lies in the shack."),
            s(
                "In the Hold, talk to her, then to Smithing Master Hewg about her, and go between the two until she takes up spirit tuning.",
                E(11100710),
                &[&[3708], &[3709]],
            ),
        ],
        ends: &[end(Done, "Roderika tunes spirit ashes beside Hewg.", &[&[3708], &[3709]])],
        sure: "Stage flags, checked against the game's scripts (stage 29).",
    },
    Line {
        id: "gurranq",
        name: "Gurranq, Beast Clergyman",
        npcs: &[120200],
        wiki: "Gurranq, Beast Clergyman",
        dlc: false,
        met: &[&[1051439205], &[1051439206], &[400238]],
        dead: &[3643],
        steps: &[
            s(
                "Reach the Bestial Sanctum in northern Caelid (D's map mark opens a sending gate behind the Third Church of Marika) and feed Gurranq a {g:2090|Deathroot}: {w:34040000|Clawmark Seal} and {g:8979|Beast Eye}.",
                E(1051430700),
                &[&[400238]],
            ),
            s(
                "Bring him all nine: four from the Tibia Mariners (Summonwater Village, eastern Liurnia, the Wyndham Ruins, by Castle Sol) and five from the chests behind the bosses of the Deathtouched and Black Knife Catacombs, Gelmir Hero's Grave, the Giants' Mountaintop Catacombs and the Hidden Path to the Haligtree.",
                E(1051430700),
                &[&[3648]],
            )
            .note("With the fourth he turns on you after a rest: hit him until he calms down, then talk to him and rest. The ninth brings an Ancient Dragon Smithing Stone, and he is gone afterwards."),
        ],
        ends: &[end(Done, "Gurranq has eaten his fill and is gone from the Sanctum.", &[&[3648]])],
        sure: "The first reward's flag and the stage flags; the game's script sets 3646 at the fourth Deathroot and 3648 at the ninth (stage 29).",
    },
    Line {
        id: "leda",
        name: "Needle Knight Leda",
        npcs: &[141800, 141803],
        wiki: "Needle Knight Leda",
        dlc: true,
        met: &[&[12059262], &[2048459255], &[2048459275]],
        dead: &[],
        steps: &[
            opt(
                "With Mohg and Starscourge Radahn defeated, Leda waits by the cocoon in the Mohgwyn Palace: touch the withered arm to reach the Land of Shadow.",
                E(12050750),
                &[&[12059260], &[4446]],
            ),
            s(
                "Talk to her at the Highroad Cross. Until the rune breaks she also leaves messages (above the Dancing Lion's arena in Belurat, by the cross in Castle Ensis) and a gold sign for the fight with Rellana.",
                E(2048450710),
                &[&[2048459255]],
            ),
            s(
                "Miquella's Great Rune breaks at the Shadow Keep's front gate, or on the road north past the bridge east of Bonny Village. Talk to her at the cross again: she asks whom to look into. Whatever the answer, she settles on the Hornsent.",
                E(2048450710),
                &[&[2048459258]],
            ),
            s(
                "Finish the Hornsent's talk at the cross as well, rest, and talk to Leda once more: she goes after him. If Messmer falls before this, she skips the Hornsent and turns to Ansbach.",
                E(2048450710),
                &[&[2048459261], &[2048459291], &[21019205]],
            ),
            opt(
                "On the Shadow Keep's ramparts by the burning boats (up from the Main Gate Plaza, before the lift to the Storehouse) lie two signs. Red: kill the Hornsent with Leda; at the cross she then gives the {a:8140|Lacerating Crossed-Tree}. Gold: defend him for {s:410000|Ash of War: Swift Slash} and {g:2002950|Leda's Rune}; Leda leaves the cross for good. Gone once Messmer's room is entered.",
                G(210001),
                &[&[7623], &[7624]],
            )
            .note("A point of no return for the Hornsent."),
            opt(
                "Only if the Hornsent was not defended: once Ansbach has the Secret Rite Scroll, talk to Leda at the cross again. Two signs then lie by his reading room on the Storehouse's first floor. Red: kill him with Leda; she then gives the {a:8130|Retaliatory Crossed-Tree}. Gold: defend him for {w:41510000|Ansbach's Longbow} and {g:2002950|Leda's Rune}.",
                G(210101),
                &[&[7621], &[7622]],
            )
            .note("A point of no return for Ansbach. After two kills and a last talk, after either gold sign, or once Enir-Ilim's fight begins, Leda is gone from the cross."),
            nr(
                "In Enir-Ilim, past the Cleansing Chamber Anteroom, Leda and the companions who still follow her fight you. Defeat them: {w:67510000|Leda's Sword}, and {p:5000100|Leda's Armor} where she fell.",
                G(200105),
                &[&[7625], &[510420]],
            ),
        ],
        ends: &[end(Done, "Leda and her allies fell in Enir-Ilim.", &[&[7625], &[510420]])],
        sure: "Talk flags from her script at the cross, the four sign fights' own flags (7621 to 7624), the Enir-Ilim fight's flag (7625) and reward flags.",
    },
    Line {
        id: "ansbach",
        name: "Sir Ansbach",
        npcs: &[141600, 141603],
        wiki: "Sir Ansbach",
        dlc: true,
        met: &[&[2045429206], &[2045429213], &[2045429214], &[2045429227], &[4406]],
        dead: &[4403],
        steps: &[
            s(
                "Talk to Ansbach at the Main Gate Cross. Until the rune breaks he also likes to hear of the crosses you have found (three of them).",
                E(2045420700),
                &[&[2045429206], &[2045429213], &[2045429214]],
            ),
            s(
                "After Miquella's Great Rune breaks, talk to him at the cross until he has nothing new. He moves to the first floor of the Specimen Storehouse once you set foot in the Storehouse.",
                E(2045420700),
                &[&[2045429227], &[4406]],
            ),
            opt(
                "Before he gets his scroll: talk to Freyja on the Storehouse's seventh floor, then tell Ansbach about her. He writes the {g:2008015|Letter for Freyja}. With the scroll handed over first he leaves at the next reload, and the letter is lost.",
                G(210101),
                &[&[400620]],
            ),
            s(
                "Bring him the {g:2008014|Secret Rite Scroll} from the Storehouse's hidden room. Without it he never leaves the Storehouse and is not in Enir-Ilim.",
                G(210101),
                &[&[21019314]],
            ),
            opt(
                "Carry the letter to Freyja, then tell Ansbach that she has read it.",
                G(210101),
                &[&[21019321]],
            ),
            opt(
                "Only while Leda still hunts (the Hornsent was not defended), after her talk at the Highroad Cross: two signs lie by his reading room. Gold: defend him for {w:41510000|Ansbach's Longbow} and {g:2002950|Leda's Rune}. Red: kill him with Leda; attire and longbow lie on his body. With both left alone he still comes to Enir-Ilim.",
                G(210101),
                &[&[7622], &[7621]],
            )
            .note("A point of no return."),
            s(
                "In Enir-Ilim his gold sign lies ready for the fight with Leda's allies and, if called there, by the Divine Gate Front Staircase for the last fight. After the last fight his things lie by the arena's entrance, called or not: {g:2006300|Furious Blade of Ansbach}, {w:19500000|Obsidian Lamina} and his attire.",
                G(200106),
                &[&[400624], &[4408]],
            ),
        ],
        ends: &[
            end(Failed, "Ansbach died in the Specimen Storehouse by Leda's hand and yours.", &[&[7621]]),
            end(Done, "Ansbach saw the last fight through.", &[&[400624], &[4408]]),
            end(
                Locked,
                "Ansbach never got the Secret Rite Scroll: he stayed behind when Leda's allies were fought.",
                &[&[4928, -21019314, -4403]],
            ),
        ],
        sure: "Talk flags from his two scripts, the sign fights' flags (7621 killed, 7622 defended) and reward flags.",
    },
    Line {
        id: "freyja",
        name: "Redmane Freyja",
        npcs: &[141700, 141702],
        wiki: "Redmane Freyja",
        dlc: true,
        met: &[&[2046429355], &[2046429360], &[2046429365], &[2046429371], &[4426]],
        dead: &[4423],
        steps: &[
            s(
                "Talk to Freyja at the Three-Path Cross until she has nothing new. Her gold signs help against the Divine Beast Dancing Lion, Rugalea and the Golden Hippopotamus.",
                E(2046420720),
                &[&[2046429371]],
            ),
            s(
                "Once you set foot in the Specimen Storehouse she stands on its seventh floor: talk to her. Do it before Ansbach gets his scroll, so that he can still write her a letter.",
                G(210103),
                &[&[21019360]],
            ),
            s(
                "Give her the {g:2008015|Letter for Freyja} from Ansbach: {w:31530000|Golden Lion Shield}. After a rest she leaves the seventh floor. Without the letter she stays, and dies there when the fight in Enir-Ilim begins, leaving her greatsword and armour.",
                G(210103),
                &[&[400600], &[4891]],
            ),
            nr(
                "With the letter delivered she stands with Leda in Enir-Ilim, past the Cleansing Chamber Anteroom; her greatsword and armour lie where she fell.",
                G(200105),
                &[&[4427], &[7625, 4891]],
            ),
        ],
        ends: &[
            end(Done, "Freyja fell in Enir-Ilim.", &[&[4427], &[7625, 4891]]),
            end(
                Failed,
                "Freyja died before Enir-Ilim: killed, or left without the letter in the Storehouse.",
                &[&[4423]],
            ),
        ],
        sure: "Stage flags, talk flags from her script and reward flags; flag 4891 (the letter handed over) decides whether she is in Enir-Ilim.",
    },
    Line {
        id: "hornsent",
        name: "Hornsent",
        npcs: &[141400, 141401, 141403],
        wiki: "Hornsent (NPC)",
        dlc: true,
        met: &[&[2046429210]],
        dead: &[4363],
        steps: &[
            s(
                "Talk to the Hornsent at the Three-Path Cross: {g:2008007|Cross Map}.",
                E(2046420700),
                &[&[2046429210]],
            ),
            s(
                "He moves on to the Highroad Cross ({g:2008012|New Cross Map}). After Miquella's Great Rune breaks, talk to him there until he speaks of his vengeance: his sign for Messmer and Leda's hunt both wait for it.",
                E(2048450700),
                &[&[2048459219], &[2048459223]],
            ),
            opt(
                "Once Leda hunts him, two signs lie on the Shadow Keep's ramparts by the burning boats (up from the Main Gate Plaza). Red: kill him with Leda; {w:7510000|Falx} and his garb lie on the body. Gold: defend him for {s:410000|Ash of War: Swift Slash} and {g:2002950|Leda's Rune}. Neither: both lines go on. The signs are gone once Messmer's room is entered.",
                G(210001),
                &[&[7623], &[7624]],
            )
            .note("A point of no return."),
            nr(
                "His gold sign lies inside Messmer's room, right of the entrance (his or Jolán's, not both). Called, he thanks you afterwards, in the room or at the Highroad Cross after two rests, and later invades in Rauh. Not called, he mourns in the room and joins Leda in Enir-Ilim.",
                G(210104),
                &[&[21019216], &[21019225], &[4369]],
            ),
            s(
                "If he thanked you: he invades at the top of the stairs by the Church of the Bud, Main Entrance, in the Ancient Ruins of Rauh. Defeat him: {w:7510000|Falx} and his garb.",
                E(2044460700),
                &[&[2044460180], &[21019225]],
            )
            .note("Ticked as passed when he was not called against Messmer."),
            nr(
                "If he was not called against Messmer: he stands with Leda in Enir-Ilim, past the Cleansing Chamber Anteroom; {w:7510000|Falx} and his garb lie where he fell.",
                G(200105),
                &[&[4370], &[7625, 4892], &[2044460180]],
            ),
        ],
        ends: &[
            end(Failed, "The Hornsent died on the Shadow Keep's ramparts by Leda's hand and yours.", &[&[7623]]),
            end(Done, "The Hornsent fell as an invader in the Ancient Ruins of Rauh.", &[&[2044460180]]),
            end(Done, "The Hornsent fell in Enir-Ilim.", &[&[4370], &[7625, 4892]]),
        ],
        sure: "Talk flags from his script, the sign fights' flags (7623 killed, 7624 defended), the invasion's flag and stage flags; flag 4892 decides whether he is in Enir-Ilim.",
    },
    Line {
        id: "thiollier",
        name: "Thiollier and St. Trina",
        npcs: &[141900, 141903, 140500],
        wiki: "Thiollier",
        dlc: true,
        met: &[&[2048439206]],
        dead: &[4463],
        steps: &[
            s("Talk to Thiollier at the Pillar Path Cross.", E(2048430700), &[&[2048439206]]),
            opt(
                "Buy something from Moore, ask him for {g:2008019|Black Syrup} and bring it to Thiollier: {g:2002140|Thiollier's Concoction}. Only while Thiollier still stands at this cross and Moore has not been answered.",
                E(2048430700),
                &[&[400630]],
            ),
            s(
                "After Miquella's Great Rune breaks, talk to him again: he is lost. Either come back after resting, or find {n:140500|St. Trina} first and tell him where she lies. He leaves for the Garden of Deep Purple.",
                E(2048430700),
                &[&[2048439205], &[4466]],
            )
            .note("Not sure what makes him ready to leave by himself: the script counts two loads of the area after the talk; the guides name the Golden Hippopotamus, the church district or the Fissure Depths grace."),
            s(
                "Climb down the Stone Coffin Fissure (sealed until the rune breaks) and defeat the Putrescent Knight; Thiollier's gold sign helps there. In the garden beyond, drink St. Trina's nectar four times (it kills you each time) until she speaks.",
                E(22000710),
                &[&[22009263]],
            ),
            s(
                "Tell Thiollier her words, twice, until he turns on you. After a rest he invades in the garden: defeat him for {a:8160|St. Trina's Smile}.",
                E(22000700),
                &[&[22000496], &[4467], &[400632]],
            ),
            s(
                "Talk to him where he lies in the garden, drink the nectar twice more (six times in all) and bring him her words a last time. Do it before the fight with Leda's allies: after that he is gone.",
                E(22000701),
                &[&[4894]],
            ),
            s(
                "In Enir-Ilim his gold sign lies ready for the fight with Leda's allies and, if called there, for the last fight. Called or not, his things lie by the last arena's entrance afterwards: {w:21500000|Thiollier's Hidden Needle} and his garb.",
                G(200106),
                &[&[400634], &[4469]],
            ),
            opt(
                "After the last fight, {p:5300000|St. Trina's Blossom} lies with St. Trina in the garden.",
                E(22000710),
                &[&[400740]],
            ),
        ],
        ends: &[
            end(Done, "Thiollier fought his last fight for St. Trina.", &[&[400634], &[4469]]),
            end(
                Locked,
                "Thiollier did not hear St. Trina's last words before Leda's allies were fought: he is gone.",
                &[&[4928, -4894, -4463]],
            ),
        ],
        sure: "Stage flags, the invasion's flag, the count of drinks and reward flags, all from the scripts; only what sends him south by himself is not certain.",
    },
    Line {
        id: "moore",
        name: "Moore",
        npcs: &[141500, 141502],
        wiki: "Moore",
        dlc: true,
        met: &[&[2045429267], &[400642]],
        dead: &[4383],
        steps: &[
            s(
                "Talk to Moore at the Main Gate Cross; he opens up once you have bought something. He trades what his forager brood finds.",
                E(2045420710),
                &[&[2045429267]],
            ),
            opt(
                "On Thiollier's behalf, ask him for {g:2008019|Black Syrup}, while Thiollier still stands at the Pillar Path Cross and Moore has not been answered.",
                E(2045420710),
                &[&[400642]],
            ),
            opt(
                "Collect the seven Forager Brood Cookbooks: one from each of the six foragers out in the land (the guides: one of them wants a Warming Stone or Sunwarmth Stone beside it first) and the seventh from Moore. What is missing is lost once he is answered. Killing two foragers makes him invade; beating him then ends his line.",
                E(2045420710),
                &[&[68510, 68520, 68530, 68540, 68550, 68560, 68830]],
            ),
            nr(
                "After Miquella's Great Rune breaks, and before Leda's allies are fought, he asks what to do. 'Put it behind you': he goes on to Enir-Ilim. 'Remain sad forever': he dies north of the Church of the Crusade, leaving {g:2008900|Moore's Bell Bearing}, {w:32520000|Verdigris Greatshield} and his armour. 'I don't know' leaves it open.",
                E(2045420710),
                &[&[2045429264], &[2045429265], &[4386], &[4387]],
            ),
            nr(
                "Having put it behind him, he stands with Leda in Enir-Ilim, past the Cleansing Chamber Anteroom; his bell bearing, greatshield and armour lie where he fell.",
                G(200105),
                &[&[4387], &[7625, 4895]],
            ),
        ],
        ends: &[
            end(Failed, "Moore stayed sad for good and died north of the Church of the Crusade.", &[&[4386]]),
            end(Failed, "Moore invaded over his dead foragers and was killed.", &[&[2045429280]]),
            end(Done, "Moore fell in Enir-Ilim.", &[&[4387], &[7625, 4895]]),
            end(
                Locked,
                "Moore was never answered before Leda's allies were fought: he stays at the Main Gate Cross.",
                &[&[4928, -2045429264, -2045429265, -4383]],
            ),
        ],
        sure: "The two answers' flags are read from his talk script (2045429264 'Put it behind you', 2045429265 'Remain sad forever'); stage and reward flags.",
    },
    Line {
        id: "igon",
        name: "Igon",
        npcs: &[140300, 140301],
        wiki: "Igon",
        dlc: true,
        met: &[&[2048429219], &[4267], &[4268]],
        dead: &[4263],
        steps: &[
            s(
                "Igon lies broken and shouting by the road at the foot of the Jagged Peak, reached through the Dragon's Pit and its boss: talk to him.",
                E(2048420700),
                &[&[2048429219], &[4267]],
            ),
            s(
                "Past the Foot of the Jagged Peak grace two drakes fight each other: defeat the Jagged Peak Drake there (the lone drake in the basin before it is another fight). Igon then lies at the mouth of the canyon to the east: talk to him for {g:2008003|Igon's Furled Finger}.",
                E(2052400700),
                &[&[400710]],
            ),
            s(
                "Defeat Bayle the Dread on the summit of the Jagged Peak. Igon's gold sign lies inside the arena, left of the entrance; calling him is a choice and changes nothing about what he leaves.",
                E(2054390700),
                &[&[2054390800]],
            ),
            s(
                "Go back to the canyon mouth where Igon lay: {w:42500000|Igon's Greatbow}, his armour and {g:2008907|Igon's Bell Bearing} lie there, even if he was never called or never met.",
                E(2052400701),
                &[&[400712], &[400714]],
            ),
        ],
        ends: &[end(Done, "Igon saw Bayle fall.", &[&[400712], &[400714]])],
        sure: "Stage flags, the two bosses' flags and reward flags.",
    },
    Line {
        id: "priestess",
        name: "Dragon Communion Priestess",
        npcs: &[140600],
        wiki: "Dragon Communion Priestess",
        dlc: true,
        met: &[&[2049399728], &[2049399722]],
        dead: &[4303],
        steps: &[
            s(
                "Talk to the priestess at the Grand Altar of Dragon Communion, below the Jagged Peak. Accepting her offer gives the {g:2002100|Ancient Dragon's Blessing}, renewed whenever you have none.",
                E(2049390700),
                &[&[2049399728], &[2049399722]],
            ),
            opt(
                "Before Bayle dies, at night, give her {g:2002140|Thiollier's Concoction}: she sleeps, wakes and blames herself. Only then is she still here after Bayle's death. She gives no more blessings afterwards.",
                E(2049390700),
                &[&[2049399722], &[4306]],
            )
            .note("The night is from the guides: her placing reads the time of day, the hours were not checked."),
            s(
                "Defeat Bayle the Dread and come back. Without the concoction she is gone: {g:2002020|Priestess Heart} and {w:11500000|Flowerstone Gavel} lie where she stood. With it she gives the {g:2006910|Dragonbolt of Florissax}.",
                E(2049390700),
                &[&[400704], &[400702]],
            ),
            opt(
                "With the concoction only: own up to having put her to sleep, and she follows you as the spirit ash {g:2215000|Ancient Dragon Florissax}.",
                E(2049390700),
                &[&[400700]],
            ),
        ],
        ends: &[
            end(Done, "The priestess follows you as a spirit ash.", &[&[400700]]),
            end(Done, "The priestess is gone and left her heart behind.", &[&[400704]]),
            end(Done, "The priestess gave her thanks and stays at the altar, her pledge broken.", &[&[400702]]),
        ],
        sure: "Reward flags and the talk flags of her script; the three outcomes are told apart by their rewards.",
    },
    Line {
        id: "dane",
        name: "Dryleaf Dane",
        npcs: &[142500, 142502],
        wiki: "Dryleaf Dane",
        dlc: true,
        met: &[&[2049449205], &[2049442701], &[400730]],
        dead: &[4563],
        steps: &[
            s(
                "Take the {g:2008029|Monk's Missive} at the Highroad Cross; the gesture {g:2009001|May the Best Win} lies beside it as a pickup of its own.",
                G(69484500),
                &[&[2048457510]],
            ),
            s(
                "At the Moorth Ruins, stand before Dane and use that gesture. Win the duel: {w:60500000|Dryleaf Arts} and {p:3000000|Dane's Hat}.",
                E(2049440700),
                &[&[400730]],
            ),
            nr(
                "Duel or not, he stands with Leda in Enir-Ilim, past the Cleansing Chamber Anteroom: {w:60510000|Dane's Footwork} where he fell. Before that his gold sign helps against Romina, by the Church of the Bud.",
                G(200105),
                &[&[400732], &[7625], &[510420]],
            ),
        ],
        ends: &[end(Done, "Dane fell in Enir-Ilim.", &[&[400732], &[7625], &[510420]])],
        sure: "Reward flags and the Enir-Ilim fight's flag.",
    },
    Line {
        id: "ymir",
        name: "Count Ymir and Jolán",
        npcs: &[142000, 142001, 140900, 140903],
        wiki: "Count Ymir, High Priest",
        dlc: true,
        met: &[&[2051459205], &[2051459202], &[400660]],
        dead: &[4503],
        steps: &[
            s(
                "Talk to Count Ymir in the Cathedral of Manus Metyr: {g:2008016|Ruins Map} and {g:2008008|Hole-Laden Necklace}.",
                E(2051450710),
                &[&[400660]],
            ),
            s(
                "Sound the hanging bell in the Finger Ruins of Rhia, in the far south-east, and report: {g:2008017|Ruins Map (2nd)} and {a:8190|Beloved Stardust}.",
                E(2051450710),
                &[&[400661]],
            ),
            s(
                "Sound the bell in the Finger Ruins of Dheo, in the north behind the Shadow Keep; the way opens with the {g:2009004|O Mother} gesture (found north of Bonny Village) at the statue by the Shadow Keep, Back Gate grace. Report: {g:2008018|Ruins Map (3rd)}.",
                E(2051450710),
                &[&[400662]],
            ),
            opt(
                "Talk to {n:140900|Swordhand of Night Jolán}, who stands at her pillar in the cathedral from Ymir's first talk on.",
                E(2051450700),
                &[&[2051459705]],
            ),
            opt(
                "Whenever Ymir is away from his throne (first after a report), the hole under it leads down to where {n:140904|Swordhand of Night Anna} invades: {w:22500000|Claws of Night}. Tell Jolán about it.",
                E(2051450730),
                &[&[400672], &[2051450180]],
            ),
            nr(
                "After the third map hear Ymir out, then rest or reload: his throne is empty. The hole under it leads to the Finger Ruins of Miyr: sound the last bell and defeat Metyr, Mother of Fingers. That ends Jolán's gold signs (Messmer, the Tree Sentinels, the Ghostflame Dragon).",
                E(2051450710),
                &[&[25000800]],
            ),
            s(
                "Back in the cathedral Jolán invades, then Ymir himself fights: {w:33520000|Maternal Staff}, {g:2008901|Ymir's Bell Bearing} and his High Priest garb. {g:2007420|Cherishing Fingers} then lies in the graveyard west of the cathedral.",
                E(2051450720),
                &[&[400664]],
            ),
            opt(
                "After a rest Jolán sits slumped at her pillar in the cathedral. The {g:2002120|Iris of Grace} gives her spirit ash, {g:2219000|Swordhand of Night Jolán}, which the puppet atop Rabbath's Rise turns into {g:2220000|Jolán and Anna}; the {g:2002130|Iris of Occultation} kills her for the {w:9500000|Sword of Night}.",
                E(2051450702),
                &[&[400670], &[400671]],
            ),
        ],
        ends: &[end(Done, "Count Ymir is dead.", &[&[400664]])],
        sure: "Reward flags, the bosses' flags and Jolán's talk flag.",
    },
    Line {
        id: "queelign",
        name: "Fire Knight Queelign",
        npcs: &[141300, 141301],
        wiki: "Fire Knight Queelign (NPC)",
        dlc: true,
        met: &[&[20000180], &[2047460180], &[400694]],
        dead: &[4343],
        steps: &[
            s(
                "Queelign invades in two places, in either order: in Belurat, in the round yard with the dead tree north-east of the Small Private Altar grace, and at the Church of the Crusade. Defeat him the first time: {a:8050|Crusade Insignia}.",
                N(141301),
                &[&[20000180], &[2047460180], &[400694]],
            ),
            s(
                "Defeat him at the other place as well: {s:414000|Ash of War: Flame Skewer} and the {g:2008036|Prayer Room Key}.",
                N(141301),
                &[&[20000180, 2047460180], &[400696]],
            ),
            nr(
                "He then lies wounded in the Prayer Room of the Shadow Keep's church district, behind the door the key opens. The {g:2002120|Iris of Grace} gives his spirit ash, {g:2218000|Fire Knight Queelign}; the {g:2002130|Iris of Occultation} kills him and leaves {w:6500000|Queelign's Greatsword}. One or the other.",
                E(21000710),
                &[&[400690], &[400692], &[21009212]],
            ),
        ],
        ends: &[
            end(Done, "Queelign follows you as a spirit ash.", &[&[400690], &[21009206]]),
            end(Done, "Queelign died by the Iris of Occultation.", &[&[400692], &[21009213], &[21009207]]),
        ],
        sure: "Invasion flags, the iris choice's flags from his talk script and the common event, and reward flags.",
    },
    // Stage 29e: the questlines the review found missing.
    Line {
        id: "melina",
        name: "Melina",
        npcs: &[110000],
        wiki: "Melina",
        dlc: false,
        met: &[&[4681], &[4680]],
        dead: &[],
        steps: &[
            s(
                "Rest at a Site of Grace in the open country of Limgrave ({l:610009|Gatefront} is the usual one): Melina offers an accord. Accept it: from now on she turns runes into strength at any grace, and she gives the {g:130|Spectral Steed Whistle}.",
                G(61423700),
                &[&[4680]],
            )
            .note("If you decline, she asks again at a later rest."),
            s(
                "Rest at a grace after Margit, the Fell Omen has fallen, or at a grace of another region: she takes you to the Roundtable Hold.",
                At::None,
                &[&[10009655]],
            ),
            opt(
                "Choose Talk to Melina at a grace in Limgrave: she speaks of the grace's guidance, of herself and of the shardbearer in Stormveil Castle.",
                At::None,
                &[&[1042379203]],
            ),
            opt(
                "At the {l:610003|Third Church of Marika} and at other churches she passes on words of Queen Marika that linger there.",
                G(61463800),
                &[&[1046389200]],
            ),
            opt("Rest on the Altus Plateau and talk to her: the Erdtree is close.", At::None, &[&[1037519201]]),
            s(
                "Rest at a grace inside Leyndell: she thanks you and takes her leave. The steed and the levelling stay with you.",
                G(110002),
                &[&[11009260]],
            )
            .note("Her gold sign lies before Morgott's fog; it has no flag of its own."),
            s(
                "Defeat Morgott, the Omen King, find the Erdtree closed by thorns and rest at the {l:110000|Elden Throne}: she comes back and gives the {g:8107|Rold Medallion}.",
                G(110000),
                &[&[400001]],
            ),
            opt(
                "On the way to the Three Fingers under the capital she asks you, at the graces there, not to take the Frenzied Flame.",
                At::None,
                &[&[35009351], &[35009353]],
            )
            .note("Taking the Frenzied Flame before the forge makes her leave for good."),
            opt("Rest at a grace on the Mountaintops of the Giants and talk to her.", At::None, &[&[1054539211]]),
            nr(
                "After the Fire Giant, rest at the {l:650009|Forge of the Giants}, talk to Melina and agree: she gives herself to the flame, the Erdtree burns and you wake in Crumbling Farum Azula.",
                G(65545300),
                &[&[110]],
            )
            .note("No way back: once Maliketh falls in Farum Azula, Leyndell is the Ashen Capital."),
        ],
        ends: &[
            end(
                Locked,
                "You took the Frenzied Flame before the Erdtree burned: Melina has left you, and at the forge you light the fire yourself.",
                &[&[109]],
            ),
            end(Done, "The Erdtree burns.", &[&[110]]),
        ],
        sure: "Flags the grace's and Melina's talk scripts set with each talk; 110 and 109 from the events of the forge and of the Three Fingers.",
    },
    Line {
        id: "boggart",
        name: "Blackguard Big Boggart",
        npcs: &[133100, 133101],
        wiki: "Blackguard Big Boggart",
        dlc: false,
        met: &[&[1036439206], &[1036439205], &[4146], &[4147]],
        dead: &[4143],
        steps: &[
            s(
                "Rya in Liurnia (her line) asks for her stolen necklace. Only then does the man at the {l:620031|Boilprawn Shack} talk about it: buy {g:8136|Rya's Necklace} from him for 1,000 runes.",
                E(1036430700),
                &[&[1036439210]],
            )
            .note("His shop opens only through this talk, which needs Rya's request (flag 1037429209). The guides add: entering the Volcano Manor before meeting Rya in Liurnia closes it for good. Killing him gives the necklace and ends his line."),
            s(
                "Buy at least one {g:830|Boiled Prawn} from him and talk to him again: he takes a liking to you.",
                E(1036430700),
                &[&[1036439213]],
            ),
            opt(
                "His gold sign now lies before {n:904910000|Magma Wyrm Makar} in the Ruin-Strewn Precipice.",
                E(39200710),
                &[&[39200800]],
            )
            .note("Ticked when Makar is defeated, with or without him."),
            s(
                "Once you have rested at a grace on the Altus Plateau, he sits by a fire in the outer moat of Leyndell, below the Capital Rampart, and sells crab.",
                E(1044520700),
                &[&[4146], &[4147]],
            )
            .note("Not sure: a flag of the Dung Eater's own talk (35009316) keeps him at the shack until the Dung Eater's invasion in the moat is beaten."),
            nr(
                "With the Dung Eater set free from his cell and his invasion in the moat not yet beaten, talk to Boggart until he warns you of the killer he has seen.",
                E(1044520700),
                &[&[1044529259]],
            )
            .note("This talk dooms him: after the next rest he lies dying. To keep him alive, beat the Dung Eater's invasion first; the warning is then never spoken."),
            s(
                "After a rest he lies bound and dying where he sat. Talk to him, and take the {g:8193|Seedbed Curse} and {g:8942|Blackguard's Bell Bearing} from his body.",
                E(1044520701),
                &[&[400308]],
            ),
        ],
        ends: &[
            end(Done, "Boggart died by the Dung Eater's hand; you have his Seedbed Curse.", &[&[400308]]),
            end(
                Done,
                "The Dung Eater's invasion is beaten and Boggart was never caught: he lives and trades on in the moat.",
                &[&[4146, 1045520180, -1044529259]],
            ),
        ],
        sure: "Stage flags (4145 the shack, 4146 the moat, 4147 dying) and the flags of his talk script. The Volcano Manor lock is the guides': the scripts only show that his shop needs Rya's request.",
    },
    Line {
        id: "gostoc",
        name: "Gatekeeper Gostoc",
        npcs: &[130200],
        wiki: "Gatekeeper Gostoc",
        dlc: false,
        met: &[&[10009351], &[10009360], &[10009353]],
        dead: &[3263],
        steps: &[
            s(
                "In the room beside Stormveil Castle's main gate, talk to the gatekeeper and choose: the hidden side path he points to, or have him open the gate.",
                E(10000700),
                &[&[10009352]],
            ),
            opt(
                "On the side path he creeps after you. Turn round at one of the four spots where he lurks and talk to him: {g:2050|Grace Mimic}.",
                E(10000701),
                &[&[400050]],
            )
            .note("Not checked in the scripts, from the guides: he does not follow you once the main gate is open, and he takes part of the runes you drop in the castle until he trades."),
            opt(
                "The dark room with the {g:8010|Rusty Key}: the door falls shut behind you, he laughs, and a Banished Knight waits inside.",
                At::None,
                &[&[10007500]],
            ),
            s("Talk to him again in the gate room: he is glad to see you alive and opens a shop.", E(10000700), &[&[10009353]])
                .note("Not sure what opens the shop: the guides name the Rusty Key, catching him behind you, or Godrick's defeat."),
            s(
                "After {n:904750000|Godrick the Grafted} has fallen, Gostoc stands at the boss's grace and stamps on the remains: talk to him.",
                E(10000706),
                &[&[10009399]],
            ),
            s(
                "When Nepheli Loux sits as the new lord in Godrick's throne room (her line and Kenneth Haight's, after Morgott), Gostoc serves her there. Talk to him: his shop now holds an {g:10140|Ancient Dragon Smithing Stone}.",
                E(10000707),
                &[&[10009516]],
            )
            .note("Killing him loses the stone: it is sold only by Gostoc himself."),
        ],
        ends: &[end(Done, "Gostoc serves the new lord of Stormveil.", &[&[10009516]])],
        sure: "Stage flags (3269 after Godrick, 3270 with Nepheli's flag 4229) and talk flags; the talk flag 10009516 releases the stone in his shop.",
    },
    Line {
        id: "great-jar",
        name: "Great-Jar",
        npcs: &[],
        wiki: "Great Jar",
        dlc: false,
        met: &[&[1047419200]],
        dead: &[],
        steps: &[
            s(
                "A giant jar stands above the {l:450200|Caelid Colosseum} in the north of Caelid (the guides: reached by the lift of the Deep Siofra Well). Talk to it: it says nothing, and three red signs appear down the slope.",
                E(1047410700),
                &[&[1047419200]],
            ),
            s(
                "Answer the signs and defeat the three {n:137300|Knight of the Great Jar} duellists.",
                E(1047410701),
                &[&[1047419201]],
            )
            .note("Not sure: the guides say all three must fall in one go, without dying in between. The knights' own flags are of the kind the game does not keep, which fits."),
            s("Talk to the Great-Jar again: {a:1032|Great-Jar's Arsenal}.", E(1047410700), &[&[400470]]),
        ],
        ends: &[end(Done, "You passed the Great-Jar's trial.", &[&[400470]])],
        sure: "Flags from its talk script and the trial's event.",
    },
    Line {
        id: "aureliette",
        name: "Aureliette",
        npcs: &[],
        wiki: "Aureliette",
        dlc: false,
        met: &[&[1051569206]],
        dead: &[3843],
        steps: &[
            s(
                "Get the {g:236000|Spirit Jellyfish Ashes} from Roderika in the Stormhill Shack (her line's first step).",
                E(1041380720),
                &[&[400190]],
            ),
            s(
                "In the {l:6500501|Stargazers' Ruins} on the Mountaintops of the Giants a spirit jellyfish calls for her sister. Summon the Spirit Jellyfish beside her: she greets her sister and fades, and the seal on the ruin's cellar is gone.",
                E(1051560700),
                &[&[1051569206]],
            ),
            s("Open the chest in the cellar: {a:3080|Primal Glintstone Blade}.", P(65515600), &[&[1051567900]]),
        ],
        ends: &[end(Done, "The sisters went to see the stars.", &[&[1051567900]])],
        sure: "The flag her event sets when the summoned jellyfish stands by her, and the chest's flag.",
    },
    Line {
        id: "grandam",
        name: "Hornsent Grandam",
        npcs: &[140200],
        wiki: "Hornsent Grandam",
        dlc: true,
        met: &[&[20009263], &[20009255], &[20009256]],
        dead: &[4483],
        steps: &[
            s(
                "Find the {g:2008013|Storeroom Key} in Belurat, Tower Settlement and open the storeroom near the {l:200002|Small Private Altar}: an old woman sits inside and curses every stranger.",
                G(200002),
                &[&[20007480]],
            ),
            s("Defeat the Divine Beast Dancing Lion at the top of Belurat: {p:5290000|Divine Beast Head}.", At::None, &[&[20000800]]),
            s(
                "Wear the Divine Beast Head and talk to her: she takes you for the sacred beast and begs for vengeance on Messmer. {g:2007600|Watchful Spirit}.",
                E(20000710),
                &[&[20009263]],
            )
            .note("Without the head she only curses you."),
            opt(
                "After a rest a {g:2001202|Scorpion Stew} stands beside her. The guides: it is set out again whenever you hold none, and one can be given to the Hornsent.",
                E(20000710),
                &[&[400720]],
            ),
            s(
                "After Messmer the Impaler has fallen, talk to her again wearing the head: {g:2001201|Gourmet Scorpion Stew}.",
                E(20000710),
                &[&[20009272], &[400722]],
            )
            .note("Not sure: the guides differ on what an early visit to the Shadow Keep, or Messmer's death before the first meeting, changes. Her script has a branch of its own for a first meeting after Messmer."),
            opt(
                "After another rest she has fallen asleep for good: one more {g:2001203|Gourmet Scorpion Stew} beside her.",
                E(20000710),
                &[&[400723]],
            ),
        ],
        ends: &[end(Done, "The Grandam has heard that Messmer fell.", &[&[20009272], &[400722]])],
        sure: "Talk flags and the rewards' flags; what Messmer's early death changes is not settled.",
    },
    Line {
        id: "pidia",
        name: "Pidia, Carian Servant",
        npcs: &[121700],
        wiki: "Pidia, Carian Servant",
        dlc: false,
        met: &[&[1035509205], &[1035509206]],
        dead: &[],
        steps: &[
            s(
                "Pidia sits on a walled-off terrace of Caria Manor that the manor's own ways do not reach (the guides: drop onto it from the cliff edge at the Three Sisters). Talk to him: he trades.",
                E(1035500700),
                &[&[1035509205], &[1035509206]],
            ),
            s(
                "When Seluvis dies (Ranni receives the Fingerslayer Blade, or his end comes another way in her line), the puppets kill Pidia. After a rest take {g:8910|Pidia's Bell Bearing} and a puppet from his body: {g:262000|Dolores the Sleeping Arrow Puppet}, or {g:259000|Nepheli Loux Puppet} if Nepheli drank Seluvis's potion.",
                E(1035500701),
                &[&[400149]],
            )
            .note("Buy what you want from him before the blade goes to Ranni."),
        ],
        ends: &[end(Done, "Pidia is dead; you have his bell bearing.", &[&[400149]])],
        sure: "Pidia has no stage flags of his own: his places follow Seluvis's (3565 to 3569), and the last step stands on the flag of his body's loot.",
    },
    Line {
        id: "gowry",
        name: "Sage Gowry",
        npcs: &[134900],
        wiki: "Sage Gowry",
        dlc: false,
        met: &[&[1050389205], &[4166]],
        dead: &[4171],
        steps: &[
            s(
                "Talk to the old sage in {l:6400601|Gowry's Shack} in Caelid and agree to look for the needle that can help Millicent.",
                E(1050380700),
                &[&[1050389207]],
            )
            .note("Killed while Millicent's line runs, he is back after a rest and hands over {g:8978|Sellia's Secret}."),
            s(
                "Bring him the {g:8975|Unalloyed Gold Needle} that Commander O'Neil drops in the Swamp of Aeonia. Come back after a rest: he hands it over mended.",
                E(1050380700),
                &[&[400310]],
            ),
            s(
                "Give the needle to Millicent in the Church of the Plague (her line). Gowry now sells sorceries.",
                E(1050380700),
                &[&[1050389255]],
            ),
            opt(
                "While Millicent rests in his shack, Gowry is away. Once you have spoken with her there he is back: ask him about her.",
                E(1050380700),
                &[&[1050389219]],
            ),
            opt(
                "After Millicent has her prosthesis he tells you what she is, and his shop has {g:7200|Pest Threads}.",
                E(1050380700),
                &[&[1050389221], &[1050389223]],
            ),
            s(
                "When Millicent has reached the Haligtree and spoken to you at the Prayer Room, talk to Gowry about her.",
                E(1050380700),
                &[&[1050389227]],
            )
            .note("This talk is one of two things that let her line go on to the fight by the rot pool (her stage 4193 asks for flag 1050389227 or 15009213)."),
            s(
                "After Millicent's end, go back to the shack. If you stood by her, he sits weeping and has no more to say. If you killed her as her challenger, he lies dead: {a:3050|Flock's Canvas Talisman} and {g:8944|Gowry's Bell Bearing}.",
                E(1050380700),
                &[&[1050389230], &[400312]],
            )
            .note("Not sure: the guides say the talisman can be had either way, by killing him."),
        ],
        ends: &[
            end(Done, "Gowry is dead; you have the Flock's Canvas Talisman.", &[&[400312]]),
            end(Done, "Gowry mourns the bud that did not flower.", &[&[1050389230]]),
        ],
        sure: "His own stage flags (4165 to 4171; 4171 with the flag of Millicent's defeat as challenger) and the flags of his talk script.",
    },
//LINES
];
