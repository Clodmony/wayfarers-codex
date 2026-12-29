//! Local walking lines from movement trials and the mapped Morne ladder.
//! Match directed graph vertices including height. Never infer a reverse
//! crossing or attach a route to the intermediate steering points.
use super::{Graph, MapName, NoteKind, Point, WayNote, dist2, dist3};

struct Bend {
    map: MapName,
    via: &'static [Point],
    steering: &'static [Point],
}

const BENDS: &[Bend] = &[
    // Liurnia: pass west of the obstruction on the bridge approach.
    Bend {
        map: MapName::Overworld,
        via: &[[2732.75, 6165., 238.75], [2730., 6172.25, 239.75]],
        steering: &[[2728.5, 6169.5, 239.5], [2728.25, 6172.25, 239.8]],
    },
    // Stormveil: enter through the doorway east of the direct chord.
    Bend {
        map: MapName::Overworld,
        via: &[[3075.75, 6705.25, 372.], [3078.75, 6711.5, 372.]],
        steering: &[[3078.7, 6707.5, 372.]],
    },
    // Siofra: stay on the low side of the uneven step. Only bypass the
    // middle vertex when both walking edges are present in this route.
    Bend {
        map: MapName::Underground,
        via: &[
            [4952., 6926.75, -404.75],
            [4955.75, 6926.5, -404.5],
            [4958.25, 6923.5, -405.25],
        ],
        steering: &[[4952., 6929.5, -405.1], [4959.25, 6929.25, -405.3]],
    },
];

// The rampart exit chord lost ground contact. Two approaches stopped on
// supported floor just short of the target. This is not a through route.
const RAMPART_EXIT: Bend = Bend {
    map: MapName::Overworld,
    via: &[[3091., 6719.25, 372.], [3092.5, 6715.25, 372.]],
    steering: &[[3091., 6715.25, 372.], [3091.75, 6714.95, 372.05]],
};

// Castle Morne, ladder 1043311592 in m60_43_31_00. Its collision spans
// 109.58 to 117.68 m. Face 11709 at the foot belongs to the runway and
// faces 5351/5352 at the head belong to the rampart. Neither the roof at
// 134 m nor the separate platform south of the runway touches this ladder.
const RUNWAY: Point = [3994.25, 8673.75, 109.5];
const RAMPART: Point = [3997.75, 8676.25, 117.5];
const ROOF: Point = [3992.75, 8680.25, 134.25];

/// A ladder or lift the stock network does not hold: the build joins floors
/// within 4 m of it only, and here one of them begins farther off. Foot and
/// length come from the map's layout and the model's own points. The two
/// landings are floor that a walk from its end reaches in the 3D map. The
/// scripts only register these ladders: none has to be let down.
pub(super) struct Climb {
    /// The lift's gate, which knows where the platform stands. None: a ladder.
    lift: Option<u32>,
    foot: Point,
    up_m: f32,
    below: Point,
    above: Point,
}

pub(super) const fn ladder(foot: Point, up_m: f32, below: Point, above: Point) -> Climb {
    Climb {
        lift: None,
        foot,
        up_m,
        below,
        above,
    }
}

const fn lift(gate: u32, foot: Point, up_m: f32, below: Point, above: Point) -> Climb {
    Climb {
        lift: Some(gate),
        ..ladder(foot, up_m, below, above)
    }
}

/// The lower and the upper stop of a lift.
fn stops(gate: &crate::ways::Gate) -> Option<(Point, Point)> {
    let lift = gate.lift.as_ref()?;
    (gate.kind == crate::ways::GateKind::Lift)
        .then_some(())
        .and(lift.lower.zip(lift.upper))
}

/// How far from a lift's stop its floor may begin. The stop is the place
/// the script watches, so it lies on the landing, not on the platform.
const STOP_M: f32 = 6.0;
const STOP_H: f32 = 1.5;

/// How far from a landing the network's point may lie, across and in height.
const LANDING_M: f32 = 3.0;
const LANDING_H: f32 = 1.0;

const CLIMBS: &[Climb] = &[
    // 3901530, Ruin-Strewn Precipice: the only way up from the lower Site
    // of Grace.
    ladder(
        [2550.68, 3529.41, 438.05],
        9.5,
        [2553.9, 3528.1, 438.45],
        [2546.3, 3531.3, 447.5],
    ),
    // Its first lift, from the village up to the lower Site of Grace, and
    // ladder 3901534, which the build hung on a floor 36 m up. The owner
    // took all three in the game (22 Dec 2026).
    lift(
        39201526,
        [2650.98, 3643.08, 282.1],
        116.0,
        [2651.5, 3635.9, 281.95],
        [2650.7, 3649.5, 398.0],
    ),
    ladder(
        [2477.71, 3533.34, 453.61],
        14.0,
        [2476.1, 3532.7, 453.65],
        [2477.7, 3534.9, 467.55],
    ),
    // 10001584 and 10001592, Stormveil Castle.
    ladder(
        [3096.04, 6697.4, 287.48],
        61.0,
        [3091.5, 6702.9, 287.9],
        [3093.7, 6695.3, 348.5],
    ),
    ladder(
        [3029.02, 6373.33, 337.93],
        9.0,
        [3028.1, 6373.9, 337.9],
        [3027.5, 6378.75, 347.0],
    ),
    // 1037541584, 1037541592 and 1038541580, the cliffs of Mt. Gelmir.
    ladder(
        [2469.54, 2616.16, 952.49],
        20.0,
        [2470.1, 2616.1, 952.5],
        [2465.3, 2612.3, 972.9],
    ),
    ladder(
        [2446.31, 2640.02, 965.88],
        45.0,
        [2447.3, 2641.5, 966.05],
        [2442.7, 2639.3, 1011.15],
    ),
    ladder(
        [2698.46, 2780.77, 807.91],
        45.0,
        [2698.3, 2778.3, 808.05],
        [2697.7, 2781.1, 852.9],
    ),
    // 16001511, Volcano Manor: its upper floor begins 7 m from the stop.
    lift(
        16001511,
        [2226.43, 2999.08, 985.7],
        36.8,
        [2225.9, 3004.1, 985.7],
        [2228.0, 2988.0, 1022.5],
    ),
    // 1037541580, 1037541594 and 1036541580, Mt. Gelmir.
    ladder(
        [2489.04, 2614.66, 940.87],
        10.0,
        [2491.3, 2616.1, 941.15],
        [2484.9, 2615.9, 950.6],
    ),
    ladder(
        [2470.09, 2634.38, 934.83],
        30.0,
        [2469.5, 2636.7, 935.05],
        [2469.5, 2633.9, 964.8],
    ),
    ladder(
        [2289.0, 2689.11, 1013.96],
        45.0,
        [2290.25, 2689.0, 1014.0],
        [2289.1, 2693.1, 1058.75],
    ),
    // 1039541598 and 1039541582, the camps below it.
    ladder(
        [2910.99, 2649.02, 727.25],
        7.5,
        [2911.3, 2649.9, 727.5],
        [2910.3, 2648.1, 734.85],
    ),
    ladder(
        [2959.18, 2740.1, 719.01],
        6.0,
        [2957.5, 2741.3, 719.1],
        [2959.5, 2739.7, 725.05],
    ),
    // 10001590, Stormveil Castle; 34111530, Carian Study Hall.
    ladder(
        [3079.72, 6716.36, 332.84],
        14.6,
        [3078.25, 6717.25, 332.75],
        [3080.3, 6715.9, 347.4],
    ),
    ladder(
        [2886.3, 5203.75, 292.87],
        10.0,
        [2885.7, 5204.9, 292.95],
        [2885.5, 5203.75, 302.75],
    ),
    // 16001580, Volcano Manor; 30081580, Sainted Hero's Grave: the build
    // broke them off at a ledge halfway.
    ladder(
        [2258.96, 3004.16, 996.56],
        21.0,
        [2258.7, 3004.9, 996.55],
        [2258.5, 3001.7, 1017.6],
    ),
    ladder(
        [3410.99, 3182.99, 762.02],
        15.0,
        [3410.7, 3179.3, 762.25],
        [3410.9, 3184.1, 777.15],
    ),
    // 1052551580, Consecrated Snowfield: the floor with the Giant's
    // Prayerbook begins 5 m from its head.
    ladder(
        [6210.86, 2415.87, 1712.28],
        19.0,
        [6211.0, 2416.0, 1712.25],
        [6211.5, 2421.0, 1731.25],
    ),
    // 1034501580, 1034511580, 1035471580 and 1039531580, wooden watchtowers:
    // their ladder begins 6.3 m above the layout's point.
    ladder(
        [1731.85, 3801.97, 417.12],
        12.45,
        [1731.9, 3801.5, 417.15],
        [1731.5, 3805.0, 429.5],
    ),
    ladder(
        [1755.71, 3515.64, 458.59],
        12.45,
        [1754.5, 3516.25, 458.5],
        [1749.5, 3512.0, 471.25],
    ),
    ladder(
        [1833.6, 4404.72, 260.25],
        12.45,
        [1832.7, 4404.3, 260.25],
        [1836.9, 4404.7, 272.75],
    ),
    ladder(
        [3036.24, 3018.36, 758.89],
        12.45,
        [3035.7, 3016.5, 758.9],
        [3037.7, 3021.3, 771.4],
    ),
];

