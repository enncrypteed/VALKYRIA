//! Skin Customization (`GuiCustomizeSkin.java` + `EnumPlayerModelParts.java`)

use super::{OPTION_BUTTON_WIDTH, SKIN_ALL_PARTS_MASK, SKIN_MODEL_PART_COUNT};
use crate::components::point_in_rect;
use crate::components::buttons::on_off_label;
use crate::components::text::push_centered_title_screen;
use crate::settings_screens::grid::{self, Control};
use crate::i18n_bridge::tr;
use crate::screens::{BUTTON_HEIGHT, BUTTON_WIDTH, ScreenDrawBatches, mouse_to_gui};
use crate::vanilla_hud::ScaledResolution;

/// All 7 vanilla 1.8.9 player skin model parts (`EnumPlayerModelParts`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SkinModelPart {
    Cape = 0,
    Jacket = 1,
    LeftSleeve = 2,
    RightSleeve = 3,
    LeftPantsLeg = 4,
    RightPantsLeg = 5,
    Hat = 6,
}

impl SkinModelPart {
    /// Alias matching [`crate::extra_menus::SkinPart`]`::LeftPants`.
    #[allow(non_upper_case_globals)]
    pub const LeftPants: Self = Self::LeftPantsLeg;

    /// Alias matching [`crate::extra_menus::SkinPart`]`::RightPants`.
    #[allow(non_upper_case_globals)]
    pub const RightPants: Self = Self::RightPantsLeg;

    /// Canonical `EnumPlayerModelParts.values()` array.
    pub const ALL: [Self; SKIN_MODEL_PART_COUNT] = [
        Self::Cape,
        Self::Jacket,
        Self::LeftSleeve,
        Self::RightSleeve,
        Self::LeftPantsLeg,
        Self::RightPantsLeg,
        Self::Hat,
    ];

    /// Numeric part ID (`0..=6`).
    #[inline]
    pub const fn part_id(self) -> u8 {
        self as u8
    }

    /// Protocol / `C15PacketClientSettings` bitmask (`1 << part_id`).
    #[inline]
    pub const fn part_mask(self) -> u8 {
        1u8 << (self as u8)
    }

    /// Alias for [`Self::part_mask`] matching `C15 ClientSettings` `displayed_skin_parts`.
    #[inline]
    pub const fn bitmask(self) -> u8 {
        self.part_mask()
    }

    /// Exact vanilla 1.8.9 `en_US.lang` translation key (`options.modelPart.*`).
    #[inline]
    pub const fn lang_key(self) -> &'static str {
        match self {
            Self::Cape => "options.modelPart.cape",
            Self::Jacket => "options.modelPart.jacket",
            Self::LeftSleeve => "options.modelPart.left_sleeve",
            Self::RightSleeve => "options.modelPart.right_sleeve",
            Self::LeftPantsLeg => "options.modelPart.left_pants_leg",
            Self::RightPantsLeg => "options.modelPart.right_pants_leg",
            Self::Hat => "options.modelPart.hat",
        }
    }

    /// Exact vanilla 1.8.9 `en_US.lang` display label (`options.modelPart.*`).
    #[inline]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Cape => "Cape",
            Self::Jacket => "Jacket",
            Self::LeftSleeve => "Left Sleeve",
            Self::RightSleeve => "Right Sleeve",
            Self::LeftPantsLeg => "Left Pants Leg",
            Self::RightPantsLeg => "Right Pants Leg",
            Self::Hat => "Hat",
        }
    }
}

/// Enabled-part bitmask state for the vanilla 1.8.9 Skin Customization screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SkinCustomizationValues {
    /// Bitmask of enabled `SkinModelPart` layers (vanilla default: all 7 ON = `0x7F`).
    pub enabled_mask: u8,
}

impl Default for SkinCustomizationValues {
    fn default() -> Self {
        Self {
            enabled_mask: SKIN_ALL_PARTS_MASK,
        }
    }
}

/// Interactive action returned by [`skin_customization_click_at`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkinCustomizationAction {
    TogglePart(SkinModelPart, bool),
    Done,
}

impl SkinCustomizationValues {
    /// Creates a [`SkinCustomizationValues`] from a `C15PacketClientSettings` skin bitmask.
    #[inline]
    pub const fn from_bitmask(mask: u8) -> Self {
        Self {
            enabled_mask: mask & SKIN_ALL_PARTS_MASK,
        }
    }

