//! Options used by the HUD widgets and their settings panes.

use super::{BEDWARS_ITEMS, ModId};
use serde::{Deserialize, Serialize};

/// Appearance copied between widgets, independent of placement and content.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudStyle {
    pub bg_color: [u8; 3],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gradient_end: Option<[u8; 3]>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub text_outline: bool,
    pub show_bg: bool,
    pub bg_opacity: u8,
    pub edge_color: [u8; 3],
    pub text_color: [u8; 3],
    #[serde(skip_serializing_if="Option::is_none")]
    pub prefix_color: Option<[u8;3]>,
    #[serde(skip_serializing_if="Option::is_none")]
    pub suffix_color: Option<[u8;3]>,
    pub chroma: bool,
    pub text_shadow: bool,
    pub modern_font: bool,
    /// Legacy bitmap widgets use the active pack. Only explicit Pixel choices
    /// opt out of font replacement when resource packs are switched.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fixed_pixel: bool,
}

impl Default for HudStyle {
    fn default() -> Self {
        Self::default_for(ModId::Fps)
    }
}

impl HudStyle {
    pub(crate) const FONT_NAMES: [&'static str; 3] = ["Pixel", "Inter", "Pack"];

    pub(crate) fn font_index(&self) -> usize {
        if self.modern_font { 1 } else if self.fixed_pixel { 0 } else { 2 }
    }

    pub(crate) fn set_font(&mut self, choice: u8) {
        self.modern_font = choice == 1;
        self.fixed_pixel = choice == 0;
    }

    pub(super) fn default_for(id: ModId) -> Self {
        Self {
            bg_color: [0; 3],
            gradient_end: None,
            text_outline: false,
            show_bg: id != ModId::PlayerPreview,
            bg_opacity: if id == ModId::Hotbar { 65 } else { 42 },
            edge_color: [0; 3],
            text_color: [255; 3],
            prefix_color: None,
            suffix_color: None,
            chroma: false,
            text_shadow: true,
            modern_font: false,
            fixed_pixel: false,
        }
    }
}

/// Content and formatting for the text, clock, coordinates and counter widgets.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct HudOptions {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub caption: String,
    /// None preserves built-in labels and the original CPS caption.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub affixes: Option<[String; 2]>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub brackets: bool,
    pub show_label: bool,
    pub cps_both_buttons: bool,
    pub show_facing: bool,
    pub decimals: u8,
    pub clock_24h: bool,
    pub clock_seconds: bool,
    pub show_status_text: bool,
    pub armor_show_percent: bool,
    pub show_reach: bool,
    pub show_combo: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub counter_items: Vec<i16>,
}

impl Default for HudOptions {
    fn default() -> Self {
        Self::default_for(ModId::Fps)
    }
}

impl HudOptions {
    pub(crate) fn label_parts(&self, id: ModId) -> [&str; 2] {
        if let Some([before, after]) = &self.affixes {
            return [before, after];
        }
        match id {
            ModId::Cps => [if self.caption.is_empty() {"CPS"} else {&self.caption}, ""],
            ModId::Fps => ["FPS", ""],
            ModId::Ping => ["Ping", "ms"],
            ModId::Coordinates => ["XYZ", ""],
            ModId::Speed => ["Speed", ""],
            ModId::SessionTime => ["Session", ""],
            ModId::HealthHud => ["HP", ""],
            ModId::Saturation => ["Saturation", ""],
            ModId::FrameTime => ["Frame", ""],

            _ => ["", ""],
        }
    }

