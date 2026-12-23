// SPDX-License-Identifier: MIT
//! What the hands do, and when. Knows nothing of the game: `Motion::tick` takes what the player
//! does, 20 times a second, `attack` and `apply` take the clicks, and `Motion::show` tells what to
//! draw of one hand in a frame between two ticks.
//!
//! Everything is worked out for a right hand (`Stance`) and mirrored for a left one.

use crate::arms::{Grasp, Grip, Limb, plumb};
use crate::fit::{self, Fit};
use crate::game::{self, Act};
use crate::moves::*;
use crate::stance::{Beat, Stance, along, circling, round, until};
use std::f32::consts::{PI, TAU};

/// Ticks without a blow after which a combo starts over.
const COMBO: f64 = 25.0;
/// A second blow this soon goes on from where the first has left the hand.
const QUICK: f64 = 13.0;
/// How long a bow is drawn unstrung, before the game's own picture of it takes over.
const NOCKED: f32 = 7.5;
/// How long a thrown trident is waited for.
const PATIENCE: f64 = 200.0;
/// How long a riptide lasts.
const RIPTIDE: f64 = 20.0;
/// How long the hand follows a trident that will come back before it beckons.
const THROWN: f32 = 10.0;
/// The hands go out and in on the water once in so many ticks.
const TREAD: f64 = 90.0;
const LONG_AGO: f64 = -1e9;

/// Which motions are on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    /// Of the small movements that never stop.
    pub strength: f32,
    pub arms: bool,
    /// Lanterns and buckets swing, and slime wobbles.
    pub sway: bool,
    pub attack: bool,
    /// What the use key does: blocks set down, tools and throws, bows and shields.
    pub apply: bool,
    pub draw: bool,
    pub walk: bool,
    pub jump: bool,
    pub sneak: bool,
    pub consume: bool,
    pub travel: bool,
    pub idle: bool,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            strength: 1.0,
            arms: true,
            sway: true,
            attack: true,
            apply: true,
            draw: true,
            walk: true,
            jump: true,
            sneak: true,
            consume: true,
            travel: true,
            idle: true,
        }
    }
}

/// The player in one tick.
#[derive(Clone, Debug, Default)]
pub struct Moment {
    pub at: [f64; 3],
    /// Which way the player looks, in degrees.
    pub yaw: f32,
    pub grounded: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    /// Standing or floating in water.
    pub wet: bool,
    pub swimming: bool,
    pub crawling: bool,
    pub climbing: bool,
    pub gliding: bool,
    /// Creative flight or riding: no steps and no falls.
    pub carried: bool,
    /// In a boat or on a mount, where the game may lower the hands to row.
    pub riding: bool,
    pub asleep: bool,
    /// The drop key is down.
    pub dropping: bool,
    pub slot: u8,
    /// What the main and the off hand hold by now, which the game may not show yet.
    pub holds: [Option<String>; 2],
    /// And whether that is a loaded crossbow.
    pub loaded: [bool; 2],
}

/// What a click is aimed at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Aim {
    #[default]
    Nothing,
    Being,
    /// A block, by its id.
    Thing(String),
}

/// What the renderer asks for one hand.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    pub off_hand: bool,
    pub left: bool,
    pub partial: f32,
    pub swing: f32,
    /// 0 with the item up, 1 with it lowered out of view.
    pub lowered: f32,
    pub item: Option<&'a str>,
    pub grip: &'a Grip,
    pub act: Act,
    /// The game doesn't show the other hand in this frame.
    pub alone: bool,
    /// The item is what the hand holds by now, and not what the game would draw.
    pub ahead: bool,
    /// A trident that comes back, and one that takes the player with it.
    pub loyal: bool,
    pub rides: bool,
    /// The player's arms are three texels wide, not four.
    pub slim: bool,
    /// How far the player looks down, in degrees.
    pub pitch: f32,
}

/// How an item is to be drawn.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Drawn {
    /// Where the game has it.
    #[default]
    Same,
    /// By the game, after this pose.
    Posed(Fit),
    /// By the mod: in this space, stretched there by `stretch` about `held`.
    Ours { at: Fit, stretch: [f32; 3], held: [f32; 3] },
    Nothing,
}

/// What to draw for one hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shown {
    pub item: Drawn,
    pub arm: Option<Limb>,
    /// The other hand's arm, where the game doesn't ask for that hand.
    pub other: Option<Limb>,
    /// An arrow in the other hand.
    pub arrow: Option<Fit>,
}

/// A value of the last tick and of this one.
#[derive(Clone, Copy, Debug, Default)]
struct Track {
    old: f32,
    now: f32,
}

impl Track {
    fn set(&mut self, to: f32) {
        (self.old, self.now) = (self.now, to);
    }

    fn ease(&mut self, target: f32, rate: f32) {
        self.set(if (target - self.now).abs() < 1e-3 { target } else { self.now + (target - self.now) * rate });
    }

    /// Steps something that goes round on, keeping it small without a jump between the two ticks.
    fn turn(&mut self, by: f32, whole: f32) {
        self.set(self.now + by);
        if self.now > whole {
            self.now -= whole;
            self.old -= whole;
        }
    }

    /// How far a movement goes round, which starts anew once nothing is left of it.
    fn roll(&mut self, by: f32, weight: Track) {
        if weight.old <= 0.0 && weight.now <= 0.0 {
            *self = Track::default();
        } else {
            self.turn(by, 1.0);
        }
    }

    fn get(&self, partial: f32) -> f32 {
        self.old + (self.now - self.old) * partial
    }
}

/// How a move goes on when its beats are through.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Once,
    Kept,
    Round,
}

/// A move under way.
#[derive(Clone, Copy, Debug)]
struct Doing {
    deed: &'static Move,
    /// This is the hand that helps.
    second: bool,
    way: Way,
    since: f64,
    rate: f32,
    from: Stance,
}

impl Doing {
    fn is(&self, deed: &'static Move) -> bool {
        std::ptr::eq(self.deed, deed)
    }

    fn ticks(&self, now: f64) -> f32 {
        ((now - self.since) as f32 * self.rate).max(0.0)
    }
}

