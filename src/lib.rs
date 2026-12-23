// SPDX-License-Identifier: MIT
//! Busy Hands: first-person hands that do what the player does.
//!
//! `moves` holds the moves, `motion` picks and plays them, `arms` knows how each item is held and
//! `game` where the game itself would have it; `stance` and `fit` are the geometry under them all.
//! `settings` is the mod's page. This file tells `motion` what the player does and draws its answer.
mod arms;
mod fit;
mod game;
mod motion;
mod moves;
mod settings;
mod stance;

use arms::{Grasp, Grip, Limb};
use fit::Fit;
use game::Act;
use mod_api::*;
use motion::{Aim, Ask, Drawn, Moment, Motion, Style};
use settings::Page;
use std::collections::HashMap;
use std::io::Read;
use std::sync::{Mutex, MutexGuard, PoisonError};

const MOD_ID: &str = "busy_hands";
const INSPECT: &str = "inspect";
const HANDS: [Hand; 2] = [Hand::Main, Hand::Off];
/// How often the width of the player's arms is looked up, in ticks.
const LOOK: u32 = 20;

#[derive(Default)]
struct Live {
    page: Page,
    motion: Motion,
    /// `None` leaves the hands to the game.
    style: Option<Style>,
    /// The player is invisible, and so are the arms.
    unseen: bool,
    /// A trident's spin, which the game poses in its own way.
    spinning: bool,
    /// How each item met so far is held.
    grips: HashMap<String, Grip>,
    /// The player's skin has the slim arms.
    slim: bool,
    ticks: u32,
    /// Where the wide and the slim model have the right and the left shoulder.
    shoulders: [[Option<[f32; 3]>; 2]; 2],
}

#[derive(Default)]
struct BusyHands {
    live: Mutex<Live>,
}

/// What a hand holds.
struct Carried {
    stack: ItemStack,
    id: String,
    /// A crossbow with something in it.
    loaded: bool,
}

impl Carried {
    fn of(host: &dyn ClientHost, stack: ItemStack) -> Carried {
        let id = stack.item().id(host).unwrap_or_default().to_owned();
        let loaded = id == "minecraft:crossbow"
            && stack.components().is_some_and(|own| {
                matches!(own.as_nbt().get(&"minecraft:charged_projectiles".into()), Some(Tag::List(shots)) if !shots.is_empty())
            });
        Carried { stack, id, loaded }
    }

    /// What both hands hold by now, which the game may not show yet.
    fn both(host: &dyn ClientHost) -> [Option<Carried>; 2] {
        let living = host.local_player().and_then(|player| host.living(player.entity()));
        HANDS.map(|hand| {
            let stack = living?.with_hand_item(host, hand, |held| held.project()).flatten()?;
            Some(Carried::of(host, stack))
        })
    }

    fn level(&self, enchantment: &str) -> i32 {
        let own = self.stack.components().and_then(|own| own.as_nbt().get(&"minecraft:enchantments".into()));
        let Some(Tag::Compound(levels)) = own else { return 0 };
        match levels.get(&enchantment.into()) {
            Some(Tag::Int(level)) => *level,
            Some(Tag::Short(level)) => i32::from(*level),
            Some(Tag::Byte(level)) => i32::from(*level),
            _ => 0,
        }
    }
}

impl BusyHands {
    /// Never held over a call into the game.
    fn live(&self) -> MutexGuard<'_, Live> {
        self.live.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn grip(&self, host: &dyn ClientHost, id: &str) -> Grip {
        let known = self.live().grips.get(id).copied();
        known.unwrap_or_else(|| {
            let grip = grip(host, id);
            self.live().grips.insert(id.to_owned(), grip);
            grip
        })
    }