    /// Split only known label boundaries, even when the value repeats the
    /// prefix or suffix. Separator spaces stay on the numeric run.
    pub(crate) fn spans<'a>(&self, id: ModId, line: &'a str) -> [&'a str;3] {
        if !self.show_label && (id.is_readout() || matches!(id,ModId::Fps|ModId::Cps|ModId::Ping)) {
            return if id == ModId::Ping && line.ends_with(" ms") {
                ["",&line[..line.len()-2],"ms"]
            } else {["",line,""]};
        }
        self.split_parts(self.label_parts(id),line)
    }

    pub(crate) fn split_parts<'a>(&self,parts:[&str;2],line:&'a str) -> [&'a str;3] {
        let [before,after]=parts.map(str::trim);
        let start = before.len()+self.brackets as usize;
        let end = line.len().saturating_sub(after.len()+self.brackets as usize);
        match (line.get(..start),line.get(start..end),line.get(end..)) {
            (Some(l),Some(v),Some(r))=>[l,v,r],
            _=>["",line,""],
        }
    }

    pub(crate) fn format_value(&self, id: ModId, value: &str) -> String {
        if !self.show_label && (id.is_readout() || matches!(id, ModId::Fps | ModId::Cps | ModId::Ping)) {
            return if id == ModId::Ping { format!("{value} ms") } else { value.into() };
        }
        self.format_parts(self.label_parts(id),value)
    }

    pub(crate) fn format_parts(&self, parts:[&str;2], value:&str) -> String {
        let [before, after] = parts.map(str::trim);
        let mut line = String::with_capacity(before.len() + after.len() + value.len() + 4);
        if self.brackets { line.push('['); }
        if !before.is_empty() {
            line.push_str(before);
            if !before.ends_with(['[', '(', '<', '#', '$']) { line.push(' '); }
        }
        line.push_str(value);
        if !after.is_empty() {
            if !after.starts_with([']', ')', '>', '%', '°', '!', '?']) { line.push(' '); }
            line.push_str(after);
        }
        if self.brackets { line.push(']'); }
        line
    }

    pub(super) fn default_for(id: ModId) -> Self {
        Self {
            caption: String::new(),
            affixes: None,
            brackets: false,
            show_label: true,
            cps_both_buttons: true,
            show_facing: true,
            decimals: 1,
            clock_24h: true,
            clock_seconds: false,
            show_status_text: true,
            armor_show_percent: true,
            show_reach: true,
            show_combo: true,
            counter_items: if id == ModId::ItemCounter {
                BEDWARS_ITEMS.to_vec()
            } else {
                Vec::new()
            },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeystrokeOptions {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caps: Vec<KeyCap>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<String>,
    pub show_mouse: bool,
    pub show_cps: bool,
    pub show_space: bool,
    pub press_color: [u8; 3],
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyCap {
    pub label: String,
    pub wide: bool,
}

impl KeystrokeOptions {
    pub(crate) fn cap_mut(&mut self, i: usize) -> &mut KeyCap {
        if self.caps.len() <= i { self.caps.resize_with(i+1, KeyCap::default); }
        &mut self.caps[i]
    }

    pub(crate) fn caption<'a>(&'a self, i:usize, fallback: &'a str) -> &'a str {
        self.caps.get(i).map(|cap|cap.label.trim()).filter(|s|!s.is_empty()).unwrap_or(fallback)
    }

    pub(crate) fn wide(&self,i:usize)->bool {
        self.caps.get(i).is_some_and(|cap|cap.wide)
    }

    /// Divide a fixed row by relative widths, keeping the outer bounds stable.
    pub(crate) fn key_span(&self, first:usize, len:usize, index:usize, width:f32, gap:f32) -> (f32,f32) {
        let weight = |i| if self.wide(i) {1.6} else {1.};
        let sum:f32=(first..first+len).map(weight).sum();
        let before:f32=(first..index).map(weight).sum();
        let unit=(width-gap*(len-1) as f32)/sum;
        (before*unit+gap*(index-first) as f32,weight(index)*unit)
    }
}

impl Default for KeystrokeOptions {
    fn default() -> Self {
        Self {
            caps: Vec::new(),
            keys: Vec::new(),
            show_mouse: true,
            show_cps: true,
            show_space: true,
            press_color: [255; 3],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ScoreboardOptions {
    #[serde(rename = "scoreboard_hide_numbers")]
    pub hide_numbers: bool,
    #[serde(rename = "scoreboard_hidden")]
    pub hidden: bool,
}

impl Default for ScoreboardOptions {
    fn default() -> Self {
        Self {
            hide_numbers: true,
            hidden: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ChatOptions {
    pub timestamps: bool,
    pub group_repeats: bool,
}

impl Default for ChatOptions {
    fn default() -> Self {
        Self {
            timestamps: true,
            group_repeats: true,
        }
    }
}

impl super::ModConfig {
    // When the axes label themselves, avoid "XYZ X … Y … Z …".
    // A player's custom prefix and suffix always take precedence.
    pub(crate) fn label_parts(&self, id: ModId) -> [&str; 2] {
        use crate::details::Field;
        if id == ModId::Coordinates && self.hud.affixes.is_none() {
            if self.val(Field::CoordAxes) != 0 {
                return ["", ""];
            }
            if self.val(Field::CoordY) == 0 {
                return ["XZ", ""];
            }
        }
        self.hud.label_parts(id)
    }

    pub(crate) fn spans<'a>(&self, id: ModId, line: &'a str) -> [&'a str; 3] {
        if id == ModId::Coordinates {
            self.hud.split_parts(self.label_parts(id), line)
        } else {
            self.hud.spans(id, line)
        }
    }
}
