// SPDX-License-Identifier: MIT
//! Where a hand is, and how it goes from one place to the next. All of it is for a right hand.

use crate::fit::{self, Fit};

/// A hand's place in the view: +x right, +y up, -z into the screen, in blocks from the eyes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    /// The middle of the fist.
    pub fist: [f32; 3],
    /// The hand's turn, as a quaternion. Of its own axes, x is where a blade in it points, y where
    /// the forearm does, and z is the palm's side.
    pub hand: [f32; 4],
    /// The item's turn in the hand, in degrees: about the blade, the forearm and the palm's axis.
    pub turn: [f32; 3],
    /// How far the item is off the hand, along the view's axes.
    pub toss: [f32; 3],
}

impl Stance {
    /// At the eyes, upright: for a beat that has a place of its own whatever the rest.
    pub const NOWHERE: Stance = Stance { fist: [0.0; 3], hand: [0.0, 0.0, 0.0, 1.0], turn: [0.0; 3], toss: [0.0; 3] };

    /// The hand's own space.
    pub fn frame(&self) -> Fit {
        Fit { t: self.fist, ..fit::turned(self.hand) }
    }

    /// The space of what the hand holds.
    pub fn grasped(&self) -> Fit {
        let [x, y, z] = self.turn;
        let hand = self.frame();
        let t = std::array::from_fn(|i| hand.t[i] + self.toss[i]);
        Fit { t, ..hand }.of(Fit::y(y)).of(Fit::z(z)).of(Fit::x(x))
    }

    fn numbers(&self) -> [f32; 13] {
        let mut all = [0.0; 13];
        all[..3].copy_from_slice(&self.fist);
        all[3..7].copy_from_slice(&self.hand);
        all[7..10].copy_from_slice(&self.turn);
        all[10..].copy_from_slice(&self.toss);
        all
    }

    fn of_numbers(n: [f32; 13]) -> Stance {
        Stance {
            fist: [n[0], n[1], n[2]],
            hand: [n[3], n[4], n[5], n[6]],
            turn: [n[7], n[8], n[9]],
            toss: [n[10], n[11], n[12]],
        }
    }

    /// The same turn, with the quaternion on the side of `other`'s.
    fn beside(mut self, other: &Stance) -> Stance {
        if self.hand.iter().zip(&other.hand).map(|(a, b)| a * b).sum::<f32>() < 0.0 {
            self.hand = self.hand.map(|v| -v);
        }
        self
    }

    /// `share` of the way to `other`.
    pub fn mix(self, other: Stance, share: f32) -> Stance {
        let (a, b) = (self.numbers(), other.beside(&self).numbers());
        Stance::of_numbers(std::array::from_fn(|i| a[i] + (b[i] - a[i]) * share))
    }

    /// With the item's turns counted so that they are within half a round of `other`'s, which
    /// looks the same.
    fn nearest(mut self, other: &Stance) -> Stance {
        for (turn, to) in self.turn.iter_mut().zip(other.turn) {
            *turn += 360.0 * ((to - *turn) / 360.0).round();
        }
        self
    }

    /// Moved, by blocks.
    pub fn off(mut self, by: [f32; 3]) -> Stance {
        for (at, by) in self.fist.iter_mut().zip(by) {
            *at += by;
        }
        self
    }
}

/// A moment of a move: when, in ticks, and where the hand is then.
#[derive(Clone, Copy, Debug)]
pub struct Beat {
    pub at: f32,
    /// The hand's own rest, moved by `fist`, rather than a place in the view.
    home: bool,
    fist: [f32; 3],
    fore: [f32; 3],
    blade: [f32; 3],
    turn: [f32; 3],
    toss: [f32; 3],
}

/// The fist at `x`, `y` of the picture (0 to 1 from its upper left corner) and `far` blocks away,
/// the forearm along `fore` and a blade in the hand along `blade`. The hand is square to the
/// forearm, and the blade leans in it as far as it must.
pub const fn beat(at: f32, [x, y, far]: [f32; 3], fore: [f32; 3], blade: [f32; 3]) -> Beat {
    // The hands are drawn with a 70 degree field of view; the picture is 16 by 9.
    let fist = [(x - 0.5) * 2.4896 * far, (0.5 - y) * 1.4004 * far, -far];
    Beat { at, home: false, fist, fore, blade, turn: [0.0; 3], toss: [0.0; 3] }
}

/// Back at rest, wherever that is for what the hand holds.
pub const fn home(at: f32) -> Beat {
    Beat { at, home: true, ..beat(at, [0.5, 0.5, 0.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]) }
}

impl Beat {
    pub const fn turned(self, turn: [f32; 3]) -> Beat {
        Beat { turn, ..self }
    }

    pub const fn tossed(self, toss: [f32; 3]) -> Beat {
        Beat { toss, ..self }
    }