#[derive(Clone, Debug)]
struct Fist {
    item: Option<String>,
    grasp: Grasp,
    /// When the item last changed, and where the hand rested before that.
    since: f64,
    rested: Beat,
    act: Act,
    /// Where it was last, less what the game's lowering takes it down by, and that.
    now: Stance,
    low: f32,
    doing: Option<Doing>,
    /// The game's own pose is followed since then, from there.
    led: Option<(f64, Stance)>,
    /// When it was last asked for.
    seen: f64,
    swing: f32,
    /// The swing under way is left to the game.
    plain: bool,
    /// Until then, a change of the item is part of what the hand does.
    quiet: f64,
    /// Whether it goes down with the game's item.
    leaving: Track,
    /// A new item comes up the game's way.
    fresh: bool,
    /// The last click of the use key.
    applied: Option<(f64, Aim)>,
    /// Until then, a trident may come back.
    awaits: f64,
}

impl Default for Fist {
    fn default() -> Self {
        Fist {
            item: None,
            grasp: Grasp::Bare,
            since: LONG_AGO,
            rested: AWAY,
            act: Act::default(),
            now: AWAY.stance(&Stance::NOWHERE),
            low: 0.0,
            doing: None,
            led: None,
            seen: LONG_AGO,
            swing: 0.0,
            plain: false,
            quiet: LONG_AGO,
            leaving: Track::default(),
            fresh: false,
            applied: None,
            awaits: LONG_AGO,
        }
    }
}

impl Fist {
    fn does(&self, deed: &'static Move) -> bool {
        self.doing.is_some_and(|doing| doing.is(deed) && !doing.second)
    }

    /// Where it rests: an empty off hand does so out of view.
    fn rest(&self, off_hand: bool) -> Beat {
        if off_hand && self.item.is_none() { AWAY } else { self.grasp.rest() }
    }

    /// Nothing that would be missed.
    fn free(&self) -> bool {
        self.led.is_none() && self.doing.is_none_or(|doing| doing.is(&SETTLE))
    }
}

#[derive(Clone, Debug)]
pub struct Motion {
    clock: f64,
    moment: Option<Moment>,
    /// The last tick's movement.
    moved: [f32; 3],
    /// How fast the player falls, and how far they have.
    fall: f32,
    fallen: f32,
    stride: Track,
    pace: Track,
    run: Track,
    lift: Track,
    lift_speed: f32,
    crouch: Track,
    breath: Track,
    /// Ways of moving: how much of each there is, and how far it has gone round.
    climb: Track,
    rungs: Track,
    stroke: Track,
    water: Track,
    crawl: Track,
    reach: Track,
    float: Track,
    plunge: Track,
    glide: Track,
    aim: Track,
    guard: Track,
    /// The hand with the shield up, and since when; and how much that lowers the other one.
    shield: (usize, f64),
    cover: Track,
    /// The swing of what hangs, pitch and roll in degrees, and the squash of what wobbles.
    hang: [Track; 2],
    hang_speed: [f32; 2],
    jelly: Track,
    jelly_speed: f32,
    /// How long the player has been in water, and until when they may shake it off.
    bathed: u32,
    soaked: f64,
    woken: bool,
    inspect: bool,
    /// The attack key was clicked; and when it last was.
    struck: bool,
    hit: f64,
    /// When a block was last dug, and since when it is.
    dug: f64,
    dug_since: f64,
    /// The last blow of a combo.
    blow: u32,
    blow_at: f64,
    dropped: f64,
    clicked: f64,
    /// Another slot was picked.
    switched: bool,
    /// A crossbow was shot.
    shot: [bool; 2],
    /// Until then, a riptide whirls the player along.
    whirl: f64,
    /// When a hand was last asked for, and since when without a break.
    shown: f64,
    begun: f64,
    fists: [Fist; 2],
}

impl Default for Motion {
    fn default() -> Self {
        let still = Track::default();
        Motion {
            clock: 0.0,
            moment: None,
            moved: [0.0; 3],
            fall: 0.0,
            fallen: 0.0,
            stride: still,
            pace: still,
            run: still,
            lift: still,
            lift_speed: 0.0,
            crouch: still,
            breath: still,
            climb: still,
            rungs: still,
            stroke: still,
            water: still,
            crawl: still,
            reach: still,
            float: still,
            plunge: still,
            glide: still,
            aim: still,
            guard: still,
            shield: (0, LONG_AGO),
            cover: still,
            hang: [still; 2],
            hang_speed: [0.0; 2],
            jelly: still,
            jelly_speed: 0.0,
            bathed: 0,
            soaked: LONG_AGO,
            woken: false,
            inspect: false,
            struck: false,
            hit: LONG_AGO,
            dug: LONG_AGO,
            dug_since: LONG_AGO,
            blow: 0,
            blow_at: LONG_AGO,
            dropped: LONG_AGO,
            clicked: LONG_AGO,
            switched: false,
            shot: [false; 2],
            whirl: LONG_AGO,
            shown: LONG_AGO,
            begun: LONG_AGO,
            fists: [Fist::default(), Fist::default()],
        }
    }
}

fn weight(on: bool) -> f32 {
    if on { 1.0 } else { 0.0 }
}

/// Within 0 to 1, or `other` where it is no number.
fn part(value: f32, other: f32) -> f32 {
    if value.is_finite() { value.clamp(0.0, 1.0) } else { other }
}

/// From 0 to 1, slowly at both ends.
fn eased(share: f32) -> f32 {
    let share = part(share, 1.0);
    share * share * (3.0 - 2.0 * share)
}

/// The part of an id after the colon.
fn name(id: &str) -> &str {
    id.rsplit(':').next().unwrap_or(id)
}

/// How a hand works on a block, or hits with what is no weapon.
fn work(item: Option<&str>, grasp: Grasp) -> &'static Move {
    let ends = |tail: &str| item.is_some_and(|id| id.ends_with(tail));
    match grasp {
        _ if ends("_pickaxe") => &PICK,
        _ if ends("_axe") => &CHOP,
        _ if ends("_shovel") => &SCOOP,
        Grasp::Blade | Grasp::Handle | Grasp::Mace | Grasp::Rod | Grasp::Trident | Grasp::Spear => &CHIP,
        _ => &PUNCH,
    }
}

