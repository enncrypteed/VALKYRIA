//! Optional vertical resolution limit for the fullscreen 3D pass.
use std::sync::OnceLock;

pub(super) fn world_size(width: u32, height: u32) -> (u32, u32) {
    static LIMIT: OnceLock<u32> = OnceLock::new();
    let limit = *LIMIT.get_or_init(|| {
        std::env::var("VALK_FULLSCREEN_HEIGHT")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    });
    capped_size(width, height, limit)
}

fn capped_size(width: u32, height: u32, limit: u32) -> (u32, u32) {
    if !matches!(limit, 720 | 900 | 1080) || height <= limit || width == 0 {
        return (width, height);
    }
    let scaled = (u64::from(width) * u64::from(limit) + u64::from(height / 2)) / u64::from(height);
    ((scaled as u32).max(1), limit)
}

pub(super) fn panel_blur(packed: u32, world_height: u32, screen_height: u32) -> u32 {
    let radius = packed & 255;
    if world_height >= screen_height || radius == 0 {
        return packed;
    }
    let texels = (radius * world_height + screen_height / 2) / screen_height;
    crate::post_process::gui_blur(packed, texels.max(1))
}

#[cfg(test)]
mod tests {
    use super::capped_size;

    #[test]
    fn hud_blur_preserves_display_radius_and_color_grade() {
        use crate::post_process::{color_grade, gui_blur};
        let grade = color_grade(2, 1, -3);
        assert_eq!(
            super::panel_blur(gui_blur(grade, 8), 900, 1440),
            gui_blur(grade, 5)
        );
        assert_eq!(
            super::panel_blur(gui_blur(grade, 8), 1440, 1440),
            gui_blur(grade, 8)
        );
        assert_eq!(
            super::panel_blur(gui_blur(grade, 1), 720, 2160),
            gui_blur(grade, 1)
        );
    }

    #[test]
    fn native_by_default_and_never_upscales_the_render_target() {
        for limit in [0, 1, 999, 1440, u32::MAX] {
            assert_eq!(capped_size(2560, 1440, limit), (2560, 1440));
        }
        assert_eq!(capped_size(1280, 720, 1080), (1280, 720));
        assert_eq!(capped_size(0, 0, 720), (0, 0));
    }

    #[test]
    fn preserves_aspect_ratio_including_ultrawide() {
        assert_eq!(capped_size(2560, 1440, 1080), (1920, 1080));
        assert_eq!(capped_size(2560, 1440, 720), (1280, 720));
        assert_eq!(capped_size(3440, 1440, 900), (2150, 900));
        assert_eq!(capped_size(1366, 768, 720), (1281, 720));
    }
}