/// Ladders the build hung on a floor they do not reach, then those it
/// missed: id, place, and the heights of foot and head from the map's layout
/// and the model's own points. Their other links go, foot and head are
/// joined where both have a floor.
const MEASURED: &[(u32, [f32; 2], f32, f32)] = &[
    (10001582, [3087.68, 6756.99], 332.7, 339.2),
    (10001590, [3079.72, 6716.36], 332.84, 347.39),
    (10001594, [3132.72, 6744.41], 326.07, 332.57),
    (16001590, [2064.82, 3038.85], 924.6, 935.1),
    (34111530, [2886.3, 5203.75], 292.87, 302.87),
    (3901538, [2479.03, 3579.63], 479.13, 489.13),
    (3901534, [2477.71, 3533.34], 453.61, 467.61),
    (1034511580, [1755.71, 3515.64], 458.59, 471.08),
    (1035471580, [1833.6, 4404.72], 260.25, 272.74),
    (1039531580, [3036.24, 3018.36], 758.9, 771.39),
    (11001580, [4427.59, 3531.83], 1052.52, 1058.53),
    (11001582, [4327.01, 3582.24], 1034.14, 1041.64),
    (11001584, [4314.13, 3506.35], 1020.58, 1030.08),
    (11001586, [4266.15, 3515.2], 1019.52, 1022.52),
    (11001588, [4249.2, 3471.57], 1013.98, 1023.48),
    (11001590, [4229.77, 3451.04], 1011.06, 1029.56),
    (11001596, [4266.16, 3467.82], 1004.17, 1014.14),
    (15001684, [5659.32, 1049.61], 1096.95, 1111.95),
    (30131582, [4514.95, 3123.75], 920.25, 944.73),
    (32111582, [5092.79, 2395.96], 1187.97, 1197.97),
    (32111580, [5090.0, 2430.09], 1175.95, 1187.95),
    (35001586, [4436.27, 3432.04], 983.97, 988.97),
    (35001582, [4379.79, 3488.81], 978.97, 988.97),
    (35001588, [4395.78, 3522.05], 973.97, 988.97),
    (35001584, [4331.0, 3453.89], 984.17, 999.17),
    (1043311586, [3920.78, 8644.64], 79.75, 95.75),
    (1046361580, [4731.14, 7322.15], 72.15, 91.15),
    (1050561580, [5654.0, 2259.5], 1327.34, 1339.83),
    (1051391584, [5981.48, 6399.77], 266.7, 285.7),
    (1052551580, [6210.86, 2415.87], 1712.28, 1731.28),
    (1052551582, [6231.05, 2369.66], 1694.81, 1703.31),
    // Ladders the build missed altogether.
    (10001584, [3096.04, 6697.4], 287.48, 348.48),
    (10001588, [3144.76, 6734.58], 352.31, 356.31),
    (10001592, [3029.02, 6373.33], 337.93, 346.93),
    (14001532, [1979.82, 5007.95], 420.19, 433.69),
    (30051580, [2746.58, 4159.27], 396.5, 401.5),
    (30071580, [2600.85, 3108.93], 765.7, 775.7),
    (30081580, [3410.99, 3182.99], 762.02, 777.02),
    (30091580, [2312.46, 2971.46], 661.46, 665.96),
    (34111532, [2922.62, 5200.88], 302.87, 307.87),
    (3901530, [2550.68, 3529.41], 438.05, 447.55),
    (1038421580, [2811.38, 5640.76], 295.28, 301.28),
    (1038421582, [2813.09, 5638.41], 301.3, 307.3),
    (1038421584, [2809.93, 5635.43], 307.15, 313.15),
    (1038491580, [2677.61, 4049.42], 454.11, 460.11),
    (1038491582, [2674.08, 4051.93], 459.96, 465.96),
    (1038491584, [2679.58, 4051.54], 448.09, 454.09),
    (1038541582, [2575.47, 2781.22], 876.07, 889.56),
    (1038541584, [2572.39, 2772.76], 876.07, 889.56),
    (1038541586, [2573.93, 2776.99], 889.49, 901.49),
    (1038541588, [2573.33, 2775.35], 902.02, 907.02),
    (1038541590, [2574.53, 2778.64], 902.02, 907.02),
    (1039541590, [2907.50, 2605.75], 744.25, 756.75),
    (1039541584, [2885.50, 2612.15], 734.73, 742.73),
    (1034501580, [1731.85, 3801.97], 417.12, 429.61),
    (1037541580, [2489.04, 2614.66], 940.87, 950.87),
    (1037541584, [2469.54, 2616.16], 952.49, 972.49),
    (1037541592, [2446.31, 2640.02], 965.88, 1010.88),
    (1038541580, [2698.45, 2780.77], 807.91, 852.91),
    (1039541598, [2910.99, 2649.02], 727.25, 734.75),
    (1039541582, [2959.18, 2740.1], 719.01, 725.01),
    (11001592, [4230.66, 3514.0], 1054.63, 1063.63),
    (11051592, [4230.65, 3514.01], 1054.63, 1063.63),
    (13001584, [5422.36, 2393.83], 1105.06, 1120.06),
    (15001686, [5668.42, 1038.68], 1106.26, 1127.26),
    (15001680, [5699.3, 1147.62], 1130.35, 1151.35),
    (15001694, [5662.28, 1137.6], 1075.24, 1083.74),
    (15001696, [5775.83, 1011.66], 987.26, 1036.76),
    (18001580, [3741.49, 7372.23], 20.0, 30.0),
    (30101580, [4370.36, 3286.71], 741.5, 751.5),
    (30131580, [4513.32, 3127.46], 942.64, 959.64),
    (30171580, [5592.12, 2999.86], 1452.0, 1462.0),
    (32001530, [4050.76, 8162.97], -8.0, -3.0),
    (32081584, [5538.04, 6310.5], 121.99, 125.99),
    (35001580, [4344.67, 3507.52], 988.97, 998.97),
    (1048571580, [5232.00, 1900.01], 1300.1, 1304.6),
    (1048571582, [5316.26, 1902.14], 1311.35, 1315.85),
    (1048571592, [5276.35, 1930.24], 1308.2, 1312.7),
    (1048571584, [5228.70, 1902.50], 1285.5, 1299.5),
    (1048571594, [5272.21, 1927.24], 1290.75, 1306.25),
    (1048571588, [5288.19, 1922.04], 1295.43, 1300.93),
    (1048571590, [5313.05, 1903.81], 1305.37, 1310.87),
    (1043311588, [3928.91, 8749.82], 0.42, 11.42),
    (1042321580, [3657.41, 8362.85], 66.67, 72.67),
    (1042321582, [3657.37, 8365.75], 72.7, 78.7),
    (1042321584, [3661.66, 8366.37], 78.55, 84.55),
    (1042541580, [3730.17, 2723.61], 948.66, 954.66),
    (1042541582, [3732.11, 2721.45], 954.68, 960.68),
    (1042541584, [3729.28, 2718.16], 960.53, 966.53),
    (1044341580, [4227.37, 7871.16], 65.2, 71.2),
    (1044341582, [4229.21, 7868.91], 71.23, 77.23),
    (1044341584, [4226.22, 7865.76], 77.08, 83.08),
    (1047381580, [4864.97, 6825.57], 162.14, 174.64),
    (1047381584, [4858.80, 6815.05], 162.14, 174.64),
    (1049411580, [5566.87, 6012.71], 231.3, 259.8),
    (1049411582, [5596.11, 6011.87], 211.3, 231.3),
    (1049411584, [5541.90, 6069.68], 211.3, 231.3),
    (1049411586, [5539.23, 6037.85], 191.3, 211.3),
    (1049411588, [5541.42, 6037.80], 211.3, 224.8),
    (1050361580, [5676.84, 7389.38], 40.45, 53.95),
    (1050361582, [5676.39, 7380.39], 40.45, 53.95),
    (1050361584, [5676.61, 7384.89], 53.88, 65.88),
    (1050361586, [5676.53, 7383.14], 66.41, 71.4),
    (1050361588, [5676.70, 7386.64], 66.41, 71.4),
    (1051361582, [6048.00, 7409.00], 89.25, 100.25),
    (1051361584, [6120.50, 7420.25], 106.0, 117.0),
    (1051361580, [6057.75, 7435.50], 81.25, 104.75),
    (1051361590, [5953.57, 7352.32], 56.47, 68.47),
    (1051361592, [5953.50, 7350.62], 69.0, 74.0),
    (1051361594, [5953.50, 7354.02], 69.0, 74.0),
    (1051571582, [6045.69, 1879.97], 1616.73, 1624.73),
    (1051571584, [6088.19, 1853.05], 1616.23, 1624.23),
    (1043311584, [4011.67, 8666.93], 109.58, 117.58),
    (1043311580, [3985.34, 8585.21], 96.53, 117.03),
    (1051391580, [5955.74, 6425.16], 271.15, 276.15),
    (1051571580, [6087.67, 1787.26], 1616.25, 1620.75),
    // Kick-down ladders, drawn hanging: their head is the model's top less
    // the 0.66 m it slides, measured on 28001588 and its floors.
    (11001576, [4287.29, 3541.58], 1022.5, 1033.5),
    (14001544, [1773.73, 4909.11], 372.58, 384.58),
    (35001598, [4395.26, 3538.15], 973.97, 988.97),
    (1039541592, [2952.5, 2652.0], 731.4, 746.9),
    (1039541594, [2952.85, 2697.35], 719.25, 735.75),
    // Climbed in pieces over points at heights where no rung ends.
    (34121530, [3830.88, 3785.09], 744.0, 761.0),
    (32081586, [5534.11, 6305.71], 118.42, 125.92),
];

