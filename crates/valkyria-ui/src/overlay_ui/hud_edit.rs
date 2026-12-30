//! HUD-only edit transactions, persistent groups and temporary telemetry.
use super::{
    OverlayInput, OverlayUiState, infer_anchor, library, resize,
};
use crate::details::Field;
use crate::overlay_state::{
    ArmorPieceTelemetry, HudDragState, ModConfig, ModId, OverlayMode, OverlayRuntime,
    OverlayTelemetry, PotionTelemetry,
};
use std::collections::{BTreeSet, VecDeque};

pub(super) type Rect = (ModId, f32, f32, f32, f32);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HudAction {
    Attach,
    PivotX,
    PivotY,
    Tools,
    Collapse,
    Search,
    Group,
    Merge,
    Font(u8),
    Shadow,
    Gradient,
    Outline,
    Border,
    Background,
    Match,
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    widgets: Vec<(ModId, ModConfig)>,
    groups: Vec<BTreeSet<ModId>>,
    merge: bool,
    snap: bool,
}
impl Snapshot {
    fn capture(rt: &OverlayRuntime) -> Self {
        let p = rt.store.profile();
        Self {
            widgets: ModId::ALL
                .into_iter()
                .filter(|id| id.meta().is_hud && p.library.includes(*id))
                .map(|id| (id, p.get(id).clone()))
                .collect(),
            groups: p.hud_groups.clone(),
            merge: p.merge_backgrounds,
            snap: rt.store.prefs.snapping,
        }
    }
    fn changed(&self, rt: &OverlayRuntime) -> bool {
        let p = rt.store.profile();
        self.merge != p.merge_backgrounds
            || self.snap != rt.store.prefs.snapping
            || self.groups != p.hud_groups
            || self.widgets.iter().any(|(id, c)| p.get(*id) != c)
    }
    fn restore(self, rt: &mut OverlayRuntime) {
        rt.store.prefs.snapping = self.snap;
        let p = rt.store.profile_mut();
        p.hud_groups = self.groups;
        p.merge_backgrounds = self.merge;
        for (id, c) in self.widgets {
            *p.get_mut(id) = c;
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct HudEdit {
    pub(super) linking: bool,
    pub(super) tools: bool,
    pub(super) collapsed: bool,
    profile: String,
    pub(super) selection: BTreeSet<ModId>,
    origins: Vec<Rect>,
    moved: bool,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
    pending: Option<Snapshot>,
    pub(super) scenario: usize,
}
#[cfg(test)]
impl HudEdit {
    pub(super) fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }
    pub(super) fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

pub(super) fn begin(rt: &mut OverlayRuntime, i: &OverlayInput<'_>) -> bool {
    if rt.mode != OverlayMode::HudEditor && !rt.editor_settings {
        return false;
    }
    if rt.hud_edit.profile != rt.store.active_profile {
        rt.hud_edit = HudEdit {
            profile: rt.store.active_profile.clone(),
            ..Default::default()
        };
        if let Some(id) = rt.editing_selected {
            select(rt, id);
        }
    }
    let canvas_active = rt.mode == OverlayMode::HudEditor
        && rt.hud_library.is_none()
        && rt.color_picker.is_none()
        && rt.resizing_hud.is_none()
        && rt.dragging_hud.is_none();
    if canvas_active && rt.hud_edit.linking {
        if i.left_pressed || i.right_pressed || i.escape_pressed {
            rt.hud_edit.linking = false;
            if i.left_pressed && let Some(target) = rt.hud_rects.iter().rev()
                .find(|&&(_,x,y,w,h)| i.mouse_x >= x && i.mouse_x < x+w && i.mouse_y >= y && i.mouse_y < y+h)
                .map(|r|r.0) {
                rt.hud_edit.pending=Some(Snapshot::capture(rt));
                super::links::change(rt,i,Some(target),None);
            }
            rt.invalidate();
        }
        return true;
    }
    if canvas_active && !i.ctrl_down && !rt.hud_edit.selection.is_empty()
        && let Some(key @ ("ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown")) = i.last_pressed_key {
        let ids=&rt.hud_edit.selection;
        if ids.iter().any(|&id|rt.store.profile().get(id).locked){return true;}
        let Some([l,t,w,h])=bounds(rt.hud_rects.iter().copied().filter(|r|ids.contains(&r.0))) else{return true};
        let sw=i.display_width.max(1) as f32;
        let sh=i.display_height.max(1) as f32;
        let step=if i.shift_down {10.}else{1.};
        let (dx,dy)=match key {
            "ArrowLeft"=>(-step,0.), "ArrowRight"=>(step,0.),
            "ArrowUp"=>(0.,-step), _=>(0.,step),
        };
        let dx=(l+dx).clamp(0.,(sw-w).max(0.))-l;
        let dy=(t+dy).clamp(0.,(sh-h).max(0.))-t;
        rt.hud_edit.pending=Some(Snapshot::capture(rt));
        for &(id,x,y,ww,hh) in rt.hud_rects.iter().filter(|r|ids.contains(&r.0)) {
            let c=rt.store.profile_mut().get_mut(id);
            c.x=(x+dx)/sw;
            c.y=(y+dy)/sh;
            c.anchor=infer_anchor(x+dx,y+dy,ww,hh,sw,sh);
            if !c.pin.and_then(|p|p.parent).is_some_and(|parent|ids.contains(&parent)){
                super::links::place(c,(id,x+dx,y+dy,ww,hh),&rt.hud_rects,[sw,sh]);
            }
        }
        rt.mark_changed(i.now_secs);
        return true;
    }
    if canvas_active && !i.ctrl_down && i.last_pressed_key == Some("KeyP") {
        rt.hud_edit.scenario = (rt.hud_edit.scenario + 1) % 4;
        rt.invalidate();
        return true;
    }
    if canvas_active && i.ctrl_down {
        // Ctrl-click selects through the floating inspector and resize handles.
        if i.left_pressed
            && let Some(&(id, x, y, ..)) = rt.hud_rects.iter().rev().find(|&&(_, x, y, w, h)| {
                i.mouse_x >= x && i.mouse_x < x + w && i.mouse_y >= y && i.mouse_y < y + h
            })
        {
            pick(rt, id, x, y, i);
            return true;
        }
        match i.last_pressed_key {
            Some("KeyF") => {
                rt.hud_edit.collapsed = false;
                rt.hud_library = Some(super::HudLibrary::new(i.now_secs));
                rt.invalidate();
                return true;
            }
            Some(key @ ("ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown"))
                if !rt.hud_edit.selection.is_empty() =>
            {
                rt.hud_edit.pending = Some(Snapshot::capture(rt));
                align_selection(rt, i, key);
                return true;
            }
            Some("KeyZ" | "KeyY") => {
                let redo = i.last_pressed_key == Some("KeyY") || i.shift_down;
                history(rt, redo, i.now_secs);
                return true;
            }
            Some("KeyG") => {
                rt.hud_edit.pending = Some(Snapshot::capture(rt));
                apply(rt, HudAction::Group, i);
                return true;
            }
            Some("KeyA") => {
                rt.hud_edit.selection = rt.hud_rects.iter().map(|r| r.0).collect();
                rt.editing_selected = rt.hud_edit.selection.first().copied();
                rt.invalidate();
                return true;
            }
            _ => {}
        }
    }
    // Snapshot once at gesture start. Intermediate drag frames allocate nothing.
    if rt.hud_edit.pending.is_none()
        && (i.left_pressed
            || i.right_pressed
            || i.left_released
            || i.scroll_delta != 0
            || i.enter_pressed
            || i.last_pressed_key.is_some()
            || i.paste_text.is_some()
            || !i.typed_chars.is_empty())
    {
        rt.hud_edit.pending = Some(Snapshot::capture(rt));
    }
    false
}
/// Move one widget or group against the viewport. For a multi-selection,
/// use the combined bounds and translate each existing group as a unit.
fn align_selection(rt: &mut OverlayRuntime, i: &OverlayInput<'_>, key: &str) {
    let (sw, sh) = (i.display_width as f32, i.display_height as f32);
    if sw <= 0. || sh <= 0. {
        return;
    }
    let ids = &rt.hud_edit.selection;
    if ids.iter().any(|&id| rt.store.profile().get(id).locked) {
        rt.push_toast("Unlock the selection to align it", i.now_secs);
        return;
    }
    let rects: Vec<_> = rt
        .hud_rects
        .iter()
        .copied()
        .filter(|r| ids.contains(&r.0))
        .collect();
    if rects.is_empty() {
        return;
    }
    let axis = usize::from(matches!(key, "ArrowUp" | "ArrowDown"));
    let fraction = if i.shift_down {
        0.5
    } else if matches!(key, "ArrowLeft" | "ArrowUp") {
        0.
    } else {
        1.
    };
    let mut groups = Vec::new();
    let mut visited = BTreeSet::new();
    for &(id, ..) in &rects {
        if visited.contains(&id) {
            continue;
        }
        let group = members(rt, id);
        visited.extend(group.iter().copied());
        if let Some(area) = bounds(rects.iter().copied().filter(|r| group.contains(&r.0))) {
            groups.push((group, area));
        }
    }
    let frame = if groups.len() > 1 {
        bounds(rects.iter().copied()).unwrap()
    } else {
        [12., 12., (sw - 24.).max(0.), (sh - 24.).max(0.)]
    };
    let profile = rt.store.profile_mut();
    for (group, area) in groups {
        let delta = frame[axis] - area[axis] + fraction * (frame[axis + 2] - area[axis + 2]);
        for &(id, x, y, w, h) in &rects {
            if !group.contains(&id) {
                continue;
            }
            let mut pos = [x, y];
            pos[axis] = (pos[axis] + delta).clamp(0., [sw - w, sh - h][axis].max(0.));
            let cfg = profile.get_mut(id);
            if axis == 0 {
                cfg.x = pos[0] / sw;
            } else {
                cfg.y = pos[1] / sh;
            }
            cfg.anchor = infer_anchor(pos[0], pos[1], w, h, sw, sh);
            if !cfg.pin.and_then(|p|p.parent).is_some_and(|parent|group.contains(&parent)) {
                super::links::place(cfg,(id,pos[0],pos[1],w,h),&rt.hud_rects,[sw,sh]);
            }
        }
    }
    rt.active_guides.clear();
    rt.mark_changed(i.now_secs);
}

pub(super) fn finish(rt: &mut OverlayRuntime) {
    if rt.dragging_hud.is_some()
        || rt.resizing_hud.is_some()
        || rt.dragging_slider.is_some()
        || rt.color_picker.is_some()
        || rt.hud_library.as_ref().is_some_and(|lib| lib.dragging())
    {
        return;
    }
    if let Some(before) = rt.hud_edit.pending.take()
        && rt.hud_edit.profile == rt.store.active_profile
        && before.changed(rt)
    {
        if rt.hud_edit.undo.len() >= 64 {
            rt.hud_edit.undo.pop_front();
        }
        rt.hud_edit.undo.push_back(before);
        rt.hud_edit.redo.clear();
    }
}

fn history(rt: &mut OverlayRuntime, redo: bool, now: f64) {
    rt.hud_edit.pending = None;
    let last = if redo {
        rt.hud_edit.redo.pop()
    } else {
        rt.hud_edit.undo.pop_back()
    };
    let Some(last) = last else {
        return;
    };
    let current = Snapshot::capture(rt);
    if redo {
        rt.hud_edit.undo.push_back(current);
    } else {
        rt.hud_edit.redo.push(current);
    }
    last.restore(rt);
    clear_selection(rt);
    rt.mark_changed(now);
}
pub(super) fn clear_selection(rt: &mut OverlayRuntime) {
    rt.editing_selected = None;
    rt.hud_edit.linking=false;
    rt.hud_edit.selection.clear();
    rt.hud_edit.origins.clear();
    rt.dragging_hud = None;
    rt.active_guides.clear();
}
fn members(rt: &OverlayRuntime, id: ModId) -> BTreeSet<ModId> {
    let p = rt.store.profile();
    let mut ids = p
        .hud_groups
        .iter()
        .find(|g| g.contains(&id))
        .cloned()
        .unwrap_or_default();
    ids.retain(|&m| p.library.includes(m) && library::visible(m, p.get(m)));
    ids.insert(id);
    ids
}
pub(super) fn targets(rt: &OverlayRuntime, id: ModId) -> BTreeSet<ModId> {
    if rt.editing_selected == Some(id) && rt.hud_edit.selection.contains(&id) {
        rt.hud_edit.selection.clone()
    } else {
        members(rt, id)
    }
}
pub(super) fn select(rt: &mut OverlayRuntime, id: ModId) {
    rt.editing_selected = Some(id);
    rt.hud_edit.selection = members(rt, id);
}
pub(super) fn is_group(rt: &OverlayRuntime) -> bool {
    let ids = &rt.hud_edit.selection;
    ids.len() > 1
        && rt
            .store
            .profile()
            .hud_groups
            .iter()
            .any(|g| ids.is_subset(g))
}

pub(super) fn pick(rt: &mut OverlayRuntime, id: ModId, x: f32, y: f32, i: &OverlayInput<'_>) {
    if i.ctrl_down {
        let set = members(rt, id);
        if rt.hud_edit.selection.contains(&id) {
            rt.hud_edit.selection.retain(|m| !set.contains(m));
            rt.editing_selected = rt.hud_edit.selection.first().copied();
        } else {
            rt.hud_edit.selection.extend(set);
            rt.editing_selected = Some(id);
        }
    } else {
        if !rt.hud_edit.selection.contains(&id) {
            select(rt, id);
        }
        rt.editing_selected = Some(id);
        let selected = &rt.hud_edit.selection;
        if selected.iter().any(|&m| rt.store.profile().get(m).locked) {
            rt.push_toast("Unlock the selection to move it", i.now_secs);
        } else {
            rt.hud_edit.moved = false;
            rt.hud_edit.origins = rt
                .hud_rects
                .iter()
                .copied()
                .filter(|r| selected.contains(&r.0))
                .collect();
            rt.dragging_hud = Some(HudDragState {
                id,
                grab_off_x: i.mouse_x - x,
                grab_off_y: i.mouse_y - y,
            });
        }
    }
    rt.invalidate();
}

pub(super) fn bounds(rects: impl Iterator<Item = Rect>) -> Option<[f32; 4]> {
    let mut a = [
        f32::INFINITY,
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NEG_INFINITY,
    ];
    for (_, x, y, w, h) in rects {
        a = [a[0].min(x), a[1].min(y), a[2].max(x + w), a[3].max(y + h)];
    }
    a[0].is_finite()
        .then_some([a[0], a[1], a[2] - a[0], a[3] - a[1]])
}

pub(super) fn drag(
    rt: &mut OverlayRuntime,
    ui: &OverlayUiState,
    i: &OverlayInput<'_>,
    d: HudDragState,
) {
    // A quick drag may deliver the last movement and button-up together.
    if (i.left_down && !i.left_released) || (i.left_released && (i.mouse_x!=0. || i.mouse_y!=0.)) {
        position_drag(rt,ui,i,d);
    }
    if !i.left_down || i.left_released {
        rt.dragging_hud = None;
        rt.active_guides.clear();
        rt.hud_edit.origins.clear();
    }
}

fn position_drag(rt:&mut OverlayRuntime,ui:&OverlayUiState,i:&OverlayInput<'_>,d:HudDragState) {
    let screen = [i.display_width as f32, i.display_height as f32];
    let [sw, sh] = screen;
    if sw <= 0. || sh <= 0. {
        return;
    }
    let rects = &rt.hud_edit.origins;
    let Some(&(_, ox, oy, ..)) = rects.iter().find(|r| r.0 == d.id) else {
        return;
    };
    let Some([l, t, w, h]) = bounds(rects.iter().copied()) else {
        return;
    };
    if !rt.hud_edit.moved
        && (i.mouse_x - d.grab_off_x - ox).hypot(i.mouse_y - d.grab_off_y - oy) < 2.
    {
        return;
    }
    rt.hud_edit.moved = true;
    let raw_x = (l + i.mouse_x - d.grab_off_x - ox).clamp(0., (sw - w).max(0.));
    let raw_y = (t + i.mouse_y - d.grab_off_y - oy).clamp(0., (sh - h).max(0.));
    let (nx, ny, guides) = if rt.store.prefs.snapping && !i.shift_down {
        let others: Vec<_> = rt
            .hud_rects
            .iter()
            .copied()
            .filter(|r| !rt.hud_edit.selection.iter().any(|&selected|
                super::links::follows(rt.store.profile(),r.0,selected)))
            .collect();
        super::snap::solve(d.id,[raw_x,raw_y,w,h],screen,
            &others,&ui.last_vanilla_ghosts,&rt.active_guides)
    } else {
        (raw_x, raw_y, Vec::new())
    };
    let auto=if rects.len()==1 {
        super::snap::stack(rt.store.profile(),(d.id,nx,ny,w,h),&rt.hud_rects,
            super::overlay_ui_scale(i.display_width,i.display_height),&guides)
    }else{None};
    rt.active_guides = guides;
    let profile = rt.store.profile_mut();
    for &(id, x, y, ww, hh) in rects {
        let c = profile.get_mut(id);
        let (x, y) = (x + nx - l, y + ny - t);
        c.x = (x / sw).clamp(0., 1.);
        c.y = (y / sh).clamp(0., 1.);
        c.anchor = infer_anchor(x, y, ww, hh, sw, sh);
        if rects.len()==1 && (c.pin.is_none() || c.pin.is_some_and(|p|p.stack)) {
            c.pin=auto;
        }else if !c.pin.and_then(|p|p.parent).is_some_and(|parent|rt.hud_edit.selection.contains(&parent)) {
            super::links::place(c,(id,x,y,ww,hh),&rt.hud_rects,screen);
        }
    }
    rt.mark_changed(i.now_secs);
}

pub(super) fn scale(rt: &mut OverlayRuntime, id: ModId, direction: i8, i: &OverlayInput<'_>) {
    if !rt.hud_edit.selection.contains(&id) {
        select(rt, id);
    }
    let ids = &rt.hud_edit.selection;
    if ids.len() <= 1 {
        resize::nudge(rt, id, direction, i.now_secs);
        return;
    }
    if ids.iter().any(|&id| rt.store.profile().get(id).locked) {
        return;
    }
    let (sw, sh) = (i.display_width as f32, i.display_height as f32);
    if sw <= 0. || sh <= 0. {
        return;
    }
    let rects: Vec<_> = rt
        .hud_rects
        .iter()
        .copied()
        .filter(|r| ids.contains(&r.0))
        .collect();
    let Some([l, t, w, h]) = bounds(rects.iter().copied()) else {
        return;
    };
    if w <= 0. || h <= 0. {
        return;
    }
    let lead = rt
        .store
        .profile()
        .get(id)
        .scale
        .clamp(resize::MIN_SCALE, resize::MAX_SCALE);
    let mut ratio = 1. + 0.05 * direction.signum() as f32 / lead;
    for &m in ids {
        let s = rt
            .store
            .profile()
            .get(m)
            .scale
            .clamp(resize::MIN_SCALE, resize::MAX_SCALE);
        ratio = ratio.clamp(resize::MIN_SCALE / s, resize::MAX_SCALE / s);
    }
    ratio = ratio.min(sw / w).min(sh / h);
    let x = l.min(sw - w * ratio);
    let y = t.min(sh - h * ratio);
    let transformed:Vec<_>=rects.iter().map(|&(m,ox,oy,mw,mh)|
        (m,x+(ox-l)*ratio,y+(oy-t)*ratio,mw*ratio,mh*ratio)).chain(
        rt.hud_rects.iter().filter(|r|!ids.contains(&r.0)).copied()).collect();
    for (m, ox, oy, mw, mh) in rects {
        let c = rt.store.profile_mut().get_mut(m);
        c.scale = (c.scale * ratio).clamp(resize::MIN_SCALE, resize::MAX_SCALE);
        let (nx, ny) = (x + (ox - l) * ratio, y + (oy - t) * ratio);
        c.x = (nx / sw).clamp(0., 1.);
        c.y = (ny / sh).clamp(0., 1.);
        c.anchor = infer_anchor(nx, ny, mw * ratio, mh * ratio, sw, sh);
        super::links::place(c,(m,nx,ny,mw*ratio,mh*ratio),&transformed,[sw,sh]);
    }
    rt.mark_changed(i.now_secs);
}

pub(super) fn apply(rt: &mut OverlayRuntime, action: HudAction, i: &OverlayInput<'_>) {
    use HudAction::*;
    let now = i.now_secs;
    match action {
        Attach | PivotX | PivotY => {
            let Some(id) = rt.editing_selected else{return};
            let cfg=rt.store.profile().get(id);
            if cfg.locked {rt.push_toast("Unlock the widget first",now);return;}
            if action==Attach && cfg.pin.and_then(|p|p.parent).is_none(){
                rt.hud_edit.linking=true;
                rt.invalidate();
            } else {
                let axis=match action {PivotX=>Some(0),PivotY=>Some(1),_=>None};
                super::links::change(rt,i,None,axis);
            }
            return;
        }
        Tools | Collapse | Search => {
            if action == Tools {
                rt.hud_edit.tools = !rt.hud_edit.tools;
            }
            if action == Collapse {
                rt.hud_edit.collapsed = !rt.hud_edit.collapsed;
                rt.hud_library = None;
            }
            if action == Search {
                rt.hud_library = Some(super::HudLibrary::new(i.now_secs));
                rt.hud_edit.collapsed = false;
            }
            rt.invalidate();
            return;
        }
        Merge => {
            let p = rt.store.profile_mut();
            p.merge_backgrounds = !p.merge_backgrounds;
        }
        Group => {
            if rt.hud_edit.selection.len() < 2 {
                return;
            }
            let ungroup = is_group(rt);
            let mut ids = rt.hud_edit.selection.clone();
            let p = rt.store.profile_mut();
            p.hud_groups.retain(|g| {
                if g.is_disjoint(&ids) {
                    true
                } else {
                    ids.extend(g);
                    false
                }
            });
            if !ungroup {
                p.hud_groups.push(ids);
            } else if let Some(primary) = rt.editing_selected {
                select(rt, primary);
            }
        }
        _ => {
            let Some(primary) = rt.editing_selected else {
                return;
            };
            let ids = targets(rt, primary);
            let base = rt.store.profile().get(primary).clone();
            let accent = rt.store.accent_rgb();
            let profile = rt.store.profile_mut();
            for id in ids {
                let c = profile.get_mut(id);
                match action {
                    Font(choice) => c.style.set_font(choice),
                    Shadow => c.style.text_shadow = !base.style.text_shadow,
                    Outline => c.style.text_outline = !base.style.text_outline,
                    Border => {
                        let next = (base.val(Field::Border) + 1) % 5;
                        c.set(Field::Border, next);
                        if next > 0 && c.style.edge_color == [0; 3] {
                            c.style.edge_color = accent;
                        }
                    }
                    Background => c.style.show_bg = !base.style.show_bg,
                    Gradient => {
                        c.style.gradient_end = if base.style.gradient_end.is_some() {
                            None
                        } else {
                            Some(accent)
                        };
                        if c.style.gradient_end.is_some() {
                            c.style.show_bg = true;
                        }
                    }
                    Match => {
                        c.style = base.style;
                        for f in [
                            Field::Padding,
                            Field::Border,
                            Field::BorderAlpha,
                            Field::Radius,
                            Field::FontSize,
                            Field::Align,
                            Field::Blur,
                        ] {
                            c.set(f, base.val(f));
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }
    rt.mark_changed(now);
}

pub(super) fn scene(rt: &OverlayRuntime) -> Option<usize> {
    match rt.hud_edit.scenario {
        1 => Some(0),
        2 => Some(3),
        3 => Some(1),
        _ => None,
    }
}

pub(super) fn telemetry(tel: &OverlayTelemetry, scene: usize) -> OverlayTelemetry {
    let mut t = tel.clone();
    let tick = (tel.elapsed_secs.max(0.) * 20.) as i32;
    let wave = (tel.elapsed_secs * 2.).sin() as f32;
    t.key_w = true;
    t.key_a = wave > 0.4;
    t.key_d = wave < -0.4;
    t.key_lmb = scene == 1 && tick % 4 < 2;
    t.key_rmb = scene == 2 && tick % 6 < 3;
    t.key_space = scene == 2 && tick % 16 < 5;
    t.sprinting_vanilla = scene != 2;
    t.fps = match scene {
        1 => 220.,
        2 => 340.,
        _ => 84.,
    } + wave * 8.;
    t.ping_ms = if scene == 3 {
        190 + tick % 45
    } else {
        24 + tick % 7
    };
    t.last_reach_age_secs = if scene == 1 { 0.1 } else { 10. };
    t.last_reach_blocks = 2.7 + wave * 0.18;
    t.combo_count = if scene == 1 {
        2 + (tick / 8 % 6) as u32
    } else {
        0
    };
    t.pos_x = if scene == 2 {
        68.
    } else {
        115. + (tick % 300) as f64 / 4.
    };
    t.pos_y = if scene == 2 { 93. } else { 64. };
    t.pos_z = -218.;
    t.yaw_deg = wave * 90.;
    for (index, count) in t.resource_counts.iter_mut().enumerate() {
        *count = if scene == 2 {
            64 - (tick / 5 % 32) as u16
        } else {
            (8 + index) as u16
        };
    }
    t.potions = match scene {
        1 => vec![
            PotionTelemetry {
                id: 1,
                name: "Speed".into(),
                amplifier: 1,
                duration_ticks: 600 - tick % 580,
                color_rgb: [104, 168, 242],
            },
            PotionTelemetry {
                id: 5,
                name: "Strength".into(),
                amplifier: 0,
                duration_ticks: 200 - tick % 180,
                color_rgb: [246, 115, 98],
            },
        ],
        2 => vec![PotionTelemetry {
            id: 3,
            name: "Haste".into(),
            amplifier: 1,
            duration_ticks: 1200 - tick % 600,
            color_rgb: [255, 205, 98],
        }],
        _ => vec![PotionTelemetry {
            id: 2,
            name: "Slowness".into(),
            amplifier: 0,
            duration_ticks: 150 - tick % 130,
            color_rgb: [137, 155, 192],
        }],
    };
    for (j, name) in ["HELM", "CHEST", "LEGS", "BOOTS"].into_iter().enumerate() {
        let left = if scene == 3 {
            6 + j as i32 * 3
        } else {
            95 - j as i32 * 12 - tick / 10 % 21
        };
        t.armor[j] = Some(ArmorPieceTelemetry {
            short_name: name,
            durability_frac: left as f32 / 100.,
            remaining: left,
            max_durability: 100,
        });
    }
    t
}
