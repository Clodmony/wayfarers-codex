//! Steps of the calculated network judged one by one on 29 Dec 2026: 45 tries
//! each, from starts up to half a metre off and at every pace, and beside the
//! falls of bodies in the game's own test walks.
use super::Point;
use super::exact::tests::{Kind, Kind::*, Pace, Pace::*, steps_of};
use crate::store::MapName::{self, *};

/// Steps beside a refused one that stay: nobody died in 45 tries. In the game
/// two characters died beside the first three, on a jump that is out now
/// ([`OUT`]), and three walked down this very slope unhurt.
pub(super) const HOLD: &[[Point; 2]] = &[
    // 45 of 45 at every pace.
    [[4301.25, 3286.25, 525.68], [4303.25, 3283.75, 527.02]],
    [[4303.25, 3283.75, 527.02], [4301.25, 3286.25, 525.68]],
    [[4304.25, 3283.25, 527.51], [4302.25, 3284.75, 526.49]],
    // 42 of 45, the other three unclear.
    [[5093.75, 5233.25, 347.2], [5091.75, 5232.25, 346.44]],
    // Half a metre beside the old line, of which half the tries missed.
    [[5241.25, 7422.25, -253.09], [5240.75, 7423.25, -256.16]],
    // Belurat Gaol, from the middle of a platform to the middle of the next:
    // 27 of 45 at a run, the others unclear, none missed. It stays doubtful,
    // as the one character that tried ran a metre beside it and fell past.
    [[4361.75, 5273.75, 181.96], [4365.75, 5273.75, 172.95]],
];

/// Steps on which bodies fell or missed, in the game or before the judge.
const OUT: &[(MapName, Point, Point)] = &[
    // The jump behind the slope underground, on whose line two of two fell 36 m,
    // and those beside refused steps of the Realm of Shadow.
    (
        Underground,
        [4301.25, 3286.75, 525.32],
        [4301.25, 3289.25, 526.44],
    ),
    (Dlc, [5081.25, 5228.75, 345.44], [5084.25, 5228.75, 344.39]),
    (Dlc, [5091.25, 5232.75, 345.82], [5092.75, 5232.75, 346.86]),
    (Dlc, [5092.75, 5232.75, 346.86], [5093.75, 5233.25, 347.2]),
    (
        Dlc,
        [5241.25, 7422.75, -252.96],
        [5240.75, 7423.25, -256.16],
    ),
    (Dlc, [4362.25, 5273.75, 181.9], [4364.75, 5273.75, 172.95]),
    // Found by looking up to 3 m round the steps that killed.
    (
        Underground,
        [4308.25, 3282.75, 528.49],
        [4301.25, 3286.25, 525.68],
    ),
    (
        Underground,
        [4305.75, 3279.75, 528.29],
        [4301.25, 3286.25, 525.68],
    ),
    (
        Underground,
        [4290.75, 3288.25, 523.33],
        [4300.25, 3287.25, 524.58],
    ),
    (
        Underground,
        [4683.75, 3515.75, 595.9],
        [4686.75, 3513.25, 597.39],
    ),
    (
        Underground,
        [4686.75, 3513.25, 597.39],
        [4683.75, 3515.75, 595.9],
    ),
    (
        Underground,
        [4790.25, 6760.25, -203.77],
        [4792.25, 6755.25, -204.53],
    ),
    (Dlc, [5086.75, 5230.25, 345.31], [5089.25, 5230.25, 347.43]),
    (
        Overworld,
        [5369.25, 6492.25, 131.67],
        [5371.25, 6492.25, 130.92],
    ),
    (
        Overworld,
        [5369.25, 6492.25, 131.67],
        [5371.75, 6493.25, 130.71],
    ),
    (
        Overworld,
        [5369.25, 6492.25, 131.67],
        [5373.25, 6493.25, 130.54],
    ),
    (
        Overworld,
        [5373.25, 6495.75, 130.4],
        [5369.75, 6496.25, 130.63],
    ),
    (
        Overworld,
        [5367.75, 6499.75, 130.06],
        [5362.25, 6506.25, 130.38],
    ),
    (
        Overworld,
        [5360.25, 6506.75, 131.22],
        [5362.75, 6504.75, 131.2],
    ),
    (
        Overworld,
        [5362.75, 6504.75, 131.2],
        [5359.75, 6507.75, 131.35],
    ),
    (
        Overworld,
        [1880.25, 4692.75, 320.95],
        [1873.75, 4687.25, 319.75],
    ),
    (
        Overworld,
        [3088.25, 6705.75, 381.35],
        [3088.75, 6704.75, 383.0],
    ),
];