    /// The game draws the player's own arm, with their skin and sleeve, and has it at the model's
    /// shoulder; `limb` says where it is wanted.
    fn draw_arm(&self, host: &dyn ClientHost, draw: &mut dyn HandDrawContext, limb: &Limb, left: bool, slim: bool) {
        let (model, side) = (usize::from(slim), usize::from(left));
        let known = self.live().shoulders[model][side];
        let shoulder = known.unwrap_or_else(|| {
            let layer = host.bake_layer(if slim { "minecraft:player_slim#main" } else { "minecraft:player#main" });
            let arm = layer.as_ref().and_then(|layer| layer.get_child(if left { "left_arm" } else { "right_arm" }));
            let shoulder = arm.map_or(arms::shoulder(left), |arm| [arm.x, arm.y, arm.z]);
            self.live().shoulders[model][side] = Some(shoulder);
            shoulder
        });
        let (roll, back) = arms::unhung(left, shoulder);
        enter(draw, &Fit { r: limb.r, t: limb.at, k: 1.0 });
        draw.scale(limb.scale);
        draw.rotate_about([0.0, 0.0, 1.0], roll, [0.0; 3]);
        draw.translate(back);
        draw.render_arm(if left { MainHand::Left } else { MainHand::Right });
        draw.pop();
    }
}

/// Everything drawn until the next `pop` goes into the space `at`.
fn enter(draw: &mut dyn HandDrawContext, at: &Fit) {
    draw.push();
    draw.translate(at.t);
    let (axis, degrees) = at.about();
    draw.rotate_about(axis, degrees, [0.0; 3]);
    draw.scale([at.k; 3]);
}

/// An item as the game draws it in a hand.
fn draw_item(draw: &mut dyn HandDrawContext, stack: &ItemStack, left: bool) -> bool {
    let (context, seed) = if left { (ItemDisplayContext::FirstPersonLeftHand, 3) } else { (ItemDisplayContext::FirstPersonRightHand, 4) };
    draw.item(stack, context, None, seed)
}

/// What the player does this tick; `None` without a player.
fn watch(host: &dyn ClientHost) -> Option<Moment> {
    let player = host.local_player()?;
    let entity = player.entity();
    let living = host.living(entity);
    let wet = entity.is_in_water(host).unwrap_or(false);
    let riding = entity.is_passenger(host).unwrap_or(false);
    let hands = Carried::both(host);
    Some(Moment {
        at: entity.position(host)?,
        yaw: entity.rotation(host).map_or(0.0, |[yaw, _]| yaw),
        grounded: entity.on_ground(host).unwrap_or(false),
        sprinting: entity.is_sprinting(host).unwrap_or(false),
        sneaking: entity.is_crouching(host).unwrap_or(false),
        wet,
        swimming: entity.is_swimming(host).unwrap_or(false),
        // The same pose, on dry land.
        crawling: !wet && entity.pose(host) == Some("swimming"),
        climbing: living.and_then(|living| living.is_climbing(host)).unwrap_or(false),
        gliding: living.and_then(|living| living.is_gliding(host)).unwrap_or(false),
        carried: riding || player.abilities(host).is_some_and(|abilities| abilities.flying),
        riding,
        asleep: living.and_then(|living| living.is_sleeping(host)).unwrap_or(false),
        dropping: host.vanilla_key_mapping("key.drop").and_then(|key| key.is_down(host)).unwrap_or(false),
        slot: player.selected_slot(host).and_then(|slot| u8::try_from(slot).ok()).unwrap_or(0),
        loaded: [0, 1].map(|i: usize| hands[i].as_ref().is_some_and(|held| held.loaded)),
        holds: hands.map(|held| held.map(|held| held.id)),
    })
}

/// Whether `player`'s skin has the slim arms; `None` while the game doesn't know the skin.
fn slim(host: &dyn ClientHost, player: u128) -> Option<bool> {
    let skins = host.client_session().client_player_skins()?;
    skins.entries.iter().find(|skin| skin.uuid == player).map(|skin| skin.slim)
}

/// How `id` is held, told by its item definition and the models under it.
fn grip(host: &dyn ClientHost, id: &str) -> Grip {
    let read = |id: &str, folder: &str| {
        let (space, path) = id.split_once(':').unwrap_or(("minecraft", id));
        let file = Identifier::parse(&format!("{space}:{folder}/{path}.json")).ok()?;
        let mut text = String::new();
        host.open_resource(PackType::ClientResources, &file).ok()??.read_to_string(&mut text).ok()?;
        Some(text)
    };
    // A model and those above it.
    let family = |first: Option<&str>| {
        let (mut texts, mut next) = (Vec::new(), first.map(str::to_owned));
        // Far more than any model has above it; a pack's loop ends here too.
        for _ in 0..12 {
            let Some(text) = next.and_then(|model| read(&model, "models")) else { break };
            next = arms::named(&text, "parent").map(str::to_owned);
            texts.push(text);
        }
        texts
    };
    let definition = read(id, "items").unwrap_or_default();
    let [first, used] = arms::models(&definition);
    let texts = family(first);
    let raised = used.map(|used| family(Some(used))).filter(|texts| !texts.is_empty());
    Grip::new(Grasp::of(id, &definition, &texts), &texts, raised.as_deref())
}

