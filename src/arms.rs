// SPDX-License-Identifier: MIT
//! How the hands hold things: where each kind of item sits in the hand, how the hand rests with
//! it, and the player's own arm behind it. For the right side; `mirrored` gives the left.

use crate::fit::{self, Fit};
use crate::stance::{Beat, beat};

/// How an item is held, by the shape the game draws it in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Grasp {
    /// Nothing held.
    Bare,
    /// A sword.
    Blade,
    /// By a handle at the lower left of its picture: tools and sticks.
    Handle,
    Mace,
    /// A fishing rod: a handle, but drawn the other way round.
    Rod,
    Trident,
    Spear,
    /// By a ring or a bail at the top, so that it swings: lanterns and buckets.
    Hanging,
    Bow,
    Crossbow,
    Shield,
    /// A block, on the fist.
    Cube,
    /// A spyglass.
    Glass,
    /// An arrow taken from the quiver, feathers up.
    Quill,
    /// Any other flat picture, standing on the fist.
    #[default]
    Flat,
    /// Held by the game in a way of its own: maps.
    Never,
}

/// The first value of the string `key` in a JSON text.
pub fn named<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = json;
    while let Some((_, after)) = rest.split_once('"') {
        let (word, after) = after.split_once('"')?;
        rest = after;
        if word == key {
            if let Some(value) = after.trim_start().strip_prefix(':').and_then(|v| v.trim_start().strip_prefix('"')) {
                return value.split_once('"').map(|(value, _)| value);
            }
        }
    }
    None
}

/// The models that an item definition (`items/<id>.json`) shows in a hand: at rest, and in use where
/// that is another one and the item is held by something else then.
pub fn models(definition: &str) -> [Option<&str>; 2] {
    // Some look otherwise in an inventory; what is left over for the hands comes last.
    let hands = if definition.contains("\"minecraft:display_context\"") { definition.split_once("\"fallback\"") } else { None };
    let text = hands.map_or(definition, |(_, after)| after);
    // A special model stands on a plain one.
    let first = named(text, "model").or_else(|| named(text, "base"));
    let used = text.split_once("\"on_true\"").filter(|_| text.contains("using_item\""));
    [first, used.and_then(|(_, after)| named(after, "base").or_else(|| named(after, "model")))]
}

/// Where the game puts a model held in first person: the model's `display`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Display {
    /// In texels.
    shift: [f32; 3],
    /// Pitch, yaw and roll in degrees.
    tilt: [f32; 3],
    size: f32,
}

impl Display {
    /// A model without one.
    const PLAIN: Display = Display { shift: [0.0; 3], tilt: [0.0; 3], size: 1.0 };
    /// Every flat picture's.
    pub const PICTURE: Display = Display { shift: [1.13, 3.2, 1.13], tilt: [0.0, -90.0, 25.0], size: 0.68 };

    /// Of the model whose text comes first, with those above it behind. The left hand's is the
    /// right's where a model gives no other.
    pub fn of(models: &[String], left: bool) -> Display {
        let right_hand = |text| Self::read(text, "firstperson_righthand");
        let own = |text| if left { Self::read(text, "firstperson_lefthand").or_else(|| right_hand(text)) } else { right_hand(text) };
        let none = if models.is_empty() { Self::PICTURE } else { Self::PLAIN };
        models.iter().find_map(|text| own(text)).unwrap_or(none)
    }

    fn read(text: &str, hand: &str) -> Option<Display> {
        let (_, after) = text.split_once(&format!("\"{hand}\""))?;
        let (_, after) = after.split_once('{')?;
        let (inside, _) = after.split_once('}')?;
        let three = |key: &str, most: f32| {
            let (_, after) = inside.split_once(&format!("\"{key}\""))?;
            let (_, after) = after.split_once('[')?;
            let mut all = after.split_once(']')?.0.split(',').map(|v| v.trim().parse::<f32>().ok().filter(|v| v.is_finite()));
            Some([all.next()??, all.next()??, all.next()??].map(|v| v.clamp(-most, most)))
        };
        let size = three("scale", 4.0).map_or(1.0, |v| v[0]);
        Some(Display {
            shift: three("translation", 80.0).unwrap_or_default(),
            tilt: three("rotation", 360.0).unwrap_or_default(),
            size: if size > 0.01 { size } else { 1.0 },
        })
    }

