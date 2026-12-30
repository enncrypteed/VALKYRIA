//! Public links open the system browser only after an explicit click.
use super::*;

pub(super) const DISCORD: &str = "https://discord.gg/valkyria";
const SHORT_URL: &str = "https://valk.ing/";
pub(super) const WEBSITE: &str = "https://valkclient.com/";

// White Discord symbol from https://discord.com/branding, rasterized at 2x.
pub(super) fn discord_icon(ctx: &Context) -> TextureHandle {
    let img = image::load_from_memory(include_bytes!("../../ui/discord.png"))
        .expect("embedded Discord symbol")
        .into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    ctx.load_texture(
        "discord-symbol",
        ColorImage::from_rgba_unmultiplied(size, &img),
        TextureOptions::LINEAR,
    )
}

pub(super) fn icon(
    p: &Painter,
    discord: &TextureHandle,
    url: &str,
    center: Pos2,
    size: f32,
    ink: Color32,
) {
    if url == DISCORD {
        let rect =
            Rect::from_center_size(center, vec2(size, size * discord.aspect_ratio().recip()));
        p.image(
            discord.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            ink,
        );
    } else {
        let r = size * 0.43;
        let s = Stroke::new((size * 0.08).max(1.25), ink);
        p.circle_stroke(center, r, s);
        p.add(Shape::ellipse_stroke(center, vec2(r * 0.43, r), s));
        p.hline(center.x - r..=center.x + r, center.y, s);
    }
}

impl Desktop {
    pub(super) fn community_links(&self, ui: &Ui, left: f32, cy: f32, width: f32, scale: f32) {
        let pal = palette(ui);
        let p = ui.painter();
        let k = scale.clamp(0.92, 1.17);
        let mid = left + width * 0.5;
        p.vline(mid, cy - 7. * k..=cy + 7. * k, Stroke::new(1_f32, pal.sub.gamma_multiply(0.42)));
        for (i, (url, label)) in [(DISCORD, "Join Discord"), (SHORT_URL, "valk.ing")].into_iter().enumerate() {
            let rect = box_at(left + i as f32 * width * 0.5 + 2., cy - 17. * k, width * 0.5 - 4., 34. * k);
            let link = hit(ui, rect, url).on_hover_text(url);
            let hover = transition(ui.ctx(), link.id, link.hovered() || link.has_focus(), 0.14);
            link.widget_info(|| WidgetInfo::labeled(WidgetType::Link, true, label));
            let accent = blend(pal.sub, pal.accent, 0.32 + 0.68 * hover);
            let ink = blend(blend(pal.ink, pal.sub, 0.22), accent, hover);
            p.rect_filled(rect, buttons::CONTROL_RADIUS, pal.accent.gamma_multiply(0.12 * hover));
            if link.has_focus() {
                p.rect_stroke(rect, buttons::CONTROL_RADIUS, Stroke::new(1_f32, accent));
            }
            let text = p.layout_no_wrap(label.into(), semibold((13. * k).round()), ink);
            let x = rect.center().x - (text.size().x + 47. * k) * 0.5;
            icon(p, &self.discord_icon, url, pos2(x + 9. * k, cy), 18. * k, accent);
            glyph(p, "External", pos2(x + text.size().x + 40. * k + hover, cy - hover), 14. * k, ink);
            p.galley(pos2(x + 26. * k, cy - text.size().y * 0.5), text, ink);
            if link.clicked() {
                ui.ctx().open_url(OpenUrl::new_tab(url));
            }
        }
    }

    pub(super) fn discord_link(&self, ui: &Ui, at: Pos2, with_label: bool) {
        let pal = palette(ui);
        let p = ui.painter();
        let size = if with_label { vec2(152., 38.) } else { vec2(52., 46.) };
        let r = Rect::from_center_size(at, size);
        let b = hit(ui, r, DISCORD).on_hover_text("Join Discord");
        b.widget_info(|| WidgetInfo::labeled(WidgetType::Link, true, "Join Discord"));
        let t = transition(ui.ctx(), b.id, b.hovered() || b.has_focus(), 0.15);
        let ink = blend(if with_label { pal.ink } else { pal.sub }, pal.accent, t);
        if with_label && self.page == Page::Welcome {
            landscape::frosted(ui,r,11.,&b,t);
        } else {
            p.rect_filled(r, 12., pal.accent.gamma_multiply(0.115 * t));
        }
        if b.has_focus() { p.rect_stroke(r, 12., Stroke::new(1_f32, pal.accent)); }
        let center = if with_label { at - vec2(55., 0.) } else { at };
        icon(p, &self.discord_icon, DISCORD, center - vec2(0., t), if with_label { 19. } else { 23. }, ink);
        if with_label {
            p.text(at, Align2::CENTER_CENTER, "Join Discord", semibold(13.5), ink);
            glyph(p, "External", at + vec2(57., 0.), 14., ink);
        }
        if b.clicked() { ui.ctx().open_url(OpenUrl::new_tab(DISCORD)); }
    }
}