/// How a new item comes up.
fn arrival(item: Option<&str>, grasp: Grasp) -> &'static Move {
    match grasp {
        Grasp::Flat if item.is_some_and(|id| id.ends_with("_nugget")) => &COIN,
        Grasp::Flat | Grasp::Quill => &RISE,
        Grasp::Cube => &HEAVE,
        Grasp::Hanging | Grasp::Shield => &LIFT,
        Grasp::Bare | Grasp::Never => &SETTLE,
        _ => &DRAW,
    }
}

/// Whether a block is opened, pressed or switched, whatever the hand holds.
fn answers(block: &str) -> bool {
    const ENDS: [&str; 37] = [
        "_door", "_trapdoor", "_gate", "chest", "barrel", "shulker_box", "_button", "lever", "_bed", "_table", "furnace",
        "smoker", "anvil", "brewing_stand", "lectern", "loom", "stonecutter", "grindstone", "hopper", "dispenser",
        "dropper", "crafter", "beacon", "jukebox", "note_block", "comparator", "repeater", "daylight_detector", "bell",
        "_sign", "cake", "composter", "respawn_anchor", "bookshelf", "_shelf", "decorated_pot", "flower_pot",
    ];
    ENDS.iter().any(|tail| name(block).ends_with(tail))
}

fn is_thrown(name: &str) -> bool {
    let egg = name == "egg" || name.ends_with("_egg") && !name.ends_with("spawn_egg");
    egg && !matches!(name, "turtle_egg" | "sniffer_egg" | "dragon_egg")
        || matches!(name, "snowball" | "experience_bottle" | "wind_charge" | "splash_potion" | "lingering_potion" | "ender_eye")
}

/// What a hand does to use its item.
fn usage(item: Option<&str>, grasp: Grasp, aim: &Aim, sneaking: bool) -> &'static Move {
    let Some(name) = item.map(name) else { return &TAP };
    let ends = |tail: &str| name.ends_with(tail);
    match aim {
        Aim::Thing(block) if !sneaking && answers(block) => &DAB,
        _ if name == "shears" => &SHEAR,
        _ if name == "ender_pearl" => &HURL,
        _ if is_thrown(name) => &THROW,
        _ if grasp == Grasp::Rod => &CAST,
        Aim::Being => &DAB,
        _ if ends("_hoe") => &TILL,
        _ if ends("_shovel") => &PAT,
        _ if ends("_axe") => &CHOP,
        _ if name == "flint_and_steel" => &SPARK,
        _ if ends("bucket") => &POUR,
        _ if matches!(grasp, Grasp::Cube | Grasp::Hanging) => &PLACE,
        _ => &DAB,
    }
}

/// What a hand does from the beginning of a use on, how fast, and how long it has already.
fn begins(act: Act, grasp: Grasp) -> Option<(&'static Move, Way, f32, f32)> {
    Some(match act {
        Act::Free | Act::Charged => return None,
        Act::Drawing { ticks } => (&NOCK, Way::Kept, 1.0, ticks + 1.0),
        Act::Cranking { ticks, whole } => (&CRANK, Way::Kept, 25.0 / whole.max(1.0), ticks + 1.0),
        Act::Poised { ticks } => (&POISE, Way::Kept, 1.0, ticks + 1.0),
        Act::Meal { left, whole, sip } => {
            let deed = if sip { &SWIG } else { &MUNCH };
            (deed, Way::Once, (32.0 / whole.max(1.0)).min(4.0), whole + 1.0 - left)
        }
        Act::Brushing { .. } => (&DUST, Way::Round, 1.0, 0.0),
        Act::Across => (&WARD, Way::Kept, 1.0, 0.0),
        Act::Tooting => (&BLOW, Way::Kept, 1.0, 0.0),
        Act::Levelled => (&LEVEL, Way::Kept, 1.0, 0.0),
        Act::Steady if grasp == Grasp::Shield => (&BRACE, Way::Kept, 1.0, 0.0),
        Act::Spinning if grasp == Grasp::Trident => (&SURGE, Way::Kept, 1.0, 0.0),
        Act::Steady | Act::Spinning => return None,
    })
}

impl Motion {
    pub fn tick(&mut self, moment: &Moment) {
        self.clock += 1.0;
        let was = self.moment.replace(moment.clone()).unwrap_or_else(|| moment.clone());
        self.travel(&was, moment);

        let aims = |act| {
            matches!(
                act,
                Act::Drawing { .. } | Act::Cranking { .. } | Act::Poised { .. } | Act::Tooting | Act::Levelled | Act::Brushing { .. }
            )
        };
        let guards = |act| matches!(act, Act::Steady | Act::Across | Act::Meal { .. });
        self.aim.ease(weight(self.fists.iter().any(|fist| aims(fist.act))), 0.3);
        self.guard.ease(weight(self.fists.iter().any(|fist| guards(fist.act))), 0.4);
        let up = self.fists.iter().position(|fist| fist.act == Act::Steady && fist.grasp == Grasp::Shield);
        if let Some(hand) = up
            && (self.cover.now <= 0.0 || self.shield.0 != hand)
        {
            self.shield = (hand, self.clock);
        }
        self.cover.ease(weight(up.is_some()), if up.is_some() { 0.5 } else { 0.3 });

        // Out of the water, and out of bed.
        if moment.wet {
            self.bathed = self.bathed.saturating_add(1);
            self.soaked = LONG_AGO;
        } else if self.bathed > 0 {
            self.soaked = if self.bathed > 20 { self.clock + 100.0 } else { LONG_AGO };
            self.bathed = 0;
        }
        self.woken |= was.asleep && !moment.asleep;

        if moment.dropping {
            self.dropped = self.clock;
        }
        if moment.slot != was.slot {
            self.switched = true;
            self.fists[0].quiet = LONG_AGO;
            self.fists[0].awaits = LONG_AGO;
        }
        let rows = moment.riding && self.clock - self.clicked > COMBO;
        for (i, fist) in self.fists.iter_mut().enumerate() {
            let same = was.holds[i] == moment.holds[i] && was.slot == moment.slot;
            self.shot[i] |= was.loaded[i] && !moment.loaded[i] && same;
            let changes = self.clock >= fist.quiet && moment.holds[i] != fist.item;
            fist.leaving.set(weight(rows || fist.fresh || changes));
        }
    }