/// How far from a ladder's own end a link may end and still be right.
const LADDER_END_M: f32 = 2.5;
/// A link this low is a step beside the ladder, not a climb.
const LADDER_STEP_M: f32 = 1.5;
/// How far from the ladder the floor at its ends may begin.
const LADDER_R_M: f32 = 5.0;

/// The measured ladders of a map, by id.
fn measured(map: MapName) -> &'static [(u32, [f32; 2], f32, f32)] {
    match map {
        MapName::Overworld => MEASURED,
        MapName::Dlc => super::ladders_dlc::MEASURED,
        _ => &[],
    }
}

/// The ladders and lifts the base network of a map does not hold.
fn climbs(map: MapName) -> &'static [Climb] {
    match map {
        MapName::Overworld => CLIMBS,
        MapName::Dlc => super::ladders_dlc::LADDERS,
        _ => &[],
    }
}

impl Climb {
    fn kind(&self) -> NoteKind {
        match self.lift {
            Some(_) => NoteKind::Lift,
            None => NoteKind::Ladder,
        }
    }

    fn lands(at: &Point, landing: &Point) -> bool {
        dist2(at, landing) <= LANDING_M && (at[2] - landing[2]).abs() <= LANDING_H
    }

    /// Foot and head in the order of a climb from `a` to `b`, when it is
    /// this one's.
    fn rungs(&self, a: &Point, b: &Point) -> Option<[Point; 2]> {
        let [x, y, h] = self.foot;
        let head = [x, y, h + self.up_m];
        if Self::lands(a, &self.below) && Self::lands(b, &self.above) {
            Some([self.foot, head])
        } else if Self::lands(a, &self.above) && Self::lands(b, &self.below) {
            Some([head, self.foot])
        } else {
            None
        }
    }
}

impl Graph {
    pub(super) fn morne_ladder(
        &mut self,
        cut: &mut std::collections::HashSet<(u32, u32)>,
        add: &mut Vec<(u32, u32)>,
    ) {
        if self.map != MapName::Overworld {
            return;
        }
        let [Some(low), Some(high), Some(roof)] =
            [RUNWAY, RAMPART, ROOF].map(|p| self.exact_anchor(p))
        else {
            return;
        };
        if self.falls.climb(high, roof) != Some(NoteKind::Ladder)
            || !self.edges(high).contains(&low)
            || self.edges(low).contains(&high)
        {
            return;
        }
        for pair in [(high, roof), (roof, high)] {
            cut.insert(pair);
            self.falls.climb.remove(&pair);
        }
        // The downward edge already exists as a doubtful leap.
        self.falls.unprice((high, low));
        self.falls.ledges.remove(&(high, low));
        self.falls.pending.remove(&(high, low));
        self.falls
            .add_climbs(self.pos.len(), &[(low, high, NoteKind::Ladder)]);
        add.push((low, high));
    }

    /// The ladders and lifts of [`climbs`] and, in the overworld, the ladders
    /// of [`MEASURED`] and every lift the network does not join at its two
    /// stops, both ways, between the nearest points in use at
    /// their landings. Runs once the surveyed points are in; where a
    /// landing has none the ladder stays out.
    pub(super) fn missing_climbs(
        &mut self,
        blocked: &mut std::collections::HashSet<(u32, u32)>,
        steps: &mut Vec<(u32, u32)>,
        walks: &[(u32, u32)],
    ) {
        // The list of lifts holds for the overworld.
        let overworld = self.map == MapName::Overworld;
        let measured = measured(self.map);
        for &(id, _, foot, head) in measured {
            let Some(k) = self.gates.gates.iter().position(|g| g.id == id) else {
                continue;
            };
            for &(a, b, _) in self.gates.edges.iter().filter(|e| e.2 as usize == k) {
                let (p, q) = (self.position(a)[2], self.position(b)[2]);
                let end = |h: f32| (h - foot).abs().min((h - head).abs()) <= LADDER_END_M;
                if (p - q).abs() > LADDER_STEP_M && !(end(p) && end(q)) {
                    blocked.insert((a, b));
                }
            }
        }
        let mut found = Vec::new();
        {
            let at = |p: &Point, r: f32, dh: f32| {
                let gap = |n: u32| dist2(&self.position(n), p);
                let used = |n: u32| {
                    self.edges(n).any(|b| !blocked.contains(&(n, b)))
                        || (steps.iter().chain(walks)).any(|&(a, b)| a == n || b == n)
                };
                let mut near: Vec<u32> = (self.index.near(p[0], p[1], r))
                    .filter(|&n| gap(n) <= r && (self.position(n)[2] - p[2]).abs() <= dh)
                    .filter(|&n| used(n))
                    .collect();
                near.sort_by(|&a, &b| gap(a).total_cmp(&gap(b)));
                near
            };
            for l in climbs(self.map) {
                let below = at(&l.below, LANDING_M, LANDING_H);
                let above = at(&l.above, LANDING_M, LANDING_H);
                if let (Some(&low), Some(&high)) = (below.first(), above.first()) {
                    found.push((low, high, l.kind(), l.lift));
                }
            }
            for &(id, [x, y], foot, head) in measured {
                let listed = |l: &Climb| dist2(&l.foot, &[x, y, foot]) < 1.0;
                if CLIMBS.iter().any(listed) {
                    continue;
                }
                let below = at(&[x, y, foot], LADDER_R_M, STOP_H);
                let above = at(&[x, y, head], LADDER_R_M, STOP_H);
                let joined = below.iter().any(|&a| {
                    let climb = |&b: &u32| above.contains(&b) && !blocked.contains(&(a, b));
                    self.edges(a).any(|b| climb(&b))
                });
                if let (false, Some(&low), Some(&high)) = (joined, below.first(), above.first()) {
                    found.push((low, high, NoteKind::Ladder, Some(id)));
                }
            }
            for gate in self.gates.gates.iter().filter(|_| overworld) {
                let Some((lower, upper)) = stops(gate) else {
                    continue;
                };
                if CLIMBS.iter().any(|l| l.lift == Some(gate.id)) {
                    continue;
                }
                let (below, above) = (at(&lower, STOP_M, STOP_H), at(&upper, STOP_M, STOP_H));
                let joined = below.iter().any(|&a| {
                    let ride = |&b: &u32| above.contains(&b) && !blocked.contains(&(a, b));
                    self.edges(a).any(|b| ride(&b))
                });
                if let (false, Some(&low), Some(&high)) = (joined, below.first(), above.first()) {
                    found.push((low, high, NoteKind::Lift, Some(gate.id)));
                }
            }
        }
        for (low, high, kind, gate) in found {
            for pair in [(low, high), (high, low)] {
                // A fall between the two gives way to the climb.
                self.falls.unprice(pair);
                self.falls.ledges.remove(&pair);
                self.falls.pending.remove(&pair);
                blocked.remove(&pair);
                if !steps.contains(&pair) && !self.edges(pair.0).contains(&pair.1) {
                    steps.push(pair);
                }
            }
            self.falls.add_climbs(self.pos.len(), &[(low, high, kind)]);
            // The rider waits for the platform like at any other lift, and
            // a ladder is climbed on foot.
            if let Some(id) = gate
                && let Some(k) = self.gates.gates.iter().position(|g| g.id == id)
            {
                let table = std::sync::Arc::make_mut(&mut self.gates);
                let k = k as u16;
                table.edges.extend([(low, high, k), (high, low, k)]);
                table.edges.sort_unstable();
                table.edges.dedup();
            }
        }
    }

