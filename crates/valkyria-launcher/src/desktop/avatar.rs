//! Offline skin access for the Wardrobe and the account thumbnail.
use super::*;
use valkyria_assets::skins::SkinCache;

// Reuse the game's own original VALK outfit and legacy skin converter.
#[allow(dead_code)]
#[path = "../../../valkyria-muninn/src/night_menu/skin.rs"]
mod skin;

fn local_skin(game: &Path, id: &str) -> Option<(Vec<u8>, bool)> {
    if matches!(id, "guest" | "valk-guest") {
        return None;
    }
    let path = game.join("valk/menu_skin.png");
    if std::fs::metadata(&path).is_ok_and(|f| f.len() <= 1024 * 1024)
        && let Ok(bytes) = std::fs::read(path)
        && let Some(skin) = skin::local(&bytes)
    {
        return Some(skin);
    }
    let uuid = id.strip_prefix("ms:")?.replace('-', "");
    if uuid.len() != 32 || !uuid.bytes().all(|v| v.is_ascii_hexdigit()) {
        return None;
    }
    let id = u128::from_str_radix(&uuid, 16).ok()?.to_be_bytes();
    let cache = SkinCache::new_offline(game.join("valk/skins"));
    let cached = cache.load_cached(id)?;
    (cached.skin_rgba.len() == 64 * 64 * 4).then_some((cached.skin_rgba, cached.is_slim_alex))
}

pub(super) fn fitting_skin(game: &Path, id: &str, preview: bool) -> (Vec<u8>, bool) {
    if preview {
        std::env::var_os("VALK_STUDIO_SKIN")
            .and_then(|path| std::fs::read(path).ok())
            .and_then(|data| skin::local(&data))
    } else {
        local_skin(game, id)
    }
    .unwrap_or_else(skin::guest)
}

fn skin_texture(ctx: &Context, data: &[u8]) -> TextureHandle {
    ctx.load_texture(
        "Valk greeter",
        ColorImage::from_rgba_unmultiplied([64, 64], data),
        TextureOptions::NEAREST,
    )
}

pub(super) fn guest_texture(ctx: &Context) -> (TextureHandle, bool) {
    let (data, slim) = skin::guest();
    (skin_texture(ctx, &data), slim)
}
