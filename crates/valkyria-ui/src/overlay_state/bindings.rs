use super::{KeybindSlot as Slot, ModId, OverlayKeybinds, OverlayRuntime, pretty_key_name};

#[derive(Clone, Debug)]
pub struct BindConflict {
    pub slot: Slot,
    pub key: String,
    pub other: Option<Slot>,
    pub label: String,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum BindResolution {
    Cancel,
    Swap,
    Replace,
    Share,
}

pub fn modifier(key: &str) -> Option<&'static str> {
    match key {
        "ControlLeft" | "ControlRight" => Some("Ctrl"),
        "ShiftLeft" | "ShiftRight" => Some("Shift"),
        "AltLeft" | "AltRight" => Some("Alt"),
        _ => None,
    }
}

pub fn input_chord(key: &str, held: &[String]) -> String {
    if modifier(key).is_some() {
        return key.to_owned();
    }
    let mut name = String::new();
    for m in ["Ctrl", "Alt", "Shift"] {
        if held.iter().any(|k| modifier(k) == Some(m)) {
            name.push_str(m);
            name.push('+');
        }
    }
    name.push_str(key);
    name
}

impl OverlayKeybinds {
    pub fn get(&self, slot: Slot) -> &str {
        match slot {
            Slot::OpenMenu => &self.open_menu,
            Slot::ToggleSprint => &self.toggle_sprint,
            Slot::Zoom => &self.zoom,
            Slot::Freelook => &self.freelook,
            Slot::LookBack => &self.look_back,
            Slot::ThirdPerson => &self.third_person,
            Slot::SwapShoulder => &self.swap_shoulder,
            Slot::MediaPause => &self.media_pause,
            Slot::MediaPrev => &self.media_prev,
            Slot::MediaNext => &self.media_next,
            Slot::MediaHide => &self.media_hide,
            Slot::ModToggle(id) => self.mod_toggles.get(&id).map_or("", String::as_str),
        }
    }
    fn put(&mut self, slot: Slot, key: String) {
        let dst = match slot {
            Slot::OpenMenu => &mut self.open_menu,
            Slot::ToggleSprint => &mut self.toggle_sprint,
            Slot::Zoom => &mut self.zoom,
            Slot::Freelook => &mut self.freelook,
            Slot::LookBack => &mut self.look_back,
            Slot::ThirdPerson => &mut self.third_person,
            Slot::SwapShoulder => &mut self.swap_shoulder,
            Slot::MediaPause => &mut self.media_pause,
            Slot::MediaPrev => &mut self.media_prev,
            Slot::MediaNext => &mut self.media_next,
            Slot::MediaHide => &mut self.media_hide,
            Slot::ModToggle(id) => {
                if key.is_empty() {
                    self.mod_toggles.remove(&id);
                } else {
                    self.mod_toggles.insert(id, key);
                }
                return;
            }
        };
        *dst = key;
    }
}