/// What leads on in their place, and how it is gone.
const IN: &[(MapName, Point, Point, Kind, Pace)] = &[
    // Below Castle Ensis along the line the game walked, the drop and the gaol.
    (
        Dlc,
        [5081.25, 5228.25, 345.39],
        [5084.0, 5228.25, 344.28],
        Drop,
        Any,
    ),
    (
        Dlc,
        [5084.0, 5228.25, 344.28],
        [5084.25, 5228.75, 344.39],
        Walk,
        Any,
    ),
    (
        Dlc,
        [5091.25, 5232.75, 345.82],
        [5092.25, 5233.0, 346.25],
        Walk,
        Any,
    ),
    (
        Dlc,
        [5092.25, 5233.0, 346.25],
        [5093.25, 5233.75, 346.55],
        Walk,
        Any,
    ),
    (
        Dlc,
        [5093.25, 5233.75, 346.55],
        [5094.75, 5232.5, 347.88],
        Jump,
        Hop,
    ),
    (
        Dlc,
        [5094.75, 5232.5, 347.88],
        [5094.75, 5231.25, 347.89],
        Walk,
        Any,
    ),
    (
        Dlc,
        [5094.75, 5232.5, 347.88],
        [5096.75, 5232.25, 348.12],
        Walk,
        Any,
    ),
    (
        Dlc,
        [4360.75, 5273.75, 181.96],
        [4361.75, 5273.75, 181.96],
        Walk,
        Any,
    ),
    (
        Dlc,
        [4361.75, 5273.75, 181.96],
        [4365.75, 5273.75, 172.95],
        Drop,
        Run,
    ),
    (
        Dlc,
        [4365.75, 5273.75, 172.95],
        [4364.75, 5274.25, 172.92],
        Walk,
        Any,
    ),
    (
        Dlc,
        [5241.25, 7422.25, -253.09],
        [5240.75, 7423.25, -256.16],
        Drop,
        Any,
    ),
    // Round the steps of the second list.
    (
        Underground,
        [4683.75, 3515.75, 595.9],
        [4684.75, 3514.25, 596.59],
        Walk,
        Any,
    ),
    (
        Underground,
        [4684.75, 3514.25, 596.59],
        [4686.75, 3513.25, 597.39],
        Walk,
        Any,
    ),
    (
        Underground,
        [4797.25, 6778.25, -211.94],
        [4796.75, 6783.25, -216.03],
        Jump,
        Sprint,
    ),
    (
        Underground,
        [4797.25, 6778.25, -211.94],
        [4794.75, 6781.75, -216.03],
        Jump,
        Sprint,
    ),
    (
        Dlc,
        [5085.25, 5230.25, 345.1],
        [5087.75, 5230.75, 345.3],
        Walk,
        Any,
    ),
    (
        Dlc,
        [5087.75, 5230.75, 345.3],
        [5090.25, 5232.25, 345.37],
        Jump,
        Run,
    ),
    (
        Dlc,
        [5090.25, 5232.25, 345.37],
        [5090.75, 5232.75, 345.31],
        Walk,
        Any,
    ),
    (
        Overworld,
        [5369.75, 6496.25, 130.63],
        [5372.75, 6494.75, 130.48],
        Jump,
        Run,
    ),
    (
        Overworld,
        [5372.75, 6494.75, 130.48],
        [5369.75, 6495.25, 130.85],
        Jump,
        Run,
    ),
    (
        Overworld,
        [5369.75, 6495.25, 130.85],
        [5369.75, 6496.25, 130.63],
        Walk,
        Any,
    ),
    (
        Overworld,
        [5360.25, 6506.75, 131.22],
        [5361.25, 6505.0, 131.02],
        Walk,
        Any,
    ),
    (
        Overworld,
        [5361.25, 6505.0, 131.02],
        [5362.75, 6504.75, 131.2],
        Walk,
        Any,
    ),
    (
        Overworld,
        [5362.75, 6504.75, 131.2],
        [5361.25, 6505.0, 131.02],
        Walk,
        Any,
    ),
    (
        Overworld,
        [5361.25, 6505.0, 131.02],
        [5360.25, 6506.75, 131.22],
        Walk,
        Any,
    ),
    (
        Overworld,
        [5360.25, 6506.75, 131.22],
        [5359.75, 6507.75, 131.35],
        Walk,
        Any,
    ),
    (
        Overworld,
        [1880.25, 4692.75, 320.95],
        [1879.25, 4692.25, 320.68],
        Walk,
        Any,
    ),
    (
        Overworld,
        [1879.25, 4692.25, 320.68],
        [1873.75, 4687.25, 319.75],
        Jump,
        Any,
    ),
    (
        Overworld,
        [1878.75, 4691.75, 320.67],
        [1873.75, 4687.25, 319.75],
        Jump,
        Any,
    ),
    (
        Overworld,
        [3088.75, 6707.25, 381.3],
        [3087.75, 6705.0, 382.0],
        Walk,
        Any,
    ),
    (
        Overworld,
        [3087.75, 6705.0, 382.0],
        [3089.25, 6706.25, 383.0],
        Jump,
        Hop,
    ),
    // Drops and jumps measured in the game that the network lacked.
    (
        Overworld,
        [4842.75, 6351.75, 164.38],
        [4845.25, 6353.25, 157.26],
        Jump,
        Hop,
    ),
    (
        Overworld,
        [3099.75, 6541.25, 368.46],
        [3099.75, 6535.25, 361.96],
        Jump,
        Any,
    ),
    (
        Dlc,
        [4959.25, 5046.75, 360.66],
        [4954.75, 5052.75, 355.35],
        Drop,
        Any,
    ),
    (
        Dlc,
        [4916.75, 5081.25, 327.63],
        [4907.25, 5082.75, 319.45],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3109.75, 6717.25, 369.65],
        [3109.75, 6712.25, 363.99],
        Jump,
        Any,
    ),
    (
        Overworld,
        [2263.25, 2719.25, 740.65],
        [2265.75, 2718.25, 735.13],
        Jump,
        Any,
    ),
    (
        Overworld,
        [3092.75, 6544.75, 370.38],
        [3092.75, 6536.75, 361.98],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3092.75, 6544.75, 370.38],
        [3098.75, 6538.75, 361.98],
        Jump,
        Any,
    ),
    (
        Overworld,
        [3099.75, 6541.25, 368.46],
        [3098.75, 6538.75, 361.98],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3105.25, 6538.25, 368.06],
        [3099.75, 6535.25, 361.96],
        Jump,
        Any,
    ),
    (
        Overworld,
        [3105.25, 6538.25, 368.06],
        [3105.25, 6533.25, 361.99],
        Jump,
        Any,
    ),
    (
        Overworld,
        [3097.75, 6746.25, 335.41],
        [3101.25, 6757.75, 325.08],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3101.25, 6754.75, 338.85],
        [3097.75, 6746.25, 335.41],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3136.75, 6762.25, 326.08],
        [3140.75, 6756.75, 315.88],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3149.25, 6758.25, 316.1],
        [3153.75, 6759.25, 311.86],
        Drop,
        Any,
    ),
    (
        Overworld,
        [3154.75, 6756.25, 316.08],
        [3153.75, 6759.25, 311.86],
        Drop,
        Any,
    ),
];