    /// What the player's own movement does to the hands.
    fn travel(&mut self, was: &Moment, moment: &Moment) {
        let mut moved: [f32; 3] = std::array::from_fn(|i| (moment.at[i] - was.at[i]) as f32);
        // A teleport or a bad number is no movement.
        if !moved.iter().all(|m| m.is_finite() && m.abs() < 6.0) {
            moved = [0.0; 3];
        }
        let speed = moved[0].hypot(moved[2]);

        let climbs = moment.climbing && !moment.grounded;
        let afloat = moment.wet && !moment.grounded && !climbs;
        let swims = moment.swimming || afloat && speed > 0.06;
        let special = moment.carried || moment.wet || moment.swimming || moment.crawling || climbs || moment.gliding;
        let steps = !special && moment.grounded;
        self.stride.turn(if steps { (speed * 0.6 * PI).min(1.5) } else { 0.0 }, TAU);
        self.pace.ease(if steps { (speed / 0.2).min(1.0) } else { 0.0 }, 0.3);
        self.run.ease(weight(moment.sprinting && steps && speed > 0.1), 0.25);
        self.crouch.ease(weight(moment.sneaking && !special), 0.35);
        self.breath.turn(0.07, TAU);

        // Rising leaves the hands behind, falling lets them float, landing knocks them down.
        let airborne = !special && !moment.grounded;
        let target = if airborne { (-moved[1] * 0.2).clamp(-0.09, 0.14) } else { 0.0 };
        if moment.grounded && !was.grounded && !special {
            self.lift_speed -= (self.fall * 0.22).min(0.16);
        }
        self.fall = if airborne { (-moved[1]).max(0.0) } else { 0.0 };
        self.fallen = if airborne { self.fallen + self.fall } else { 0.0 };
        self.lift_speed = (self.lift_speed + (target - self.lift.now) * 0.35) * 0.62;
        self.lift.set((self.lift.now + self.lift_speed).clamp(-0.25, 0.25));

        // What hangs from a hand is left behind by it and swings back.
        let look = |yaw: f32| if yaw.is_finite() { yaw } else { 0.0 };
        let turned = (look(moment.yaw) - look(was.yaw) + 540.0).rem_euclid(360.0) - 180.0;
        let push: [f32; 3] = std::array::from_fn(|i| moved[i] - self.moved[i]);
        self.moved = moved;
        let (sin, cos) = look(moment.yaw).to_radians().sin_cos();
        let (ahead, right) = (push[2] * cos - push[0] * sin, -push[0] * cos - push[2] * sin);
        let step = self.stride.now.sin() * self.pace.now;
        let drive = [
            -110.0 * ahead + 0.5 * step + 25.0 * push[1],
            -110.0 * right - 0.45 * turned.clamp(-40.0, 40.0) + 0.45 * step,
        ];
        for ((hang, speed), drive) in self.hang.iter_mut().zip(&mut self.hang_speed).zip(drive) {
            *speed = ((*speed + drive - 0.16 * hang.now) * 0.86).clamp(-18.0, 18.0);
            hang.set((hang.now + *speed).clamp(-50.0, 50.0));
        }
        let foot = (self.stride.now * 2.0).cos() * self.pace.now;
        let squash = 0.075 * foot + 0.6 * push[1].clamp(-0.4, 0.4) + 0.0015 * turned.abs().min(60.0);
        self.jelly_speed = ((self.jelly_speed + squash - 0.42 * self.jelly.now) * 0.74).clamp(-0.2, 0.2);
        self.jelly.set((self.jelly.now + self.jelly_speed).clamp(-0.3, 0.3));

        self.climb.ease(weight(climbs), 0.3);
        self.rungs.roll(moved[1].abs() / 1.88, self.climb);
        self.crawl.ease(weight(moment.crawling && !climbs), 0.25);
        self.reach.roll(speed / 1.3, self.crawl);
        self.stroke.ease(weight(swims && !climbs), 0.2);
        self.water.roll((speed.hypot(moved[1]) / 0.2).clamp(0.4, 1.3) / 31.0, self.stroke);
        self.float.ease(weight(afloat && !swims), 0.15);
        self.glide.ease(weight(moment.gliding), 0.15);
        self.plunge.ease(weight(airborne && self.fallen > 2.5), 0.25);
    }

    /// The attack key: a click that may strike, or, `held`, another tick of digging a block. Like
    /// `apply`, this comes before the tick it belongs to.
    pub fn attack(&mut self, held: bool) {
        let at = self.clock + 1.0;
        self.clicked = at;
        if held {
            if at - self.dug > 2.5 {
                self.dug_since = at;
            }
            self.dug = at;
        } else {
            self.struck = true;
        }
    }

    /// The use key: a hand tries to use its item on `aim`.
    pub fn apply(&mut self, off_hand: bool, aim: Aim) {
        let at = self.clock + 1.0;
        self.clicked = at;
        let fist = &mut self.fists[usize::from(off_hand)];
        fist.applied = Some((at, aim));
        // The swing shows a tick later, and the last block may be gone from the hand before that.
        fist.quiet = fist.quiet.max(at + 3.0);
    }

    /// Asks for a look at the item in the main hand.
    pub fn inspect(&mut self) {
        self.inspect = true;
    }

    /// Whether a hand is to be shown with what it holds by now, even where the game still draws
    /// what it held before.
    pub fn ahead(&self, off_hand: bool, partial: f32) -> bool {
        self.clock + f64::from(part(partial, 1.0)) < self.fists[usize::from(off_hand)].quiet
    }

