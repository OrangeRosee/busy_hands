// SPDX-License-Identifier: MIT
//! The mod's page on Options > Mods.

use crate::motion::Style;
use mod_api::*;

const STRENGTH: &str = "strength";
/// In the order of the page.
const KEYS: [&str; 13] = [
    "enabled", STRENGTH, "arms", "sway", "attack", "use", "draw", "consume", "travel", "walk", "jump", "sneak", "idle",
];

/// The game's handles of `KEYS`. One it has none for reads as its default.
pub type Page = [Option<SettingKey>; KEYS.len()];

pub fn register(r: &mut dyn Registrar) -> Page {
    KEYS.map(|key| {
        let label = format!("option.busy_hands.{key}");
        let tooltip = format!("{label}.tooltip");
        let spec = match key {
            STRENGTH => SettingSpec::range(key, label, 0.1, 2.0, 0.1, 1.0),
            _ => SettingSpec::toggle(key, label, true),
        };
        // Refused only for a key or a range the mod itself got wrong.
        r.register_setting(spec.tooltip(tooltip)).ok()
    })
}

/// `None` while the mod is switched off on its page.
pub fn read(host: &dyn ClientHost, page: &Page) -> Option<Style> {
    let handle = |key: &str| KEYS.iter().zip(page).find(|(known, _)| **known == key).and_then(|(_, handle)| *handle);
    let on = |key: &str| handle(key).and_then(|handle| host.setting_bool(handle).ok()).unwrap_or(true);
    let strength = || handle(STRENGTH).and_then(|handle| host.setting_f64(handle).ok()).filter(|v| v.is_finite());
    on("enabled").then(|| Style {
        strength: strength().unwrap_or(1.0) as f32,
        attack: on("attack"),
        apply: on("use"),
        draw: on("draw"),
        walk: on("walk"),
        jump: on("jump"),
        sneak: on("sneak"),
        consume: on("consume"),
        travel: on("travel"),
        idle: on("idle"),
        arms: on("arms"),
        sway: on("sway"),
    })
}
