//! The DLC's ladders, each one measured: foot and head come from the map's
//! layout and the ladder model's own points.
//!
//! The base network joined some ladders to a floor their rungs never reach
//! ([`WRONG_ENDS`], cut wherever the network is read) and left others out
//! ([`LADDERS`], joined between floor that a walk from each end reaches).
use super::Point;
use super::clearance::{Climb, ladder};

/// Climbs of the base network that end at the wrong floor, by ladder.
pub(super) const WRONG_ENDS: &[[Point; 2]] = &[
    // 20011582: runs 739.25 to 752.75.
    [[4020.25, 5148.25, 752.75], [4026.25, 5147.0, 765.75]],
    // 21001586: runs 476.5 to 483.5.
    [[5549.25, 4509.0, 483.5], [5542.25, 4511.0, 505.5]],
    // 28001580: runs -568.5 to -560.0.
    [[5557.5, 6228.25, -560.0], [5558.25, 6230.5, -538.0]],
    // 28001582: runs -560.0 to -551.06.
    [[5524.0, 6190.75, -551.0], [5522.75, 6188.5, -538.0]],
    // 28001584: runs -568.0 to -551.0.
    [[5443.75, 6155.0, -567.75], [5442.25, 6151.0, -538.0]],
    // 28001588: a kick-down ladder; its rungs hang 5 to 12.7 above -567 and
    // the floor above is at -555.
    [[5451.75, 6173.0, -566.75], [5453.75, 6176.5, -538.0]],
    // 41021580: runs 41.38 to 61.38.
    [[4868.25, 6322.0, 41.75], [4870.0, 6323.0, 75.25]],
    // 42001580: runs 256.0 to 261.0.
    [[5154.5, 5723.25, 261.0], [5157.0, 5725.25, 270.0]],
    // 42001582: runs 221.0 to 231.0.
    [[5109.0, 5796.5, 221.0], [5104.5, 5801.0, 236.0]],
    // 42021580: runs 334.0 to 339.0.
    [[5355.25, 5364.5, 339.0], [5359.0, 5365.25, 375.25]],
    // 2047441580: runs 349.0 to 360.0.
    [[5099.5, 5192.75, 360.0], [5098.75, 5194.75, 376.0]],
    // 2047441586: runs 336.0 to 348.0.
    [[4981.0, 5198.25, 348.0], [4984.75, 5200.0, 356.0]],
    // 2048441580: runs 411.1 to 420.04.
    [[5247.0, 5295.75, 420.0], [5243.75, 5297.5, 429.0]],
    // 2049431580: runs 376.47 to 383.47.
    [[5585.75, 5588.75, 383.5], [5586.0, 5594.25, 413.5]],
];

/// Links of the base network that go down 20 to 30 m and that nothing backs:
/// six off the Lava Intake's lowered pipe with only the pool below, and one
/// over a 12 m step that the collision scan found obstructed.
pub(super) const FALSE_FALLS: &[[Point; 2]] = &[
    [[5134.75, 5750.75, 250.75], [5102.0, 5779.0, 220.75]],
    [[5134.75, 5750.75, 250.75], [5106.75, 5779.75, 220.75]],
    [[5134.75, 5750.75, 250.75], [5114.5, 5775.75, 220.75]],
    [[5134.75, 5750.75, 250.75], [5108.5, 5768.75, 220.75]],
    [[5134.75, 5750.75, 250.75], [5116.5, 5762.75, 220.75]],
    [[5129.0, 5758.5, 245.25], [5114.5, 5775.75, 220.75]],
    [[5035.75, 6124.5, 116.0], [5043.75, 6115.0, 95.5]],
];

/// Links of the base network that killed the player in the game's own walks of
/// 23 Dec 2026. No other way is known at any of them.
pub(super) const DEADLY: &[[Point; 2]] = &[
    // Ruined Forge of Starfall Past: four of four fell 25 m.
    [[5325.25, 4324.75, 319.5], [5320.75, 4332.25, 320.25]],
    [[5325.25, 4324.75, 319.5], [5325.5, 4330.0, 320.25]],
    // Belurat Gaol: slid past the ledge at 189 and fell to 150.
    [[4350.5, 5268.25, 201.0], [4355.25, 5270.75, 189.25]],
    // Belurat Gaol: the ledge at 173 does not stop a body, it fell to 141.
    [[4361.25, 5274.25, 181.75], [4365.75, 5273.75, 173.0]],
    // A drop of 14 m: landed twice of three times, with 36 % of the health
    // lost, and once missed the ledge and fell more than 58 m.
    [[5399.25, 6570.0, 39.75], [5392.5, 6583.5, 26.0]],
    // Ancient Ruins, up at the Grand Stairway: fell 35 m.
    [[4256.5, 4982.5, 564.0], [4261.0, 4979.5, 566.25]],
    // Below Castle Ensis: a notch in the ledge, two of two fell 62 m.
    [[5081.25, 5227.75, 345.25], [5085.0, 5229.25, 344.75]],
    // The next gap on that ledge: a hop beside this line fell 61 m.
    [[5091.0, 5232.0, 345.25], [5093.75, 5233.25, 347.25]],
];