    fn turn(&self) -> Fit {
        let [x, y, z] = self.tilt;
        Fit::x(x).of(Fit::y(y)).of(Fit::z(z))
    }
}

/// Turned to face the player, standing up in the hand: a picture's right, up and front.
const FACING: Fit = Fit { r: [[0.0, 1.0, 0.0], [0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]], ..Fit::STILL };
/// Strapped along the outer side of the forearm: a shield's right, up and front.
const STRAPPED: Fit = Fit { r: [[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, -1.0]], ..Fit::STILL };

impl Grasp {
    /// By the item's id, the text of its item definition (`items/<id>.json`) and those of its
    /// model and the models above that.
    pub fn of(id: &str, definition: &str, models: &[String]) -> Grasp {
        let name = id.rsplit(':').next().unwrap_or(id);
        let ends = |tails: &[&str]| tails.iter().any(|tail| name.ends_with(tail));
        let has = |part: &str| definition.contains(part) || models.iter().any(|text| text.contains(part));
        let flat = has("generated\"");
        if name == "filled_map" {
            Grasp::Never
        } else if name == "shield" {
            Grasp::Shield
        } else if ends(&["_spear"]) {
            Grasp::Spear
        } else if name == "trident" {
            Grasp::Trident
        } else if name == "bow" {
            Grasp::Bow
        } else if name == "crossbow" {
            Grasp::Crossbow
        } else if name == "spyglass" {
            Grasp::Glass
        } else if has("handheld_rod\"") {
            Grasp::Rod
        } else if has("handheld_mace\"") {
            Grasp::Mace
        } else if ends(&["_sword"]) {
            Grasp::Blade
        } else if has("handheld\"") || name == "brush" {
            Grasp::Handle
        } else if flat && ends(&["lantern", "bucket"]) && name != "milk_bucket" {
            // Milk is lifted to the mouth, as a bottle is.
            Grasp::Hanging
        } else if flat {
            Grasp::Flat
        } else if has("block/") || has("minecraft:special") {
            Grasp::Cube
        } else {
            Grasp::Flat
        }
    }

    /// The hand at rest.
    pub const fn rest(self) -> Beat {
        match self {
            // Held up, for what hangs below.
            Grasp::Hanging => beat(0.0, [0.780, 0.723, 1.073], [-0.028, 0.549, -0.835], [0.175, 0.825, 0.537]),
            Grasp::Spear => beat(0.0, [0.835, 1.003, 0.888], [-0.122, 0.020, -0.992], [0.280, 0.960, 0.0]),
            Grasp::Trident => beat(0.0, [0.805, 1.003, 0.888], [-0.122, 0.020, -0.992], [0.310, 0.950, 0.0]),
            Grasp::Shield => beat(0.0, [0.760, 0.960, 0.860], [-0.620, 0.150, -0.770], [0.300, 0.950, 0.0]),
            _ => beat(0.0, [0.805, 1.003, 0.888], [-0.122, 0.020, -0.992], [0.156, 0.988, 0.0]),
        }
    }