    /// What to draw of one hand in this frame.
    pub fn show(&mut self, style: &Style, ask: &Ask<'_>) -> Shown {
        let t = part(ask.partial, 1.0);
        let (now, i, side) = (self.clock + f64::from(t), usize::from(ask.off_hand), if ask.left { -1.0 } else { 1.0 });
        let (swing, lowered) = (part(ask.swing, 0.0), part(ask.lowered, 0.0));
        // A swimmer's spin doesn't show in their pose, so the game isn't trusted with the item.
        let whirled = now < self.whirl;
        let act = if whirled && ask.act == Act::Free { Act::Spinning } else { ask.act };
        let ask = &Ask { act, ..*ask };
        self.decide(style, ask, now, t, swing, lowered);
        if ask.item.is_none() && !style.arms {
            // An empty hand without our arms is the game's.
            return Shown::default();
        }

        let mut stance = self.go(style, i, now, t, false);
        let game = ask.act.pose(ask.left, swing, lowered);
        let seat = ask.grip.seat(ask.left, ask.act.raises());
        let mirror = |fit: Fit, left: bool| if left { fit.mirrored() } else { fit };
        if let Some((since, from)) = self.fists[i].led {
            // The item is where the game holds it, and the hand on it.
            let Some(game) = game else { return Shown::default() };
            let hand = mirror(game, ask.left).of(seat.undone());
            let there = Stance { fist: hand.t, hand: fit::quaternion(&hand.r), ..Stance::NOWHERE };
            stance = from.mix(there, eased((now - since) as f32 / 4.0));
            self.fists[i].now = stance;
        }
        let fist = &mut self.fists[i];
        fist.low = lowered * fist.leaving.get(t);
        let (grasp, low, doing) = (fist.grasp, fist.low, fist.doing.map(|doing| (doing, doing.ticks(now))));
        let mut all = self.sway(style, i, now, t, &stance);
        if grasp == Grasp::Never {
            // The game lowers and swings it, and has its own arms on it.
            let there = all.at(stance.fist);
            let shift = std::array::from_fn(|k| 0.6 * (there[k] - stance.fist[k]));
            return Shown { item: Drawn::Posed(mirror(Fit::shift(shift), ask.left)), ..Shown::default() };
        }
        if fist_swings(&self.fists[i], ask.act, swing) {
            all = game::swing(swing, 0.0).of(game::swing(0.0, 0.0).undone()).of(all);
        }
        all = Fit::shift([0.0, -low, 0.0]).of(all);

        let mut shown = Shown::default();
        let limb = |hand: Fit, left: bool| {
            let limb = Limb::of(&hand, ask.slim);
            Some(if left { limb.mirrored() } else { limb })
        };
        // An empty off hand rests out of view, and a big map takes both of the game's own arms.
        let away = ask.off_hand && ask.item.is_none() && (!self.busy(style, i, t) || self.fists[0].grasp == Grasp::Never);
        if style.arms && !away {
            shown.arm = limb(all.of(stance.frame()), ask.left);
        }
        if ask.alone {
            let other = self.go(style, 1 - i, now, t, true);
            if style.arms && self.busy(style, 1 - i, t) {
                let sway = self.sway(style, 1 - i, now, t, &other);
                shown.other = limb(sway.of(other.frame()), !ask.left);
                if doing.is_some_and(|(doing, ticks)| doing.is(&NOCK) && ticks < NOCKED) {
                    let quill = Grip::new(Grasp::Quill, &[], None).seat(!ask.left, false);
                    shown.arrow = Some(mirror(sway.of(other.grasped()).of(quill), !ask.left));
                }
            }
        }

        let gone = doing.is_some_and(|(doing, ticks)| (doing.deed.gone[0]..doing.deed.gone[1]).contains(&ticks));
        let Some(item) = ask.item.filter(|_| !gone) else {
            shown.item = Drawn::Nothing;
            return shown;
        };
        let mut held = ask.grip.held(ask.left);
        let [pitch, roll] = if style.sway { [self.hang[0].get(t), side * self.hang[1].get(t)] } else { [0.0; 2] };
        let mut at = if grasp == Grasp::Hanging && ask.act.free() {
            let [spin, twist, _] = stance.turn;
            let look = if ask.pitch.is_finite() { ask.pitch } else { 0.0 };
            let hand = all.at(std::array::from_fn(|k| stance.fist[k] + stance.toss[k]));
            Fit::shift(hand).of(plumb(look, [pitch, roll])).of(Fit::x(-spin)).of(Fit::z(twist)).of(seat)
        } else {
            all.of(stance.grasped()).of(seat)
        };
        // Slime and honey give way to every move.
        let jelly = style.sway && matches!(name(item), "slime_block" | "honey_block");
        let mut stretch = [1.0; 3];
        if jelly {
            let squash = self.jelly.get(t);
            stretch = [1.0 + 0.5 * squash, 1.0 - squash, 1.0 + 0.5 * squash];
            let lean = Fit::x(-0.55 * pitch).of(Fit::z(-0.55 * roll));
            at = at.of(Fit::shift(held)).of(lean).of(Fit::shift(held.map(|v| -v)));
        }
        at = mirror(at, ask.left);
        held[0] *= side;
        // The game thrusts with these in a way of its own.
        let thrusts = matches!(grasp, Grasp::Spear | Grasp::Trident);
        let own = jelly || thrusts || whirled || ask.ahead || shown.arrow.is_some();
        shown.item = match game.filter(|_| !own).map(|game| at.of(game.undone())) {
            _ if !at.sane() => Drawn::Same,
            Some(pose) if pose.sane() => Drawn::Posed(pose),
            _ => Drawn::Ours { at, stretch, held },
        };
        shown
    }

    /// Whether a hand that rests out of view is in it.
    fn busy(&self, style: &Style, i: usize, t: f32) -> bool {
        let ways = [&self.climb, &self.stroke, &self.crawl, &self.float, &self.plunge, &self.glide];
        self.fists[i].doing.is_some() || style.travel && ways.iter().any(|way| way.get(t) > 0.0)
    }

    fn start(&mut self, i: usize, deed: &'static Move, way: Way, now: f64, alone: bool) {
        self.start_with(i, deed, way, now, 1.0, alone);
    }

    fn start_with(&mut self, i: usize, deed: &'static Move, way: Way, since: f64, rate: f32, alone: bool) {
        let fist = &mut self.fists[i];
        fist.doing = Some(Doing { deed, second: false, way, since, rate, from: fist.now });
        fist.led = None;
        let other = &mut self.fists[1 - i];
        if !deed.other.is_empty() && (alone || other.item.is_none()) {
            other.doing = Some(Doing { deed, second: true, way, since, rate, from: other.now });
        } else {
            self.dismiss(1 - i, since);
        }
    }

