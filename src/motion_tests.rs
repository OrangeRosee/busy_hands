// SPDX-License-Identifier: MIT
//! `Film` stands in for the game: it swings, lowers and uses items by vanilla's rules and asks
//! `Motion` for each frame, and the tests watch the outcome.

use crate::arms::{Grasp, Grip, Limb};
use crate::fit::Fit;
use crate::game::{self, Act};
use crate::motion::{Aim, Ask, Drawn, Moment, Motion, Style};
use std::collections::HashMap;

/// What a hand uses its item for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Task {
    Eat,
    Sip,
    Draw,
    Crank,
    Poise,
    Block,
    Sweep,
    Hoot,
    Warding,
    Lancing,
    Whirling,
}

/// One hand as it is seen in a frame.
#[derive(Clone, Debug)]
pub struct Seen {
    pub id: Option<String>,
    /// The space the item's model is put into, and how it is stretched there about a point.
    pub item: Option<Fit>,
    pub stretch: [f32; 3],
    pub held: [f32; 3],
    /// Drawn by the mod, not by the game.
    pub ours: bool,
    pub raised: bool,
    pub left: bool,
    pub arm: Option<Limb>,
    pub other: Option<Limb>,
    pub arrow: Option<Fit>,
}

type Stack = Option<(String, bool)>;

#[derive(Clone)]
pub struct Film {
    pub motion: Motion,
    pub style: Style,
    /// The main hand is the left one.
    pub left: bool,
    pub moment: Moment,
    /// Blocks moved in each tick.
    pub speed: [f64; 3],
    pub pitch: f32,
    pub loyal: bool,
    pub rides: bool,
    pub slim: bool,
    shown: [Stack; 2],
    height: [[f32; 2]; 2],
    /// Ticks into the swing, and how far it was and is.
    swings: [(Option<i32>, f32, f32); 2],
    using: Option<(usize, Task, i32, i32)>,
    rested: f32,
    grips: HashMap<String, Grip>,
}

