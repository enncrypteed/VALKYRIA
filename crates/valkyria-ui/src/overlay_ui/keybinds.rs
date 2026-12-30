//! Grouped action bindings, per-mod toggles and built-in shortcuts.
use super::{HitAction, HitRegion, INK, INK_2, INK_3, LINE, OverlayUiState, RAISE, RAISE_2, WHITE};
use super::canvas::{Canvas,LabelRole};
use super::icons::{IconKind, draw_icon};
use super::menu::bar_ink;
use super::motion::{alpha, mix};
use crate::overlay_state::{KeybindSlot, ModId, OverlayRuntime, pretty_key_name};

fn description(slot: KeybindSlot) -> &'static str {
    match slot {
        KeybindSlot::OpenMenu => "Open or close the VALKYRIA interface.",
        KeybindSlot::ToggleSprint => "Switch sprinting on or off while moving.",
        KeybindSlot::Zoom => "Zoom in using your selected activation mode.",
        KeybindSlot::Freelook => "Look around without turning your player.",
        KeybindSlot::LookBack => "Use the perspective selected in Look Back.",
        KeybindSlot::ThirdPerson => "Switch to the chase camera from any view.",
        KeybindSlot::SwapShoulder => "Mirror the offset in Camera Tweaks.",
        KeybindSlot::MediaPause => "Play or pause the selected media session.",
        KeybindSlot::MediaPrev => "Skip to the previous track.",
        KeybindSlot::MediaNext => "Skip to the next track.",
        KeybindSlot::MediaHide => "Hide or show the player in menus and on the HUD.",
        KeybindSlot::ModToggle(id) => id.meta().desc,
    }
}

/// Clear the binding in the current scope. The key field keeps its own
/// click target and stays in the same position after clearing.
#[allow(clippy::too_many_arguments)]
fn unbind_button(
    canvas: &mut Canvas<'_>, ui: &mut OverlayUiState, slot: KeybindSlot, index: usize,
    [left, mid, right]: [f32; 3], [top, bottom]: [f32; 2], mouse: [f32; 2],
    dp: f32, accent: [f32; 4],
) {
    let x = left + 9. * dp;
    let y = mid - 12. * dp;
    let h = 24. * dp;
    let lo = y.max(top);
    let hi = (y + h).min(bottom);
    if slot == KeybindSlot::OpenMenu || hi <= lo || right - x < 28. * dp { return; }
    let px = 12.5 * dp;
    let text_w = canvas.measure(px, true, canvas.modern_menu, "Unbind");
    let full = text_w + 33. * dp;
    let compact = full + 4. * dp > right - x;
    let w = if compact { h } else { full };
    let hit = HitRegion { x, y: lo, w, h: hi-lo, action: HitAction::Unbind(slot) };
    let hot = hit.contains(mouse[0], mouse[1]);
    let over = ui.motion.over(super::detail::Part::Unbind(index), hot);
    let ink = super::widgets::focus_ink(accent, canvas.light);
    let tint = mix(ink, canvas.foreground(WHITE), 0.4*over);
    canvas.panel([x,y,w,h], 7.*dp, dp, alpha(accent,0.10+0.12*over), alpha(ink,0.20+0.24*over));
    draw_icon(canvas, IconKind::Close, x+12.*dp, mid, 13.*dp, tint);
    if !compact {
        canvas.label(x+23.*dp, mid-px*0.5, px, LabelRole::Selected, "Unbind", tint);
    }
    ui.hits.push(hit);
}