    fn missing_rungs(&self, from: u32, to: u32) -> Option<[Point; 2]> {
        if !self.stock_survey {
            return None;
        }
        let kind = self.falls.climb(from, to)?;
        let (a, b) = (self.position(from), self.position(to));
        climbs(self.map)
            .iter()
            .filter(|l| l.kind() == kind)
            .find_map(|l| l.rungs(&a, &b))
            .or_else(|| {
                if self.map != MapName::Overworld {
                    return None;
                }
                let on = self.gates.on(from, to).iter();
                on.filter_map(|&(_, _, k)| stops(&self.gates.gates[k as usize]))
                    .find_map(|(low, high)| {
                        let near = |p: &Point, q: &Point| {
                            dist2(p, q) <= STOP_M && (p[2] - q[2]).abs() <= STOP_H
                        };
                        let up = near(&a, &low) && near(&b, &high);
                        // The base network's own landings lie on the platform.
                        if dist2(&a, &b) < STOP_M || !(up || near(&a, &high) && near(&b, &low)) {
                            return None;
                        }
                        let (x, y) = ((low[0] + high[0]) / 2.0, (low[1] + high[1]) / 2.0);
                        Some([[x, y, a[2]], [x, y, b[2]]])
                    })
            })
    }

    pub(super) fn morne_rungs(&self, a: u32, b: u32) -> Option<[Point; 2]> {
        if !self.stock_survey
            || self.map != MapName::Overworld
            || self.falls.climb(a, b) != Some(NoteKind::Ladder)
        {
            return None;
        }
        let foot = [3994.65, 8677.62, 109.56];
        let top = [3995.6, 8677.5, 117.65];
        let pair = [self.position(a), self.position(b)];
        if pair == [RUNWAY, RAMPART] {
            Some([foot, top])
        } else if pair == [RAMPART, RUNWAY] {
            Some([top, foot])
        } else {
            None
        }
    }

    pub(super) fn steering(&self, a: u32, b: u32) -> Option<Vec<Point>> {
        let two = |steps: [Point; 2]| steps.to_vec();
        (self.crown_jump(a, b).or_else(|| self.pit_jump(a, b)))
            .map(two)
            .or_else(|| self.coast_line(a, b).map(|l| l.to_vec()))
            .or_else(|| self.mouth_line(a, b))
            .or_else(|| self.ladder_line(a, b))
            .or_else(|| self.morne_rungs(a, b).map(two))
            .or_else(|| self.missing_rungs(a, b).map(two))
    }
}

impl Bend {
    fn matches(&self, graph: &Graph, nodes: &[u32]) -> bool {
        let Some(span) = nodes.get(..self.via.len()) else {
            return false;
        };
        graph.map == self.map
            && graph.position(span[0]) == self.via[0]
            && span
                .iter()
                .zip(self.via)
                .all(|(&n, &at)| graph.exact_anchor(at) == Some(n))
            && span
                .windows(2)
                .all(|w| !graph.falls.marked(w[0]) && graph.walk_edge(w[0], w[1]))
    }
}

impl Graph {
    /// The checked Academy jump spans a drop onto a fallen strut, a
    /// walk up it, then jumps onto the cap and over the railing. The straight chord
    /// passes more than two metres above the first landing. Preserve
    /// the gaps and give the guide the measured walks between them.
    /// These points never become graph nodes or new ways onto the bridge.
    pub(super) fn academy_bridge(
        &self,
        points: &mut Vec<Point>,
        notes: &mut Vec<WayNote>,
        goal: Option<Point>,
    ) -> bool {
        const LIP: Point = [1974.25, 4912.75, 422.5];
        const STAIRS: Point = [1991., 4915.5, 425.];
        const FOOT: Point = [1976.6, 4912.65, 419.85];
        const STRUT_END: Point = [1988.47, 4915.02, 423.81];
        const CAP: Point = [1988.88, 4915.16, 424.94];
        const CAP_END: Point = [1989.79, 4915.58, 424.94];
        if !self.stock_survey || self.map != MapName::Overworld {
            return false;
        }
        let Some(n) = notes
            .iter()
            .position(|n| n.kind == NoteKind::Jump && n.at == LIP && n.text.is_some())
        else {
            return false;
        };
        let Some(i) = points.windows(2).position(|w| w == [LIP, STAIRS]) else {
            return false;
        };
        if !self
            .exact_anchor(LIP)
            .zip(self.exact_anchor(STAIRS))
            .is_some_and(|(a, b)| {
                self.checked(a, b).is_some()
                    && self.edges(a).contains(&b)
                    && self.gates.on(a, b).is_empty()
            })
        {
            return false;
        }
        let jump = |at: Point, to: Point, text: &str| WayNote {
            kind: NoteKind::Jump,
            at,
            down_m: at[2] - to[2],
            hp_pct: 0,
            text: Some(text.into()),
        };
        // The cap and stairs stand at the same height. Keep the short
        // walk on the cap or the cursor can advance across the railing.
        points.splice(i + 1..i + 1, [FOOT, STRUT_END, CAP, CAP_END]);
        notes[n].down_m = LIP[2] - FOOT[2];
        notes.splice(
            n + 1..n + 1,
            [
                jump(STRUT_END, CAP, "Jump onto the cap. A miss is deadly."),
                jump(
                    CAP_END,
                    STAIRS,
                    "Jump over the railing onto the stairs. A miss is deadly.",
                ),
            ],
        );

        // The stairs are also the graph's nearest node to the Crystal
        // Dart. Only on that approach, follow the measured turn on the
        // stairs and the last hop onto the ledge by the pickup.
        const DART: Point = [1986.8, 4908.9, 424.9];
        const RAIL: Point = [1991.79, 4908.85, 426.97];
        const LEDGE: Point = [1989.33, 4908.73, 426.78];
        let approach = [
            STAIRS,
            [1991.97, 4916.25, 424.9],
            [1992.68, 4915.03, 425.37],
            [1992.67, 4912.68, 426.06],
            RAIL,
            LEDGE,
            [1988., 4908.85, 425.41],
        ];
        if points.last() == Some(&STAIRS)
            && goal.is_some_and(|g| dist3(&g, &DART) < 0.5)
            && !approach.windows(2).any(|w| self.crosses_cut(w[0], w[1]))
        {
            points.extend_from_slice(&approach[1..]);
            notes.push(jump(RAIL, LEDGE, "Jump across to the ledge."));
        }
        true
    }

    pub(super) fn stop_at_approach(&self, nodes: &[u32], points: &mut Vec<Point>) -> bool {
        if self.stock_survey
            && nodes.len() >= 2
            && RAMPART_EXIT.matches(self, &nodes[nodes.len() - 2..])
            && points.ends_with(RAMPART_EXIT.via)
        {
            points.pop();
            points.extend_from_slice(RAMPART_EXIT.steering);
            return true;
        }
        false
    }

    /// Retain the search nodes for gates, reachability and action notes.
    /// Report whether the selected line differs from the raw graph.
    pub(super) fn walking_line(&self, nodes: &[u32]) -> (Vec<Point>, bool) {
        let mut points = Vec::with_capacity(nodes.len());
        let mut changed = false;
        let mut rest = nodes;
        while let Some((&node, tail)) = rest.split_first() {
            points.push(self.position(node));
            if let Some(&next) = tail.first()
                && let Some(steps) = self.steering(node, next)
            {
                points.extend(steps);
                rest = tail;
                changed = true;
            } else if self.stock_survey
                && let Some(b) = BENDS.iter().find(|b| b.matches(self, rest))
            {
                rest = &rest[b.via.len() - 1..];
                points.extend_from_slice(b.steering);
                changed = true;
            } else {
                rest = tail;
            }
        }
        (points, changed)
    }
}

