//! Entity attachments and effects, sign text and banner patterns.
//!
//! Sign layout uses the active font atlas for glyph widths. The banner
//! compositor layers dyed masks in the order stored on the block entity.

mod banner_compose;
mod entity_layers;
mod sign_text;

#[cfg(test)]
mod tests;

pub use banner_compose::*;
pub use entity_layers::*;
pub use sign_text::*;
pub(crate) use entity_layers::append_centered_shaded_cube;
