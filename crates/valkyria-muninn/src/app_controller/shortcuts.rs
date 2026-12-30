//! Transient input state never enters a saved profile.
use valkyria_render::FrameInput;
use valkyria_ui::{
    details::Field as F,
    overlay_state::{KeybindSlot as K, ModId, OverlayRuntime},
};

#[derive(Default, Debug)]
struct Press {
    down: bool,
    latched: bool,
    since: f64,
    wait_release: bool,
    was_latched: bool,
}
impl Press {
    fn tick(
        &mut self,
        down: bool,
        pressed: bool,
        mode: i16,
        threshold: i16,
        now: f64,
        allowed: bool,
    ) -> bool {
        if !allowed || self.wait_release {
            *self = Self {
                wait_release: down,
                ..Default::default()
            };
            return false;
        }
        let start = (!self.down && down) || pressed;
        if start {
            self.since = now;
            self.was_latched = self.latched;
            if mode == 1 {
                self.latched = !self.latched
            }
        }
        if mode == 2 && !down && (self.down || pressed) {
            self.latched =
                !self.was_latched && (now - self.since).max(0.) * 1000. < threshold as f64;
        }
        self.down = down;
        match mode {
            1 => self.latched,
            2 => {
                if down {
                    true
                } else {
                    self.latched
                }
            }
            _ => down,
        }
    }
}
#[derive(Default, Debug)]
pub(crate) struct Shortcuts {
    zoom: Press,
    free: Press,
    back: Press,
    third: Press,
    pub zooming: bool,
    pub orbit: bool,
    pub mirror: bool,
    pub perspective: Option<u8>,
    pub distance: f64,
    pub fov: Option<f32>,
    previous: Option<u8>,
    blend: f32,
}
impl Shortcuts {
    pub fn tick(
        &mut self,
        rt: &OverlayRuntime,
        input: &FrameInput,
        pressed: Option<K>,
        allowed: bool,
        now: f64,
        dt: f32,
        host: &str,
    ) {
        let enabled = allowed && !input.focus_lost && !input.is_key_held("F3");
        let p = rt.store.profile();
        let held = |slot| rt.held(slot, &input.held_key_names);
        let read = |button: &mut Press, slot, id, mode, ok| {
            let cfg = p.get(id);
            button.tick(
                held(slot),
                pressed == Some(slot),
                cfg.val(mode),
                cfg.val(F::TapThreshold),
                now,
                enabled && ok && rt.is_mod_active(id, host),
            )
        };
        self.zooming = read(&mut self.zoom, K::Zoom, ModId::Zoom, F::ZoomMode, true);
        self.orbit = read(
            &mut self.free,
            K::Freelook,
            ModId::Freelook,
            F::FreelookMode,
            !input.cycle_camera_pressed,
        );
        if !rt.is_mod_active(ModId::CameraTweaks, host) {
            self.mirror = false
        } else if enabled && pressed == Some(K::SwapShoulder) {
            self.mirror = !self.mirror
        }
        let view_ok = enabled
            && !self.orbit
            && !input.cycle_camera_pressed
            && rt.is_mod_active(ModId::LookBack, host);
        let back = read(
            &mut self.back,
            K::LookBack,
            ModId::LookBack,
            F::LookMode,
            view_ok && pressed != Some(K::ThirdPerson),
        );
        let chase = read(
            &mut self.third,
            K::ThirdPerson,
            ModId::LookBack,
            F::ThirdMode,
            view_ok && pressed != Some(K::LookBack),
        );
        let cfg = p.get(ModId::LookBack);
        let target = if chase {
            Some(1)
        } else if back {
            Some([2, 1, 0][cfg.val(F::LookView) as usize])
        } else {
            None
        };
        let duration = cfg.val(F::LookTransition) as f32 * 0.001;
        if !view_ok || duration == 0. || rt.store.prefs.reduce_motion {
            self.blend = if target.is_some() { 1. } else { 0. };
        } else {
            if target.is_some() && self.previous != target {
                self.blend = 0.
            }
            self.blend = (self.blend + dt / duration * (if target.is_some() { 1. } else { -1. }))
                .clamp(0., 1.);
        }
        if target.is_some() || self.blend <= 0. {
            self.previous = target
        }
        self.perspective = self.previous;
        let smooth = self.blend * self.blend * (3. - 2. * self.blend);
        self.distance = cfg.val(F::LookDistance) as f64 * 0.1 * (0.5 + 0.5 * smooth as f64);
        let fov = cfg.val(F::LookFov);
        self.fov = (self.perspective.is_some() && fov > 29).then_some(fov.max(30) as f32);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hold_toggle_quick_and_focus_loss() {
        let mut p = Press::default();
        for (down, mode, now, want) in [
            (true, 0, 0., true),
            (false, 0, 0.2, false),
            (true, 1, 1., true),
            (false, 1, 1.3, true),
            (true, 1, 2., false),
            (false, 1, 2.1, false),
            (true, 2, 3., true),
            (false, 2, 3.1, true),
            (true, 2, 4., true),
            (false, 2, 4.1, false),
            (true, 2, 5., true),
            (false, 2, 5.5, false),
        ] {
            assert_eq!(p.tick(down, false, mode, 220, now, true), want);
        }
        assert!(!p.tick(true, false, 0, 220, 6., false));
        assert!(!p.tick(true, false, 0, 220, 6.1, true));
        assert!(!p.tick(false, false, 0, 220, 6.2, true));
        assert!(p.tick(true, false, 0, 220, 6.3, true));
    }
    #[test]
    fn f5_cancels_the_temporary_owner() {
        let mut rt = OverlayRuntime::default();
        rt.suggest_camera_key();
        rt.store.profile_mut().get_mut(ModId::LookBack).enabled = true;
        let mut keys = Shortcuts::default();
        let mut input = FrameInput {
            held_key_names: vec!["ControlLeft".into(), "KeyV".into()],
            ..Default::default()
        };
        keys.tick(&rt, &input, Some(K::LookBack), true, 1., 0.016, "");
        assert_eq!(keys.perspective, Some(2));
        input.cycle_camera_pressed = true;
        keys.tick(&rt, &input, None, true, 1.1, 0.016, "");
        assert_eq!(keys.perspective, None);
        input.cycle_camera_pressed = false;
        keys.tick(&rt, &input, None, true, 1.2, 0.016, "");
        assert_eq!(keys.perspective, None);
    }
}