    /// Beside its place, by blocks.
    pub const fn off(self, [x, y, z]: [f32; 3]) -> Beat {
        Beat { fist: [self.fist[0] + x, self.fist[1] + y, self.fist[2] + z], ..self }
    }

    pub fn stance(&self, rest: &Stance) -> Stance {
        if self.home {
            let add = |a: [f32; 3], b: [f32; 3]| std::array::from_fn(|i| a[i] + b[i]);
            return Stance {
                fist: add(rest.fist, self.fist),
                hand: rest.hand,
                turn: add(rest.turn, self.turn),
                toss: add(rest.toss, self.toss),
            };
        }
        let (y, blade) = (fit::unit(self.fore), fit::unit(self.blade));
        let lean = fit::dot(blade, y);
        let x = fit::unit(std::array::from_fn(|i| blade[i] - lean * y[i]));
        let z = fit::cross(x, y);
        let hand = fit::quaternion(&std::array::from_fn(|i| [x[i], y[i], z[i]]));
        let [spin, twist, tip] = self.turn;
        let tip = tip + lean.clamp(-1.0, 1.0).asin().to_degrees();
        Stance { fist: self.fist, hand, turn: [spin, twist, tip], toss: self.toss }
    }
}

/// Between the middle two of four moments, by a monotone cubic: smooth, and never past a beat.
/// The outer ones may be missing, and the hand is still there then.
fn between(around: [Option<(f32, Stance)>; 4], ticks: f32) -> Option<Stance> {
    let [before, a, b, after] = around;
    let ((a_at, a), (b_at, b)) = (a?, b?);
    let b = b.beside(&a);
    let long = (b_at - a_at).max(1e-3);
    let t = ((ticks - a_at) / long).clamp(0.0, 1.0);
    let (x, y) = (a.numbers(), b.numbers());
    let speed = |outer: Option<(f32, Stance)>, near: &Stance, at: f32| {
        outer.map(|(o_at, outer)| {
            let (o, n) = (outer.beside(near).numbers(), near.numbers());
            let gap = o_at - at;
            let slopes: [f32; 13] = std::array::from_fn(|i| {
                let (p, q) = ((o[i] - n[i]) / gap, (y[i] - x[i]) / long);
                if p * q <= 0.0 { 0.0 } else { 2.0 * p * q / (p + q) }
            });
            slopes
        })
    };
    let u = speed(before, &a, a_at).unwrap_or([0.0; 13]);
    let v = speed(after, &b, b_at).unwrap_or([0.0; 13]);
    let (t2, t3) = (t * t, t * t * t);
    Some(Stance::of_numbers(std::array::from_fn(|i| {
        x[i] * (2.0 * t3 - 3.0 * t2 + 1.0)
            + u[i] * long * (t3 - 2.0 * t2 + t)
            + y[i] * (3.0 * t2 - 2.0 * t3)
            + v[i] * long * (t3 - t2)
    })))
}

/// Where a move, begun at `from`, is after `ticks`; `None` once it is over.
pub fn along(from: &Stance, beats: &[Beat], rest: &Stance, ticks: f32) -> Option<Stance> {
    let next = beats.iter().position(|beat| ticks < beat.at)?;
    let from = from.nearest(&beats.first()?.stance(rest));
    let get = |i: Option<usize>| match i? {
        0 => Some((0.0, from)),
        i => beats.get(i - 1).map(|beat| (beat.at, beat.stance(rest))),
    };
    between([get(next.checked_sub(1)), get(Some(next)), get(Some(next + 1)), get(Some(next + 2))], ticks.max(0.0))
}

/// The same, but the hand stays at the last beat.
pub fn until(from: &Stance, beats: &[Beat], rest: &Stance, ticks: f32) -> Stance {
    along(from, beats, rest, ticks).unwrap_or_else(|| beats.last().map_or(*rest, |beat| beat.stance(rest)))
}

/// Where a move that goes round is `ticks` after its beginning at `from`; its last beat is its
/// first again.
pub fn circling(from: &Stance, beats: &[Beat], rest: &Stance, ticks: f32) -> Option<Stance> {
    let (first, last) = (beats.first()?, beats.last()?);
    let (count, whole) = (beats.len() - 1, last.at - first.at);
    if count == 0 || whole <= 0.0 {
        return None;
    }
    // Where it began, then the beats, one round after another.
    let from = from.nearest(&first.stance(rest));
    let get = |i: usize| match i.checked_sub(1) {
        None => Some((0.0, from)),
        Some(i) => beats.get(i % count).map(|beat| (beat.at + whole * (i / count) as f32, beat.stance(rest))),
    };
    let begun = 1 + ((ticks - first.at) / whole).floor().max(0.0) as usize * count;
    let next = (begun..=begun + count).find(|i| get(*i).is_some_and(|(at, _)| ticks < at))?;
    between([next.checked_sub(2).and_then(get), get(next - 1), get(next), get(next + 1)], ticks.max(0.0))
}