#[test]
fn the_steps_that_kill_are_out_and_others_lead_on() {
    let steps = [Underground, Dlc, Overworld].map(|m| (m, steps_of(m)));
    let find = |map, a: Point, b: Point| {
        let all = &steps.iter().find(|s| s.0 == map).unwrap().1;
        let same = |p: &Point, q: &Point| super::dist3(p, q) < 0.02;
        all.iter().find(|s| same(&s.0, &a) && same(&s.1, &b))
    };
    let back: Vec<_> = OUT
        .iter()
        .filter(|s| find(s.0, s.1, s.2).is_some())
        .collect();
    assert!(back.is_empty(), "back in: {back:#?}");
    let as_said = |s: &&(MapName, Point, Point, Kind, Pace)| {
        find(s.0, s.1, s.2).is_none_or(|f| (f.2, f.3) != (s.3, s.4))
    };
    let not: Vec<_> = IN.iter().filter(as_said).collect();
    assert!(not.is_empty(), "not in as judged: {not:#?}");
    let gone: Vec<_> = (HOLD.iter())
        .filter(|[a, b]| {
            [Underground, Dlc]
                .iter()
                .all(|&m| find(m, *a, *b).is_none())
        })
        .collect();
    assert!(gone.is_empty(), "judged, but not in: {gone:?}");
}
