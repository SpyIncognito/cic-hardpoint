//! The game's own action list, as `ListTriggerableActions` gave it on PTU 5.0 (18 Dec 2026, 191
//! actions, the same in seven probe runs), in actions.json: category, name and whether a hold may
//! be sent. Used while the game is closed, and for the holdable flags. The game's list wins when
//! it answers.

use std::collections::HashMap;

use serde::Deserialize;

use sc_game::GameAction;

use crate::catalog::Catalog;

/// The newest actions file format this build reads.
pub const ACTIONS_FORMAT: u32 = 1;

/// An action as a catalog file writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionEntry {
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub holdable: bool,
    /// The name the page shows, over the game's own.
    #[serde(default)]
    pub label: Option<String>,
    /// The word a push or key shows for it ("ATC"), where it has one.
    #[serde(default)]
    pub short: Option<String>,
    /// Whether a press holds by default (decision J). A widget or press may say otherwise.
    #[serde(default)]
    pub hold: Option<bool>,
    /// Whether a press works, and its status shows, only while in a ship's seat. A widget or
    /// press may say otherwise.
    #[serde(default, rename = "inSeat")]
    pub in_seat: Option<bool>,
    /// The add list's heading for its widget; Actions and its category when the file gives none.
    #[serde(default)]
    pub group: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ActionsFile {
    format: u32,
    actions: Vec<ActionEntry>,
}

/// An actions file's entries, or why it cannot be read.
pub fn parse_actions(text: &str) -> Result<Vec<ActionEntry>, String> {
    let file: ActionsFile = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if file.format != ACTIONS_FORMAT {
        return Err(format!(
            "format {} is not one this version reads (format {ACTIONS_FORMAT})",
            file.format
        ));
    }
    Ok(file.actions)
}

/// Never offered, even if a game build lists them: the game keeps push-to-talk to itself.
pub const EXCLUDED: &[&str] = &["foip_pushtotalk", "foip_pushtotalk_proximity"];

/// Any case: the game's action names are not checked for case, so neither is this.
pub fn is_excluded(name: &str) -> bool {
    name.to_ascii_lowercase().starts_with("foip_pushtotalk")
}

/// A shipped actions file's game actions, without what is never offered.
pub(crate) fn game_actions_of(entries: &[ActionEntry]) -> Vec<GameAction> {
    entries
        .iter()
        .map(|a| GameAction {
            name: a.name.clone(),
            category: a.category.clone().unwrap_or_default(),
            holdable: a.holdable,
        })
        .filter(|a| !is_excluded(&a.name))
        .collect()
}

/// The game's English names, keyed by action: the string keyed `ui_<action>` in the unmodified
/// 5.0.0 LIVE strings, as `action_names.json` records.
pub(crate) fn parse_action_names(text: &str) -> Result<HashMap<String, String>, String> {
    let file: serde_json::Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let names = file["names"]
        .as_array()
        .ok_or("names must be a list")?
        .iter()
        .filter_map(|n| {
            Some((
                n["action"].as_str()?.to_owned(),
                n["name"].as_str()?.to_owned(),
            ))
        })
        .collect();
    Ok(names)
}

impl Catalog {
    /// Every action the game offered on 5.0, in its order, as the shipped file gives them.
    pub fn game_actions(&self) -> &[GameAction] {
        &self.shipped.game_actions
    }

    pub fn game_action(&self, name: &str) -> Option<&GameAction> {
        self.shipped.game_action(name)
    }

    /// The word a push or key shows for a shipped action ("ATC"), where the catalog gives one.
    pub fn action_short(&self, name: &str) -> Option<&str> {
        self.shipped
            .actions
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| a.short.as_deref())
    }

    /// An action's default label: the player's catalog label, the game's own name for it, the
    /// shipped file's label where the game has no name, else its name made readable
    /// ("v_salvage_focus_left" is "Salvage focus left"). A label the user gives always wins.
    pub fn action_label(&self, name: &str) -> String {
        if let Some(label) = self.player.action_label(name) {
            return label.to_owned();
        }
        if let Some(game) = self.shipped.action_names.get(name) {
            return game.clone();
        }
        if let Some(label) = self
            .shipped
            .actions
            .iter()
            .find(|a| a.name == name)
            .and_then(|a| a.label.as_deref())
        {
            return label.to_owned();
        }
        readable(name)
    }

    /// The game's list without what is never offered. When the game gives none: the shipped list
    /// and the actions the player's catalog adds. The game's list, when there is one, wins.
    pub fn offered(&self, from_game: Vec<GameAction>) -> Vec<GameAction> {
        if from_game.is_empty() {
            let added = self
                .player
                .actions
                .iter()
                .filter(|a| self.game_action(&a.name).is_none() && !is_excluded(&a.name))
                .map(|a| GameAction {
                    name: a.name.clone(),
                    category: a.category.clone().unwrap_or_else(|| "player".to_owned()),
                    holdable: false,
                });
            return self.game_actions().iter().cloned().chain(added).collect();
        }
        from_game
            .into_iter()
            .filter(|a| !is_excluded(&a.name))
            .collect()
    }
}