    /// From the game's space of a held item, in which it puts the model by `display`, to the
    /// hand's own (`Stance`), `size` times as big; and the point held, in the former. `used` is an
    /// item with a model of its own for use.
    fn seat(self, display: &Display, left: bool, used: bool, size: f32) -> (Fit, [f32; 3]) {
        let tilt = display.turn();
        // The point of the model that is held, in texels, how it is turned in the hand and grown
        // there, and where in the hand the point is.
        let (mut held, turn, grow, at) = match self {
            Grasp::Blade => ([3.5, 3.5, 8.0], Fit::z(-45.0), 1.25, [0.0; 3]),
            Grasp::Handle => ([3.0, 3.0, 8.0], Fit::z(-45.0), 1.1, [0.0, 0.09, 0.0]),
            Grasp::Mace => ([4.0, 4.0, 8.0], Fit::z(-45.0), 0.9, [0.0, 0.09, 0.0]),
            Grasp::Rod => ([3.0, 3.0, 8.0], Fit::z(35.0).of(Fit::x(180.0)).of(Fit::z(-45.0)), 1.25, [0.0; 3]),
            // The model hangs head up from the corner of its box.
            Grasp::Trident => ([0.0, -11.0, 0.0], Fit::x(50.0).of(Fit::z(-90.0)), 0.85, [0.0; 3]),
            Grasp::Spear => ([11.0, 5.0, 8.0], Fit::z(-135.0), 1.25, [0.0; 3]),
            // Hangs by itself; not turned by the hand.
            Grasp::Hanging => ([8.0, 15.0, 8.0], Fit::STILL, 1.0, [0.0; 3]),
            Grasp::Bow => ([8.0, 8.0, 8.0], Fit::z(-61.0), 1.25, [0.04, 0.0, 0.15]),
            Grasp::Crossbow => {
                ([10.5, 5.5, 8.0], Fit::z(-12.0).of(Fit::y(90.0)).of(Fit::z(-45.0)), 1.32, [0.15, 0.0, 0.0])
            }
            Grasp::Shield => ([0.0, 0.0, -2.0], STRAPPED, 1.0, [-0.17, -0.30, -0.04]),
            Grasp::Glass => ([8.0, 4.0, 8.0], Fit::z(-90.0), 0.6, [0.0; 3]),
            Grasp::Quill => ([10.0, 10.0, 8.0], Fit::z(135.0), 1.0, [0.0; 3]),
            // As the game turns it, but with the side it shows on the left turned to the player.
            Grasp::Cube => {
                let show = if display.tilt[0] == 0.0 && display.tilt[1] != 0.0 { 63.0 } else { 18.0 };
                ([8.0, 0.0, 8.0], Fit::z(-14.5).of(FACING).of(Fit::y(show)).of(tilt), 0.625, [0.19, 0.15, 0.03])
            }
            // A horn's thin end is on the thumb's side of either hand.
            Grasp::Flat if used && left => ([8.0, 1.5, 8.0], FACING.of(Fit::y(180.0)), 0.81, [0.07, 0.09, 0.0]),
            Grasp::Flat | Grasp::Bare | Grasp::Never => ([8.0, 1.5, 8.0], FACING, 0.81, [0.07, 0.09, 0.0]),
        };
        // A model can't be mirrored, so the left hand's is seen from its other side; what faces
        // the player goes on doing so.
        let tilt = if !left {
            tilt
        } else if matches!(self, Grasp::Hanging | Grasp::Shield | Grasp::Cube | Grasp::Flat | Grasp::Bare | Grasp::Never) {
            held[0] = 16.0 - held[0];
            tilt
        } else {
            held[2] = 16.0 - held[2];
            tilt.of(Fit::y(180.0))
        };
        let held = Fit::shift(display.shift.map(|v| v / 16.0)).of(tilt).at(held.map(|v| (v / 16.0 - 0.5) * display.size));
        (Fit::shift(at).of(turn).of(Fit::size(grow * size)).of(tilt.undone()).of(Fit::shift(held.map(|v| -v))), held)
    }
}

/// How one item is held, by either hand. The left hand's is a mirror image of a right hand's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    pub grasp: Grasp,
    /// Of the right and the left hand; of a shield, lowered and raised, and of a horn as well.
    seats: [[(Fit, [f32; 3]); 2]; 2],
}

