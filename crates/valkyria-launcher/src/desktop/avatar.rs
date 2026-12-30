//! Offline skin access for the Wardrobe and the account thumbnail.
use super::*;
use valkyria_assets::skins::SkinCache;

// Reuse the game's own original VALK outfit and legacy skin converter.
#[allow(dead_code)]
#[path = "../../../valkyria-muninn/src/night_menu/skin.rs"]
mod skin;

pub(super) fn account_id(id: &str) -> Option<[u8; 16]> {
    let hex = valkyria_auth::strip_uuid_dashes(id.strip_prefix("ms:")?).ok()?;
    Some(u128::from_str_radix(&hex, 16).ok()?.to_be_bytes())
}

fn local_skin(game: &Path, id: &str) -> Option<(Vec<u8>, bool)> {
    let uuid = account_id(id)?;
    let cache = SkinCache::new_offline(game.join("valk/skins"));
    let cached = cache.load_account_skin(uuid)?;
    Some((cached.skin_rgba, cached.is_slim_alex))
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

pub(super) fn skin_texture(ctx: &Context, data: &[u8]) -> TextureHandle {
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