/// "v_toggle_landing_system" as "Toggle landing system".
fn readable(name: &str) -> String {
    let bare = name.strip_prefix("v_").unwrap_or(name);
    let mut words = String::with_capacity(bare.len() + 4);
    let mut prev_lower = false;
    for c in bare.chars() {
        if c == '_' {
            words.push(' ');
        } else if c.is_ascii_uppercase() && prev_lower {
            words.push(' ');
            words.push(c.to_ascii_lowercase());
        } else {
            words.push(c.to_ascii_lowercase());
        }
        prev_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    let mut chars = words.trim().chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::LazyLock;

    static BUILT_IN: LazyLock<Catalog> = LazyLock::new(Catalog::built_in);
    static GAME_ACTIONS: LazyLock<&[GameAction]> = LazyLock::new(|| BUILT_IN.game_actions());

    fn action_label(name: &str) -> String {
        BUILT_IN.action_label(name)
    }

    fn game_action(name: &str) -> Option<&'static GameAction> {
        BUILT_IN.game_action(name)
    }

    fn offered(from_game: Vec<GameAction>) -> Vec<GameAction> {
        BUILT_IN.offered(from_game)
    }

    fn hold_in(entries: &[ActionEntry], name: &str) -> Option<bool> {
        entries.iter().find(|a| a.name == name).and_then(|a| a.hold)
    }

    #[test]
    fn has_the_191_actions_with_their_five_holds() {
        assert_eq!(GAME_ACTIONS.len(), 191);
        let names: HashSet<_> = GAME_ACTIONS.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names.len(), 191);
        let mut holdable: Vec<_> = GAME_ACTIONS
            .iter()
            .filter(|a| a.holdable)
            .map(|a| a.name.as_str())
            .collect();
        holdable.sort_unstable();
        assert_eq!(
            holdable,
            [
                "foip_viewownplayer",
                "v_ifcs_speed_limiter_down",
                "v_ifcs_speed_limiter_up",
                "v_invoke_ping",
                "v_scanning_trigger_scan",
            ]
        );
        assert!(GAME_ACTIONS.iter().all(|a| !a.category.is_empty()));
    }

    /// The eleven actions 0.3.0 kept as a confirm group, now only actions set to hold: the
    /// shipped `"hold": true` entries are those eleven, no more and no fewer.
    #[test]
    fn the_shipped_holds_are_the_eleven_of_the_old_confirm_group() {
        let mut held: Vec<String> = shipped_actions()
            .into_iter()
            .filter(|a| a.hold == Some(true))
            .map(|a| a.name)
            .collect();
        held.sort_unstable();
        assert_eq!(
            held,
            [
                "v_eject",
                "v_emergency_exit",
                "v_open_all_doors",
                "v_power_set_off",
                "v_power_toggle",
                "v_self_destruct",
                "v_toggle_all_doorlocks",
                "v_toggle_all_doors",
                "v_toggle_all_portlocks",
                "v_unlock_all_doors",
                "v_unlock_all_ports",
            ]
        );
        assert_eq!(BUILT_IN.hold_actions(), held);
    }

    #[test]
    fn a_step_may_send_an_action_unless_its_hold_resolves_to_true() {
        assert!(crate::engine::holds_as_step("v_eject"));
        assert!(!crate::engine::holds_as_step("v_lights"));
        let mine = r#"{ "format": 1, "actions": [
            { "name": "v_lights", "hold": true },
            { "name": "v_self_destruct", "hold": false }
        ] }"#;
        let player = crate::engine::player::from_texts(None, Some(mine), None);
        assert!(player.errors.is_empty(), "{:?}", player.errors);
        crate::catalog::install_on_this_thread(BUILT_IN.with_player(player));
        assert!(crate::engine::holds_as_step("v_lights"));
        assert!(!crate::engine::holds_as_step("v_self_destruct"));
    }

    #[test]
    fn a_ship_action_is_in_seat_and_an_emote_or_the_mobiglas_is_not() {
        for a in [
            "v_atc_request",
            "v_toggle_docking_request",
            "v_power_toggle",
            "v_lights",
            "v_set_quantum_mode",
            "v_flightready",
        ] {
            assert!(BUILT_IN.action_in_seat(a), "{a}");
        }
        for a in [
            "emote_wave",
            "mobiglas",
            "visor_wipe",
            "headtrack_recenter_device",
        ] {
            assert!(!BUILT_IN.action_in_seat(a), "{a}");
        }
        assert!(!BUILT_IN.action_in_seat("v_new_in_a_later_game"));
        let shipped = shipped_actions();
        assert!(
            shipped.iter().all(|a| a.in_seat.is_some()),
            "every shipped action says"
        );
    }

    #[test]
    fn a_players_actions_file_may_set_in_seat() {
        let file = r#"{ "format": 1, "actions": [
            { "name": "emote_wave", "inSeat": true },
            { "name": "v_atc_request", "inSeat": false }
        ] }"#;
        let player = crate::engine::player::from_texts(None, Some(file), None);
        let cat = BUILT_IN.with_player(player);
        assert!(cat.action_in_seat("emote_wave"));
        assert!(!cat.action_in_seat("v_atc_request"));
    }

    fn shipped_actions() -> Vec<ActionEntry> {
        let split = crate::format3::Split::of_file(crate::shipped::ACTIONS.text).unwrap();
        parse_actions(&split.actions_text()).unwrap()
    }

    #[test]
    fn a_shipped_file_beside_the_exe_may_turn_a_hold_off() {
        let dir = std::env::temp_dir().join(format!("hp-shipped-hold-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("format3")).unwrap();
        let mut file: serde_json::Value =
            serde_json::from_str(crate::shipped::ACTIONS.text).unwrap();
        file["actions"]["v_eject"]["hold"] = false.into();
        std::fs::write(dir.join(crate::shipped::ACTIONS.rel), file.to_string()).unwrap();
        let shipped = crate::catalog::Shipped::load(Some(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(shipped.fallbacks.is_empty(), "{:?}", shipped.fallbacks);
        assert_eq!(hold_in(&shipped.actions, "v_eject"), Some(false));
        assert_eq!(hold_in(&shipped.actions, "v_self_destruct"), Some(true));
    }

    #[test]
    fn a_default_label_is_the_games_own_name_where_it_has_one() {
        assert_eq!(
            action_label("v_master_mode_cycle"),
            "Cycle Master Mode (Short Press)"
        );
        assert_eq!(
            action_label("v_flight_advanced_hud_toggle"),
            "Advanced HUD - Toggle"
        );
        // Every recorded name is for an action of the 5.0 list.
        let names = &BUILT_IN.shipped.action_names;
        assert!(names.len() >= 70);
        assert!(names.keys().all(|a| game_action(a).is_some()));
    }

    #[test]
    fn the_names_record_the_unmodified_english_strings_they_were_read_from() {
        let file: serde_json::Value =
            serde_json::from_str(crate::shipped::ACTION_NAMES.text).unwrap();
        let from = file["source_file"].as_str().unwrap_or_default();
        for part in ["global.ini", "English", "unmodified", "13468618"] {
            assert!(
                from.contains(part),
                "source_file does not name {part}: {from}"
            );
        }
    }

    #[test]
    fn without_a_game_name_the_action_name_is_made_readable() {
        assert_eq!(action_label("v_salvage_focus_left"), "Salvage focus left");
        assert_eq!(action_label("toggle_flashlight"), "Toggle flashlight");
        assert_eq!(action_label("v_some_laterAction"), "Some later action");
        assert_eq!(action_label(""), "");
    }

    #[test]
    fn without_a_game_name_a_shipped_label_names_the_action() {
        assert_eq!(action_label("v_flightready"), "Flight ready (game key)");
        assert_eq!(action_label("foip_cyclechannel"), "FOIP: cycle channel");
        assert_eq!(
            action_label("v_ifcs_gravity_compensation_toggle"),
            "IFCS - Gravity Compensation - Toggle"
        );
        assert_eq!(
            action_label("v_mining_use_consumable1"),
            "Mining: use consumable 1"
        );
        assert_eq!(action_label("emote_atease"), "Emote: At ease");
        // The game's own name stays over a shipped label.
        let shipped = &BUILT_IN.shipped;
        for a in shipped.actions.iter().filter(|a| a.label.is_some()) {
            assert!(!shipped.action_names.contains_key(&a.name), "{}", a.name);
        }
    }

    #[test]
    fn push_to_talk_is_never_offered() {
        let listed = vec![
            GameAction {
                name: "foip_pushtotalk".to_owned(),
                category: "player".to_owned(),
                holdable: true,
            },
            GameAction {
                name: "v_lights".to_owned(),
                category: "lights_controller".to_owned(),
                holdable: false,
            },
        ];
        let names: Vec<_> = offered(listed).into_iter().map(|a| a.name).collect();
        assert_eq!(names, ["v_lights"]);
        assert!(offered(Vec::new()).iter().all(|a| !is_excluded(&a.name)));
        assert!(game_action("foip_pushtotalk_proximity").is_none());
    }
}
