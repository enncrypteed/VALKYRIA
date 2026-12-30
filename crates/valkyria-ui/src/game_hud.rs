//! Layout shared by the game HUD, editor previews, and chat input.
use crate::{
    details::Field as F,
    overlay_state::{ModConfig, ModId},
    vanilla_hud::{SidebarStyle, calculate_chatbox_height, calculate_chatbox_width},
};

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct ChatLayout {
    pub position: Option<[f32; 2]>,
    pub scale: f32,
    pub width: f32,
    pub open: f32,
    pub closed: f32,
}
impl ChatLayout {
    pub fn from_config(c: &ModConfig, base: [f32; 4]) -> Self {
        let opt = |f, i: usize| match c.val(f) {
            0 => base[i],
            v => v as f32 / 100.,
        };
        let position = ([c.x, c.y] != ModId::ChatTweaks.meta().default_pos).then_some([c.x, c.y]);
        Self {
            position,
            scale: (base[0] * c.scale).clamp(0.05, 2.5),
            width: opt(F::ChatPanelWidth, 1),
            open: opt(F::ChatOpenHeight, 2),
            closed: opt(F::ChatClosedHeight, 3),
        }
    }
    /// Gui-space text origin and the actual closed viewport, with room for
    /// scrolling and a taller history view when chat is focused.
    pub fn bounds(self, width: f32, height: f32, gap: u8, focused: bool) -> [f32; 4] {
        let sc = self.scale.max(0.05);
        let line = 9. + gap as f32;
        let size = |n| ((calculate_chatbox_height(n) as f32 / line).floor().max(1.)) * line * sc;
        let w = (((calculate_chatbox_width(self.width) as f32 / sc).ceil() + 4.) * sc)
            .min((width - 2. * sc).max(1.));
        let closed = size(self.closed);
        let h = if focused { size(self.open) } else { closed };
        let (x, bottom) = match self.position {
            // Leave room for hearts, hunger and armor only when the default
            // chat rectangle actually reaches the centered survival HUD.
            None => (2., height - if 2.+w > width*0.5-94. { 54. } else { 28. }),
            Some([x, y]) => (
                (x * width).clamp(0., (width - w).max(0.)),
                (y * height + closed).clamp(h.min(height), height),
            ),
        };
        [x, bottom, w, h]
    }
}

#[test]
fn automatic_chat_clears_the_hotbar_without_moving_custom_layouts() {
    let chat=ChatLayout {scale:1.,width:1.,open:1.,closed:0.44,position:None};
    assert_eq!(chat.bounds(384.,240.,0,false)[1],186.);
    assert_eq!(chat.bounds(384.,240.,0,true)[1],186.);
    assert_eq!(chat.bounds(1000.,500.,0,false)[1],472.);
    let fixed=ChatLayout {position:Some([0.,0.5]),..chat};
    assert_eq!(fixed.bounds(384.,240.,0,false)[1],210.);
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStyle {
    pub pos: Option<[f32; 2]>,
    pub scale: f32,
    pub rows: usize,
    pub limit: usize,
    pub heads: bool,
    pub ping: i16,
    pub header: bool,
    pub footer: bool,
    pub alpha: f32,
    pub row_alpha: f32,
}
impl TabStyle {
    pub fn new(c: &ModConfig) -> Self {
        Self {
            pos: ([c.x, c.y] != ModId::TabList.meta().default_pos).then_some([c.x, c.y]),
            scale: c.scale.clamp(0.5, 2.5),
            rows: c.val(F::TabRows) as usize,
            limit: c.val(F::TabLimit) as usize,
            heads: c.val(F::TabHeads) != 0,
            ping: c.val(F::TabPing),
            header: c.val(F::TabHeader) != 0,
            footer: c.val(F::TabFooter) != 0,
            alpha: c.val(F::TabAlpha) as f32 / 100.,
            row_alpha: c.val(F::TabRowAlpha) as f32 / 100.,
        }
    }
}
pub fn sidebar(c: &ModConfig) -> SidebarStyle {
    SidebarStyle {
        size: (c.scale * c.val(F::SidebarSize) as f32)
            .round()
            .clamp(40., 250.) as u8,
        x: c.val(F::SidebarX) as u8,
        y: c.val(F::SidebarY) as u8,
        gap: c.val(F::RowGap) as u8,
        alpha: c.style.bg_opacity.min(90),
        title_alpha: c.val(F::ScoreTitleAlpha) as u8,
        pos: ([c.x, c.y] != ModId::ScoreboardTweaks.meta().default_pos).then_some([c.x, c.y]),
        title: c.val(F::ScoreTitle) != 0,
        compact: c.val(F::ScoreCompact) != 0,
        auto: c.val(F::ScoreAuto) != 0,
        hide: c.scoreboard.hide_numbers,
    }
}

pub fn prepare_scores(sb: &mut crate::vanilla_hud::ScoreboardData, style: SidebarStyle) {
    if !style.title {
        sb.title.clear();
    }
    let score = |s: &str| {
        s.rsplit_once('\t')
            .and_then(|(_, n)| n.trim().parse::<i32>().ok())
    };
    let lines = &mut sb.lines;
    if lines.iter().all(|l| score(l).is_some()) {
        lines.sort_by_key(|s| std::cmp::Reverse(score(s)));
    }
    lines.truncate(15);
    let hide = style.hide
        || (style.auto
            && lines.len() > 1
            && [0, 1].into_iter().any(|d| {
                lines
                    .windows(2)
                    .all(|p| match (score(&p[0]), score(&p[1])) {
                        (Some(a), Some(b)) => a.checked_sub(b) == Some(d),
                        _ => false,
                    })
            }));
    if style.compact {
        lines.retain(|l| {
            let mut chars = l.split('\t').next().unwrap_or("").chars();
            while let Some(c) = chars.next() {
                if c == '§' {
                    chars.next();
                } else if !c.is_whitespace() {
                    return true;
                }
            }
            false
        })
    }
    if hide {
        for l in lines {
            if let Some(i) = l.rfind('\t') {
                l.truncate(i)
            }
        }
    }
}