/// Drops of the base network onto a lift's platform: with the lift at its
/// other stop the shaft is open there. The same fall in Limgrave Tunnels left
/// a body with 1 health.
pub(super) const SHAFTS: &[[Point; 2]] = &[
    // Lift 20011536: ends at the lower stop, 20 m of shaft below it.
    [[4229.25, 5257.75, 617.5], [4219.5, 5266.75, 603.75]],
    // Lift 20001516: ends at the upper stop, 45 m of shaft below it.
    [[4310.0, 5305.75, 576.5], [4308.0, 5301.5, 570.25]],
];

/// Ladders joined by id, like those of the overworld: 28001588 is let down
/// first, so its climb carries its gate.
pub(super) const MEASURED: &[(u32, [f32; 2], f32, f32)] =
    &[(28001588, [5455.47, 6174.29], -567.0, -555.0)];

/// Ladders with no climb, or only a wrong or partial one, in the base network.
pub(super) const LADDERS: &[Climb] = &[
    // 21011580
    ladder(
        [5487.01, 4382.04, 710.0],
        39.0,
        [5488.0, 4382.75, 710.0],
        [5492.0, 4380.5, 749.0],
    ),
    // 21011582
    ladder(
        [5488.64, 4357.42, 799.0],
        10.0,
        [5489.25, 4360.25, 799.0],
        [5485.0, 4361.75, 809.0],
    ),
    // 21011588
    ladder(
        [5513.77, 4312.74, 789.1],
        10.0,
        [5511.75, 4312.75, 789.0],
        [5515.0, 4316.0, 799.0],
    ),
    // 28001584
    ladder(
        [5440.89, 6153.75, -568.0],
        17.0,
        [5436.75, 6155.75, -567.75],
        [5441.75, 6162.75, -551.0],
    ),
    // 40001586
    ladder(
        [4800.0, 4671.0, 199.0],
        20.0,
        [4799.0, 4671.25, 199.0],
        [4798.5, 4669.75, 219.25],
    ),
    // 40021582
    ladder(
        [6026.56, 5276.82, -185.0],
        10.0,
        [6026.5, 5275.0, -185.0],
        [6026.0, 5279.5, -175.0],
    ),
    // 40021594
    ladder(
        [6058.33, 5373.76, -70.0],
        5.0,
        [6057.25, 5375.0, -70.0],
        [6056.0, 5371.5, -65.0],
    ),
    // 41021580
    ladder(
        [4869.77, 6322.37, 41.38],
        20.0,
        [4868.25, 6322.0, 41.75],
        [4868.0, 6322.5, 61.75],
    ),
    // 42001580
    ladder(
        [5154.16, 5728.13, 256.0],
        5.0,
        [5154.75, 5727.5, 256.0],
        [5151.25, 5725.0, 261.25],
    ),
    // 42001582
    ladder(
        [5106.08, 5799.55, 221.0],
        10.0,
        [5106.5, 5801.0, 221.75],
        [5104.75, 5805.25, 231.0],
    ),
    // 42001586
    ladder(
        [5168.66, 5814.75, 233.5],
        15.0,
        [5172.0, 5814.0, 233.75],
        [5172.0, 5816.5, 248.5],
    ),
    // 42021580
    ladder(
        [5354.85, 5362.99, 334.0],
        5.0,
        [5353.5, 5361.5, 334.25],
        [5355.25, 5364.5, 339.0],
    ),
    // 2047441582
    ladder(
        [5100.6, 5324.65, 380.9],
        5.0,
        [5101.75, 5324.5, 381.0],
        [5097.75, 5324.75, 386.75],
    ),
    // 2047441580
    ladder(
        [5100.9, 5193.91, 349.0],
        11.0,
        [5102.0, 5194.5, 349.25],
        [5099.5, 5192.75, 360.0],
    ),
    // 2047451586
    ladder(
        [4929.17, 5118.04, 330.16],
        14.0,
        [4927.25, 5118.5, 330.5],
        [4928.0, 5116.25, 344.25],
    ),
    // 2049431586
    ladder(
        [5527.68, 5599.15, 378.45],
        18.0,
        [5528.0, 5599.25, 378.5],
        [5525.5, 5600.25, 396.5],
    ),
    // 2049441580
    ladder(
        [5622.04, 5234.25, 288.3],
        34.5,
        [5625.75, 5233.75, 288.25],
        [5623.75, 5236.75, 322.0],
    ),
];
