// SPDX-License-Identifier: MIT
//! Where the game itself puts a held item: the formulas of its first-person renderer.
//!
//! The game puts these on an item after a mod's pose. Knowing them, `Motion` can undo them and have
//! the item where it wants it.

use crate::fit::Fit;
use std::f32::consts::{PI, TAU};

/// What the game does with an item in a frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Act {
    /// Not in use: swung.
    #[default]
    Free,
    /// A loaded crossbow, turned aside.
    Charged,
    /// Eating or, by the `sip`, drinking: ticks left and in all.
    Meal { left: f32, whole: f32, sip: bool },
    /// Drawing a bow, for this many ticks.
    Drawing { ticks: f32 },
    /// Loading a crossbow, for this many ticks of the time it takes.
    Cranking { ticks: f32, whole: f32 },
    /// Holding a trident ready, for this many ticks.
    Poised { ticks: f32 },
    /// Brushing: ticks left at this moment.
    Brushing { left: f32 },
    /// A sword held across to block, which the game leaves as it is.
    Across,
    /// In use, held as it is: a raised shield.
    Steady,
    /// The same with a horn at the mouth.
    Tooting,
    /// Whirled along by a riptide.
    Spinning,
    /// A spear held out in a charge, which the game moves in a way of its own.
    Levelled,
}

/// The game's swing of an item in the right hand, `lowered` by 0 to 1.
pub fn swing(swing: f32, lowered: f32) -> Fit {
    let root = swing.sqrt();
    let (out, late, last) = ((root * PI).sin(), (swing * PI).sin(), (swing * swing * PI).sin());
    Fit::shift([0.56 - 0.4 * out, -0.52 - 0.6 * lowered + 0.2 * (root * TAU).sin(), -0.72 - 0.2 * late])
        .of(Fit::y(45.0 - 20.0 * last))
        .of(Fit::z(-20.0 * out))
        .of(Fit::x(-80.0 * out))
        .of(Fit::y(-45.0))
}

impl Act {
    /// The hand could do something else.
    pub fn free(self) -> bool {
        matches!(self, Act::Free | Act::Charged)
    }

    /// Shown by another model of the item, which has a display of its own.
    pub fn raises(self) -> bool {
        matches!(self, Act::Steady | Act::Tooting)
    }

    /// The game's pose of the item, less a drawn bow's slight stretch.
    pub fn pose(self, left: bool, swing: f32, lowered: f32) -> Option<Fit> {
        let still = Fit::shift([0.56, -0.52 - 0.6 * lowered, -0.72]);
        let right = match self {
            Act::Levelled => return None,
            Act::Charged if swing < 0.001 => still.of(Fit::shift([-0.641864, 0.0, 0.0])).of(Fit::y(10.0)),
            Act::Free | Act::Charged => self::swing(swing, lowered),
            Act::Steady | Act::Tooting | Act::Across => still,
            Act::Spinning => still.of(Fit::shift([-0.4, 0.8, 0.3])).of(Fit::y(65.0)).of(Fit::z(-85.0)),
            Act::Meal { left, whole, .. } => {
                let part = (left / whole.max(1.0)).clamp(0.0, 1.0);
                let bob = if part < 0.8 { ((left / 4.0 * PI).cos() * 0.1).abs() } else { 0.0 };
                let near = 1.0 - part.powi(27);
                Fit::shift([near * 0.6, bob - near * 0.5, 0.0])
                    .of(Fit::y(near * 90.0))
                    .of(Fit::x(near * 10.0))
                    .of(Fit::z(near * 30.0))
                    .of(still)
            }
            Act::Brushing { left: ticks } => {
                let sweep = Fit::x(-15.0 + 75.0 * ((1.0 - ticks.rem_euclid(10.0) / 10.0) * TAU).cos());
                if left {
                    // No mirror image of the right hand's.
                    return Some(
                        Fit::shift([-0.56, -0.52 - 0.6 * lowered, -0.72])
                            .of(Fit::shift([0.1, 0.83, 0.35]))
                            .of(Fit::x(-80.0))
                            .of(Fit::y(-90.0))
                            .of(sweep)
                            .of(Fit::shift([-0.3, 0.22, 0.35])),
                    );
                }
                still.of(Fit::shift([-0.25, 0.22, 0.35])).of(Fit::x(-80.0)).of(Fit::y(90.0)).of(sweep)
            }
            Act::Drawing { .. } | Act::Cranking { .. } | Act::Poised { .. } => {
                let (at, pitch, yaw, push) = match self {
                    Act::Cranking { .. } => ([-0.4785682, -0.094387, 0.05731531], -11.935, 65.3, 0.04),
                    Act::Poised { .. } => ([-0.5, 0.7, 0.1], -55.0, 35.3, 0.2),
                    _ => ([-0.2785682, 0.18344387, 0.15731531], -13.935, 35.3, 0.04),
                };
                still
                    .of(Fit::shift(at))
                    .of(Fit::x(pitch))
                    .of(Fit::y(yaw))
                    .of(Fit::z(-9.785))
                    .of(Fit::shift([0.0, 0.0, self.power() * push]))
                    .of(Fit::y(-45.0))
            }
        };
        Some(if left { right.mirrored() } else { right })
    }

