//! Shared geometry and timing for the overlay. Values are in logical pixels.
use crate::overlay_state::OverlayPrefs;

pub(super) const PANEL: f32 = 14.;
pub(super) const CONTROL: f32 = 9.;
pub(super) const TITLE: f32 = 30.;
pub(super) const SECTION: f32 = 20.;
pub(super) const MOD_NAME: f32 = 18.;
pub(super) const NAV_LABEL: f32 = 16.;
pub(super) const LABEL: f32 = 16.;
pub(super) const CAPTION: f32 = 13.5;
pub(super) const PRESS_SECONDS: f32 = 0.18;
pub(super) const BLOOM_SECONDS: f32 = 0.52;
pub(super) const SWITCH_ASPECT: f32 = 1.85;
pub(super) const SWITCH: f32 = 20.;
pub(super) const SLIDE: f64 = 0.23;
pub(super) const OMEGA: f32 = 20.;
pub(super) const SWITCH_OMEGA: f32 = 32.;

#[derive(Clone, Copy, Default)]
pub(super) struct Metrics {
    corners: i8,
    catalog: bool,
    density: i8,
}

impl From<&OverlayPrefs> for Metrics {
    fn from(p: &OverlayPrefs) -> Self {
        Self {
            corners: p.menu_corners.clamp(-1, 1),
            catalog: p.catalog_layout(),
            density: p.menu_density.clamp(-1, 1),
        }
    }
}

impl Metrics {
    pub(super) fn radius(self, base: f32) -> f32 {
        base * match self.corners {
            -1 => 0.32,
            1 => 1.32,
            // Classic uses a 12 px window, 10 px cards and 6 px controls at 1x.
            _ if self.catalog => 2. / 3.,
            _ => 1.,
        }
    }

    pub(super) fn row(self, base: f32) -> f32 {
        (base + self.density as f32 * 5.).max(36.)
    }


}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_state::MenuStyle;

    #[test]
    fn classic_catalog_corners_keep_the_other_presets_and_layouts_intact() {
        let mut prefs = OverlayPrefs::default();
        prefs.menu_style = MenuStyle::Modern;
        prefs.native_menu = false;
        prefs.tabbed_menu = false;
        for (setting, scale) in [(-1, 0.32), (0, 2. / 3.), (1, 1.32)] {
            prefs.menu_corners = setting;
            let metrics = Metrics::from(&prefs);
            for base in [18., 15., CONTROL] {
                assert_eq!(metrics.radius(base), base * scale);
            }
        }
        prefs.menu_corners = 0;
        prefs.native_menu = true;
        assert_eq!(Metrics::from(&prefs).radius(18.), 18.);
    }
}