/// Where a move that only ever goes round is, `part` of the way through.
pub fn round(beats: &[Beat], rest: &Stance, part: f32) -> Option<Stance> {
    let (first, last) = (beats.first()?, beats.last()?);
    let whole = last.at - first.at;
    let ticks = first.at + part.rem_euclid(1.0) * whole;
    let next = beats.iter().position(|beat| ticks < beat.at)?.max(1);
    let get = |i: usize| beats.get(i).map(|beat| (beat.at, beat.stance(rest)));
    let before = if next >= 2 { get(next - 2) } else { get(beats.len() - 2).map(|(at, s)| (at - whole, s)) };
    let after = if next + 1 < beats.len() { get(next + 1) } else { get(1).map(|(at, s)| (at + whole, s)) };
    between([before, get(next - 1), get(next), after], ticks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apart(a: &Stance, b: &Stance) -> f32 {
        let (a, b) = (a.grasped(), b.grasped());
        [[0.0; 3], [0.7, 0.0, 0.0], [0.0, 0.7, 0.0]]
            .iter()
            .flat_map(|p| a.at(*p).into_iter().zip(b.at(*p)))
            .fold(0.0, |most, (x, y)| most.max((x - y).abs()))
    }

    const REST: Beat = beat(0.0, [0.8, 1.0, 0.9], [0.0, 0.0, -1.0], [0.1, 1.0, 0.0]);
    const SOME: &[Beat] = &[
        beat(2.0, [0.6, 0.6, 0.8], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        beat(5.0, [0.3, 0.7, 0.7], [-0.5, 0.5, -0.3], [0.0, 0.0, -1.0]).turned([0.0, 0.0, 360.0]),
        home(9.0).turned([0.0, 0.0, 360.0]),
    ];

    #[test]
    fn a_beat_points_where_it_says() {
        let s = REST.stance(&Stance::NOWHERE);
        let hand = s.frame();
        assert!((hand.r[2][1] + 1.0).abs() < 1e-5 && hand.r[1][0] > 0.99, "{hand:?}");
        assert!((s.fist[0] - 0.3 * 2.4896 * 0.9).abs() < 1e-5);
        assert!((s.fist[1] + 0.5 * 1.4004 * 0.9).abs() < 1e-5);
    }

    #[test]
    fn a_move_begins_where_the_hand_is_and_ends_at_rest() {
        let rest = REST.stance(&Stance::NOWHERE);
        let from = SOME[1].stance(&rest);
        assert!(apart(&along(&from, SOME, &rest, 0.0).unwrap(), &from) < 1e-4);
        assert_eq!(along(&from, SOME, &rest, 9.0), None);
        let mut last = from;
        for i in 1..900 {
            let s = along(&from, SOME, &rest, i as f32 / 100.0).unwrap();
            assert!(apart(&s, &last) < 0.05, "{i}");
            last = s;
        }
        assert!(apart(&last, &rest) < 1e-2);
    }

    #[test]
    fn a_round_has_no_seam() {
        let rest = REST.stance(&Stance::NOWHERE);
        let loop_of = [
            beat(0.0, [0.6, 0.6, 0.8], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            beat(4.0, [0.3, 0.7, 0.7], [-0.5, 0.5, -0.3], [0.0, 0.0, -1.0]),
            beat(6.0, [0.4, 0.9, 0.7], [-0.5, 0.5, 0.3], [1.0, 0.0, -1.0]),
            beat(10.0, [0.6, 0.6, 0.8], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        ];
        let mut last = round(&loop_of, &rest, 0.999).unwrap();
        for i in 0..=2000 {
            let s = round(&loop_of, &rest, i as f32 / 1000.0).unwrap();
            assert!(apart(&s, &last) < 0.02, "{i}");
            last = s;
        }
        assert!(round(&[], &rest, 0.5).is_none());
    }

    #[test]
    fn a_move_goes_round_from_where_the_hand_was() {
        let rest = REST.stance(&Stance::NOWHERE);
        let dig = [
            beat(1.0, [0.6, 0.6, 0.8], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
            beat(4.0, [0.3, 0.7, 0.7], [-0.5, 0.5, -0.3], [0.0, 0.0, -1.0]),
            beat(7.0, [0.6, 0.6, 0.8], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]),
        ];
        assert!(apart(&circling(&rest, &dig, &rest, 0.0).unwrap(), &rest) < 1e-4);
        let mut last = rest;
        for i in 1..6000 {
            let s = circling(&rest, &dig, &rest, i as f32 / 100.0).unwrap();
            assert!(apart(&s, &last) < 0.05, "{i}");
            last = s;
        }
        assert!(apart(&circling(&rest, &dig, &rest, 34.0).unwrap(), &dig[1].stance(&rest)) < 1e-3);
        assert!(circling(&rest, &dig[..1], &rest, 1.0).is_none());
        assert!(apart(&until(&rest, &dig, &rest, 50.0), &dig[2].stance(&rest)) < 1e-4);
    }
}
