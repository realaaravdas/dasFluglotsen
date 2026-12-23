//! Rebindable keyboard controls. Each action has two slots (primary / secondary); the pause menu's Controls section
//! edits them and `settings.cfg` stores them as `key_<action>=<Key>,<Key>`. Esc, Enter, 1-5 and Alt stay fixed.

use winit::keyboard::KeyCode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Action {
    Forward,
    Back,
    Left,
    Right,
    Sprint,
    /// crouch on foot / descend with the drone
    Down,
    /// ascend with the drone / buggy brake
    Up,
    Interact,
    Computer,
    Drone,
    Cover,
    StopTracking,
    Flashlight,
    DropItem,
    Radio,
    Mute,
    PerfOverlay,
    Fullscreen,
}

/// (action, settings key, label shown in the menu, default primary, default secondary)
pub const ACTIONS: &[(Action, &str, &str, KeyCode, Option<KeyCode>)] = &[
    (Action::Forward, "forward", "Move forward", KeyCode::KeyW, Some(KeyCode::ArrowUp)),
    (Action::Back, "back", "Move back", KeyCode::KeyS, Some(KeyCode::ArrowDown)),
    (Action::Left, "left", "Move left", KeyCode::KeyA, Some(KeyCode::ArrowLeft)),
    (Action::Right, "right", "Move right", KeyCode::KeyD, Some(KeyCode::ArrowRight)),
    (Action::Sprint, "sprint", "Walk briskly / boost", KeyCode::ShiftLeft, Some(KeyCode::ShiftRight)),
    (Action::Down, "down", "Crouch / drone down", KeyCode::ControlLeft, Some(KeyCode::KeyC)),
    (Action::Up, "up", "Drone up / brake", KeyCode::Space, None),
    (Action::Interact, "interact", "Use / interact", KeyCode::KeyE, None),
    (Action::Computer, "computer", "ATC computer", KeyCode::Tab, None),
    (Action::Drone, "drone", "Camera drone", KeyCode::KeyB, None),
    (Action::Cover, "cover", "Ask for cover / return", KeyCode::KeyH, None),
    (Action::StopTracking, "untrack", "Stop tracking", KeyCode::KeyX, None),
    (Action::Flashlight, "flashlight", "Flashlight", KeyCode::KeyF, None),
    (Action::DropItem, "drop", "Drop item", KeyCode::KeyG, None),
    (Action::Radio, "radio", "Handheld radio", KeyCode::KeyR, None),
    (Action::Mute, "mute", "Mute audio", KeyCode::KeyM, None),
    (Action::PerfOverlay, "perf", "Performance overlay", KeyCode::F3, None),
    (Action::Fullscreen, "fullscreen", "Fullscreen", KeyCode::F11, None),
];

/// Keys that can never be bound (they keep their fixed meaning).
pub fn reserved(k: KeyCode) -> bool {
    matches!(
        k,
        KeyCode::Escape | KeyCode::Enter | KeyCode::NumpadEnter | KeyCode::AltLeft | KeyCode::AltRight | KeyCode::Digit1 | KeyCode::Digit2 | KeyCode::Digit3 | KeyCode::Digit4 | KeyCode::Digit5 | KeyCode::SuperLeft | KeyCode::SuperRight
    )
}

#[derive(Debug, Clone, PartialEq)]
pub struct Keymap {
    binds: Vec<[Option<KeyCode>; 2]>,
    /// the menu is waiting for a key press for (action index, slot)
    pub listening: Option<(usize, usize)>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self { binds: ACTIONS.iter().map(|(_, _, _, a, b)| [Some(*a), *b]).collect(), listening: None }
    }
}

fn idx(a: Action) -> usize {
    ACTIONS.iter().position(|(x, ..)| *x == a).unwrap_or(0)
}