/// What the game does with an item in this frame.
fn act(host: &dyn ClientHost, held: &Carried, off_hand: bool, using: Option<ItemUse>, partial: f32, spinning: bool) -> Act {
    let Some(using) = using else {
        return match held.id.as_str() {
            // Only the main hand turns a loaded crossbow aside.
            "minecraft:crossbow" if held.loaded && !off_hand => Act::Charged,
            "minecraft:crossbow" => Act::Free,
            _ if spinning => Act::Spinning,
            _ => Act::Free,
        };
    };
    let whole = using.ticks_used.saturating_add(using.ticks_remaining) as f32;
    let left = using.ticks_remaining as f32 - partial + 1.0;
    let ticks = whole - left;
    match held.stack.use_animation(host) {
        UseAnimation::Eat => Act::Meal { left, whole, sip: false },
        UseAnimation::Drink => Act::Meal { left, whole, sip: true },
        UseAnimation::Bow => Act::Drawing { ticks },
        UseAnimation::Crossbow if held.loaded => if off_hand { Act::Free } else { Act::Charged },
        UseAnimation::Crossbow => {
            Act::Cranking { ticks, whole: (25.0 - 5.0 * held.level("minecraft:quick_charge") as f32).max(1.0) }
        }
        UseAnimation::Trident => Act::Poised { ticks },
        UseAnimation::Brush => Act::Brushing { left },
        UseAnimation::Block if held.id != "minecraft:shield" => Act::Across,
        UseAnimation::TootHorn => Act::Tooting,
        UseAnimation::Spear => Act::Levelled,
        _ => Act::Steady,
    }
}

#[mod_api::sunrise_mod]
impl Hooks for BusyHands {
    fn register(&self, r: &mut dyn Registrar, _cx: &RegistrationContext) {
        let page = settings::register(r);
        self.live().page = page;
        r.register_key_mapping(
            KeyRegistration::new(INSPECT, "key.keyboard.i")
                .label("key.busy_hands.inspect")
                .category("key.category.busy_hands.main")
                .context(KeyConflictContext::InGame),
        );
    }

    fn client_resources_reloaded(&self, _context: &dyn ClientReloadHost, _event: &mut ClientResourcesReloadedEvent) {
        // Another pack may hold things in another way.
        let mut live = self.live();
        live.grips.clear();
        live.shoulders = Default::default();
    }

