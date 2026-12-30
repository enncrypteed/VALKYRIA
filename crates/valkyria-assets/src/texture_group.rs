use crate::{RgbaTexture, VanillaAssets};

pub(crate) fn load_archive_texture(
    assets: &mut VanillaAssets,
    key: &str,
    path: &str,
    missing: &mut Vec<String>,
) -> RgbaTexture {
    match assets.load_rgba_texture(path) {
        Ok(tex) if tex.width > 0 && tex.height > 0 && !tex.rgba.is_empty() => tex,
        _ => {
            missing.push(key.to_owned());
            crate::vanilla_missing_texture()
        }
    }
}

macro_rules! texture_paths {
    ($prefix:literal; $($key:expr => $path:literal),+ $(,)?) => {
        [$(($key, concat!("assets/minecraft/textures/", $prefix, $path, ".png"))),+]
    };
}

// Keep field order, archive paths and pack reloads in sync. The loader controls
// pack overrides and cache lookups, including when a key counts as missing.
macro_rules! texture_group {
    ($(#[$doc:meta])* $group:ident, $paths:ident, $count:literal, $prefix:literal;
        $($field:ident => $path:literal),+ $(,)?) => {
        pub const $paths: [(&str, &str); $count] = crate::texture_group::texture_paths! {
            $prefix; $(stringify!($field) => $path),+
        };

        $(#[$doc])*
        #[derive(Debug, Clone)]
        pub struct $group {
            $(pub $field: RgbaTexture,)+
            pub missing_entries: Vec<String>,
        }

        impl $group {
            pub fn load(assets: &mut VanillaAssets) -> Self {
                Self::load_with(|key, path, missing| {
                    crate::texture_group::load_archive_texture(assets, key, path, missing)
                })
            }

            pub(crate) fn load_with(
                mut load: impl FnMut(&str, &str, &mut Vec<String>) -> RgbaTexture,
            ) -> Self {
                let mut missing_entries = Vec::new();
                let [$($field),+] = $paths.map(|(key, path)| load(key, path, &mut missing_entries));
                Self {
                    $($field,)+
                    missing_entries,
                }
            }

            pub fn iter(&self) -> [(&'static str, &RgbaTexture); $count] {
                [$( (stringify!($field), &self.$field) ),+]
            }

            pub fn list_names(&self) -> Vec<&'static str> {
                let mut names = $paths.map(|(key, _)| key).to_vec();
                names.sort_unstable();
                names
            }

            pub const fn len(&self) -> usize {
                $paths.len()
            }

            pub const fn is_empty(&self) -> bool {
                $paths.is_empty()
            }
        }
    };
}

pub(crate) use {texture_group, texture_paths};