impl Keymap {
    pub fn keys(&self, a: Action) -> [Option<KeyCode>; 2] {
        self.binds[idx(a)]
    }
    pub fn slot(&self, i: usize, slot: usize) -> Option<KeyCode> {
        self.binds.get(i).and_then(|b| b[slot.min(1)])
    }
    /// The action a freshly pressed key triggers, if any.
    pub fn action_for(&self, k: KeyCode) -> Option<Action> {
        ACTIONS.iter().zip(&self.binds).find(|(_, b)| b.contains(&Some(k))).map(|((a, ..), _)| *a)
    }
    pub fn is(&self, a: Action, k: KeyCode) -> bool {
        self.binds[idx(a)].contains(&Some(k))
    }
    /// Is any key bound to `a` held?
    pub fn held(&self, a: Action, down: &std::collections::HashSet<KeyCode>) -> bool {
        self.binds[idx(a)].iter().flatten().any(|k| down.contains(k))
    }
    /// Bind `k` to (action index, slot); the key is taken away from any other slot first. Reserved keys are refused.
    pub fn bind(&mut self, i: usize, slot: usize, k: KeyCode) -> bool {
        if reserved(k) || i >= self.binds.len() {
            return false;
        }
        for b in self.binds.iter_mut() {
            for s in b.iter_mut() {
                if *s == Some(k) {
                    *s = None;
                }
            }
        }
        self.binds[i][slot.min(1)] = Some(k);
        true
    }
    pub fn clear(&mut self, i: usize, slot: usize) {
        if let Some(b) = self.binds.get_mut(i) {
            b[slot.min(1)] = None;
        }
    }
    /// Short name for the HUD / menus ("W", "Shift", "F3").
    pub fn label(&self, a: Action) -> String {
        self.binds[idx(a)].iter().flatten().next().map(|k| key_label(*k)).unwrap_or_else(|| "unbound".to_string())
    }
    /// `settings.cfg` lines for every action.
    pub fn to_cfg(&self) -> String {
        let mut out = String::new();
        for ((_, name, ..), b) in ACTIONS.iter().zip(&self.binds) {
            let v: Vec<&str> = b.iter().map(|k| k.map(key_name).unwrap_or("")).collect();
            out.push_str(&format!("key_{}={}\n", name, v.join(",")));
        }
        out
    }
    /// Read one `key_<action>` line; returns false if the line is not a key binding.
    pub fn read_cfg(&mut self, k: &str, v: &str) -> bool {
        let Some(name) = k.strip_prefix("key_") else { return false };
        let Some(i) = ACTIONS.iter().position(|(_, n, ..)| *n == name) else { return true };
        let mut it = v.split(',');
        for slot in 0..2 {
            let kn = it.next().unwrap_or("").trim();
            self.binds[i][slot] = key_from_name(kn).filter(|k| !reserved(*k));
        }
        true
    }
}

/// Stable names used in `settings.cfg` (and in menus via `key_label`).
const KEY_NAMES: &[(KeyCode, &str, &str)] = &[
    (KeyCode::KeyA, "A", "A"), (KeyCode::KeyB, "B", "B"), (KeyCode::KeyC, "C", "C"), (KeyCode::KeyD, "D", "D"),
    (KeyCode::KeyE, "E", "E"), (KeyCode::KeyF, "F", "F"), (KeyCode::KeyG, "G", "G"), (KeyCode::KeyH, "H", "H"),
    (KeyCode::KeyI, "I", "I"), (KeyCode::KeyJ, "J", "J"), (KeyCode::KeyK, "K", "K"), (KeyCode::KeyL, "L", "L"),
    (KeyCode::KeyM, "M", "M"), (KeyCode::KeyN, "N", "N"), (KeyCode::KeyO, "O", "O"), (KeyCode::KeyP, "P", "P"),
    (KeyCode::KeyQ, "Q", "Q"), (KeyCode::KeyR, "R", "R"), (KeyCode::KeyS, "S", "S"), (KeyCode::KeyT, "T", "T"),
    (KeyCode::KeyU, "U", "U"), (KeyCode::KeyV, "V", "V"), (KeyCode::KeyW, "W", "W"), (KeyCode::KeyX, "X", "X"),
    (KeyCode::KeyY, "Y", "Y"), (KeyCode::KeyZ, "Z", "Z"),
    (KeyCode::Digit0, "Digit0", "0"), (KeyCode::Digit6, "Digit6", "6"), (KeyCode::Digit7, "Digit7", "7"),
    (KeyCode::Digit8, "Digit8", "8"), (KeyCode::Digit9, "Digit9", "9"),
    (KeyCode::F1, "F1", "F1"), (KeyCode::F2, "F2", "F2"), (KeyCode::F3, "F3", "F3"), (KeyCode::F4, "F4", "F4"),
    (KeyCode::F5, "F5", "F5"), (KeyCode::F6, "F6", "F6"), (KeyCode::F7, "F7", "F7"), (KeyCode::F8, "F8", "F8"),
    (KeyCode::F9, "F9", "F9"), (KeyCode::F10, "F10", "F10"), (KeyCode::F11, "F11", "F11"), (KeyCode::F12, "F12", "F12"),
    (KeyCode::ArrowUp, "ArrowUp", "Up"), (KeyCode::ArrowDown, "ArrowDown", "Down"), (KeyCode::ArrowLeft, "ArrowLeft", "Left"),
    (KeyCode::ArrowRight, "ArrowRight", "Right"),
    (KeyCode::Space, "Space", "Space"), (KeyCode::Tab, "Tab", "Tab"), (KeyCode::Backspace, "Backspace", "Backspace"),
    (KeyCode::ShiftLeft, "ShiftLeft", "Shift"), (KeyCode::ShiftRight, "ShiftRight", "R-Shift"),
    (KeyCode::ControlLeft, "ControlLeft", "Ctrl"), (KeyCode::ControlRight, "ControlRight", "R-Ctrl"),
    (KeyCode::CapsLock, "CapsLock", "Caps"), (KeyCode::Insert, "Insert", "Ins"), (KeyCode::Delete, "Delete", "Del"),
    (KeyCode::Home, "Home", "Home"), (KeyCode::End, "End", "End"), (KeyCode::PageUp, "PageUp", "PgUp"),
    (KeyCode::PageDown, "PageDown", "PgDn"), (KeyCode::Backquote, "Backquote", "`"), (KeyCode::Minus, "Minus", "-"),
    (KeyCode::Equal, "Equal", "="), (KeyCode::BracketLeft, "BracketLeft", "["), (KeyCode::BracketRight, "BracketRight", "]"),
    (KeyCode::Backslash, "Backslash", "\\"), (KeyCode::Semicolon, "Semicolon", ";"), (KeyCode::Quote, "Quote", "'"),
    (KeyCode::Comma, "Comma", ","), (KeyCode::Period, "Period", "."), (KeyCode::Slash, "Slash", "/"),
    (KeyCode::Numpad0, "Numpad0", "Num0"), (KeyCode::Numpad1, "Numpad1", "Num1"), (KeyCode::Numpad2, "Numpad2", "Num2"),
    (KeyCode::Numpad3, "Numpad3", "Num3"), (KeyCode::Numpad4, "Numpad4", "Num4"), (KeyCode::Numpad5, "Numpad5", "Num5"),
    (KeyCode::Numpad6, "Numpad6", "Num6"), (KeyCode::Numpad7, "Numpad7", "Num7"), (KeyCode::Numpad8, "Numpad8", "Num8"),
    (KeyCode::Numpad9, "Numpad9", "Num9"),
];