    /// Only listens: the click goes on to the game as it was.
    fn interaction_key_mapping_triggered(&self, host: &mut dyn ClientHost, event: &mut InteractionKeyMappingTriggeredEvent) -> Flow {
        match event.key {
            InteractionKey::Attack => self.live().motion.attack(event.attempt == InteractionAttempt::Held),
            InteractionKey::Use => {
                let aim = match host.crosshair_target() {
                    Some(CrosshairTarget::Block { state, .. }) => Aim::Thing(state.block().id(&*host).unwrap_or_default().to_owned()),
                    Some(CrosshairTarget::Entity { .. }) => Aim::Being,
                    _ => Aim::Nothing,
                };
                self.live().motion.apply(event.hand == Hand::Off, aim);
            }
            _ => {}
        }
        Flow::Continue
    }

    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let mut inspect = false;
        if let Ok(key) = host.mod_key_mapping(MOD_ID, INSPECT) {
            while key.consume_click(host).unwrap_or(false) {
                inspect = true;
            }
        }
        let host = &*host;
        let page = self.live().page;
        let style = settings::read(host, &page);
        let paused = host.is_paused();
        let moment = if style.is_some() && !paused { watch(host) } else { None };
        let player = host.local_player().map(|player| player.entity());
        let unseen = player
            .and_then(|entity| host.living(entity))
            .zip(host.effect_key("minecraft:invisibility"))
            .is_some_and(|(living, effect)| living.effect(host, effect).is_some());
        let spinning = player.and_then(|entity| entity.pose(host)) == Some("spin_attack");
        let looks = self.live().ticks % LOOK == 0;
        let slim = if looks { host.local_player().and_then(|player| slim(host, player.uuid())) } else { None };
        let mut live = self.live();
        live.ticks = live.ticks.wrapping_add(1);
        live.slim = slim.unwrap_or(live.slim);
        live.style = style;
        live.unseen = unseen;
        live.spinning = spinning;
        if inspect {
            live.motion.inspect();
        }
        match moment {
            Some(moment) => live.motion.tick(&moment),
            // A paused game keeps its picture.
            None if paused => {}
            None => live.motion = Motion::default(),
        }
    }

    fn render_hand(&self, host: &dyn ClientHost, event: &mut RenderHandEvent<'_, '_>) -> Flow {
        let (render, draw) = (&mut *event.render, &mut *event.draw);
        // Another mod's pose of the hand, which is kept.
        let theirs = Fit::from_angles(render.translation, render.rotation, render.scale);
        let off_hand = render.hand == Hand::Off;
        let (style, unseen, spinning, slim, ahead) = {
            let live = self.live();
            let Some(style) = live.style.filter(|_| theirs.sane()) else { return Flow::Continue };
            (style, live.unseen, live.spinning, live.slim, live.motion.ahead(off_hand, render.partial))
        };

        // The game shows what the hand held a moment ago; some moves can't wait for it.
        let shown = render.stack.map(|stack| Carried::of(host, stack.clone()));
        let mut hands = Carried::both(host);
        let using = host.local_item_use();
        let lone = game::alone(
            [0, 1].map(|i: usize| hands[i].as_ref().map(|held| (held.id.as_str(), held.loaded))),
            using.map(|using| usize::from(using.hand == Hand::Off)).and_then(|i| Some((i, hands[i].as_ref()?.id.as_str()))),
        );
        let what = |held: &Option<Carried>| held.as_ref().map(|held| (held.id.clone(), held.loaded));
        let actual = hands[usize::from(off_hand)].take();
        let ahead = ahead && what(&actual) != what(&shown);
        let held = if ahead { actual } else { shown };

        let left = host.gui_options().main_hand_left != off_hand;
        let using = using.filter(|using| using.hand == render.hand);
        let grip = held.as_ref().map_or_else(Grip::bare, |held| self.grip(host, &held.id));
        let answer = self.live().motion.show(
            &style,
            &Ask {
                off_hand,
                left,
                partial: render.partial,
                swing: render.swing,
                lowered: render.equip,
                item: held.as_ref().map(|held| held.id.as_str()),
                grip: &grip,
                act: held.as_ref().map_or(Act::Free, |held| act(host, held, off_hand, using, render.partial, spinning)),
                alone: lone == Some(usize::from(off_hand)),
                ahead,
                loyal: held.as_ref().is_some_and(|held| held.level("minecraft:loyalty") > 0),
                rides: held.as_ref().is_some_and(|held| held.level("minecraft:riptide") > 0),
                slim,
                pitch: render.interpolated_pitch,
            },
        );

        enter(draw, &theirs);
        if !unseen {
            for (limb, left) in [(answer.arm, left), (answer.other, !left)] {
                if let Some(limb) = limb {
                    self.draw_arm(host, draw, &limb, left, slim);
                }
            }
        }
        let arrow = answer.arrow.zip(Identifier::parse("minecraft:arrow").ok().and_then(|id| host.item_key(&id)));
        if let Some((at, arrow)) = arrow {
            enter(draw, &at);
            draw_item(draw, &ItemStack::of(arrow), !left);
            draw.pop();
        }
        let flow = match (answer.item, &held) {
            (Drawn::Posed(pose), _) => {
                let pose = theirs.of(pose);
                (render.translation, render.rotation, render.scale) = (pose.t, pose.angles(), pose.k);
                Flow::Continue
            }
            (Drawn::Ours { at, stretch, held: point }, Some(held)) => {
                enter(draw, &at);
                draw.translate(point);
                draw.scale(stretch);
                draw.translate(point.map(|v| -v));
                let drawn = draw_item(draw, &held.stack, left);
                draw.pop();
                if drawn { Flow::Cancel } else { Flow::Continue }
            }
            (Drawn::Nothing, _) => Flow::Cancel,
            _ => Flow::Continue,
        };
        draw.pop();
        flow
    }
}