/// The model texts that tell how an item is held and shown.
pub fn models(id: &str) -> (&'static str, Vec<String>, Option<Vec<String>>) {
    let flat = r#"{"display":{"firstperson_righthand":{"rotation":[0,-90,25],"translation":[1.13,3.2,1.13],"scale":[0.68,0.68,0.68]}}}"#;
    let tool = r#"{"parent":"minecraft:item/handheld","display":{"firstperson_righthand":{"rotation":[0,-90,25],"translation":[1.13,3.2,1.13],"scale":[0.68,0.68,0.68]},"firstperson_lefthand":{"rotation":[0,90,-25],"translation":[1.13,3.2,1.13],"scale":[0.68,0.68,0.68]}}}"#;
    let cube = r#"{"parent":"minecraft:block/cube","display":{"firstperson_righthand":{"rotation":[0,45,0],"translation":[0,0,0],"scale":[0.4,0.4,0.4]},"firstperson_lefthand":{"rotation":[0,225,0],"translation":[0,0,0],"scale":[0.4,0.4,0.4]}}}"#;
    let crossbow = r#"{"display":{"firstperson_righthand":{"rotation":[-90,0,-55],"translation":[1.13,3.2,1.13],"scale":[0.68,0.68,0.68]},"firstperson_lefthand":{"rotation":[-90,0,35],"translation":[1.13,3.2,1.13],"scale":[0.68,0.68,0.68]}}}"#;
    let mace = r#"{"parent":"minecraft:item/handheld_mace","display":{"firstperson_righthand":{"rotation":[0,-90,25],"translation":[0,3,0.8],"scale":[0.9,0.9,0.9]},"firstperson_lefthand":{"rotation":[0,90,-25],"translation":[0,3,0.8],"scale":[0.9,0.9,0.9]}}}"#;
    let rod = r#"{"parent":"minecraft:item/handheld_rod","display":{"firstperson_righthand":{"rotation":[0,90,25],"translation":[0,1.6,0.8],"scale":[0.68,0.68,0.68]},"firstperson_lefthand":{"rotation":[0,-90,-25],"translation":[0,1.6,0.8],"scale":[0.68,0.68,0.68]}}}"#;
    let spear = r#"{"display":{"firstperson_righthand":{"rotation":[-20,90,-35],"translation":[3.13,2,0.13],"scale":[1.36,1.36,0.68]},"firstperson_lefthand":{"rotation":[-20,-90,35],"translation":[3.13,2,0.13],"scale":[1.36,1.36,0.68]}}}"#;
    let trident = r#"{"display":{"firstperson_righthand":{"rotation":[0,-90,25],"translation":[-3,17,1],"scale":[1,1,1]},"firstperson_lefthand":{"rotation":[0,90,-25],"translation":[13,17,1],"scale":[1,1,1]}}}"#;
    let shield = r#"{"display":{"firstperson_righthand":{"rotation":[0,180,5],"translation":[-10,1.75,-10],"scale":[1.25,1.25,1.25]},"firstperson_lefthand":{"rotation":[0,180,5],"translation":[10,0,-10],"scale":[1.25,1.25,1.25]}}}"#;
    let raised = r#"{"display":{"firstperson_righthand":{"rotation":[0,180,-5],"translation":[-15,3.25,-11],"scale":[1.25,1.25,1.25]},"firstperson_lefthand":{"rotation":[0,180,-5],"translation":[5,5,-11],"scale":[1.25,1.25,1.25]}}}"#;
    let horn = r#"{"display":{"firstperson_righthand":{"rotation":[0,-55,-5],"translation":[-1,-2.5,-7.5]},"firstperson_lefthand":{"rotation":[0,115,5],"translation":[0,-2.5,-7.5]}}}"#;
    let name = id.rsplit(':').next().unwrap_or(id);
    let text = match name {
        "crossbow" => crossbow,
        "mace" => mace,
        "fishing_rod" => rod,
        "trident" => trident,
        "shield" => return ("", vec![shield.to_owned()], Some(vec![raised.to_owned()])),
        "goat_horn" => return ("generated\"", vec![tool.replace("handheld", "generated")], Some(vec![horn.to_owned()])),
        n if n.ends_with("_spear") => spear,
        n if n.ends_with("_block") || n.ends_with("_log") || n == "stone" => cube,
        n if ["_sword", "axe", "_shovel", "_hoe", "stick"].iter().any(|tail| n.ends_with(tail)) => tool,
        _ => return (r#"{"parent":"minecraft:item/generated"}"#, vec![flat.to_owned()], None),
    };
    ("", vec![text.to_owned()], None)
}

pub fn grip(id: Option<&str>) -> Grip {
    let Some(id) = id else { return Grip::bare() };
    let (definition, texts, raised) = models(id);
    Grip::new(Grasp::of(id, definition, &texts), &texts, raised.as_deref())
}

impl Film {
    pub fn new(main: Option<&str>, off: Option<&str>) -> Film {
        let holds = [main, off].map(|id| id.map(|id| format!("minecraft:{id}")));
        Film {
            motion: Motion::default(),
            style: Style::default(),
            left: false,
            shown: holds.clone().map(|id| id.map(|id| (id, false))),
            moment: Moment { grounded: true, holds, ..Moment::default() },
            speed: [0.0; 3],
            pitch: 0.0,
            loyal: false,
            rides: false,
            slim: false,
            height: [[1.0; 2]; 2],
            swings: [(None, 0.0, 0.0); 2],
            using: None,
            rested: 100.0,
            grips: HashMap::new(),
        }
    }

    pub fn swing(&mut self, hand: usize) {
        if self.swings[hand].0.is_none_or(|ticks| !(0..3).contains(&ticks)) {
            self.swings[hand].0 = Some(-1);
        }
    }

    /// The attack key, clicked.
    pub fn click(&mut self) {
        self.motion.attack(false);
        self.rested = 0.0;
        self.swing(0);
    }

    /// The attack key, held on a block for one more tick.
    pub fn dig(&mut self) {
        self.motion.attack(true);
        self.rested = 0.0;
        self.swing(0);
    }

    /// The use key, clicked, which the given hand's item answers with a swing.
    pub fn apply(&mut self, hand: usize, aim: Aim) {
        for tried in 0..=hand {
            self.motion.apply(tried == 1, aim.clone());
        }
        self.swing(hand);
    }

    /// What a hand holds from now on, by no change of the slot.
    pub fn hold(&mut self, hand: usize, item: Option<&str>) {
        self.moment.holds[hand] = item.map(|id| format!("minecraft:{id}"));
        self.moment.loaded[hand] = false;
    }

    /// Another slot, and what is in it.
    pub fn pick(&mut self, slot: u8, item: Option<&str>) {
        self.moment.slot = slot;
        self.using = None;
        self.hold(0, item);
    }

    pub fn begin(&mut self, hand: usize, task: Task) {
        let whole = match task {
            Task::Eat | Task::Sip => 32,
            Task::Crank => 25,
            Task::Sweep => 200,
            _ => 72000,
        };
        for tried in 0..=hand {
            self.motion.apply(tried == 1, Aim::Nothing);
        }
        self.using = Some((hand, task, whole, whole));
    }

    pub fn end(&mut self) {
        self.using = None;
    }

    pub fn uses(&self) -> bool {
        self.using.is_some()
    }

    /// For how long a hand's item is in use.
    pub fn used(&self, hand: usize) -> Option<f32> {
        self.using.filter(|(using, ..)| *using == hand).map(|(_, _, left, whole)| (whole - left) as f32)
    }

    pub fn tick(&mut self) {
        if let Some((_, task, left, _)) = &mut self.using {
            *left -= 1;
            if *left <= 0 && matches!(task, Task::Eat | Task::Sip) {
                self.using = None;
            }
        }
        for (ticks, old, now) in &mut self.swings {
            *ticks = ticks.map(|ticks| ticks + 1).filter(|ticks| *ticks < 6);
            (*old, *now) = (*now, ticks.unwrap_or(0) as f32 / 6.0);
        }
        self.rested += 1.0;
        for hand in 0..2 {
            let holds = self.moment.holds[hand].clone().map(|id| (id, self.moment.loaded[hand]));
            let ready = if hand == 0 { (self.rested / 12.5).min(1.0).powi(3) } else { 1.0 };
            let target = if self.shown[hand] == holds { ready } else { 0.0 };
            let [_, now] = self.height[hand];
            let next = now + (target - now).clamp(-0.4, 0.4);
            self.height[hand] = [now, next];
            if next < 0.1 {
                self.shown[hand] = holds;
            }
        }
        for (at, by) in self.moment.at.iter_mut().zip(self.speed) {
            *at += by;
        }
        self.motion.tick(&self.moment);
    }

    fn act(&self, hand: usize, partial: f32, stack: &Stack) -> Act {
        let loaded = stack.as_ref().is_some_and(|(_, loaded)| *loaded);
        let Some((_, task, left, whole)) = self.using.filter(|(using, ..)| *using == hand) else {
            return if loaded && hand == 0 { Act::Charged } else { Act::Free };
        };
        let (left, whole) = (left as f32 - partial + 1.0, whole as f32);
        let ticks = whole - left;
        match task {
            Task::Eat | Task::Sip => Act::Meal { left, whole, sip: task == Task::Sip },
            Task::Draw => Act::Drawing { ticks },
            Task::Crank => Act::Cranking { ticks, whole },
            Task::Poise => Act::Poised { ticks },
            Task::Block => Act::Steady,
            Task::Sweep => Act::Brushing { left },
            Task::Hoot => Act::Tooting,
            Task::Warding => Act::Across,
            Task::Lancing => Act::Levelled,
            Task::Whirling => Act::Spinning,
        }
    }

    /// Both hands in a frame: `None` for one that the game hides.
    pub fn frame(&mut self, partial: f32) -> [Option<Seen>; 2] {
        let shown = self.shown.clone();
        let (holds, loaded) = (self.moment.holds.clone(), self.moment.loaded);
        let held = [0, 1].map(|hand: usize| holds[hand].as_ref().map(|id| (id.as_str(), loaded[hand])));
        let using = self.using.and_then(|(hand, ..)| Some((hand, held[hand]?.0)));
        let alone = game::alone(held, using);
        [0, 1].map(|hand| {
            if alone.is_some_and(|only| only != hand) {
                return None;
            }
            let holds = holds[hand].clone().map(|id| (id, loaded[hand]));
            let ahead = self.motion.ahead(hand == 1, partial) && holds != shown[hand];
            let stack = if ahead { holds } else { shown[hand].clone() };
            let id = stack.as_ref().map(|(id, _)| id.clone());
            let act = self.act(hand, partial, &stack);
            let [low, high] = self.height[hand];
            let lowered = 1.0 - (low + (high - low) * partial);
            let (_, old, now) = self.swings[hand];
            let step = if now < old { now - old + 1.0 } else { now - old };
            let swing = old + step * partial;
            let left = self.left != (hand == 1);
            let known = |id: &String| *self.grips.entry(id.clone()).or_insert_with(|| grip(Some(id)));
            let grip = id.as_ref().map_or_else(Grip::bare, known);
            let ask = Ask {
                off_hand: hand == 1,
                left,
                partial,
                swing,
                lowered,
                item: id.as_deref(),
                grip: &grip,
                act,
                alone: alone.is_some(),
                ahead,
                loyal: self.loyal,
                rides: self.rides,
                slim: self.slim,
                pitch: self.pitch,
            };
            let got = self.motion.show(&self.style, &ask);
            let game = act.pose(left, swing, lowered);
            let (item, stretch, held) = match got.item {
                Drawn::Same => (id.as_ref().and(game), [1.0; 3], [0.0; 3]),
                Drawn::Posed(pose) => (game.map(|game| pose.of(game)), [1.0; 3], [0.0; 3]),
                Drawn::Ours { at, stretch, held } => (Some(at), stretch, held),
                Drawn::Nothing => (None, [1.0; 3], [0.0; 3]),
            };
            Some(Seen {
                id,
                item,
                stretch,
                held,
                ours: matches!(got.item, Drawn::Ours { .. }),
                raised: act.raises(),
                left,
                arm: got.arm,
                other: got.other,
                arrow: got.arrow,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::*;
    use crate::stance::Stance;

    fn on(block: &str) -> Aim {
        Aim::Thing(format!("minecraft:{block}"))
    }

    impl Film {
        /// Lets `ticks` pass, looking at each at a few moments.
        fn run(&mut self, ticks: u32) {
            for _ in 0..ticks {
                self.tick();
                for part in 0..4 {
                    self.frame(part as f32 / 4.0);
                }
            }
        }

        fn does(&self, hand: usize) -> Option<&'static Move> {
            self.motion.fists[hand].doing.map(|doing| doing.deed)
        }

        fn fist(&self, hand: usize) -> [f32; 3] {
            self.motion.fists[hand].now.fist
        }
    }

    #[track_caller]
    fn assert_does(film: &Film, hand: usize, deed: &'static Move) {
        let does = film.does(hand);
        assert!(does.is_some_and(|does| std::ptr::eq(does, deed)), "{does:?}\ninstead of {deed:?}");
    }

    fn fist_of(limb: &Limb) -> [f32; 3] {
        limb.point([-1.0, 8.0, 0.0])
    }

    fn apart(a: [f32; 3], b: [f32; 3]) -> f32 {
        (0..3).map(|i| (a[i] - b[i]).abs()).fold(0.0, f32::max)
    }

    fn fits(a: &Fit, b: &Fit) -> f32 {
        [[0.0; 3], [0.5, 0.0, 0.0], [0.0, 0.5, 0.0], [0.0, 0.0, 0.5]].iter().map(|p| apart(a.at(*p), b.at(*p))).fold(0.0, f32::max)
    }

    fn rest(grasp: Grasp) -> Stance {
        grasp.rest().stance(&Stance::NOWHERE)
    }

    #[test]
    fn a_hand_with_nothing_to_do_rests_and_holds_its_item() {
        for (id, grasp) in [("diamond_sword", Grasp::Blade), ("bread", Grasp::Flat), ("stone", Grasp::Cube), ("lantern", Grasp::Hanging)] {
            let mut film = Film::new(Some(id), None);
            film.run(60);
            let [main, off] = film.frame(0.5);
            let (main, off) = (main.unwrap(), off.unwrap());
            let arm = main.arm.unwrap();
            assert!(apart(fist_of(&arm), rest(grasp).fist) < 0.02, "{id}");
            // The point it is held by is near the fist, wherever the game puts the model.
            let held = main.item.unwrap().at(grip(main.id.as_deref()).held(false));
            assert!(apart(held, fist_of(&arm)) < 0.25, "{id} {held:?}");
            // The empty off hand is out of view.
            assert!(off.arm.is_none() && off.item.is_none() && main.other.is_none());
        }
    }

    #[test]
    fn an_empty_main_hand_has_our_arm_instead_of_the_games() {
        let mut film = Film::new(None, None);
        film.run(10);
        let main = film.frame(0.5)[0].clone().unwrap();
        assert!(main.item.is_none() && main.arm.is_some());
        film.style.arms = false;
        film.run(3);
        let grip = Grip::bare();
        let ask = Ask {
            off_hand: false,
            left: false,
            partial: 0.5,
            swing: 0.3,
            lowered: 0.0,
            item: None,
            grip: &grip,
            act: Act::Free,
            alone: false,
            ahead: false,
            loyal: false,
            rides: false,
            slim: false,
            pitch: 0.0,
        };
        assert_eq!(film.motion.show(&film.style, &ask), crate::motion::Shown::default());
    }

    /// Half a minute and more of everything, made up from `seed`.
    fn session(seed: u32, left: bool, mut watch: impl FnMut(&Film, u32, [Option<Seen>; 2])) {
        let mut state = seed.wrapping_mul(2654435761).wrapping_add(12345);
        let mut roll = move |sides: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 12) % sides
        };
        let items = [
            Some("diamond_sword"), Some("iron_axe"), Some("bow"), Some("crossbow"), Some("trident"), Some("mace"),
            Some("bread"), Some("stone"), Some("lantern"), Some("iron_spear"), Some("ender_pearl"), Some("gold_nugget"),
            Some("fishing_rod"), Some("slime_block"), Some("shield"), None, Some("filled_map"),
        ];
        let mut film = Film::new(Some("diamond_sword"), Some("torch"));
        film.left = left;
        let (mut digs, mut free) = (0, 0);
        for n in 0..900 {
            if n % 90 == 0 {
                let way = roll(9);
                let m = &mut film.moment;
                (m.wet, m.swimming, m.climbing, m.gliding, m.crawling, m.riding) =
                    (way == 1 || way == 2, way == 2, way == 3, way == 4, way == 5, way == 6);
                m.carried = way == 6;
                m.sprinting = way == 7;
                m.sneaking = way == 8;
                film.speed = [0.15, 0.0, 0.05];
            }
            let up = (n as f64 * 0.35).sin();
            film.speed[1] = if n / 60 % 2 == 0 { up * 0.35 } else { 0.0 };
            film.moment.grounded = film.speed[1] == 0.0;
            film.moment.yaw = (n as f32 * 0.21).sin() * 70.0;
            if digs > 0 {
                digs -= 1;
                film.dig();
            } else if film.uses() {
                free += 1;
                if free > 40 || roll(30) == 0 {
                    film.end();
                    free = 0;
                }
            } else {
                match roll(24) {
                    0..=2 => film.click(),
                    3 => {
                        film.click();
                        digs = roll(30);
                    }
                    4 | 5 => film.pick(roll(9) as u8, items[roll(items.len() as u32) as usize]),
                    6 => film.apply(0, on(["dirt", "chest", "stone"][roll(3) as usize])),
                    7 => film.apply(roll(2) as usize, Aim::Nothing),
                    8 => film.hold(1, items[roll(items.len() as u32) as usize]),
                    9 => film.motion.inspect(),
                    10 | 11 => {
                        let hand = roll(2) as usize;
                        let task = match film.moment.holds[hand].as_deref() {
                            Some("minecraft:bow") => Task::Draw,
                            Some("minecraft:crossbow") => Task::Crank,
                            Some("minecraft:trident") => Task::Poise,
                            Some("minecraft:shield") => Task::Block,
                            Some("minecraft:bread") => Task::Eat,
                            _ => continue,
                        };
                        film.begin(hand, task);
                    }
                    _ => {}
                }
            }
            film.tick();
            for part in 0..FINE {
                let seen = film.frame(part as f32 / FINE as f32);
                watch(&film, n * FINE + part, seen);
            }
        }
    }

    /// Frames in a tick: so many that even the fastest blow goes a small step in each.
    const FINE: u32 = 24;

    #[test]
    fn nothing_jumps() {
        std::thread::scope(|all| {
            for part in 0..6 {
                all.spawn(move || jumps_nowhere(part * 4..part * 4 + 4));
            }
        });
    }

    fn jumps_nowhere(seeds: std::ops::Range<u32>) {
        for seed in seeds {
            let mut last: [Option<Seen>; 2] = [None, None];
            session(seed, seed % 2 == 1, |film, n, seen| {
                for (hand, (a, b)) in last.iter().zip(&seen).enumerate() {
                    let (Some(a), Some(b)) = (a, b) else { continue };
                    if let (Some(x), Some(y)) = (&a.arm, &b.arm) {
                        let gap = apart(fist_of(x), fist_of(y));
                        assert!(gap < 0.12, "seed {seed}, frame {n}, hand {hand}: {gap} {:?} {:?}", b.id, film.does(hand));
                    }
                    // A map goes the game's own way.
                    let same = a.id == b.id && a.raised == b.raised && b.id.as_deref() != Some("minecraft:filled_map");
                    if let (Some(x), Some(y), true) = (&a.item, &b.item, same) {
                        let gap = fits(x, y);
                        assert!(gap < 0.25, "seed {seed}, frame {n}, hand {hand}: {gap} {:?} {:?}", b.id, film.does(hand));
                    }
                }
                last = seen;
            });
        }
    }

    #[test]
    fn a_left_hander_sees_the_mirror_image() {
        for seed in [3, 8] {
            let mut right = Vec::new();
            session(seed, false, |_, _, seen| right.push(seen));
            let mut n = 0;
            session(seed, true, |_, _, seen| {
                for (a, b) in right[n].iter().zip(&seen) {
                    assert_eq!(a.is_some(), b.is_some());
                    let (Some(a), Some(b)) = (a, b) else { continue };
                    for (a, b) in [(&a.arm, &b.arm), (&a.other, &b.other)] {
                        assert_eq!(a.is_some(), b.is_some());
                        if let (Some(a), Some(b)) = (a, b) {
                            assert!(apart(fist_of(&a.mirrored()), fist_of(b)) < 1e-3, "{n}");
                        }
                    }
                    assert_eq!((a.item.is_some(), a.ours), (b.item.is_some(), b.ours));
                }
                n += 1;
            });
        }
    }

    #[test]
    fn the_game_is_told_to_draw_an_item_where_the_hand_has_it() {
        for seed in 0..6 {
            session(seed, seed % 2 == 1, |film, n, _| {
                for hand in 0..2 {
                    let Some((id, loaded)) = film.shown[hand].clone() else { continue };
                    if id.ends_with("map") {
                        continue;
                    }
                    let grip = grip(Some(&id));
                    let act = film.act(hand, 0.8, &Some((id.clone(), loaded)));
                    let left = film.left != (hand == 1);
                    let ask = |ahead| Ask {
                        off_hand: hand == 1,
                        left,
                        partial: 0.8,
                        swing: 0.35,
                        lowered: 0.2,
                        item: Some(&id),
                        grip: &grip,
                        act,
                        alone: false,
                        ahead,
                        loyal: false,
                        rides: false,
                        slim: false,
                        pitch: 20.0,
                    };
                    let mut one = film.motion.clone();
                    let mut other = film.motion.clone();
                    let posed = one.show(&film.style, &ask(false)).item;
                    let Drawn::Ours { at, .. } = other.show(&film.style, &ask(true)).item else { continue };
                    if let (Drawn::Posed(pose), Some(game)) = (posed, act.pose(left, 0.35, 0.2)) {
                        assert!(fits(&pose.of(game), &at) < 2e-3, "seed {seed}, frame {n}: {id} {act:?}");
                    }
                }
            });
        }
    }

    #[test]
    fn blows_follow_on_from_each_other_and_start_over_after_a_rest() {
        let mut film = Film::new(Some("diamond_sword"), None);
        film.run(20);
        let mut blow = |wait: u32, deed: &'static Move| {
            film.run(wait - 1);
            film.click();
            film.run(1);
            assert_does(&film, 0, deed);
        };
        blow(1, &SWEEP);
        blow(9, &POKE);
        blow(13, &STAB);
        blow(13, &SWEEP);
        blow(16, &SLASH);
        blow(40, &SWEEP);
        // A blow can't be cut short at once.
        film.click();
        film.run(1);
        assert_does(&film, 0, &SWEEP);
        film.run(40);
        assert!(film.does(0).is_none());
        for (id, deed) in [("iron_spear", &THRUST), ("trident", &PRONG), ("mace", &SMASH), ("iron_axe", &CHOP), ("bread", &PUNCH)] {
            let mut film = Film::new(Some(id), None);
            film.run(10);
            film.click();
            film.run(1);
            assert_does(&film, 0, deed);
            film.run(40);
            assert!(film.does(0).is_none(), "{id}");
        }
    }

    #[test]
    fn digging_goes_round_until_the_key_is_let_go() {
        for (id, deed) in [(Some("iron_pickaxe"), &PICK), (Some("iron_shovel"), &SCOOP), (Some("iron_hoe"), &CHIP), (None, &PUNCH)] {
            let mut film = Film::new(id, None);
            film.run(10);
            film.click();
            for _ in 0..70 {
                film.dig();
                film.run(1);
                assert_does(&film, 0, deed);
            }
            film.run(4);
            assert_does(&film, 0, &SETTLE);
            film.run(6);
            assert!(film.does(0).is_none());
        }
        // The key is held and the player turns to a block.
        let mut film = Film::new(Some("iron_axe"), None);
        film.run(10);
        film.dig();
        film.run(1);
        assert_does(&film, 0, &CHOP);
    }

    #[test]
    fn a_sword_on_a_block_chips_at_it_after_its_blow() {
        let mut film = Film::new(Some("diamond_sword"), None);
        film.run(10);
        film.click();
        let mut deeds = Vec::new();
        for _ in 0..30 {
            film.dig();
            film.run(1);
            deeds.push(film.does(0).unwrap());
        }
        assert!(std::ptr::eq(deeds[2], &SWEEP) && std::ptr::eq(deeds[8], &CHIP) && std::ptr::eq(deeds[29], &CHIP));
    }

    #[test]
    fn each_use_has_a_move_of_its_own() {
        let being = Aim::Being;
        for (id, aim, deed) in [
            (Some("stone"), on("dirt"), &PLACE),
            (Some("stone"), on("chest"), &DAB),
            (Some("torch"), on("stone"), &DAB),
            (None, on("oak_door"), &TAP),
            (Some("iron_hoe"), on("grass_block"), &TILL),
            (Some("iron_shovel"), on("grass_block"), &PAT),
            (Some("iron_axe"), on("oak_log"), &CHOP),
            (Some("iron_axe"), on("oak_door"), &DAB),
            (Some("shears"), being.clone(), &SHEAR),
            (Some("flint_and_steel"), on("tnt"), &SPARK),
            (Some("water_bucket"), on("stone"), &POUR),
            (Some("fishing_rod"), Aim::Nothing, &CAST),
            (Some("snowball"), being.clone(), &THROW),
            (Some("brown_egg"), Aim::Nothing, &THROW),
            (Some("cow_spawn_egg"), on("stone"), &DAB),
            (Some("ender_pearl"), Aim::Nothing, &HURL),
            (Some("wheat"), being, &DAB),
            (Some("lantern"), on("stone"), &PLACE),
        ] {
            let mut film = Film::new(id, None);
            film.run(10);
            film.apply(0, aim.clone());
            film.run(2);
            assert_does(&film, 0, deed);
            film.run(70);
            assert!(film.does(0).is_none(), "{id:?}");
        }
        // Sneaking, a block is set down on a chest; and the off hand has its uses too.
        let mut film = Film::new(Some("bread"), Some("stone"));
        film.moment.sneaking = true;
        film.run(10);
        film.apply(1, on("chest"));
        film.run(2);
        assert_does(&film, 1, &PLACE);
        assert!(film.does(0).is_none());
    }

    #[test]
    fn a_swing_nobody_asked_for_is_a_drop_or_a_dab() {
        let mut film = Film::new(Some("bread"), None);
        film.run(10);
        film.moment.dropping = true;
        film.swing(0);
        film.run(1);
        film.moment.dropping = false;
        film.run(1);
        assert_does(&film, 0, &DROP);
        film.run(20);
        film.swing(0);
        film.run(2);
        assert_does(&film, 0, &DAB);
    }

    #[test]
    fn what_is_thrown_leaves_the_hand_and_the_next_one_comes() {
        let mut film = Film::new(Some("snowball"), None);
        film.run(10);
        film.apply(0, Aim::Nothing);
        let mut there = Vec::new();
        for _ in 0..24 {
            film.tick();
            there.push(film.frame(0.5)[0].as_ref().unwrap().item.is_some());
        }
        assert!(there[1] && !there[5] && !there[10] && there[16], "{there:?}");
    }

    #[test]
    fn the_last_block_set_down_leaves_an_empty_hand_in_view() {
        let mut film = Film::new(Some("stone"), None);
        film.run(20);
        film.apply(0, on("dirt"));
        film.hold(0, None);
        film.run(1);
        for _ in 0..30 {
            film.run(1);
            let main = film.frame(0.0)[0].clone().unwrap();
            // The hand is never pulled down for the change.
            assert!(main.arm.is_some() && film.motion.fists[0].low == 0.0);
        }
        assert!(film.does(0).is_none() && film.motion.fists[0].item.is_none());
    }

    #[test]
    fn a_new_item_comes_up_from_below() {
        let mut film = Film::new(Some("diamond_sword"), None);
        film.run(20);
        let high = fist_of(&film.frame(0.0)[0].as_ref().unwrap().arm.unwrap())[1];
        film.pick(1, Some("bread"));
        let mut low = high;
        for _ in 0..6 {
            film.tick();
            for part in 0..4 {
                let main = film.frame(part as f32 / 4.0)[0].clone().unwrap();
                low = low.min(fist_of(&main.arm.unwrap())[1]);
            }
        }
        assert!(low < high - 0.6, "{low} {high}");
        assert_does(&film, 0, &RISE);
        film.run(10);
        assert!(film.does(0).is_none());
        for (id, deed) in [("iron_axe", &DRAW), ("stone", &HEAVE), ("gold_nugget", &COIN)] {
            film.pick(film.moment.slot + 1, Some(id));
            film.run(5);
            assert_does(&film, 0, deed);
            film.run(30);
        }
        // Another of the same.
        film.pick(8, Some("gold_nugget"));
        film.run(1);
        assert_does(&film, 0, &COIN);
    }

    #[test]
    fn an_attack_never_lowers_the_hand() {
        let mut film = Film::new(Some("diamond_sword"), None);
        film.run(20);
        film.click();
        for _ in 0..12 {
            film.run(1);
            assert_eq!(film.motion.fists[0].low, 0.0);
        }
    }

    #[test]
    fn a_bow_is_strung_drawn_and_let_go() {
        for left in [false, true] {
            let mut film = Film::new(Some("bow"), Some("torch"));
            film.left = left;
            film.run(20);
            film.begin(0, Task::Draw);
            for n in 0..40 {
                film.tick();
                let [main, off] = film.frame(0.5);
                let main = main.unwrap();
                assert!(off.is_none());
                assert!(main.other.is_some(), "the other hand draws the string");
                // The arrow is on its way, and the bow still unstrung.
                assert_eq!((main.arrow.is_some(), main.ours), (n < 8, n < 8), "{n}");
                // The main hand is on its own side, or a little over the middle.
                let side = if left { -1.0 } else { 1.0 };
                assert!(fist_of(&main.arm.unwrap())[0] * side > -0.1);
            }
            assert_does(&film, 0, &NOCK);
            film.end();
            film.run(1);
            assert_does(&film, 0, &LOOSE);
            assert_does(&film, 1, &FETCH);
            film.run(30);
            assert!(film.does(0).is_none() && film.does(1).is_none());
        }
        // Let go at once, it isn't shot.
        let mut film = Film::new(Some("bow"), None);
        film.run(20);
        film.begin(0, Task::Draw);
        film.run(2);
        film.end();
        film.run(1);
        assert_does(&film, 0, &SETTLE);
        assert_does(&film, 1, &SETTLE);
    }

    #[test]
    fn a_crossbow_is_loaded_and_shot() {
        let mut film = Film::new(Some("crossbow"), None);
        film.run(20);
        film.begin(0, Task::Crank);
        film.run(26);
        assert_does(&film, 0, &CRANK);
        film.end();
        film.moment.loaded[0] = true;
        film.run(1);
        assert_does(&film, 0, &LOADED);
        assert_does(&film, 1, &LOADED);
        film.run(40);
        assert!(film.does(0).is_none());
        film.motion.apply(false, Aim::Nothing);
        film.moment.loaded[0] = false;
        film.run(1);
        assert_does(&film, 0, &KICK);
        film.run(30);
        // Another slot is no shot.
        film.moment.loaded[0] = true;
        film.run(10);
        film.pick(3, Some("crossbow"));
        film.run(1);
        assert_does(&film, 0, &DRAW);
    }

    #[test]
    fn a_trident_is_thrown_waited_for_and_caught() {
        let mut film = Film::new(Some("trident"), None);
        film.loyal = true;
        film.run(20);
        film.begin(0, Task::Poise);
        film.run(15);
        assert_does(&film, 0, &POISE);
        film.end();
        film.hold(0, None);
        film.run(1);
        assert_does(&film, 0, &LAUNCH);
        film.run(7);
        assert_does(&film, 0, &LAUNCH);
        film.run(9);
        assert_does(&film, 0, &BECKON);
        // It beckons once, and stays up until the trident is there.
        film.run(40);
        let up = film.fist(0);
        film.run(30);
        assert_does(&film, 0, &BECKON);
        assert!(apart(film.fist(0), up) < 1e-4);
        film.hold(0, Some("trident"));
        film.run(4);
        assert_does(&film, 0, &CATCH);
        film.run(20);
        assert!(film.does(0).is_none());
        // Too short a throw, and one that nobody waits for.
        film.begin(0, Task::Poise);
        film.run(5);
        film.end();
        film.run(1);
        assert_does(&film, 0, &SETTLE);
        film.loyal = false;
        film.begin(0, Task::Poise);
        film.run(15);
        film.end();
        film.hold(0, None);
        film.run(30);
        assert!(film.does(0).is_none());
    }

    #[test]
    fn a_trident_that_takes_the_player_along_is_held_ahead_for_as_long() {
        let mut film = Film::new(Some("trident"), None);
        film.rides = true;
        film.run(20);
        film.begin(0, Task::Poise);
        film.run(15);
        film.end();
        film.run(8);
        assert_does(&film, 0, &SURGE);
        // The trident points where the arm does.
        let there = film.motion.fists[0].now;
        let (item, arm) = (there.grasped(), there.frame());
        let along: f32 = (0..3).map(|k| item.r[k][0] * arm.r[k][1]).sum();
        assert!(along > 0.99, "{along}");
        film.run(20);
        assert!(film.does(0).is_none());
        assert!(apart(film.fist(0), rest(Grasp::Trident).fist) < 0.05);
    }

    #[test]
    fn a_wait_for_a_trident_ends() {
        let mut film = Film::new(Some("trident"), None);
        film.loyal = true;
        film.run(5);
        film.begin(0, Task::Poise);
        film.run(15);
        film.end();
        film.hold(0, None);
        film.run(30);
        assert_does(&film, 0, &BECKON);
        let mut picks = film.clone();
        film.run(200);
        assert!(film.does(0).is_none());
        picks.pick(4, None);
        picks.run(8);
        assert!(picks.does(0).is_none());
    }

    #[test]
    fn a_shield_comes_up_and_lowers_the_other_hand() {
        let mut film = Film::new(Some("diamond_sword"), Some("shield"));
        film.run(20);
        let before = film.fist(0);
        film.begin(1, Task::Block);
        film.run(20);
        assert_does(&film, 1, &BRACE);
        assert!(film.does(0).is_none() && film.fist(0)[1] < before[1] - 0.2, "{:?} {before:?}", film.fist(0));
        film.end();
        film.run(20);
        assert!(film.does(1).is_none() && apart(film.fist(0), before) < 0.01);
    }

    #[test]
    fn a_meal_is_eaten_to_the_end_or_put_down() {
        let mut film = Film::new(Some("bread"), None);
        film.run(20);
        film.begin(0, Task::Eat);
        film.run(20);
        assert_does(&film, 0, &MUNCH);
        assert!(film.fist(0)[0] < 0.3);
        let mut broken = film.clone();
        while film.uses() {
            film.run(1);
        }
        film.hold(0, None);
        film.run(12);
        assert!(film.does(0).is_none() && film.motion.fists[0].item.is_none());
        broken.end();
        broken.run(1);
        assert_does(&broken, 0, &SETTLE);
        // The next one follows at once.
        film.hold(0, Some("bread"));
        film.run(30);
        film.begin(0, Task::Eat);
        film.run(31);
        film.begin(0, Task::Eat);
        film.run(3);
        assert_does(&film, 0, &MUNCH);
        assert!(film.motion.fists[0].doing.unwrap().ticks(film.motion.clock) < 4.0);
        film.end();
        film.begin(0, Task::Sip);
        film.run(3);
        assert_does(&film, 0, &MUNCH);
    }

    #[test]
    fn the_hands_go_with_the_player() {
        let mut film = Film::new(None, None);
        film.run(20);
        assert!(film.frame(0.5)[1].as_ref().unwrap().arm.is_none());
        let ways: [fn(&mut Moment); 5] = [
            |m| m.climbing = true,
            |m| (m.wet, m.swimming) = (true, true),
            |m| m.crawling = true,
            |m| m.gliding = true,
            |m| m.wet = true,
        ];
        for (n, way) in ways.into_iter().enumerate() {
            let mut film = film.clone();
            film.moment.grounded = false;
            film.speed = if n == 4 { [0.0; 3] } else { [0.1, 0.1, 0.0] };
            way(&mut film.moment);
            film.run(40);
            let [main, off] = film.frame(0.5);
            let (main, off) = (main.unwrap().arm.unwrap(), off.unwrap().arm.expect("both hands have to do with it"));
            assert!(apart(fist_of(&main), rest(Grasp::Bare).fist) > 0.05, "{n}");
            assert!(fist_of(&off)[0] < 0.0, "{n}");
            film.moment = Moment { grounded: true, ..film.moment.clone() };
            let m = &mut film.moment;
            (m.climbing, m.wet, m.swimming, m.crawling, m.gliding) = (false, false, false, false, false);
            film.speed = [0.0; 3];
            film.run(110);
            assert!(film.frame(0.5)[1].as_ref().unwrap().arm.is_none(), "{n}");
        }
    }

    #[test]
    fn a_long_fall_lifts_the_hands_and_a_jump_does_not() {
        let mut film = Film::new(None, None);
        film.run(10);
        let mut fall = |down: f64, ticks: u32| {
            film.moment.grounded = false;
            film.speed[1] = -down;
            film.run(ticks);
            let up = film.motion.plunge.now;
            film.moment.grounded = true;
            film.speed[1] = 0.0;
            film.run(60);
            up
        };
        assert_eq!(fall(0.3, 8), 0.0);
        assert!(fall(1.0, 20) > 0.8);
    }

    #[test]
    fn water_is_shaken_off_and_sleep_ends_with_a_stretch() {
        let mut film = Film::new(None, None);
        film.moment.wet = true;
        film.run(30);
        film.moment.wet = false;
        film.speed = [0.2, 0.0, 0.0];
        film.run(10);
        assert!(film.does(0).is_none(), "not while walking");
        film.speed = [0.0; 3];
        film.run(12);
        assert_does(&film, 0, &SHAKE);
        assert_does(&film, 1, &SHAKE);
        film.run(80);
        assert!(film.does(0).is_none() && film.does(1).is_none());
        // The hands aren't drawn while the player sleeps.
        film.moment.asleep = true;
        for _ in 0..100 {
            film.tick();
        }
        film.moment.asleep = false;
        film.run(2);
        assert_does(&film, 0, &STRETCH);
        // With something in the hand, neither.
        let mut film = Film::new(Some("bread"), None);
        film.moment.wet = true;
        film.run(30);
        film.moment.wet = false;
        film.run(30);
        assert!(film.does(0).is_none());
    }

    #[test]
    fn an_item_is_looked_over_until_something_is_done_with_it() {
        for (id, deed) in [("diamond_sword", Some(&ADMIRE)), ("bread", Some(&JUGGLE)), ("lantern", None)] {
            let mut film = Film::new(Some(id), None);
            film.run(10);
            film.motion.inspect();
            film.run(3);
            assert!(film.does(0).is_some_and(|does| deed.is_some_and(|deed| std::ptr::eq(does, deed))) == deed.is_some());
            film.click();
            film.run(1);
            assert_does(&film, 0, if id == "diamond_sword" { &SWEEP } else { &PUNCH });
            // Not in the middle of something.
            film.motion.inspect();
            film.run(2);
            assert_does(&film, 0, if id == "diamond_sword" { &SWEEP } else { &PUNCH });
        }
    }

    #[test]
    fn a_map_is_the_games_own() {
        let mut film = Film::new(Some("filled_map"), None);
        film.moment.wet = true;
        film.run(20);
        film.click();
        film.run(5);
        let [main, off] = film.frame(0.5);
        let (main, off) = (main.unwrap(), off.unwrap());
        assert!(main.arm.is_none() && off.arm.is_none() && main.item.is_some() && !main.ours);
    }

    #[test]
    fn slime_wobbles_and_other_blocks_do_not() {
        for (id, wobbles) in [("slime_block", true), ("honey_block", true), ("stone", false)] {
            let mut film = Film::new(Some(id), None);
            film.run(10);
            film.speed = [0.2, 0.0, 0.0];
            let (mut least, mut most) = (1.0f32, 1.0f32);
            for _ in 0..60 {
                film.tick();
                let high = film.frame(0.5)[0].as_ref().unwrap().stretch[1];
                (least, most) = (least.min(high), most.max(high));
            }
            assert_eq!(most - least > 0.12, wobbles, "{id} {least} {most}");
            assert!(most < 1.35 && least > 0.65);
        }
    }

    #[test]
    fn what_is_switched_off_is_left_to_the_game() {
        // Blows: the game's swing, on our arm.
        let mut film = Film::new(Some("diamond_sword"), None);
        film.style.attack = false;
        film.run(20);
        film.click();
        film.run(4);
        assert!(film.does(0).is_none() && film.motion.fists[0].plain);
        // The use key.
        let mut film = Film::new(Some("stone"), Some("shield"));
        film.style.apply = false;
        film.run(20);
        film.apply(0, on("dirt"));
        film.run(3);
        assert!(film.does(0).is_none() && film.motion.fists[0].plain);
        film.run(20);
        film.begin(1, Task::Block);
        film.run(10);
        let off = film.frame(0.5)[1].clone().unwrap();
        assert!(fits(&off.item.unwrap(), &Act::Steady.pose(true, 0.0, 0.0).unwrap()) < 0.03);
        film.end();
        film.run(20);
        assert!(film.motion.fists[1].led.is_none());
        // Meals.
        let mut film = Film::new(Some("bread"), None);
        film.style.consume = false;
        film.run(20);
        film.begin(0, Task::Eat);
        film.run(12);
        assert!(film.does(0).is_none() && film.motion.fists[0].led.is_some());
        // New items.
        let mut film = Film::new(Some("bread"), None);
        film.style.draw = false;
        film.run(20);
        film.pick(2, Some("stone"));
        film.run(4);
        assert!(film.does(0).is_none() && film.motion.fists[0].low > 0.3);
        film.run(10);
        assert_eq!(film.motion.fists[0].low, 0.0);
        // The arms.
        let mut film = Film::new(Some("bow"), None);
        film.style.arms = false;
        film.run(5);
        film.begin(0, Task::Draw);
        film.run(12);
        let main = film.frame(0.5)[0].clone().unwrap();
        assert!(main.arm.is_none() && main.other.is_none() && main.item.is_some());
    }

    #[test]
    fn hands_out_of_sight_take_up_nothing_old() {
        let mut film = Film::new(Some("diamond_sword"), None);
        film.run(20);
        film.click();
        film.run(3);
        // Third person for a while.
        for _ in 0..5 {
            film.tick();
        }
        film.run(1);
        assert!(film.does(0).is_none());
        // A bow drawn meanwhile is drawn when it is seen.
        let mut film = Film::new(Some("bow"), None);
        film.run(20);
        film.begin(0, Task::Draw);
        for _ in 0..30 {
            film.tick();
        }
        film.run(1);
        assert_does(&film, 0, &NOCK);
        assert!(film.motion.fists[0].doing.unwrap().ticks(film.motion.clock) > 25.0);
    }

    #[test]
    fn a_boat_takes_both_hands() {
        let mut film = Film::new(Some("diamond_sword"), None);
        film.moment.riding = true;
        film.moment.carried = true;
        film.run(40);
        assert_eq!(film.motion.fists[0].leaving.now, 1.0);
        film.click();
        film.run(5);
        assert_eq!(film.motion.fists[0].leaving.now, 0.0);
    }

    #[test]
    fn bad_numbers_and_leaps_do_no_harm() {
        let mut film = Film::new(Some("diamond_sword"), Some("lantern"));
        film.run(10);
        film.moment.at = [f64::NAN, 0.0, 0.0];
        film.moment.yaw = f32::NAN;
        film.run(2);
        film.moment.at = [1e7, -60.0, 1e7];
        film.moment.yaw = 1e9;
        film.pitch = f32::NAN;
        film.style.strength = f32::INFINITY;
        film.run(5);
        let grip = grip(Some("minecraft:diamond_sword"));
        for bad in [f32::NAN, f32::INFINITY, -1.0, 1e9] {
            let act = Act::Meal { left: bad, whole: bad, sip: false };
            for act in [Act::Free, act, Act::Drawing { ticks: bad }, Act::Cranking { ticks: bad, whole: bad }, Act::Brushing { left: bad }] {
                let ask = Ask {
                    off_hand: false,
                    left: false,
                    partial: bad,
                    swing: bad,
                    lowered: bad,
                    item: Some("minecraft:diamond_sword"),
                    grip: &grip,
                    act,
                    alone: true,
                    ahead: false,
                    loyal: true,
                    rides: false,
                    slim: true,
                    pitch: bad,
                };
                let shown = film.motion.clone().show(&film.style, &ask);
                for limb in [shown.arm, shown.other].into_iter().flatten() {
                    assert!(limb.at.iter().chain(&limb.scale).chain(limb.r.iter().flatten()).all(|v| v.is_finite()), "{ask:?}");
                }
                match shown.item {
                    Drawn::Posed(fit) | Drawn::Ours { at: fit, .. } => assert!(fit.sane(), "{ask:?}"),
                    _ => {}
                }
            }
        }
        film.pitch = 0.0;
        film.style.strength = 1.0;
        film.moment.yaw = 0.0;
        film.run(60);
        let main = film.frame(0.5)[0].clone().unwrap();
        assert!(apart(fist_of(&main.arm.unwrap()), rest(Grasp::Blade).fist) < 0.05);
    }
}