    /// A hand that helped the other one is no longer needed.
    fn dismiss(&mut self, i: usize, now: f64) {
        let fist = &mut self.fists[i];
        if fist.doing.is_some_and(|doing| doing.second) {
            fist.doing =
                Some(Doing { deed: &SETTLE, second: false, way: Way::Once, since: now, rate: 1.0, from: fist.now });
        }
    }

    /// Finds out what a hand does from now on.
    fn decide(&mut self, style: &Style, ask: &Ask<'_>, now: f64, t: f32, swing: f32, lowered: f32) {
        let (i, grasp) = (usize::from(ask.off_hand), ask.grip.grasp);
        let begun = self.meet(style, ask, now, t, swing, lowered);
        if grasp == Grasp::Never {
            let fist = &mut self.fists[i];
            (fist.doing, fist.led, fist.act, fist.swing) = (None, None, ask.act, swing);
            if i == 0 {
                (self.struck, self.inspect) = (false, false);
            }
            return;
        }
        self.follow(style, ask, now, begun);
        let digs = i == 0 && now - self.dug < 2.5;
        if i == 0 {
            self.strike(style, ask, now, digs);
        }
        self.swung(style, ask, now, digs, swing);
        self.pause(style, ask, now, digs, swing);
    }

    /// What the hand holds, and how it has come by it. Tells whether the hands have only just come
    /// into view.
    fn meet(&mut self, style: &Style, ask: &Ask<'_>, now: f64, t: f32, swing: f32, lowered: f32) -> bool {
        let (i, grasp, alone) = (usize::from(ask.off_hand), ask.grip.grasp, ask.alone);
        if now - self.shown > 1.5 {
            // No hand was drawn for a while, so there is nothing to go on from.
            self.begun = now;
            for fist in &mut self.fists {
                (fist.doing, fist.led, fist.seen) = (None, None, LONG_AGO);
            }
        }
        self.shown = now;
        let hidden = now - self.fists[i].seen > 1.5;
        let begun = hidden && now - self.begun < 1.0;
        let switched = i == 0 && std::mem::take(&mut self.switched);
        let changed = self.fists[i].item.as_deref() != ask.item;
        let fist = &mut self.fists[i];
        fist.seen = now;
        if changed || hidden {
            (fist.since, fist.rested) = (if hidden { LONG_AGO } else { now }, fist.rest(i == 1));
            fist.item = ask.item.map(str::to_owned);
            fist.grasp = grasp;
            fist.act = Act::default();
        }
        if changed && i == 0 {
            self.blow_at = LONG_AGO;
        }

        let new = arrival(ask.item, grasp);
        if begun {
            (fist.swing, fist.plain, fist.fresh, fist.leaving) = (swing, false, false, Track::default());
            let rest = self.rest(style, i, now, t, false);
            self.fists[i].now = rest;
            if lowered > 0.8 && style.draw && ask.item.is_some() {
                self.fists[i].now = rest.off([0.0, -1.0, 0.0]);
                self.start(i, new, Way::Once, now, alone);
            }
        } else if hidden {
            if ask.item.is_some() {
                self.start(i, &FETCH, Way::Once, now, alone);
            }
        } else if changed && now >= fist.quiet {
            let caught = fist.awaits > now && grasp == Grasp::Trident;
            if caught || style.draw || ask.item.is_none() {
                fist.now = fist.now.off([0.0, -fist.low, 0.0]);
                fist.leaving = Track::default();
                if caught {
                    fist.awaits = LONG_AGO;
                }
                self.start(i, if caught { &CATCH } else { new }, Way::Once, now, alone);
            } else {
                (fist.doing, fist.led, fist.fresh) = (None, None, true);
                fist.leaving = Track { old: 1.0, now: 1.0 };
                self.dismiss(1 - i, now);
            }
        } else if switched && !changed && style.draw && ask.item.is_some() {
            // Another of the same, which the game changes without a sign.
            let same = self.moment.as_ref().is_some_and(|moment| moment.holds[0].as_deref() == ask.item);
            if same {
                self.start(i, new, Way::Once, now, alone);
            }
        }
        if lowered <= 0.0 {
            self.fists[i].fresh = false;
        }
        begun
    }

    /// The item's use: begun, ended or going on.
    fn follow(&mut self, style: &Style, ask: &Ask<'_>, now: f64, begun: bool) {
        let (i, alone) = (usize::from(ask.off_hand), ask.alone);
        let was = std::mem::replace(&mut self.fists[i].act, ask.act);
        let shot = std::mem::take(&mut self.shot[i]);
        let grasp = self.fists[i].grasp;
        let again = matches!((was, ask.act), (Act::Meal { left: a, .. }, Act::Meal { left: b, .. }) if b > a + 4.0);
        if shot && ask.act.free() && style.apply && grasp == Grasp::Crossbow {
            self.fists[i].quiet = now + 6.0;
            self.start(i, &KICK, Way::Once, now, alone);
            return;
        }
        if std::mem::discriminant(&was) == std::mem::discriminant(&ask.act) && !again {
            return;
        }
        if let Some((deed, way, rate, passed)) = begins(ask.act, grasp) {
            let ours = if let Act::Meal { left, .. } = ask.act {
                // What is left of it, a bottle or nothing, is in the hand from then on.
                self.fists[i].quiet = now + f64::from(left) + 10.0;
                style.consume
            } else {
                style.apply
            };
            if ours {
                // One already under way when the hands come into view goes on where it is.
                let since = if begun { now - f64::from(passed.max(0.0)) } else { now };
                self.start_with(i, deed, way, since, rate, alone);
            } else {
                let fist = &mut self.fists[i];
                (fist.doing, fist.led) = (None, Some((now, fist.now)));
                self.dismiss(1 - i, now);
            }
            return;
        }
        let loaded = self.moment.as_ref().is_some_and(|moment| moment.loaded[i]);
        let (deed, quiet) = match was {
            Act::Free | Act::Charged => return,
            _ if self.fists[i].led.is_some() => (&SETTLE, None),
            // It ends by itself.
            Act::Meal { left, .. } if left < 3.0 => return,
            Act::Drawing { ticks } if ticks >= 2.0 => (&LOOSE, None),
            Act::Cranking { ticks, whole } if loaded || ticks + 1.01 >= whole => (&LOADED, Some(6.0)),
            Act::Poised { ticks } if ticks >= 9.0 && ask.rides => {
                self.whirl = now + RIPTIDE;
                (&SETTLE, None)
            }
            Act::Poised { ticks } if ticks >= 9.0 => {
                self.fists[i].awaits = if ask.loyal { now + PATIENCE } else { LONG_AGO };
                (&LAUNCH, Some(20.0))
            }
            _ => (&SETTLE, None),
        };
        self.fists[i].quiet = quiet.map_or(LONG_AGO, |quiet| now + quiet);
        self.start(i, deed, Way::Once, now, alone);
    }