pub fn key_name(k: KeyCode) -> &'static str {
    KEY_NAMES.iter().find(|(c, ..)| *c == k).map(|(_, n, _)| *n).unwrap_or("")
}

pub fn key_from_name(n: &str) -> Option<KeyCode> {
    KEY_NAMES.iter().find(|(_, name, _)| *name == n).map(|(c, ..)| *c)
}

pub fn key_label(k: KeyCode) -> String {
    KEY_NAMES.iter().find(|(c, ..)| *c == k).map(|(_, _, l)| l.to_string()).unwrap_or_else(|| format!("{k:?}"))
}

/// Can this key be offered for binding at all (has a stable settings name and is not reserved)?
pub fn bindable(k: KeyCode) -> bool {
    !reserved(k) && !key_name(k).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_classic_layout() {
        let m = Keymap::default();
        assert_eq!(m.action_for(KeyCode::KeyW), Some(Action::Forward));
        assert_eq!(m.action_for(KeyCode::ArrowUp), Some(Action::Forward));
        assert_eq!(m.action_for(KeyCode::Tab), Some(Action::Computer));
        assert_eq!(m.action_for(KeyCode::Escape), None);
        // every default key has a settings name
        for (_, _, _, a, b) in ACTIONS {
            assert!(bindable(*a));
            if let Some(b) = b {
                assert!(bindable(*b));
            }
        }
    }

    #[test]
    fn rebinding_moves_the_key_and_survives_settings() {
        let mut m = Keymap::default();
        let fwd = ACTIONS.iter().position(|a| a.0 == Action::Forward).unwrap();
        let drone = ACTIONS.iter().position(|a| a.0 == Action::Drone).unwrap();
        // binding B to forward takes it away from the drone
        assert!(m.bind(fwd, 0, KeyCode::KeyB));
        assert!(m.is(Action::Forward, KeyCode::KeyB));
        assert_eq!(m.slot(drone, 0), None);
        assert!(!m.bind(fwd, 0, KeyCode::Escape), "Esc stays reserved");

        let cfg = m.to_cfg();
        let mut back = Keymap::default();
        for line in cfg.lines() {
            let (k, v) = line.split_once('=').unwrap();
            assert!(back.read_cfg(k, v));
        }
        assert_eq!(back, m);
        assert!(!back.read_cfg("difficulty", "0.4"));
    }
}