#[allow(clippy::too_many_arguments)]
fn binding_group(
    canvas: &mut Canvas<'_>,
    rt: &OverlayRuntime,
    ui: &mut OverlayUiState,
    slots: impl ExactSizeIterator<Item = KeybindSlot>,
    [x, y, w]: [f32; 3],
    [top, bottom]: [f32; 2],
    [mx, my]: [f32; 2],
    dp: f32,
) -> f32 {
    let modern = canvas.modern_menu;
    let accent = super::native::accent(rt, 1.);
    let slots=slots.filter(|slot|rt.available_binding(*slot)).collect::<Vec<_>>();
    let row = 61. * dp;
    let height = slots.len() as f32 * row;
    if height == 0. {
        canvas.text(x + 14. * dp, y + 10. * dp, 13. * dp, false, modern, "Choose Show all to assign a mod shortcut.", INK_3, false);
        return y + 36. * dp;
    }
    let surface = if modern {
        alpha(super::native::Theme::new(rt).card, if canvas.glass { 0.94 } else { 1. })
    } else { RAISE };
    let divider = if canvas.light { alpha(super::DARK_INK, 0.09) } else { LINE };
    canvas.panel([x, y, w, height], 12. * dp, dp, surface, divider);
    for (i, slot) in slots.into_iter().enumerate() {
        let cy = y + row * i as f32;
        if cy >= bottom { break; }
        if cy + row <= top { continue; }
        if i != 0 {
            canvas.push_solid(|d| d.push_rect(x + 15. * dp, cy.round(), w - 30. * dp, dp.round().max(1.), divider));
        }
        let capturing = rt.capturing_keybind == Some(slot);
        let code = rt.keybind_value(slot);
        let label = if capturing { "Press key...".to_owned() }
            else if code.is_empty() { "Unbound".to_owned() } else { pretty_key_name(code) };
        let key_w = 152. * dp;
        let key_x = x + w - key_w - 58. * dp;
        let key_y = cy + (row - 32. * dp) * 0.5;
        let hit = HitRegion { x: key_x, y: key_y, w: key_w, h: 32. * dp, action: HitAction::StartRebind(slot) };
        let over = hit.contains(mx, my);
        let fill = if capturing && !canvas.light { accent } else if over || capturing {
            alpha(accent, 0.20)
        } else if canvas.light { alpha(accent, 0.075) } else { RAISE_2 };
        let ink = if capturing && canvas.light { accent } else if capturing { bar_ink(accent, WHITE) }
            else if code.is_empty() { INK_3 } else { INK };
        canvas.panel([key_x, key_y, key_w, hit.h], 8. * dp, dp, fill, if over { accent } else { LINE });
        let px = 14. * dp;
        let px = px * ((key_w - 46. * dp) / canvas.measure(px, true, modern, &label).max(1.)).min(1.);
        let mid = cy + row * 0.5;
        let start = key_x + (key_w - 24. * dp - canvas.measure(px, true, modern, &label)) * 0.5;
        draw_icon(canvas, IconKind::Keyboard, start + 8. * dp, mid, 16. * dp, ink);
        canvas.label(start+24.*dp, mid-px*0.5, px, LabelRole::Selected, &label, ink);
        ui.hits.push(hit);

        // The per-mod toggle list already has a clear (X) action.
        let can_unbind = !code.is_empty() && slot != KeybindSlot::OpenMenu
            && !matches!(slot, KeybindSlot::ModToggle(_));
        if code != slot.default_key() && !(can_unbind && slot.default_key().is_empty()) {
            let reset = HitRegion {
                x: x + w - 48. * dp, y: key_y, w: 34. * dp, h: 32. * dp, action: HitAction::ResetKeybind(slot),
            };
            let icon = if matches!(slot, KeybindSlot::ModToggle(_)) { IconKind::Close } else { IconKind::Reset };
            let color = if reset.contains(mx, my) { WHITE } else { INK_3 };
            draw_icon(canvas, icon, reset.x + reset.w * 0.5, cy + row * 0.5, 17. * dp, color);
            ui.hits.push(reset);
        }

        let left = x + 17. * dp;
        let tw = canvas.label(left,cy+11.*dp,15.*dp,LabelRole::Label,slot.label(),INK);
        if can_unbind {
            unbind_button(canvas, ui, slot, i, [left+tw,cy+18.5*dp,key_x], [top,bottom], [mx,my], dp, accent);
        }
        let desc = if capturing { "Esc cancels. Backspace restores the default binding." } else if rt.store.prefs.private_mode && slot == KeybindSlot::OpenMenu { "Open or close the interface." } else { description(slot) };
        let px = 12.5 * dp;
        let px = px * ((key_x - left - 12. * dp) / canvas.measure(px, false, modern, desc).max(1.)).min(1.);
        canvas.label(left,cy+34.*dp,px,LabelRole::Description,desc,if capturing { INK } else { INK_2 });
    }
    y + height
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_keybinds_page(
    canvas: &mut Canvas<'_>,
    runtime: &OverlayRuntime,
    ui: &mut OverlayUiState,
    x: f32,
    y_top: f32,
    w: f32,
    y_bottom: f32,
    mouse_x: f32,
    mouse_y: f32,
    dp: f32,
) -> f32 {
    let modern = canvas.modern_menu;
    let top = y_top - runtime.scroll_y;
    let clip = [y_top, y_bottom];
    let mouse = [mouse_x, mouse_y];
    let accent = super::native::accent(runtime, 1.);
    let tint = if canvas.light { accent } else { mix(accent, WHITE, 0.40) };
    let local=runtime.store.profile().profile_keys;
    let scope=HitRegion{x:x+w-155.*dp,y:top,w:155.*dp,h:28.*dp,action:HitAction::BindingScope};
    canvas.panel([scope.x,top,scope.w,scope.h],7.*dp,dp,alpha(accent,if local{0.21}else{0.08}),LINE);
    canvas.text_centered_in(scope.x,top,scope.w,scope.h,13.*dp,true,modern,if local{"Profile keys"}else{"Global keys"},tint,false);
    ui.hits.push(scope);
    let hint = if w>610.*dp {"Click to bind  ·  Del clears  ·  Backspace resets  ·  Esc cancels"} else {"Del clears  ·  Esc cancels"};
    canvas.text(x, top+6.*dp, 13.*dp, false, modern,hint, INK_2, false);
    let mut cy = binding_group(canvas, runtime, ui, KeybindSlot::ALL.into_iter(), [x, top + 32. * dp, w], clip, mouse, dp);

    let show_all = runtime.show_unbound_mods;
    let toggles = runtime.store.bindings().mod_toggles.keys().copied();
    let filter = HitRegion {
        x: x + w - 124. * dp, y: cy + 9. * dp, w: 124. * dp, h: 30. * dp, action: HitAction::ShowUnboundMods,
    };
    let label = if show_all { "Assigned only" } else { "Show all" };
    let ink = if filter.contains(mouse_x, mouse_y) { WHITE } else { tint };
    canvas.label(x,cy+16.*dp,15.*dp,LabelRole::Section,"Mod toggles",tint);
    if modern && canvas.modern_font.is_some() {
        let icon = if show_all { crate::modern_font::Symbol::Enabled } else { crate::modern_font::Symbol::Grid };
        let label_w = canvas.measure(13. * dp, true, modern, label);
        let left = filter.x + filter.w - label_w - 8. * dp;
        super::icons::symbol(canvas, icon, left - 15. * dp, filter.y + 15. * dp, 16. * dp, ink);
        canvas.text(left, filter.y + 8.5 * dp, 13. * dp, true, modern, label, ink, false);
    } else {
        canvas.text_centered_in(filter.x, filter.y, filter.w, filter.h, 13. * dp, true, modern, label, ink, false);
    }
    ui.hits.push(filter);
    let group = [x, cy + 45. * dp, w];
    cy = if show_all {
        binding_group(canvas, runtime, ui, ModId::ALL.into_iter().map(KeybindSlot::ModToggle), group, clip, mouse, dp)
    } else {
        binding_group(canvas, runtime, ui, toggles.map(KeybindSlot::ModToggle), group, clip, mouse, dp)
    };

    canvas.text(x, cy + 15. * dp, 15. * dp, true, modern, "Built-in shortcuts", tint, false);
    cy += 40. * dp;
    let card = super::native::Theme::new(runtime).card;
    canvas.panel([x,cy,w,96.*dp], 12.*dp, dp, alpha(card, if canvas.glass {0.94} else {1.}), LINE);
    for (label, key) in [
        ("Search mods", "Ctrl K"),
        ("Skip snapping while dragging", "Shift"),
        ("Close menu or HUD editor", "Esc"),
    ] {
        if cy + 32. * dp > y_top && cy < y_bottom {
            let px = 13. * dp;
            canvas.text(x + 17. * dp, cy + 9. * dp, px, false, modern, label, INK_2, false);
            canvas.text_centered_in(x + w - 210. * dp, cy, 152. * dp, 32. * dp, px, true, modern, key, INK, false);
        }
        cy += 32. * dp;
    }
    cy - top + 8. * dp
}

pub(super) fn action_row(ctx:&mut super::rows::SettingsRowCtx<'_, '_>, rt:&OverlayRuntime, y:f32, slot:KeybindSlot)->f32{
    let code=rt.keybind_value(slot);
    let height=ctx.row_bg_and_label(y,slot.label(),code!=slot.default_key());
    if height<=0. {return y;}
    let dp=ctx.dp;
    let active=rt.capturing_keybind==Some(slot);
    let label=if active{"Press keys…".to_owned()}else if code.is_empty(){"Unbound".to_owned()}else{pretty_key_name(code)};
    let w=(ctx.w*0.49).min(191.*dp);
    let x=ctx.x+ctx.w-w;
    if !code.is_empty() {
        let (left, size, bold) = ctx.label_layout();
        let tw = ctx.canvas.measure(size, bold, ctx.canvas.modern_menu, slot.label());
        unbind_button(ctx.canvas, ctx.ui, slot, ctx.row_index, [left+tw, y+height*0.5, x],
            [ctx.y_top, ctx.y_bottom], [ctx.mouse_x, ctx.mouse_y], dp, ctx.accent);
    }
    let top=y+(height-30.*dp)*0.5;
    let over=(x..x+w).contains(&ctx.mouse_x)&&(top..top+30.*dp).contains(&ctx.mouse_y);
    ctx.canvas.panel([x,top,w,30.*dp],7.*dp,dp,alpha(ctx.accent,if active{0.25}else if over{0.17}else{0.07}),if active{ctx.accent}else{LINE});
    let px=13.*dp;
    let px=px*((w-12.*dp)/ctx.canvas.measure(px,true,true,&label).max(1.)).min(1.);
    ctx.canvas.text_centered_in(x,top,w,30.*dp,px,true,true,&label,INK,false);
    let lo=top.max(ctx.y_top);
    let hi=(top+30.*dp).min(ctx.y_bottom);
    if hi>lo {ctx.ui.hits.push(HitRegion{x,y:lo,w,h:hi-lo,action:HitAction::StartRebind(slot)})}
    y+height
}

pub(super) fn conflict(canvas:&mut Canvas<'_>,ui:&mut OverlayUiState,rt:&OverlayRuntime,[width,height]:[f32;2],dp:f32,[mx,my]:[f32;2]){
    use crate::overlay_state::BindResolution::*;
    let Some(conflict)=&rt.bind_conflict else{return};
    let w=(480.*dp).min(width-18.*dp);
    let h=172.*dp;
    let x=(width-w)*0.5;let y=(height-h)*0.5;
    let accent=super::catalog::accent(rt);
    canvas.push_solid(|d|d.push_rect(0.,0.,width,height,[0.,0.,0.,0.55]));
    canvas.panel([x,y,w,h],16.*dp,dp,super::native::Theme::new(rt).card,LINE);
    let title=format!("{} is already assigned",pretty_key_name(&conflict.key));
    let msg=format!("{}  /  {}",conflict.label,conflict.slot.label());
    let tip=if conflict.other.is_none(){"Keep both also triggers the Minecraft action."}
        else if rt.keybind_value(conflict.slot).is_empty() {
            if conflict.other==Some(KeybindSlot::OpenMenu){"Choose another shortcut for the menu first."}
            else{"Replace removes this shortcut from the previous action."}
        }
        else if conflict.other==Some(KeybindSlot::OpenMenu){"Swap keys to keep the menu accessible."}
        else{"Replace clears the previous action. Swap exchanges the keys."};
    for (text,offset,sz,strong) in [(title.as_str(),17.,19.,true),(msg.as_str(),52.,15.,true),(tip,79.,13.,false)]{
        let px=sz*dp;
        let px=px*((w-36.*dp)/canvas.measure(px,strong,true,text).max(1.)).min(1.);
        canvas.text(x+18.*dp,y+offset*dp,px,strong,true,text,if strong{INK}else{INK_2},false);
    }
    let mut buttons=vec![("Cancel",Cancel)];
    if let Some(other)=conflict.other{
        if other!=KeybindSlot::OpenMenu{buttons.push(("Replace",Replace));}
        if !rt.keybind_value(conflict.slot).is_empty(){buttons.push(("Swap",Swap));}
    }else{buttons.push(("Keep both",Share));}
    let bw=(w-36.*dp-8.*dp*(buttons.len()-1) as f32)/buttons.len() as f32;
    for (i,(text,action)) in buttons.into_iter().enumerate(){
        let x=x+18.*dp+i as f32*(bw+8.*dp);let y=y+115.*dp;
        let hit=HitRegion{x,y,w:bw,h:38.*dp,action:HitAction::ResolveBind(action)};
        let over=hit.contains(mx,my);
        canvas.panel([x,y,bw,hit.h],8.*dp,dp,alpha(accent,if over{0.32}else{0.13}),if over{accent}else{LINE});
        canvas.text_centered_in(x,y,bw,hit.h,14.*dp,true,true,text,INK,false);ui.hits.push(hit);
    }
}