    /// The main hand's blows, and its work on a block.
    fn strike(&mut self, style: &Style, ask: &Ask<'_>, now: f64, digs: bool) {
        let struck = std::mem::take(&mut self.struck);
        if struck {
            self.hit = now;
        }
        if !style.attack || !ask.act.free() {
            return;
        }
        let grasp = ask.grip.grasp;
        let work = work(ask.item, grasp);
        let works = self.fists[0].doing.filter(|doing| doing.is(work));
        let weapon = matches!(grasp, Grasp::Blade | Grasp::Spear | Grasp::Trident | Grasp::Mace);
        if struck && weapon {
            let gap = now - self.blow_at;
            if gap < 2.5 {
                return;
            }
            self.blow = if gap > COMBO { 0 } else { (self.blow + 1) % 3 };
            self.blow_at = now;
            let blow = match (grasp, self.blow) {
                (Grasp::Spear, _) => &THRUST,
                (Grasp::Trident, _) => &PRONG,
                (Grasp::Mace, _) => &SMASH,
                (_, 0) => &SWEEP,
                (_, 1) if gap < QUICK => &POKE,
                (_, 1) => &SLASH,
                _ => &STAB,
            };
            self.start(0, blow, Way::Once, now, ask.alone);
            return;
        }
        // A click in the middle of a stroke changes nothing.
        let clicked = struck && works.is_none_or(|doing| doing.ticks(now) >= work.stroke);
        let begins = digs && works.is_none() && (!weapon || now - self.dug_since > 5.0);
        if clicked || begins {
            self.start(0, work, Way::Round, now, ask.alone);
        }
    }

    /// The game swings the hand: for a blow, which is under way already, or for anything else.
    fn swung(&mut self, style: &Style, ask: &Ask<'_>, now: f64, digs: bool, swing: f32) {
        let i = usize::from(ask.off_hand);
        let (hit, dropped) = (self.hit, now - self.dropped < 4.5);
        let fist = &mut self.fists[i];
        let edge = swing > 0.0 && (fist.swing <= 0.0 || swing < fist.swing);
        fist.swing = swing;
        if !edge || !ask.act.free() || fist.does(&LAUNCH) {
            return;
        }
        let applied = fist.applied.take().filter(|(at, _)| now - at < 4.5);
        // A blow's swing shows a tick after its click.
        let newer = applied.as_ref().is_some_and(|(at, _)| *at > hit);
        let strikes = i == 0 && (digs || now - hit < 1.5 || now - hit < 3.0 && !newer);
        fist.plain = if strikes { !style.attack } else { !style.apply };
        if strikes || !style.apply {
            return;
        }
        let sneaking = self.moment.as_ref().is_some_and(|moment| moment.sneaking);
        let deed = match applied {
            Some((_, aim)) => usage(ask.item, ask.grip.grasp, &aim, sneaking),
            None if i == 0 && dropped => &DROP,
            None => usage(ask.item, ask.grip.grasp, &Aim::Being, sneaking),
        };
        let long = deed.beats.last().map_or(0.0, |beat| beat.at);
        self.fists[i].quiet = now + f64::from(long) + 4.0;
        let way = if deed.stroke > 0.0 { Way::Round } else { Way::Once };
        self.start(i, deed, way, now, ask.alone);
    }

    /// What a hand does when nothing asks more of it.
    fn pause(&mut self, style: &Style, ask: &Ask<'_>, now: f64, digs: bool, swing: f32) {
        let (i, alone) = (usize::from(ask.off_hand), ask.alone);
        let fist = &self.fists[i];
        let waits = fist.awaits > now && ask.item.is_none();
        let ends = fist.doing.is_some_and(|doing| {
            // Work goes on while the key is held, but for a whole stroke at least.
            doing.way == Way::Round && doing.deed.stroke > 0.0 && !digs && doing.ticks(now) >= doing.deed.stroke
        });
        if ends || fist.does(&BECKON) && !waits {
            self.start(i, &SETTLE, Way::Once, now, alone);
        } else if waits && fist.doing.is_none_or(|doing| doing.is(&LAUNCH) && doing.ticks(now) >= THROWN) {
            self.start(i, &BECKON, Way::Kept, now, alone);
        }
        if i != 0 {
            return;
        }
        let (inspect, woken) = (std::mem::take(&mut self.inspect), std::mem::take(&mut self.woken));
        let free = self.fists[0].free() && ask.act.free() && swing <= 0.0;
        let empty = style.travel && self.fists.iter().all(|fist| fist.item.is_none() && fist.free());
        if !free {
            return;
        }
        if inspect {
            let look = match ask.grip.grasp {
                Grasp::Blade | Grasp::Handle | Grasp::Mace | Grasp::Rod | Grasp::Spear | Grasp::Trident => &ADMIRE,
                Grasp::Flat | Grasp::Cube => &JUGGLE,
                _ => return,
            };
            self.start(0, look, Way::Once, now, alone);
        } else if woken && empty {
            for fist in &mut self.fists {
                fist.now = fist.now.off([0.0, -0.6, 0.0]);
            }
            self.start(0, &STRETCH, Way::Once, now, alone);
        } else if self.soaked > now && empty && self.pace.now < 0.3 && self.lift.now.abs() < 0.05 {
            self.soaked = LONG_AGO;
            self.start(0, &SHAKE, Way::Once, now, alone);
        }
    }

