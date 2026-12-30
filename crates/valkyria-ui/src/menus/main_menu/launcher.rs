//! Shared title, launcher and overlay colors.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TitleTheme {
    #[default]
    Violet,
    Black,
    Light,
}

pub const TITLE_WORLD_ATLAS: u64 = u64::from_be_bytes(*b"VlkWorld");

type Ink = [f32; 4];

#[derive(Clone, Copy)]
pub struct TitleColors {
    pub base: Ink,
    pub surface: Ink,
    pub selected: Ink,
    pub primary: Ink,
    pub on_primary: Ink,
    pub text: Ink,
    pub muted: Ink,
    pub border: Ink,
    pub accent: Ink,
}
fn rgb(value: u32, alpha: f32) -> Ink {
    [
        ((value >> 16) & 255) as f32 / 255.,
        ((value >> 8) & 255) as f32 / 255.,
        (value & 255) as f32 / 255.,
        alpha,
    ]
}

/// Shared 8-bit surface colors for the desktop launcher and the in-game mod browser.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LauncherColors {
    pub background: [u8; 3],
    pub card: [u8; 3],
    pub sidebar: [u8; 3],
    pub accent: [u8; 3],
}

impl TitleTheme {
    pub fn launcher_colors(self) -> LauncherColors {
        let [background, card, sidebar, accent] = match self {
            Self::Violet => [[10, 9, 16], [22, 20, 32], [13, 12, 22], [199, 180, 255]],
            Self::Black => [[6, 6, 7], [22, 22, 25], [11, 11, 13], [193, 175, 255]],
            Self::Light => [
                [242, 243, 248],
                [255, 255, 255],
                [246, 246, 251],
                [87, 54, 184],
            ],
        };
        LauncherColors {
            background,
            card,
            sidebar,
            accent,
        }
    }

    /// The palette supplies the tint of the centered title buttons.
    pub fn glass_style(self) -> crate::options_view::ButtonStyle {
        let c = self.colors();
        let (tint, opacity) = match self {
            Self::Violet => (c.selected, 0.63),
            Self::Black => (c.base, 0.68),
            Self::Light => (c.surface, 0.79),
        };
        let [r, g, b] = self.launcher_colors().accent.map(|v| v as f32 / 255.);
        crate::options_view::ButtonStyle {
            fill: [tint[0], tint[1], tint[2], opacity],
            ..crate::options_view::ButtonStyle::glass([r, g, b, 1.])
        }
    }

    pub fn from_launcher(value: &str) -> Self {
        match value {
            "light" => Self::Light,
            "black" | "" => Self::Black,
            _ => Self::Violet,
        }
    }
    pub fn colors(self) -> TitleColors {
        let [
            base,
            surface,
            selected,
            primary,
            on_primary,
            text,
            muted,
            border,
            accent,
        ] = match self {
            Self::Violet => [
                0x0d0b16, 0x211d30, 0x392966, 0x6f46e2, 0xffffff, 0xf6f5ff, 0xbdb7d2, 0x3c354f,
                0xc9b7ff,
            ],
            Self::Black => [
                0x080809, 0x1b1b20, 0x322c45, 0xd5c7ff, 0x150e22, 0xf7f7f9, 0xbbb9c6, 0x38383f,
                0xd5c7ff,
            ],
            Self::Light => [
                0xf4f3fa, 0xffffff, 0xe3dcfc, 0x291c4c, 0xffffff, 0x1b192a, 0x5d596e, 0xd8d6e5,
                0x593ac1,
            ],
        }
        .map(|v| rgb(v, 1.));
        TitleColors {
            base,
            surface,
            selected,
            primary,
            on_primary,
            text,
            muted,
            border,
            accent,
        }
    }
}