impl Grip {
    pub fn new(grasp: Grasp, models: &[String], raised: Option<&[String]>) -> Grip {
        let seats = [false, true].map(|left| {
            // What the game shows bigger in use stays as big as it was.
            let usual = Display::of(models, left).size;
            [models, raised.unwrap_or(models)].map(|models| {
                let display = Display::of(models, left);
                grasp.seat(&display, left, raised.is_some(), usual / display.size)
            })
        });
        Grip { grasp, seats }
    }

    /// An empty hand's.
    pub fn bare() -> Grip {
        Grip::new(Grasp::Bare, &[], None)
    }

    /// From the space the game puts the model in to the hand's own.
    pub fn seat(&self, left: bool, raised: bool) -> Fit {
        self.seats[usize::from(left)][usize::from(raised)].0
    }

    /// The point held, in the former space.
    pub fn held(&self, left: bool) -> [f32; 3] {
        self.seats[usize::from(left)][0].1
    }
}

/// An arm to draw: the player model's own, with its shoulder at `at` and its axes along `r`'s
/// columns, and scaled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limb {
    pub at: [f32; 3],
    pub r: [[f32; 3]; 3],
    pub scale: [f32; 3],
}

/// The middle of the fist along the arm's model, and the shoulder's end of it, in texels.
const FIST: f32 = 8.0;
const END: f32 = -2.0;
/// Half the height of the view a block away (70 degrees), and half its width on a wide screen.
const EDGE: f32 = 0.70;
const SIDE: f32 = 1.7;
/// How far an arm may be stretched to keep the shoulder's end out of view.
const LONGEST: f32 = 1.6;
/// How far the game leans the arms it draws in first person, in degrees: 0.1 radians.
const LEAN: f32 = 5.729578;

/// Where the player's model has the shoulder of an arm, in texels.
pub const fn shoulder(left: bool) -> [f32; 3] {
    [if left { 5.0 } else { -5.0 }, 2.0, 0.0]
}

/// The game draws an arm at the `shoulder` of its model, in texels, and leant. This has it at the
/// origin and straight: a turn about z, in degrees, and then a move.
pub fn unhung(left: bool, shoulder: [f32; 3]) -> (f32, [f32; 3]) {
    (if left { LEAN } else { -LEAN }, shoulder.map(|v| -v / 16.0))
}

impl Limb {
    /// The arm of a hand. `slim` arms are three texels wide.
    pub fn of(hand: &Fit, slim: bool) -> Limb {
        let axis = |j: usize, sign: f32| -> [f32; 3] { std::array::from_fn(|i| sign * hand.r[i][j]) };
        // The model's x is the palm's side, its y runs down to the hand, its front is the blade's side.
        let (x, y, z) = (axis(2, 1.0), axis(1, 1.0), axis(0, -1.0));
        let natural = (FIST - END) / 16.0;
        // Below the view, or beside it.
        let [fx, fy, fz] = hand.t;
        let below = [fy - EDGE * fz + 0.20, y[1] - EDGE * y[2]];
        let beside = [-fx - SIDE * fz + 0.20, -y[0] - SIDE * y[2]];
        let long = [below, beside]
            .into_iter()
            .filter(|[_, falls]| *falls > 0.05)
            .map(|[above, falls]| above / falls)
            .fold(LONGEST * natural, f32::min)
            .max(natural);
        let stretch = long / natural;
        let middle = if slim { -0.5 } else { -1.0 } / 16.0;
        let up = FIST * stretch / 16.0;
        let at = std::array::from_fn(|i| hand.t[i] - middle * x[i] - up * y[i]);
        Limb { at, r: std::array::from_fn(|i| [x[i], y[i], z[i]]), scale: [1.0, stretch, 1.0] }
    }