/// The measured bends, from their first point to their last, and whether
/// their walk is in the graph.
#[cfg(test)]
pub(super) fn bends_found(g: &Graph) -> Vec<(&'static str, [Point; 2], bool)> {
    BENDS
        .iter()
        .chain([&RAMPART_EXIT])
        .filter(|b| b.map == g.map)
        .map(|b| {
            let nodes: Option<Vec<_>> = b.via.iter().map(|&p| g.exact_anchor(p)).collect();
            let found = nodes.is_some_and(|n| b.matches(g, &n));
            ("BENDS", [b.via[0], b.via[b.via.len() - 1]], found)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{GraphBuilder, World, length};
    use std::sync::Arc;

    fn bridge_graph() -> Graph {
        let mut b = GraphBuilder::default();
        let start = b.add_node([1977.75, 4868., 423.5]);
        let lip = b.add_node([1974.25, 4912.75, 422.5]);
        let stairs = b.add_node([1991., 4915.5, 425.]);
        b.add_two_way(start, lip);
        b.add_edge(lip, stairs);
        let mut graph = b.finish(MapName::Overworld);
        graph.set_fall_ways(&[crate::fall::FallWay {
            from: lip,
            to: stairs,
            at: graph.position(lip),
            depth_m: -2.5,
            kind: crate::fall::JUMP.into(),
            via: "Drop onto the strut. A miss is deadly.".into(),
            landing: Some(graph.position(stairs)),
            block: "m14_00_00_00".into(),
            cut: false,
        }]);
        graph
    }

    #[test]
    fn the_strut_is_only_on_the_checked_crossing_and_the_turn_only_for_the_dart() {
        let mut g = bridge_graph();
        let walk = |g: &Graph, goal| g.find(g.position(0), true, goal, Some(425.)).unwrap();
        let plain = walk(&g, [1986.8, 4908.9]);
        assert_eq!(plain.notes.len(), 1);
        g.stock_survey = true;
        let stairs = walk(&g, [1991., 4915.5]);
        assert_eq!(stairs.notes.len(), 3);
        assert_eq!(stairs.points.last(), Some(&g.position(2)));
        let dart = walk(&g, [1986.8, 4908.9]);
        assert_eq!(dart.nodes(), plain.nodes());
        assert_eq!(dart.notes.len(), 4);
        assert_eq!(dart.length_m, length(&dart.points));
        assert!(!g.edges(2).contains(&1));
        g.falls.ways.clear();
        assert_eq!(walk(&g, [1986.8, 4908.9]).points, plain.points);
    }

    // Replay the two landings and the turn on the same path, before
    // any new search. Also runs on the surveyed Academy data.
    #[test]
    fn academy_bridge_replay() {
        use crate::coords::{BlockId, WorldMapper, px_to_global};
        use crate::guide::{Cue, GuideSettings, Run, tests::on_map_target};
        use crate::navigate::{Follower, Graphs, Here, Target};
        use crate::pull::{Drawing, Plan};
        use crate::{flow, line};

        let map = MapName::Overworld;
        let g = if let Some(dir) = std::env::var_os("CODEX_ACADEMY_PATHS") {
            let mut graphs = Graphs::default();
            graphs.set_dir(Some(dir.into()));
            graphs.raw(map, &|_| ()).unwrap()
        } else {
            let mut g = bridge_graph();
            g.stock_survey = true;
            Arc::new(g)
        };
        let here = |at| Here {
            map,
            at,
            have_height: true,
        };
        let goal = Target {
            route: "academy".into(),
            waypoint: 22,
            name: "Crystal Dart".into(),
            map,
            x: 1986.8,
            y: 4908.9,
            h: Some(424.9),
            dungeon: None,
        };
        let mut follower = Follower::default();
        let path = follower
            .find(here([1977.87, 4867.49, 423.68]), goal, Some(&g), None, 0)
            .clone();
        assert_eq!(path.notes.len(), 4);
        let plan = Plan::new(&g, &path.points);
        let pieces = (0..plan.locked.len())
            .map(|i| plan.original(i, "pin"))
            .collect();
        let drawing = Arc::new(Drawing { plan, pieces });
        let mapper = WorldMapper::new(vec![]);
        let mut was = (0, 0);
        for (i, (at, stop, end_h, mist)) in [
            ([1976.65, 4913.05, 423.54], Some(Cue::Hurt), 422.5, false),
            ([1978.55, 4913.41, 420.68], Some(Cue::Hurt), 423.81, true),
            ([1981.52, 4913.91, 421.46], Some(Cue::Hurt), 423.81, true),
            ([1984.69, 4914.45, 422.53], Some(Cue::Hurt), 423.81, false),
            ([1988.47, 4915.02, 423.81], Some(Cue::Hurt), 423.81, false),
            ([1989.22, 4915.29, 424.83], Some(Cue::Hurt), 424.94, false),
            ([1991.97, 4916.25, 424.9], Some(Cue::Break), 426.97, true),
            ([1992.67, 4912.68, 426.06], Some(Cue::Break), 426.97, true),
            ([1991.79, 4908.85, 426.97], Some(Cue::Break), 426.97, false),
            ([1989.33, 4908.73, 426.78], None, 425.41, false),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(
                matches!(
                    follower.step(Some(here(at)), Some(&path.target), 0, i as f64),
                    crate::navigate::Step::Keep
                ),
                "{at:?}"
            );
            let run = Run::of(
                &path,
                &path.points,
                Some(here(at)),
                Some(drawing.clone()),
                was,
            );
            let mut t = on_map_target([0.; 3], path.points.clone());
            t.path_heights = true;
            let points = run.apply_drawing(&mut t, &mapper).unwrap();
            run.apply(&mut t);
            t.path_local = points;
            was = t.run;
            assert_eq!(t.stop, stop, "{at:?}");
            assert!(
                (t.path_local.last().unwrap()[1] - end_h).abs() < 0.01,
                "{at:?}"
            );
            if mist {
                let player = mapper
                    .to_local(
                        BlockId::parse(&t.frame).unwrap(),
                        &px_to_global(map, [at[0], at[1]], at[2]),
                    )
                    .unwrap();
                let line =
                    line::line(&t, player, &GuideSettings::default(), &line::Look::CLEAR).unwrap();
                // A runner on this walk, not just a preview beyond the next jump.
                assert!(
                    (0..30).any(|i| !line.runners(&flow::Look::CLEAR, i as f64 / 30.).is_empty()),
                    "{at:?}"
                );
            }
        }
    }

    fn fixture(b: &Bend) -> (Graph, Vec<u32>) {
        let mut builder = GraphBuilder::default();
        let nodes: Vec<_> = b.via.iter().map(|&p| builder.add_node(p)).collect();
        for pair in nodes.windows(2) {
            builder.add_two_way(pair[0], pair[1]);
        }
        (builder.finish(b.map), nodes)
    }

    #[test]
    fn corrections_require_stock_data_and_the_complete_directed_walk() {
        for b in BENDS {
            let (mut graph, mut nodes) = fixture(b);
            assert_eq!(graph.walk_points(&nodes), b.via);
            graph.stock_survey = true;
            let mut expected = vec![b.via[0]];
            expected.extend_from_slice(b.steering);
            expected.push(*b.via.last().unwrap());
            assert_eq!(graph.walk_points(&nodes), expected);
            for end in 1..nodes.len() {
                assert_eq!(graph.walk_points(&nodes[..end]), b.via[..end]);
            }
            nodes.reverse();
            assert_eq!(
                graph.walk_points(&nodes),
                b.via.iter().copied().rev().collect::<Vec<_>>()
            );
            nodes.reverse();
            graph.set_climbs(&[(0, 1, NoteKind::Ladder)]);
            assert_eq!(graph.walk_points(&nodes), b.via);
            assert_eq!(graph.walking_line(&nodes).0, b.via);
        }
    }

    #[test]
    fn a_gate_dungeon_boundary_or_duplicate_anchor_keeps_the_original_line() {
        for b in BENDS {
            let (mut graph, nodes) = fixture(b);
            graph.stock_survey = true;
            graph.set_inside(vec![[0, 1]]);
            assert_eq!(graph.walking_line(&nodes).0, b.via);
            graph.set_inside(vec![]);
            Arc::make_mut(&mut graph.gates).edges.push((0, 1, 0));
            assert_eq!(graph.walking_line(&nodes).0, b.via);

            let mut builder = GraphBuilder::default();
            for &p in b.via {
                builder.add_node(p);
            }
            builder.add_node(b.via[0]);
            for pair in nodes.windows(2) {
                builder.add_edge(pair[0], pair[1]);
            }
            let mut ambiguous = builder.finish(b.map);
            ambiguous.stock_survey = true;
            assert_eq!(ambiguous.walk_points(&nodes), b.via);
        }
    }

    #[test]
    fn local_and_world_paths_keep_nodes_and_charge_the_walked_distance() {
        for b in BENDS {
            let (mut graph, nodes) = fixture(b);
            graph.stock_survey = true;
            let [x, y, h] = *b.via.last().unwrap();
            let found = graph.find(b.via[0], true, [x, y], Some(h)).unwrap();
            assert_eq!(found.nodes(), nodes);
            assert_eq!(found.length_m, length(&found.points));
            assert!(found.length_m > length(b.via));
            let world = World::new(vec![Arc::new(graph)], &[]);
            let steps: Vec<_> = nodes.iter().map(|&n| ((0, n), None)).collect();
            let route = world.route(&steps, [x, y], Some(h), 0);
            assert_eq!(route.parts[0].points, found.points);
            assert_eq!(route.parts[0].nodes, nodes);
            assert_eq!(route.length_m, found.length_m);
            assert!((route.cost_m - route.length_m).abs() < 0.001);
        }
    }

    #[test]
    #[ignore = "set CODEX_GATE_FIXTURE to the calibrated stock paths directory"]
    fn stock_graphs_use_the_measured_lines() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_GATE_FIXTURE").unwrap().into()));
        for b in BENDS {
            let graph = graphs.get(b.map, &|_| {}).unwrap();
            let [x, y, h] = *b.via.last().unwrap();
            let f = graph.find(b.via[0], true, [x, y], Some(h)).unwrap();
            if graph.exact_points() > 0 {
                // Points of its own on the same way.
                let near = |p: Option<&Point>, q: &Point| p.is_some_and(|p| dist3(p, q) < 1.5);
                assert!(near(f.points.first(), &b.via[0]) && !f.ends_short);
                assert!(near(f.points.last(), &[x, y, h]), "{:?}", f.points);
                let line: f32 = b.via.windows(2).map(|w| dist3(&w[0], &w[1])).sum();
                assert!(f.length_m < line + 12., "{:?} {}", b.via, f.length_m);
                continue;
            }
            assert_eq!(f.points.first(), b.via.first());
            assert_eq!(f.points.last(), b.via.last());
            assert_eq!(&f.points[1..f.points.len() - 1], b.steering, "{:?}", b.via);
        }
    }

    #[test]
    fn rampart_approach_reaches_the_stop_without_moving_a_through_node() {
        let (mut graph, nodes) = fixture(&RAMPART_EXIT);
        graph.stock_survey = true;
        let [a, b] = [RAMPART_EXIT.via[0], RAMPART_EXIT.via[1]];
        let f = graph.find(a, true, [b[0], b[1]], Some(b[2])).unwrap();
        assert!(!f.ends_short);
        assert_eq!(f.nodes(), nodes);
        assert_eq!(&f.points[1..], RAMPART_EXIT.steering);
        assert_eq!(graph.position(nodes[1]), b);
        // Only the graph node is within the arrival radius at its far edge.
        let edge = [b[0] + super::super::END_HOP_M, b[1]];
        assert!(!graph.find(a, true, edge, Some(b[2])).unwrap().ends_short);
        let reverse = graph.find(b, true, [a[0], a[1]], Some(a[2])).unwrap();
        assert!(!reverse.ends_short);
        assert_eq!(reverse.points, [b, a]);
        let mut through = graph.walk_points(&[0, 1, 0]);
        assert!(!graph.stop_at_approach(&[0, 1, 0], &mut through));
        assert_eq!(through, [a, b, a]);
        let world = World::new(vec![Arc::new(graph)], &[]);
        let route = world.route(
            &[((0, 0), None), ((0, 1), None)],
            [b[0], b[1]],
            Some(b[2]),
            0,
        );
        assert!(!route.parts[0].ends_short);
        assert_eq!(route.parts[0].points, f.points);
        let at_edge = world.route(&[((0, 0), None), ((0, 1), None)], edge, Some(b[2]), 0);
        assert!(!at_edge.parts[0].ends_short);
        assert!((route.cost_m - f.length_m).abs() < 0.001);
    }

    /// A measured ladder that has to be let down first keeps its gate on
    /// every link between its foot and its head, and reaches both.
    fn hung_ladders_keep_their_gate(g: &Graph) {
        for &(id, [x, y], foot, head) in measured(g.map) {
            let Some(k) = (g.gates.gates.iter()).position(|t| t.id == id && !t.flags.is_empty())
            else {
                continue;
            };
            let end = |n: u32, h: f32| (g.position(n)[2] - h).abs() <= LADDER_END_M;
            let mut links = 0;
            // The index hands out whole cells: the next ladder may be in one.
            let beside = |n: &u32| dist2(&g.position(*n), &[x, y, 0.0]) <= LADDER_R_M;
            for a in g.near(x, y, LADDER_R_M).filter(beside) {
                for b in g.edges(a).filter(beside) {
                    let climbs = g.falls.climb(a, b) == Some(NoteKind::Ladder);
                    if !climbs || !end(a, foot) || !end(b, head) {
                        continue;
                    }
                    let gated = |e: (u32, u32)| {
                        (g.gates.edges.iter()).any(|&(u, v, i)| (u, v) == e && i as usize == k)
                    };
                    assert!(
                        gated((a, b)) && gated((b, a)),
                        "ladder {id} without its gate: {:?} -> {:?}",
                        g.position(a),
                        g.position(b)
                    );
                    links += 1;
                }
            }
            println!("ladder {id}: {links} links, all behind its gate");
            assert!(links > 0, "ladder {id} is not in");
        }
    }

    /// The underground's refused steps are out of the network the game reads.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_refused_steps_of_the_underground_are_out() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut raw = graphs.raw(MapName::Underground, &|_| {}).unwrap();
        let g = std::sync::Arc::make_mut(&mut raw);
        g.apply_live_fixes(&crate::paths::live::hand(MapName::Underground));
        use crate::paths::refused::{UNDERGROUND, UNDERGROUND_DEADLY};
        let mut back = Vec::new();
        for [p, q] in UNDERGROUND.iter().chain(UNDERGROUND_DEADLY) {
            if sought(&[*p, *q]) {
                back.extend(crossing(g, [*p, *q]));
            }
            // The calculated network has points of its own.
            let (a, b) = match (g.exact_anchor(*p), g.exact_anchor(*q)) {
                (Some(a), Some(b)) => (a, b),
                _ if g.exact_points() > 0 => continue,
                _ => panic!("no point at {p:?} or {q:?}"),
            };
            assert!(
                !g.edges(a).contains(&b) && !g.edges(b).contains(&a),
                "{p:?} -> {q:?}"
            );
        }
        none_back(back);
    }

    /// How far a point of the calculated network lies from an end of a step
    /// at most to be the same place, sideways and in height (metres).
    const BESIDE_M: f32 = 1.25;

    /// The steps of the calculated network that lead from beside one end of a
    /// refused step to beside its other end, either way.
    fn crossing(g: &Graph, [p, q]: [Point; 2]) -> Vec<[Point; 2]> {
        let beside = |p: Point| {
            let at = |n: &u32| {
                let q = g.position(*n);
                dist2(&q, &p) <= BESIDE_M && (q[2] - p[2]).abs() <= BESIDE_M
            };
            (g.near(p[0], p[1], BESIDE_M))
                .filter(|n| g.exact_node(*n) && at(n))
                .collect::<Vec<_>>()
        };
        let (from, to) = (beside(p), beside(q));
        let both = |(a, b): (&Vec<u32>, &Vec<u32>)| {
            let legs = a.iter().flat_map(|&n| g.edges(n).map(move |m| (n, m)));
            let legs = legs.filter(|l| b.contains(&l.1));
            legs.map(|(n, m)| [g.position(n), g.position(m)])
                .collect::<Vec<_>>()
        };
        [(&from, &to), (&to, &from)].map(both).concat()
    }

    /// The refused steps to look for: those that fall or climb, and those that
    /// killed. The other level ones were refused at a wall or a gap between
    /// two points, and good ground lies all round them.
    fn sought(step: &[Point; 2]) -> bool {
        use crate::paths::{ladders_dlc::DEADLY, refused::UNDERGROUND_DEADLY};
        (step[0][2] - step[1][2]).abs() >= 3.
            || DEADLY.contains(step)
            || UNDERGROUND_DEADLY.contains(step)
    }

    fn none_back(steps: Vec<[Point; 2]>) {
        let new: Vec<_> = steps
            .iter()
            .filter(|s| !super::super::judged::HOLD.contains(s))
            .collect();
        assert!(new.is_empty(), "refused steps are back: {new:?}");
    }

    #[test]
    fn a_refused_step_is_found_again_beside_its_place() {
        use crate::paths::exact::tests::{two_state_table, walk_legs};
        let mut b = GraphBuilder::default();
        b.add_node([300., 10., 9.]);
        let mut g = b.finish(MapName::Overworld);
        let (top, foot) = ([300., 10., 9.], [303., 10., 1.]);
        g.replace_with(two_state_table(
            vec![top, foot, [330., 10., 1.]],
            walk_legs(3),
        ));
        let refused = [[300.5, 10.5, 9.5], [303., 9.5, 0.5]];
        assert_eq!(crossing(&g, refused), [[top, foot], [foot, top]]);
        // Another floor, another landing.
        assert!(crossing(&g, [[300., 10., 5.], refused[1]]).is_empty());
        assert!(crossing(&g, [refused[0], [306., 10., 1.]]).is_empty());
    }

    /// Two ways of the old network, point by point.
    fn the_pit_and_the_coast(g: &Graph) {
        // Dragon's Pit: in through the cave mouth, down the pit, and on to its
        // terminus, from where Charo's Hidden Grave is reached.
        let pit = g.find([5123.5, 6003.75, 363.5], true, [5319.7, 6064.3], Some(95.9));
        let pit = pit.expect("a way through Dragon's Pit");
        assert!(
            pit.points.contains(&[5141.0, 6003.8, 363.3]),
            "{:?}",
            pit.points
        );
        let edge = [5277.5, 5960.5, 294.5];
        let at = pit.points.iter().position(|p| *p == edge);
        assert!(!pit.ends_short && at.is_some(), "{:?}", pit.points);
        assert_eq!(pit.points[at.unwrap() + 1], [5277.5, 5963.0, 96.0]);
        let note = pit.notes.iter().find(|n| n.at == edge).expect("a note");
        assert_eq!((note.kind, note.hp_pct), (NoteKind::Scripted, 0));
        assert_eq!(note.text.as_deref(), Some("jump into the pit"));
        // From the plateau down to the coast, off the ledge's west tip.
        let coast = g.find([5399.25, 6570.0, 39.75], true, [5392.5, 6583.5], Some(26.0));
        let coast = coast.expect("a way down to the coast");
        let tip = [5399.2, 6585.0, 41.1];
        let at = coast.points.iter().position(|p| *p == tip);
        assert!(!coast.ends_short && at.is_some(), "{:?}", coast.points);
        assert_eq!(coast.points[at.unwrap() + 1], [5397.0, 6585.0, 25.2]);
        let note = coast.notes.iter().find(|n| n.at == tip).expect("a note");
        assert_eq!((note.kind, note.hp_pct), (NoteKind::Drop, 0));
        assert!(coast.length_m < 80.0, "{:?}", coast.points);
    }

    /// Every ladder of the DLC's list is climbed both ways on the network the
    /// game reads, and no climb to a wrong floor is left.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_dlc_ladders_end_where_they_are_measured() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut raw = graphs.raw(MapName::Dlc, &|_| {}).unwrap();
        let g = std::sync::Arc::make_mut(&mut raw);
        g.apply_live_fixes(&crate::paths::live::hand(MapName::Dlc));
        use crate::paths::ladders_dlc::{DEADLY, FALSE_FALLS, SHAFTS, WRONG_ENDS};
        let falls = FALSE_FALLS.iter().chain(DEADLY).chain(SHAFTS);
        let falls = falls.chain(crate::paths::refused::DLC);
        // The calculated network has points of its own, each step judged.
        let new = g.exact_points() > 0;
        let mut back = Vec::new();
        for [p, q] in WRONG_ENDS.iter().chain(falls) {
            if sought(&[*p, *q]) {
                back.extend(crossing(g, [*p, *q]));
            }
            let (a, b) = match (g.exact_anchor(*p), g.exact_anchor(*q)) {
                (Some(a), Some(b)) => (a, b),
                _ if new => continue,
                _ => panic!("no point at {p:?} or {q:?}"),
            };
            assert!(
                !g.edges(a).contains(&b) && !g.edges(b).contains(&a),
                "{p:?}"
            );
        }
        none_back(back);
        // A fall over 20 m kills. Only a way known by hand or measured may
        // look like one: it goes down in steps, or the game catches it.
        for a in 0..g.node_count() as u32 {
            for b in g.edges(a) {
                let (p, q) = (g.position(a), g.position(b));
                let known = g.falls.ways.contains_key(&(a, b)) || g.falls.climb(a, b).is_some();
                assert!(
                    p[2] - q[2] <= 20.0 || known || g.edges(b).contains(&a),
                    "a deep fall nobody knows: {p:?} -> {q:?}"
                );
            }
        }
        if !new {
            the_pit_and_the_coast(g);
            hung_ladders_keep_their_gate(g);
        }
        let mut missing = Vec::new();
        for l in climbs(MapName::Dlc) {
            let at = |p: Point| {
                (g.near(p[0], p[1], LANDING_M))
                    .filter(|&n| Climb::lands(&g.position(n), &p))
                    .collect::<Vec<_>>()
            };
            let (low, high) = (at(l.below), at(l.above));
            let climb = |a: u32, b: u32| {
                g.edges(a).contains(&b) && g.falls.climb(a, b) == Some(NoteKind::Ladder)
            };
            let stands = (low.iter()).any(|&a| high.iter().any(|&b| climb(a, b) && climb(b, a)));
            // A way down may take a fall beside the ladder; the way up may not
            // end short of the head.
            let up = g.find(l.below, true, [l.above[0], l.above[1]], Some(l.above[2]));
            let up = up.is_ok_and(|f| !f.ends_short);
            println!("{:?} stands {stands}, way up {up}", l.foot);
            // The calculated network fastens it to the nearest point it has.
            if !(stands || new) || !up {
                missing.push(l.foot);
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// Every point and link of a network; the flags as the census writes them.
    fn dump(g: &Graph, to: &std::path::Path) {
        let (mut nodes, mut links) = (Vec::new(), Vec::new());
        let gates = g.gates.edges.iter().map(|&(a, b, _)| (a, b));
        let gates = gates.collect::<std::collections::HashSet<_>>();
        for a in 0..g.node_count() as u32 {
            nodes.extend(g.position(a).iter().flat_map(|v| v.to_le_bytes()));
            for b in g.edges(a) {
                links.extend(a.to_le_bytes().into_iter().chain(b.to_le_bytes()));
                let k = (a, b);
                let flags = u16::from(gates.contains(&k))
                    | u16::from(g.falls.climb.contains_key(&k)) << 1
                    | u16::from(g.falls.ledges.contains_key(&k)) << 2
                    | u16::from(g.falls.shut.contains(&k)) << 5
                    | u16::from(g.falls.obstructed(a, b)) << 6
                    | u16::from(g.falls.ways.contains_key(&k)) << 7;
                links.extend(flags.to_le_bytes().into_iter().chain([0u8; 4]));
            }
        }
        std::fs::write(to.with_extension("coords"), nodes).unwrap();
        std::fs::write(to.with_extension("links"), links).unwrap();
    }

    /// On every map a ladder that has to be let down first is behind its
    /// gate, and all seven of them are looked at.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn every_hung_ladder_keeps_its_gate() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let mut seen = 0;
        for map in MapName::ALL {
            let g = graphs.raw(map, &|_| {}).unwrap();
            hung_ladders_keep_their_gate(&g);
            seen += (measured(map).iter())
                .filter(|l| {
                    g.gates
                        .gates
                        .iter()
                        .any(|t| t.id == l.0 && !t.flags.is_empty())
                })
                .count();
        }
        assert_eq!(seen, 7);
    }

    /// On the stock network every ladder of the list is climbed both ways,
    /// every lift is a ride between its two stops, and the lower grace of
    /// Ruin-Strewn Precipice reaches the ones above.
    #[test]
    #[ignore = "requires the stock paths in CODEX_CARIA_PATHS"]
    fn the_missing_ladders_stand() {
        let mut graphs = crate::navigate::Graphs::default();
        graphs.set_dir(Some(std::env::var_os("CODEX_CARIA_PATHS").unwrap().into()));
        let g = graphs.raw(MapName::Overworld, &|_| {}).unwrap();
        let way = |a: Point, b: Point| g.find(a, true, [b[0], b[1]], Some(b[2])).unwrap();
        for l in CLIMBS {
            // The calculated network has no steps for a lift: the ride is a
            // connection of its own, from stop to stop.
            if l.lift.is_some() && g.exact_points() > 0 {
                let stop = |p: &Point, h: f32| {
                    dist2(p, &l.foot) <= LANDING_M && (p[2] - h).abs() <= LANDING_M
                };
                let (low, high) = (l.foot[2], l.foot[2] + l.up_m);
                let ride = graphs.links().iter().any(|k| {
                    let (a, b) = (&k.from.at, &k.to.at);
                    stop(a, low) && stop(b, high) || stop(b, low) && stop(a, high)
                });
                assert!(ride, "no ride at {:?}", l.foot);
                continue;
            }
            for (a, b) in [(l.below, l.above), (l.above, l.below)] {
                let f = way(a, b);
                println!("{:?} {} m, {:?}", l.foot, f.length_m, f.nodes());
                assert!(!f.ends_short && f.length_m < l.up_m + 40.0);
                // The calculated network may know a shorter way to drop down.
                let drops = f.nodes().iter().all(|&n| g.exact_node(n))
                    && a[2] > b[2]
                    && f.notes.iter().any(|n| n.kind == NoteKind::Drop);
                assert!(drops || f.notes.iter().any(|n| n.kind == l.kind()));
            }
        }
        // Lifts are rides of the whole world, here with every door open.
        let maps = MapName::ALL.map(|m| graphs.raw(m, &|_| {}).unwrap());
        let p = crate::plan::Planner::new(maps.to_vec(), graphs.links().to_vec());
        graphs.set_state(p.all(&p.now(&crate::ways::WorldState::observed())));
        let world = graphs.world(&|_| {}).unwrap();
        let reach = |a: Point, b: Point| {
            let (o, [x, y, h]) = (MapName::Overworld, b);
            let walk = g.find(a, true, [x, y], Some(h));
            if let Some(f) = walk.ok().filter(|f| !f.ends_short) {
                println!("{a:?} -> {b:?}: {} m on foot", f.length_m);
                return true;
            }
            let ride = world.find(o, a, true, o, [x, y], Some(h)).ok();
            println!(
                "{a:?} -> {b:?}: {:?} m by lift",
                ride.as_ref().map(|r| r.length_m)
            );
            ride.is_some_and(|r| r.parts.last().is_some_and(|p| !p.ends_short))
        };
        let grace = [2572.1, 3607.4, 404.8];
        for above in [
            [2467.5, 3640.7, 516.0],
            [2356.6, 3593.5, 519.1],
            [2385.9, 3518.6, 656.4],
        ] {
            assert!(reach(grace, above), "{above:?}");
        }
        // For ladder-check/check.py and falls.py, which measure every ladder
        // and every fall of a map.
        if let Some(dir) = std::env::var_os("CODEX_DUMP") {
            let dir = std::path::PathBuf::from(dir);
            dump(&g, &dir.join("whole"));
            for map in [MapName::Underground, MapName::Dlc] {
                let g = graphs.raw(map, &|_| {}).unwrap();
                dump(&g, &dir.join(map.as_str()));
            }
        }
        hung_ladders_keep_their_gate(&g);
        for map in [MapName::Underground, MapName::Dlc] {
            hung_ladders_keep_their_gate(&graphs.raw(map, &|_| {}).unwrap());
        }
        // No measured ladder leads to a floor it does not reach.
        let mut owner = std::collections::HashMap::new();
        for &(a, b, k) in &g.gates.edges {
            owner.insert((a, b), g.gates.gates[k as usize].id);
        }
        for &(id, [x, y], foot, head) in MEASURED {
            let mut right = false;
            for a in g.near(x, y, LADDER_R_M) {
                for b in g.edges(a) {
                    let (p, q) = (g.position(a), g.position(b));
                    if g.falls.climb(a, b) != Some(NoteKind::Ladder)
                        || q[2] - p[2] <= LADDER_STEP_M
                        || dist2(&q, &[x, y, 0.0]) > LADDER_R_M
                        || p[2] > head + 1.0
                        || q[2] < foot - 1.0
                    {
                        continue;
                    }
                    let end = |h: f32| (h - foot).abs().min((h - head).abs()) <= LADDER_END_M;
                    // The next ladder may begin beside this one's head.
                    let other = owner.get(&(a, b)).is_some_and(|&o| o != id);
                    let other = other
                        || MEASURED.iter().any(|&(i, at, low, high)| {
                            let near = |h: f32, v: f32| (h - v).abs() <= LADDER_END_M;
                            i != id
                                && dist2(&q, &[at[0], at[1], 0.0]) <= LADDER_R_M
                                && near(p[2], low)
                                && near(q[2], high)
                        });
                    if other {
                        continue;
                    }
                    assert!(
                        end(p[2]) && end(q[2]),
                        "ladder {id} from {foot} to {head}: {p:?} -> {q:?}"
                    );
                    right |= q[2] - p[2] > (head - foot) / 2.0;
                }
            }
            println!(
                "measured ladder {id}: {}",
                if right { "right" } else { "NO WAY" }
            );
        }
        // Every lift whose stops have a floor is ridden both ways.
        let mut wrong = Vec::new();
        for gate in &g.gates.gates {
            let Some((low, high)) = stops(gate) else {
                continue;
            };
            let floor = |p: &Point| {
                let n = g.nearest(*p, STOP_M, STOP_H, false)?;
                Some(g.position(n))
            };
            // Its upper floor begins beyond the stop: it is in the list.
            if CLIMBS.iter().any(|l| l.lift == Some(gate.id)) {
                continue;
            }
            let (Some(low), Some(high)) = (floor(&low), floor(&high)) else {
                println!("lift {}: a stop without a floor", gate.id);
                continue;
            };
            // The calculated network has them as rides of the world, which
            // `lifts_are_placed_at_both_stops` looks at.
            let new = |p: &Point| {
                g.nearest(*p, STOP_M, STOP_H, false)
                    .is_some_and(|n| g.exact_node(n))
            };
            if new(&low) || new(&high) {
                continue;
            }
            for (a, b) in [(low, high), (high, low)] {
                let up = (a[2] - b[2]).abs();
                let f = g.find(a, true, [b[0], b[1]], Some(b[2]));
                let ok = (f.as_ref()).is_ok_and(|f| !f.ends_short && f.length_m < up + 80.0);
                if !ok {
                    let said = f.map(|f| (f.length_m, f.ends_short));
                    wrong.push((gate.id, a, b, said));
                }
            }
        }
        assert!(wrong.is_empty(), "lifts not ridden: {wrong:?}");
        // The owner's way through it, stop by stop, and back.
        let climb = [
            ("village grace", [2564.4, 3616.9, 240.7]),
            ("first lift, below", [2651.5, 3635.9, 282.0]),
            ("first lift, above", [2650.7, 3649.5, 398.0]),
            ("lower grace", grace),
            ("second lift, above", [2574.4, 3593.1, 426.6]),
            ("ladder 3901532, below", [2552.9, 3547.8, 427.6]),
            ("ladder 3901530, below", [2552.7, 3533.6, 438.3]),
            ("ladder 3901530, above", [2547.9, 3526.2, 447.5]),
            ("ladder 3901534, below", [2476.1, 3531.3, 453.6]),
            ("ladder 3901534, above", [2479.4, 3536.5, 467.5]),
            ("ladder 3901536, below", [2501.2, 3592.4, 468.9]),
            ("ladder 3901536, above", [2502.5, 3587.8, 478.6]),
            ("third lift, below", [2479.6, 3627.8, 481.3]),
            ("Overlook", [2467.5, 3640.7, 516.0]),
            ("Makar", [2356.6, 3593.5, 519.1]),
            ("Abandoned Coffin", [2385.9, 3518.6, 656.4]),
        ];
        // Over ladder 3901538 and the walkway to the sword on the roof.
        let sword = way([2502.5, 3587.8, 478.6], [2530.2, 3518.7, 486.3]);
        assert!(
            !sword.ends_short && sword.length_m < 200.0,
            "{}",
            sword.length_m
        );
        for w in climb.windows(2) {
            for (a, b) in [(w[0], w[1]), (w[1], w[0])] {
                assert!(reach(a.1, b.1), "{} -> {}", a.0, b.0);
            }
        }
    }
}