    /// How far a weapon is drawn, 0 to 1.
    pub fn power(self) -> f32 {
        match self {
            Act::Cranking { ticks, whole } => (ticks / whole.max(1.0)).clamp(0.0, 1.0),
            Act::Poised { ticks } => (ticks / 10.0).clamp(0.0, 1.0),
            Act::Drawing { ticks } => {
                let part = ticks.max(0.0) / 20.0;
                ((part * part + part * 2.0) / 3.0).min(1.0)
            }
            _ => 0.0,
        }
    }
}

/// The hand, 0 or 1, that the game shows without the other, by what they hold (and whether that is
/// a loaded crossbow) and by the hand and the item in use.
pub fn alone(held: [Option<(&str, bool)>; 2], using: Option<(usize, &str)>) -> Option<usize> {
    let drawn = |id: &str| matches!(id, "minecraft:bow" | "minecraft:crossbow");
    let loaded = |hand: usize| held[hand].is_some_and(|(id, loaded)| loaded && id == "minecraft:crossbow");
    match using {
        Some((hand, id)) if drawn(id) => Some(hand),
        Some((0, _)) if loaded(1) => Some(0),
        None if loaded(0) => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_at_rest_is_where_vanilla_has_it() {
        let rest = Act::Free.pose(false, 0.0, 0.0).unwrap();
        for (got, want) in [(rest.at([0.0; 3]), [0.56, -0.52, -0.72]), (rest.at([0.0, 0.0, 1.0]), [0.56, -0.52, 0.28])] {
            assert!((0..3).all(|i| (got[i] - want[i]).abs() < 1e-5), "{got:?}");
        }
        let left = Act::Steady.pose(true, 0.0, 1.0).unwrap();
        assert_eq!(left.at([0.0; 3]), [-0.56, -1.12, -0.72]);
        assert_eq!(Act::Levelled.pose(false, 0.0, 0.0), None);
    }

    #[test]
    fn a_hand_is_alone_when_the_game_hides_the_other() {
        let (bow, sword) = (Some(("minecraft:bow", false)), Some(("minecraft:iron_sword", false)));
        let crossbow = |loaded| Some(("minecraft:crossbow", loaded));
        for (held, using, lone) in [
            ([None, None], None, None),
            ([bow, sword], None, None),
            ([bow, sword], Some((0, "minecraft:bow")), Some(0)),
            ([sword, bow], Some((1, "minecraft:bow")), Some(1)),
            ([sword, bow], Some((0, "minecraft:iron_sword")), None),
            ([crossbow(true), sword], None, Some(0)),
            ([crossbow(false), sword], None, None),
            ([sword, crossbow(true)], None, None),
            ([sword, crossbow(true)], Some((0, "minecraft:apple")), Some(0)),
            ([crossbow(true), sword], Some((1, "minecraft:apple")), None),
        ] {
            assert_eq!(alone(held, using), lone, "{held:?} {using:?}");
        }
    }

    #[test]
    fn a_swing_ends_where_it_began() {
        let (start, end) = (swing(0.0, 0.0), swing(1.0, 0.0));
        for p in [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]] {
            assert!((0..3).all(|i| (start.at(p)[i] - end.at(p)[i]).abs() < 1e-4));
        }
        assert!((swing(0.3, 0.0).t[1] - start.t[1]).abs() > 0.02);
    }
}