    /// Returns the 7-bit skin parts bitmask (`0x00..=0x7F`).
    #[inline]
    pub const fn bitmask(self) -> u8 {
        self.enabled_mask & SKIN_ALL_PARTS_MASK
    }

    /// Returns `true` if `part` is currently enabled.
    #[inline]
    pub const fn is_enabled(self, part: SkinModelPart) -> bool {
        (self.enabled_mask & part.part_mask()) != 0
    }

    /// Sets `part` enabled/disabled.
    #[inline]
    pub fn set_enabled(&mut self, part: SkinModelPart, enabled: bool) {
        if enabled {
            self.enabled_mask |= part.part_mask();
        } else {
            self.enabled_mask &= !part.part_mask();
        }
        self.enabled_mask &= SKIN_ALL_PARTS_MASK;
    }

    /// Applies a [`SkinCustomizationAction`] directly to `self`. Returns `true` when `Done`.
    pub fn apply(&mut self, action: SkinCustomizationAction) -> bool {
        match action {
            SkinCustomizationAction::TogglePart(part, enabled) => {
                self.set_enabled(part, enabled);
                false
            }
            SkinCustomizationAction::Done => true,
        }
    }
}

/// Returns `(x, y, width, height)` in scaled GUI pixels for a Skin Customization part button
/// (`GuiCustomizeSkin.java:19-23`).
#[inline]
pub const fn skin_part_button_rect(
    res: ScaledResolution,
    part: SkinModelPart,
) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let base_y = (res.scaled_height as i32) / 6;
    let idx = part as i32;
    let x = gui_width / 2 - 155 + (idx % 2) * 160;
    let y = base_y + 24 * (idx / 2);
    (x, y, OPTION_BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Returns `(x, y, width, height)` for the Skin Customization `"Done"` button
/// (`GuiCustomizeSkin.java:25-29`: 7 parts -> rounds up to row 4 -> `sh / 6 + 96`).
#[inline]
pub const fn skin_done_button_rect(res: ScaledResolution) -> (i32, i32, i32, i32) {
    let gui_width = res.scaled_width as i32;
    let gui_height = res.scaled_height as i32;
    let rows = (SKIN_MODEL_PART_COUNT as i32 + 1) / 2;
    (gui_width / 2 - BUTTON_WIDTH / 2, gui_height / 6 + 24 * rows, BUTTON_WIDTH, BUTTON_HEIGHT)
}

/// Formats a localized Skin Customization part button label (`"{Part}: ON"` / `"{Part}: OFF"`).
pub fn format_skin_part_label(part: SkinModelPart, enabled: bool) -> String {
    let prefix = tr(part.lang_key(), part.label());
    on_off_label(&prefix, enabled)
}

/// Hit-tests the Skin Customization screen at display pixel `(mouse_x_px, mouse_y_px)`.
pub fn skin_customization_click_at(
    res: ScaledResolution,
    vals: &SkinCustomizationValues,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> Option<SkinCustomizationAction> {
    let (mouse_gui_x, mouse_gui_y) = mouse_to_gui(res, mouse_x_px, mouse_y_px)?;

    for part in SkinModelPart::ALL {
        let (bx, by, bw, bh) = skin_part_button_rect(res, part);
        if point_in_rect(mouse_gui_x, mouse_gui_y, bx, by, bw, bh) {
            return Some(SkinCustomizationAction::TogglePart(
                part,
                !vals.is_enabled(part),
            ));
        }
    }

    let (dx, dy, dw, dh) = skin_done_button_rect(res);
    if point_in_rect(mouse_gui_x, mouse_gui_y, dx, dy, dw, dh) {
        return Some(SkinCustomizationAction::Done);
    }

    None
}

/// Builds `GuiCustomizeSkin` draw batches.
pub fn build_skin_customization_screen(
    res: ScaledResolution,
    vals: &SkinCustomizationValues,
    mouse_x_px: f32,
    mouse_y_px: f32,
) -> ScreenDrawBatches {
    grid::draw(
        res,
        [mouse_x_px, mouse_y_px],
        skin_done_button_rect(res),
        || SkinModelPart::ALL.map(|part| {
            let label = format_skin_part_label(part, vals.is_enabled(part));
            Control::new(skin_part_button_rect(res, part), label)
        }),
        |out, _| {
            let title = tr("options.skinCustomisation.title", "Skin Customization");
            push_centered_title_screen(out, res.scaled_width as i32, 20, &title, res.scale_factor as f32);
        },
    )
}