    pub fn mirrored(mut self) -> Limb {
        let other = Fit { r: self.r, t: self.at, k: 1.0 }.mirrored();
        (self.r, self.at) = (other.r, other.t);
        self
    }

    /// A point of the arm's model, in texels, where it is drawn.
    #[cfg(test)]
    pub fn point(&self, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| self.at[i] + (0..3).map(|k| self.r[i][k] * self.scale[k] * p[k] / 16.0).sum::<f32>())
    }
}

/// What hangs from a hand, turned by its swing and the view's pitch.
pub fn plumb(pitch: f32, swing: [f32; 2]) -> Fit {
    // Down is down, mostly wherever the player looks.
    let (sin, cos) = (pitch.clamp(-90.0, 90.0) * 0.6).to_radians().sin_cos();
    Fit::x(swing[0]).of(Fit::z(swing[1])).of(Fit::between([0.0, 1.0, 0.0], fit::unit([0.0, cos, sin])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fit::turned;
    use crate::stance::Stance;

    /// The texts of a model with these first-person displays, and of a flat one above it.
    fn shown(right: &str, left: &str) -> Vec<String> {
        let hand = |hand: &str, at: &str| if at.is_empty() { String::new() } else { format!("\"firstperson_{hand}hand\": {{ {at} }},") };
        let own = format!("{{\"display\": {{ {} {} \"gui\": {{}} }} }}", hand("right", right), hand("left", left));
        let flat = r#"{ "display": { "firstperson_righthand": { "rotation": [ 0, -90, 25 ], "translation": [ 1.13, 3.2, 1.13 ], "scale": [ 0.68, 0.68, 0.68 ] } } }"#;
        vec![own, flat.to_owned()]
    }

    /// What the game's display does to a point of the model, in texels, for the hand given.
    fn game(models: &[String], left: bool, p: [f32; 3]) -> [f32; 3] {
        let Display { shift, tilt: [x, y, z], size } = Display::of(models, left);
        let side = if left { -1.0 } else { 1.0 };
        Fit::shift([side * shift[0] / 16.0, shift[1] / 16.0, shift[2] / 16.0])
            .of(Fit::x(x))
            .of(Fit::y(side * y))
            .of(Fit::z(side * z))
            .of(Fit::size(size))
            .at(p.map(|v| v / 16.0 - 0.5))
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn items_are_held_by_their_shape() {
        let (tool, rod, flat, cube, chest) = (
            r#"{"parent":"minecraft:item/handheld"}"#,
            r#"{"parent":"minecraft:item/handheld_rod"}"#,
            r#"{"parent":"minecraft:item/generated"}"#,
            r#"{"parent":"minecraft:block/cube_all"}"#,
            r#"{"type":"minecraft:special","base":"minecraft:item/chest"}"#,
        );
        for (id, text, grasp) in [
            ("minecraft:iron_sword", tool, Grasp::Blade),
            ("minecraft:iron_axe", tool, Grasp::Handle),
            ("mymod:big_wrench", tool, Grasp::Handle),
            ("minecraft:torch", flat, Grasp::Flat),
            ("minecraft:lantern", flat, Grasp::Hanging),
            ("minecraft:jack_o_lantern", cube, Grasp::Cube),
            ("minecraft:sea_lantern", cube, Grasp::Cube),
            ("minecraft:water_bucket", flat, Grasp::Hanging),
            ("minecraft:milk_bucket", flat, Grasp::Flat),
            ("minecraft:stone", cube, Grasp::Cube),
            ("minecraft:chest", chest, Grasp::Cube),
            ("minecraft:trident", chest, Grasp::Trident),
            ("minecraft:apple", flat, Grasp::Flat),
            ("minecraft:carrot_on_a_stick", rod, Grasp::Rod),
            ("minecraft:shield", chest, Grasp::Shield),
            ("minecraft:iron_spear", flat, Grasp::Spear),
            ("minecraft:filled_map", flat, Grasp::Never),
            ("mymod:thing", "", Grasp::Flat),
        ] {
            assert_eq!(Grasp::of(id, text, &[]), grasp, "{id}");
            assert_eq!(Grasp::of(id, "", &[String::new(), text.to_owned()]), grasp, "{id}");
        }
    }

    #[test]
    fn a_name_and_a_display_are_read_from_json_texts() {
        let text = r#"{ "model": { "type": "minecraft:model", "model" : "minecraft:item/lantern" } }"#;
        assert_eq!(named(text, "model"), Some("minecraft:item/lantern"));
        assert_eq!(named(text, "type"), Some("minecraft:model"));
        for text in ["", "\"", "{}", "\"model", "\"model\":", "\"model\":\"x", "\"model\":{}"] {
            assert_eq!(named(text, "model"), None);
        }
        let brush = shown("", r#""rotation": [ 55, -85, 0 ], "translation": [ 8.0, 0.5, -5.5 ]"#);
        assert_eq!(Display::of(&brush, false), Display::PICTURE);
        assert_eq!(Display::of(&brush, true), Display { shift: [8.0, 0.5, -5.5], tilt: [55.0, -85.0, 0.0], size: 1.0 });
        // A model's right hand is its left hand's too.
        let block = shown(r#""rotation": [0, 45, 0], "scale": [0.4, 0.4, 0.4]"#, "");
        assert_eq!(Display::of(&block, true), Display::of(&block, false));
        assert_eq!(Display::of(&["{}".to_owned()], false), Display::PLAIN);
        assert_eq!(Display::of(&[], true), Display::PICTURE);
        for bad in ["\"rotation\": [1, 2]", "\"rotation\": [a, b, c]", "\"scale\": [0, 0, 0]", "\"rotation\": [1e99, 0, 0]", "\"rotation\": 5"] {
            let got = Display::of(&shown(bad, ""), false);
            assert!(got.size == 1.0 && got.tilt == [0.0; 3], "{bad} {got:?}");
        }
    }

    #[test]
    fn a_definition_tells_the_models_for_the_hands() {
        let special = |base: &str| format!(r#"{{"type":"minecraft:special","base":"{base}","model":{{"type":"minecraft:x"}}}}"#);
        let used = format!(r#"{{"type":"minecraft:condition","on_false":{},"on_true":{},"property":"minecraft:using_item"}}"#, special("low"), special("high"));
        let shield = format!(r#"{{"model":{used}}}"#);
        assert_eq!(models(&shield), [Some("low"), Some("high")]);
        let case = r#"{"model":{"type":"minecraft:model","model":"flat"},"when":["gui"]}"#;
        let trident = format!(r#"{{"model":{{"type":"minecraft:select","cases":[{case}],"fallback":{used},"property":"minecraft:display_context"}}}}"#);
        assert_eq!(models(&trident), [Some("low"), Some("high")]);
        let spear = format!(r#"{{"model":{{"cases":[{case}],"fallback":{{"type":"minecraft:model","model":"long"}},"property":"minecraft:display_context"}}}}"#);
        assert_eq!(models(&spear), [Some("long"), None]);
        assert_eq!(models(r#"{"model":{"type":"minecraft:model","model":"stone"}}"#), [Some("stone"), None]);
        assert_eq!(models(""), [None, None]);
    }

    #[test]
    fn a_handle_is_in_the_fist_and_its_head_up_the_blade_in_either_hand() {
        let same = shown(
            r#""rotation": [0, -90, 25], "translation": [1.13, 3.2, 1.13], "scale": [0.68, 0.68, 0.68]"#,
            r#""rotation": [0, 90, -25], "translation": [1.13, 3.2, 1.13], "scale": [0.68, 0.68, 0.68]"#,
        );
        let odd = shown("", r#""rotation": [55, -85, 0], "translation": [8.0, 0.5, -5.5], "scale": [1, 1, 1]"#);
        for models in [&same, &odd] {
            let grip = Grip::new(Grasp::Blade, models, None);
            for left in [false, true] {
                // In the hand's space, and for the left hand in its mirror image.
                let seen = |p: [f32; 3]| {
                    let mut at = game(models, left, p);
                    at[0] *= if left { -1.0 } else { 1.0 };
                    grip.seat(left, false).at(at)
                };
                assert!(near(seen([3.5, 3.5, 8.0]), [0.0; 3]), "{:?}", seen([3.5, 3.5, 8.0]));
                let tip = seen([14.5, 14.5, 8.0]);
                assert!(tip[0] > 0.5 && tip[1].abs() < 1e-3 && tip[2].abs() < 1e-3, "{tip:?}");
            }
        }
    }

    #[test]
    fn a_block_stands_on_the_fist_and_shows_its_front_in_either_hand() {
        let plain = shown(
            r#""rotation": [0, 45, 0], "translation": [0, 4.2, 0], "scale": [0.4, 0.4, 0.4]"#,
            r#""rotation": [0, 225, 0], "translation": [0, 4.2, 0], "scale": [0.4, 0.4, 0.4]"#,
        );
        // A furnace, whose front is its model's north.
        let front = shown(r#""rotation": [0, 135, 0], "translation": [0, 0, 0], "scale": [0.4, 0.4, 0.4]"#, "");
        for models in [&plain, &front] {
            let grip = Grip::new(Grasp::Cube, models, None);
            for left in [false, true] {
                let seen = |p: [f32; 3]| {
                    let mut at = game(models, left, p);
                    at[0] *= if left { -1.0 } else { 1.0 };
                    grip.seat(left, false).at(at)
                };
                let (low, high) = (seen([8.0, 0.0, 8.0]), seen([8.0, 16.0, 8.0]));
                assert!(near(low, [0.19, 0.15, 0.03]), "{low:?}");
                assert!((high[0] - low[0] - 0.25 * 14.5f32.to_radians().cos()).abs() < 1e-3, "{high:?}");
                if std::ptr::eq(models, &front) {
                    // Towards the elbow, which is where the player looks from.
                    let (north, south) = (seen([8.0, 8.0, 0.0]), seen([8.0, 8.0, 16.0]));
                    assert!(north[1] < south[1] - 0.2, "{north:?} {south:?}");
                }
            }
        }
    }

    #[test]
    fn a_shield_sits_alike_on_both_arms_lowered_and_raised() {
        let low = shown(
            r#""rotation": [0, 180, 5], "translation": [-10, 1.75, -10], "scale": [1.25, 1.25, 1.25]"#,
            r#""rotation": [0, 180, 5], "translation": [10, 0, -10], "scale": [1.25, 1.25, 1.25]"#,
        );
        let high = shown(
            r#""rotation": [0, 180, -5], "translation": [-15, 3.25, -11], "scale": [1.25, 1.25, 1.25]"#,
            r#""rotation": [0, 180, -5], "translation": [5, 5, -11], "scale": [1.25, 1.25, 1.25]"#,
        );
        let grip = Grip::new(Grasp::Shield, &low, Some(&high));
        let mut all = Vec::new();
        for left in [false, true] {
            for raised in [false, true] {
                let models = if raised { &high } else { &low };
                all.push([[0.0, 0.0, -2.0], [0.0, 11.0, 0.0], [0.0, 0.0, 5.0]].map(|p| {
                    let mut at = game(models, left, p);
                    at[0] *= if left { -1.0 } else { 1.0 };
                    grip.seat(left, raised).at(at)
                }));
            }
        }
        for other in &all[1..] {
            assert!(all[0].iter().zip(other).all(|(a, b)| near(*a, *b)), "{all:?}");
        }
    }

    fn hands() -> impl Iterator<Item = Fit> {
        (0..=8).flat_map(|x| {
            (0..=6).flat_map(move |y| {
                [[0.0, 1.0, 0.0], [-0.12, 0.02, -0.99], [-0.6, 0.4, -0.7], [0.3, 0.9, -0.2], [-1.0, 0.0, 0.0]].into_iter().map(move |fore| {
                    let at = [0.3 + 0.1 * x as f32, 0.4 + 0.12 * y as f32, 0.8];
                    beat(0.0, at, fore, [0.2, 0.7, 0.6]).stance(&Stance::NOWHERE).frame()
                })
            })
        })
    }

    #[test]
    fn the_fist_is_in_place_and_the_shoulder_out_of_view() {
        for hand in hands() {
            for slim in [false, true] {
                let limb = Limb::of(&hand, slim);
                let middle = if slim { -0.5 } else { -1.0 };
                assert!(near(limb.point([middle, FIST, 0.0]), hand.t), "{hand:?}");
                assert!((1.0..=LONGEST + 1e-3).contains(&limb.scale[1]));
                // As far as it may be stretched; the moves keep to where that is enough.
                if limb.scale[1] < LONGEST - 1e-3 {
                    for (x, z) in [(-3.0, -2.0), (-3.0, 2.0), (1.0, -2.0), (1.0, 2.0)] {
                        let end = limb.point([x, END, z]);
                        let out = end[2] > -0.05 || end[1] / -end[2] < -0.7 || end[0] / -end[2] > 1.5;
                        assert!(out, "{hand:?} {end:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_limb_keeps_its_place_mirrored() {
        for hand in hands() {
            let limb = Limb::of(&hand, false);
            let ([x, y, z], q) = (limb.point([-3.0, 4.0, 1.0]), limb.mirrored().point([3.0, 4.0, 1.0]));
            assert!(near([-x, y, z], q));
        }
    }

    #[test]
    fn an_arm_drawn_by_the_game_is_where_the_limb_is() {
        for hand in hands() {
            for (left, at) in [(false, shoulder(false)), (true, shoulder(true)), (true, [4.0, 3.5, -1.0])] {
                let limb = if left { Limb::of(&hand, false).mirrored() } else { Limb::of(&hand, false) };
                // What `draw_arm` does, in its order, and what the game does after it.
                let (roll, back) = unhung(left, at);
                let ([x, y, z], degrees) = Fit::turn(limb.r).about();
                let turn = turned(rotation([x, y, z], degrees));
                let leans = Fit::z(if left { -0.1f32 } else { 0.1 }.to_degrees());
                for p in [[0.0; 3], [-3.0, 10.0, 2.0], [1.0, -2.0, -2.0]] {
                    let seen = Fit::shift(at.map(|v| v / 16.0)).of(leans).at(p.map(|v| v / 16.0));
                    let seen = Fit::z(roll).of(Fit::shift(back)).at(seen);
                    let seen = Fit::shift(limb.at).of(turn).at(std::array::from_fn(|i| seen[i] * limb.scale[i]));
                    assert!(near(seen, limb.point(p)), "{left} {p:?} {seen:?}");
                }
            }
        }
    }

    /// The quaternion of a turn about an axis.
    fn rotation([x, y, z]: [f32; 3], degrees: f32) -> [f32; 4] {
        let (sin, cos) = (degrees.to_radians() / 2.0).sin_cos();
        [x * sin, y * sin, z * sin, cos]
    }

    #[test]
    fn what_hangs_is_upright_and_leans_with_its_swing() {
        assert!(near(plumb(0.0, [0.0; 2]).at([0.0, 1.0, 0.0]), [0.0, 1.0, 0.0]));
        let down = plumb(60.0, [0.0; 2]).at([0.0, 1.0, 0.0]);
        assert!(down[2] > 0.5 && down[1] > 0.7, "{down:?}");
        assert!(plumb(0.0, [20.0, 0.0]).at([0.0, 1.0, 0.0])[2] > 0.3);
    }
}