    /// Where a hand rests, with what the player's way of moving makes of it. A `hidden` hand is one
    /// that the game doesn't show, and is empty as far as we are concerned.
    fn rest(&self, style: &Style, i: usize, now: f64, t: f32, hidden: bool) -> Stance {
        let fist = &self.fists[i];
        let bare = hidden || fist.item.is_none();
        let mut rest = if hidden { AWAY } else { fist.rest(i == 1) }.stance(&Stance::NOWHERE);
        let new = eased((now - fist.since) as f32 / 5.0);
        if new < 1.0 && !hidden {
            rest = fist.rested.stance(&Stance::NOWHERE).mix(rest, new);
        }
        if style.travel {
            // One hand after the other; what is held stays more in place.
            let (late, share) = (0.5 * i as f32, if bare { 1.0 } else { 0.33 });
            let ways: [(&Track, f32, &[Beat], f32); 3] = [
                (&self.climb, share, &CLIMB, self.rungs.get(t) + late),
                (&self.stroke, share, &STROKE, self.water.get(t)),
                (&self.crawl, 1.0, &CRAWL, self.reach.get(t) + late),
            ];
            for (weight, share, beats, part) in ways {
                let weight = weight.get(t) * share;
                if let (true, Some(there)) = (weight > 0.0, round(beats, &rest, part)) {
                    rest = rest.mix(there, weight);
                }
            }
            let tread = ((now / TREAD).fract() as f32 * TAU).sin();
            let float = FLOAT.off([-0.09 * tread, -0.03 * tread, 0.0]);
            for (weight, there) in [(&self.float, float), (&self.plunge, FALL), (&self.glide, GLIDE)] {
                rest = rest.mix(there.stance(&rest), weight.get(t) * share);
            }
        }
        let ((shield, since), cover) = (self.shield, self.cover.get(t));
        if style.apply && shield != i && cover > 0.0 && !bare {
            rest = rest.mix(until(&rest, COVER.beats, &rest, (now - since) as f32), cover);
        }
        rest
    }

    /// Brings a hand to where it is by `now`.
    fn go(&mut self, style: &Style, i: usize, now: f64, t: f32, hidden: bool) -> Stance {
        let rest = self.rest(style, i, now, t, hidden);
        let fist = &mut self.fists[i];
        let there = fist.doing.and_then(|doing| {
            let beats = if doing.second { doing.deed.other } else { doing.deed.beats };
            let ticks = doing.ticks(now);
            match doing.way {
                Way::Once => along(&doing.from, beats, &rest, ticks),
                Way::Kept => Some(until(&doing.from, beats, &rest, ticks)),
                Way::Round => circling(&doing.from, beats, &rest, ticks),
            }
        });
        if there.is_none() {
            fist.doing = None;
        }
        fist.now = there.unwrap_or(rest);
        fist.now
    }

    /// The small movements that never stop, about the fist.
    fn sway(&self, style: &Style, i: usize, now: f64, t: f32, stance: &Stance) -> Fit {
        let (mut shift, mut turn) = ([0.0f32; 3], [0.0f32; 3]);
        let mut add = |by: f32, shift_by: [f32; 3], turn_by: [f32; 3]| {
            for k in 0..3 {
                shift[k] += by * shift_by[k];
                turn[k] += by * turn_by[k];
            }
        };
        // A drawn bow must stay still, and a raised shield mostly.
        let steady = (1.0 - 0.85 * self.aim.get(t)) * (1.0 - 0.5 * self.guard.get(t));
        // The hands swing against each other.
        let side = if i == 1 { PI } else { 0.0 };
        if style.idle {
            let breath = (self.breath.get(t) + side * 0.4).sin();
            add(steady, [0.0, 0.006 * breath, 0.0], [0.5 * breath, 0.0, 0.6 * breath]);
        }
        if style.walk {
            let phase = self.stride.get(t) + side;
            let (run, walk) = (self.run.get(t), self.pace.get(t));
            let (sway, bounce) = (phase.sin(), (phase * 2.0).cos());
            add(steady * walk, [0.008 * sway, 0.006 * bounce, 0.012 * sway], [1.2 * sway, 0.0, sway]);
            add(steady * run, [-0.008, -0.014, 0.010], [-1.5, 2.0, 1.8]);
            add(steady * run * walk, [-0.010 * sway, 0.008 * bounce, 0.020 * sway], [1.6 * sway, 0.8 * sway, sway]);
        }
        if style.jump {
            // In a long fall the hands have a place of their own.
            let lift = self.lift.get(t) * (1.0 - self.plunge.get(t));
            add(steady * lift, [0.08, 0.8, 0.0], [45.0, 0.0, -30.0]);
        }
        if style.sneak {
            add(steady * self.crouch.get(t), [-0.02, -0.02, 0.03], [2.0, 3.0, 4.0]);
        }
        // It takes strength to keep a string drawn or an arm up.
        let strain = match self.fists[i].act {
            Act::Drawing { ticks } => ((ticks - 16.0) / 8.0).clamp(0.0, 1.0),
            Act::Poised { ticks } => ((ticks - 12.0) / 8.0).clamp(0.0, 1.0),
            Act::Levelled => 0.6,
            _ => 0.0,
        };
        if style.apply && strain > 0.0 {
            let shake = |speed: f64| ((now * speed) % f64::from(TAU)).sin() as f32;
            let (a, b) = (shake(2.3), shake(3.1));
            add(strain, [0.0015 * b, 0.0025 * a, 0.0], [0.25 * a, 0.0, 0.25 * b]);
        }
        let strength = if style.strength.is_finite() { style.strength.clamp(0.0, 2.0) } else { 1.0 };
        let there = std::array::from_fn(|k| stance.fist[k] + strength * shift[k]);
        Fit::from_angles(there, turn.map(|v| v * strength), 1.0).of(Fit::shift(stance.fist.map(|v| -v)))
    }
}

/// Whether the game's swing shows on the hand.
fn fist_swings(fist: &Fist, act: Act, swing: f32) -> bool {
    fist.plain && act.free() && swing > 0.0
}

#[cfg(test)]
#[path = "motion_tests.rs"]
mod tests;