impl OverlayRuntime {
    /// Run once after loading both vanilla controls and the overlay store.
    pub fn suggest_camera_key(&mut self) {
        if self.store.keybinds.camera_initialized {
            return;
        }
        let key = Slot::LookBack.default_key();
        let global = &self.store.keybinds;
        let taken = Slot::ALL
            .into_iter()
            .any(|slot| global.get(slot).eq_ignore_ascii_case(key))
            || global
                .mod_toggles
                .values()
                .any(|k| k.eq_ignore_ascii_case(key))
            || self.game_keys.contains_key(key);
        if !taken && global.look_back.is_empty() {
            self.store.keybinds.look_back = key.into();
        }
        self.store.keybinds.camera_initialized = true;
    }
    pub fn keybind_value(&self, slot: Slot) -> &str {
        self.store.bindings().get(slot)
    }
    fn slots(&self) -> impl Iterator<Item = Slot> + '_ {
        Slot::ALL
            .into_iter()
            .chain(
                self.store
                    .bindings()
                    .mod_toggles
                    .keys()
                    .copied()
                    .map(Slot::ModToggle),
            )
            .filter(|s| self.available_binding(*s))
    }
    // A named combination wins over an unmodified binding. Unrelated held
    // movement modifiers (e.g. Control during a sprint) do not block plain V.
    pub fn action_for(&self, key: &str, held: &[String]) -> Option<Slot> {
        if key.is_empty() {
            return None;
        }
        let mut best = None;
        let mut best_len = 0;
        for slot in self.slots() {
            let code = self.keybind_value(slot);
            if code.is_empty() {
                continue;
            }
            let mut pieces = code.rsplit('+');
            if !pieces.next().is_some_and(|k| k.eq_ignore_ascii_case(key)) {
                continue;
            }
            let count = pieces.clone().count() + 1;
            if count > best_len && pieces.all(|m| held.iter().any(|k| modifier(k) == Some(m))) {
                best = Some(slot);
                best_len = count;
            }
        }
        best
    }
    pub fn held(&self, slot: Slot, held: &[String]) -> bool {
        let key = self.keybind_value(slot).rsplit('+').next().unwrap_or("");
        !key.is_empty()
            && held.iter().any(|k| k.eq_ignore_ascii_case(key))
            && self.action_for(key, held) == Some(slot)
    }
    pub fn set_keybind_value(&mut self, slot: Slot, key: String, now: f64) -> bool {
        self.bind_conflict = None;
        if slot == Slot::OpenMenu && key.is_empty() {
            self.push_toast("Choose a menu shortcut first", now);
            return false;
        }
        if !key.is_empty() && !self.keybind_value(slot).eq_ignore_ascii_case(&key) {
            let other = self
                .slots()
                .find(|&s| s != slot && self.keybind_value(s).eq_ignore_ascii_case(&key));
            let label = other.map(|s| s.label().to_owned()).or_else(|| {
                if slot == Slot::ToggleSprint && key == "ControlLeft" {
                    None
                } else {
                    self.game_keys.get(&key).cloned()
                }
            });
            if let Some(label) = label {
                self.bind_conflict = Some(BindConflict {
                    slot,
                    key,
                    other,
                    label,
                });
                self.invalidate();
                return false;
            }
        }
        self.store.bindings_mut().put(slot, key);
        self.mark_changed(now);
        true
    }
    pub fn resolve_binding(&mut self, choice: BindResolution, now: f64) {
        let Some(pending) = self.bind_conflict.take() else {
            return;
        };
        self.invalidate();
        let BindConflict {
            slot, key, other, ..
        } = pending;
        let previous = self.keybind_value(slot).to_owned();
        if choice == BindResolution::Cancel {
            return;
        }
        match (other, choice) {
            (Some(old), BindResolution::Swap) if !previous.is_empty() => {
                if self.keybind_value(old) != key {
                    return;
                }
                self.store.bindings_mut().put(old, previous)
            }
            (Some(old), BindResolution::Replace) if old != Slot::OpenMenu => {
                if self.keybind_value(old) != key {
                    return;
                }
                self.store.bindings_mut().put(old, String::new())
            }
            (None, BindResolution::Share) => {}
            _ => return,
        }
        self.store.bindings_mut().put(slot, key.clone());
        self.mark_changed(now);
        self.push_toast(format!("{} · {}", slot.label(), pretty_key_name(&key)), now);
    }
    fn toggle_for_key(&self, key: &str) -> Option<ModId> {
        self.store
            .bindings()
            .mod_toggles
            .iter()
            .find_map(|(&id, bound)| {
                (self.library().includes(id) && !key.is_empty() && key.eq_ignore_ascii_case(bound))
                    .then_some(id)
            })
    }
    pub fn trigger_toggle(&mut self, id: ModId, host: &str, now: f64) {
        if !self.is_open() && self.capturing_keybind.is_none() {
            self.toggle_mod(id, host, now);
        }
    }
    pub fn handle_mod_shortcut(&mut self, key: &str, host: &str, now: f64) {
        if !self.is_open()
            && self.capturing_keybind.is_none()
            && let Some(id) = self.toggle_for_key(key)
        {
            self.toggle_mod(id, host, now);
        }
    }
    pub fn change_binding_scope(&mut self, now: f64) {
        if self.store.profile().local_keys.is_none() {
            let global = self.store.keybinds.clone();
            self.store.profile_mut().local_keys = Some(global);
        }
        let profile = self.store.profile_mut();
        profile.profile_keys = !profile.profile_keys;
        self.capturing_keybind = None;
        self.mark_changed(now)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seed_v_once_and_preserve_existing_bindings() {
        let mut rt = OverlayRuntime::default();
        rt.suggest_camera_key();
        assert_eq!(rt.keybind_value(Slot::LookBack), "KeyV");
        assert!(rt.set_keybind_value(Slot::LookBack, String::new(), 0.));
        rt.suggest_camera_key();
        assert!(rt.keybind_value(Slot::LookBack).is_empty());
        let mut rt = OverlayRuntime::default();
        rt.game_keys.insert("KeyV".into(), "Example".into());
        rt.suggest_camera_key();
        assert!(rt.keybind_value(Slot::LookBack).is_empty());
        assert!(!rt.set_keybind_value(Slot::LookBack, "KeyV".into(), 0.));
        assert!(rt.bind_conflict.as_ref().unwrap().other.is_none());
        rt.resolve_binding(BindResolution::Share, 0.);
        assert_eq!(rt.keybind_value(Slot::LookBack), "KeyV");
    }
    #[test]
    fn chord_priority_and_private_profile_overrides() {
        let mut rt = OverlayRuntime::default();
        rt.suggest_camera_key();
        rt.change_binding_scope(0.);
        let held = ["Mouse4".into(), "ShiftLeft".into(), "ControlRight".into()];
        let chord = input_chord("Mouse4", &held);
        assert_eq!(chord, "Ctrl+Shift+Mouse4");
        assert!(rt.set_keybind_value(Slot::LookBack, "Mouse4".into(), 0.));
        assert!(rt.set_keybind_value(Slot::MediaNext, chord, 0.));
        assert!(rt.held(Slot::MediaNext, &held));
        assert!(!rt.held(Slot::LookBack, &held));
        assert!(rt.held(Slot::LookBack, &held[..2]));
        rt.change_binding_scope(0.);
        assert_eq!(rt.keybind_value(Slot::LookBack), "KeyV");
        assert!(rt.keybind_value(Slot::MediaNext).is_empty());
        rt.change_binding_scope(0.);
        assert!(rt.held(Slot::MediaNext, &held));
    }
    #[test]
    fn swapping_or_replacing_never_drops_menu_key() {
        let mut rt = OverlayRuntime::default();
        rt.suggest_camera_key();
        assert!(rt.set_keybind_value(Slot::MediaPause, "Mouse5".into(), 0.));
        assert!(!rt.set_keybind_value(Slot::LookBack, "Mouse5".into(), 0.));
        rt.resolve_binding(BindResolution::Swap, 0.);
        assert_eq!(rt.keybind_value(Slot::MediaPause), "KeyV");
        assert_eq!(rt.keybind_value(Slot::LookBack), "Mouse5");
        assert!(!rt.set_keybind_value(Slot::LookBack, "KeyV".into(), 0.));
        rt.resolve_binding(BindResolution::Replace, 0.);
        assert!(rt.keybind_value(Slot::MediaPause).is_empty());
        let menu = rt.keybind_value(Slot::OpenMenu).to_owned();
        assert!(!rt.set_keybind_value(Slot::LookBack, menu.clone(), 0.));
        rt.resolve_binding(BindResolution::Replace, 0.);
        assert_eq!(rt.keybind_value(Slot::OpenMenu), menu);
        assert_eq!(rt.keybind_value(Slot::LookBack), "KeyV");
    }
}
