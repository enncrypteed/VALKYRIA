//! Chat history, wrapped display lines and hit testing.
use super::*;
use std::collections::VecDeque;

/// A single rendered chat line stored in `GuiNewChat.drawnChatLines` (index `0` = bottom/newest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractiveChatLine {
    pub spans: Vec<ChatSpan>,
    pub line_id: i32,
}

impl InteractiveChatLine {
    /// Creates a rendered line from `spans` with `line_id = 0`.
    pub fn new(spans: Vec<ChatSpan>) -> Self {
        Self { spans, line_id: 0 }
    }

    /// Creates a rendered line with an explicit vanilla `line_id`.
    pub fn with_id(spans: Vec<ChatSpan>, line_id: i32) -> Self {
        Self { spans, line_id }
    }

    /// Returns the total vanilla pixel width of this line.
    pub fn width_px(&self) -> u32 {
        self.spans.iter().map(measure_span_width).sum()
    }
}

/// Exact vanilla 1.8.9 `GuiNewChat` max retained history lines (`100`).
pub const INTERACTIVE_CHAT_MAX_LINES: usize = 100;

/// Unwrapped original chat message stored in `GuiNewChat.chatLines` for `refreshChat()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractiveChatEntry {
    pub spans: Vec<ChatSpan>,
    pub updated_counter: i32,
    pub line_id: i32,
}

/// Wrapped chat line stored in `GuiNewChat.drawnChatLines` alongside its tick counter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InteractiveDrawnLine {
    pub line: InteractiveChatLine,
    pub updated_counter: i32,
}

/// Visible line returned by [`InteractiveChatLog::visible_drawn_lines`] with exact `GuiNewChat.drawChat` alpha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VisibleInteractiveLine<'a> {
    pub drawn: &'a InteractiveDrawnLine,
    /// Vanilla 1.8.9 alpha byte (`4..=255`, already scaled by `chatOpacity * 0.9 + 0.1`).
    pub alpha_u8: u8,
}

/// Exact 1-to-1 stateful port of `net.minecraft.client.gui.GuiNewChat` preserving `ClickEvent`,
/// `HoverEvent`, and `insertion` across line wrapping (`setChatLine`), chat box resizes
/// (`refreshChat`), scrolling (`scroll` / `isScrolled`), `line_id` replacement (`deleteChatLine`),
/// 200-tick fade-out (`drawChat`), and pixel-accurate hit-testing (`getChatComponent`).
#[derive(Debug, Clone, Default)]
pub struct InteractiveChatLog {
    chat_lines: Vec<InteractiveChatEntry>,
    drawn_chat_lines: Vec<InteractiveDrawnLine>,
    scroll_pos: usize,
    is_scrolled: bool,
}

impl InteractiveChatLog {
    /// Creates an empty `InteractiveChatLog`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Current scroll offset in wrapped lines (`0` = bottom / newest).
    pub fn scroll_pos(&self) -> usize {
        self.scroll_pos
    }

    /// Mirrors `GuiNewChat.isScrolled` (becomes `true` when messages arrive while scrolled up).
    pub fn is_scrolled(&self) -> bool {
        self.is_scrolled
    }

    /// Unwrapped original messages (index `0` = newest, capped at 100).
    pub fn chat_lines(&self) -> &[InteractiveChatEntry] {
        &self.chat_lines
    }

    /// Wrapped display lines (index `0` = bottom-most / newest, capped at 100).
    pub fn drawn_chat_lines(&self) -> &[InteractiveDrawnLine] {
        &self.drawn_chat_lines
    }

    /// Clears all chat history and resets scroll state (`GuiNewChat.clearChatMessages`).
    pub fn clear(&mut self) {
        self.drawn_chat_lines.clear();
        self.chat_lines.clear();
        self.reset_scroll();
    }

    /// Resets scroll back to the bottom (`GuiNewChat.resetScroll`).
    pub fn reset_scroll(&mut self) {
        self.scroll_pos = 0;
        self.is_scrolled = false;
    }

    /// Mirrors `GuiNewChat.printChatMessage(IChatComponent)`.
    pub fn print_chat_message(
        &mut self,
        spans: Vec<ChatSpan>,
        update_counter: i32,
        layout: &ChatHitTestLayout,
    ) {
        self.print_chat_message_with_optional_deletion(spans, 0, update_counter, layout);
    }

    /// Mirrors `GuiNewChat.printChatMessageWithOptionalDeletion(IChatComponent, int)`.
    pub fn print_chat_message_with_optional_deletion(
        &mut self,
        spans: Vec<ChatSpan>,
        line_id: i32,
        update_counter: i32,
        layout: &ChatHitTestLayout,
    ) {
        self.set_chat_line(spans, line_id, update_counter, false, layout);
    }

    /// Exact port of `GuiNewChat.setChatLine(IChatComponent, int, int, boolean)`.
    pub fn set_chat_line(
        &mut self,
        spans: Vec<ChatSpan>,
        line_id: i32,
        update_counter: i32,
        display_only: bool,
        layout: &ChatHitTestLayout,
    ) {
        if line_id != 0 {
            if display_only {
                self.drawn_chat_lines.retain(|l| l.line.line_id != line_id);
            } else {
                self.delete_chat_line(line_id);
            }
        }

        let wrap_width = layout.effective_width().max(1) as u32;
        let wrapped = wrap_interactive_spans(&spans, wrap_width);

        for mut line in wrapped {
            if layout.chat_open && self.scroll_pos > 0 {
                self.is_scrolled = true;
                self.scroll(1, layout);
            }
            line.line_id = line_id;
            self.drawn_chat_lines.insert(
                0,
                InteractiveDrawnLine {
                    line,
                    updated_counter: update_counter,
                },
            );
        }

        while self.drawn_chat_lines.len() > INTERACTIVE_CHAT_MAX_LINES {
            self.drawn_chat_lines.pop();
        }

        if !display_only {
            self.chat_lines.insert(
                0,
                InteractiveChatEntry {
                    spans,
                    updated_counter: update_counter,
                    line_id,
                },
            );
            while self.chat_lines.len() > INTERACTIVE_CHAT_MAX_LINES {
                self.chat_lines.pop();
            }
        }
    }

    /// Exact port of `GuiNewChat.deleteChatLine(int)` (`GuiNewChat.java:226-245`).
    pub fn delete_chat_line(&mut self, line_id: i32) {
        self.drawn_chat_lines.retain(|l| l.line.line_id != line_id);
        if let Some(pos) = self.chat_lines.iter().position(|e| e.line_id == line_id) {
            self.chat_lines.remove(pos);
        }
    }

    /// Exact port of `GuiNewChat.refreshChat()` (`GuiNewChat.java:143-151`): re-wraps all
    /// retained `chatLines` for the current `layout` width while preserving `ClickEvent`/`HoverEvent`.
    pub fn refresh_chat(&mut self, layout: &ChatHitTestLayout) {
        self.drawn_chat_lines.clear();
        self.reset_scroll();
        let snapshot = self.chat_lines.clone();
        for entry in snapshot.into_iter().rev() {
            self.set_chat_line(
                entry.spans,
                entry.line_id,
                entry.updated_counter,
                true,
                layout,
            );
        }
    }

    /// Exact port of `GuiNewChat.scroll(int)` (`GuiNewChat.java:168-179`).
    pub fn scroll(&mut self, amount: isize, layout: &ChatHitTestLayout) {
        let line_count = layout.line_count() as isize;
        let total = self.drawn_chat_lines.len() as isize;
        let mut next = (self.scroll_pos as isize) + amount;
        if next > total - line_count {
            next = total - line_count;
        }
        if next <= 0 {
            self.scroll_pos = 0;
            self.is_scrolled = false;
        } else {
            self.scroll_pos = next as usize;
        }
    }

    /// Exact port of `GuiNewChat.getChatComponent(int mouseX, int mouseY)` (`GuiNewChat.java:181-220`).
    pub fn get_chat_component(
        &self,
        mouse_x_px: i32,
        mouse_y_px: i32,
        layout: &ChatHitTestLayout,
    ) -> Option<ChatComponentHitResult> {
        let mut effective_layout = *layout;
        effective_layout.scroll_pos = self.scroll_pos;
        let lines: Vec<InteractiveChatLine> = self
            .drawn_chat_lines
            .iter()
            .map(|d| d.line.clone())
            .collect();
        hit_test_chat_component(&lines, mouse_x_px, mouse_y_px, &effective_layout)
    }

    /// Returns visible wrapped lines (bottom-to-top, newest first) with exact `GuiNewChat.drawChat`
    /// 200-tick -> 20-tick quadratic fade alpha scaled by `chat_opacity * 0.9 + 0.1` (`> 3` cutoff).
    pub fn visible_drawn_lines(
        &self,
        current_tick: i32,
        chat_open: bool,
        chat_opacity: f32,
        line_count: usize,
    ) -> Vec<VisibleInteractiveLine<'_>> {
        let opacity_scale = if chat_opacity.is_finite() {
            chat_opacity.clamp(0.0, 1.0) * 0.9 + 0.1
        } else {
            1.0
        };
        let mut out = Vec::new();
        let mut idx = 0usize;
        while idx + self.scroll_pos < self.drawn_chat_lines.len() && idx < line_count {
            let drawn = &self.drawn_chat_lines[idx + self.scroll_pos];
            let age = current_tick.wrapping_sub(drawn.updated_counter);
            if age < 200 || chat_open {
                let base_alpha = if chat_open {
                    255i32
                } else if age < 0 {
                    255i32
                } else {
                    let t = ((1.0 - (age as f64) / 200.0) * 10.0).clamp(0.0, 1.0);
                    (255.0 * t * t) as i32
                };
                let alpha_u8 = ((base_alpha as f32) * opacity_scale) as i32;
                if alpha_u8 > 3 {
                    out.push(VisibleInteractiveLine {
                        drawn,
                        alpha_u8: alpha_u8.clamp(0, 255) as u8,
                    });
                }
            }
            idx += 1;
        }
        out
    }
}

/// Wraps a sequence of [`ChatSpan`]s to `max_width` GUI pixels using vanilla 1.8.9 `ascii.png`
/// widths while preserving `style`, `click_event`, `hover_event`, and `insertion` across line
/// breaks (matching `GuiUtilRenderComponents.splitText`).
///
/// Returned lines are ordered top-to-bottom; when pushing into `drawnChatLines` (newest-first
/// at index `0`), push each returned line onto the front in iteration order, matching
/// `GuiNewChat.setChatLine`.
pub(crate) fn wrap_interactive_spans(spans: &[ChatSpan], max_width: u32) -> Vec<InteractiveChatLine> {
    if max_width == 0 {
        return vec![InteractiveChatLine::new(spans.to_vec())];
    }

    let trim_to_width = |text: &str, limit: u32, bold: bool| -> usize {
        let mut width = 0u32;
        let mut end = 0usize;
        for (idx, ch) in text.char_indices() {
            let cw = ascii_char_width(ch, bold);
            if width + cw > limit {
                break;
            }
            width += cw;
            end = idx + ch.len_utf8();
        }
        end
    };

    let mut current_line_width = 0u32;
    let mut current_line: Vec<ChatSpan> = Vec::new();
    let mut lines: Vec<InteractiveChatLine> = Vec::new();
    let mut queue: VecDeque<ChatSpan> = spans.iter().cloned().collect();

    while let Some(span) = queue.pop_front() {
        let mut text = span.text;
        let inherited = InheritedStyle {
            style: span.style,
            click_event: span.click_event,
            hover_event: span.hover_event,
            insertion: span.insertion,
        };
        let mut had_newline = false;
        let mut finish_line = false;

        if let Some(nl_idx) = text.find('\n') {
            let after = text[nl_idx + 1..].to_owned();
            text.truncate(nl_idx);
            if !after.is_empty() {
                queue.push_front(ChatSpan {
                    text: after,
                    style: inherited.style,
                    click_event: inherited.click_event.clone(),
                    hover_event: inherited.hover_event.clone(),
                    insertion: inherited.insertion.clone(),
                });
            }
            had_newline = true;
            finish_line = true;
        }

        let mut span_width = measure_str_width(&text, inherited.style.bold);
        let mut piece = text.as_str();

        if current_line_width + span_width > max_width {
            let avail = max_width.saturating_sub(current_line_width);
            let mut split_at = trim_to_width(&text, avail, inherited.style.bold);

            if split_at < text.len() {
                let head = &text[..split_at];
                let mut rem_start = split_at;

                if let Some(space_idx) = head.rfind(' ') {
                    if measure_str_width(&text[..space_idx], inherited.style.bold) > 0 {
                        split_at = space_idx;
                        rem_start = space_idx;
                    } else if current_line_width > 0 && !text.contains(' ') {
                        split_at = 0;
                        rem_start = 0;
                    }
                } else if current_line_width > 0 && !text.contains(' ') {
                    split_at = 0;
                    rem_start = 0;
                }

                if split_at == 0 && current_line_width == 0 {
                    if let Some(first_ch) = text.chars().next() {
                        split_at = first_ch.len_utf8();
                        rem_start = split_at;
                    }
                }

                let rem_slice = &text[rem_start..];
                if !rem_slice.is_empty() || had_newline {
                    let mut rem = rem_slice.to_owned();
                    if had_newline {
                        rem.push('\n');
                    }
                    queue.push_front(ChatSpan {
                        text: rem,
                        style: inherited.style,
                        click_event: inherited.click_event.clone(),
                        hover_event: inherited.hover_event.clone(),
                        insertion: inherited.insertion.clone(),
                    });
                }
            }

            piece = &text[..split_at];
            span_width = measure_str_width(piece, inherited.style.bold);
            finish_line = true;
        }

        if current_line_width + span_width <= max_width || current_line.is_empty() {
            current_line_width += span_width;
            push_interactive_span(&mut current_line, piece, &inherited);
        } else {
            finish_line = true;
        }

        if finish_line {
            lines.push(InteractiveChatLine::new(current_line));
            current_line = Vec::new();
            current_line_width = 0;
        }
    }

    lines.push(InteractiveChatLine::new(current_line));
    lines
}

/// Viewport and chat-box parameters matching `GuiNewChat.getChatComponent`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChatHitTestLayout {
    /// Whether the chat GUI (`GuiChat`) is currently open. Hit-testing always returns `None` when closed.
    pub chat_open: bool,
    /// GUI scale factor (`ScaledResolution.getScaleFactor()`, clamped to `>= 1`).
    pub scale_factor: i32,
    /// Chat scale multiplier (`gameSettings.chatScale`, typically `0.0..=1.0`, clamped to `>= 0.01`).
    pub chat_scale: f32,
    /// Chat box width in scaled GUI pixels (`GuiNewChat.getChatWidth()`, default `320`).
    pub chat_width: u32,
    /// Chat box height in scaled GUI pixels (`GuiNewChat.getChatHeight()`, default `180`).
    pub chat_height: u32,
    /// Current scroll offset in lines (`0` = anchored at bottom/newest line).
    pub scroll_pos: usize,
}

impl Default for ChatHitTestLayout {
    fn default() -> Self {
        Self {
            chat_open: true,
            scale_factor: 1,
            chat_scale: 1.0,
            chat_width: 320,
            chat_height: 180,
            scroll_pos: 0,
        }
    }
}

impl ChatHitTestLayout {
    /// Number of visible lines (`GuiNewChat.getLineCount() = chat_height / 9`).
    pub fn line_count(&self) -> usize {
        (self.chat_height as i32 / INTERACTIVE_FONT_HEIGHT).max(0) as usize
    }

    /// Effective chat width in unscaled font pixels (`floor(chat_width / chat_scale)`).
    pub fn effective_width(&self) -> i32 {
        let scale = self.chat_scale.max(0.01);
        (self.chat_width as f32 / scale).floor() as i32
    }
}

/// Result of a successful chat hit-test over a rendered [`InteractiveChatLine`] using LWJGL
/// framebuffer coordinates (`hit_test_chat_component`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatComponentHitResult {
    /// Index into `drawn_lines` (`0` = bottom-most / newest line; includes `scroll_pos`).
    pub line_index: usize,
    /// 0-based visible row from the bottom of the chat box (`0..line_count`).
    pub visible_row: usize,
    /// Index of the hovered [`ChatSpan`] inside `drawn_lines[line_index].spans`.
    pub span_index: usize,
    /// Cloned hovered [`ChatSpan`] containing its text, style, `click_event`, `hover_event`, and `insertion`.
    pub span: ChatSpan,
    /// Start X coordinate of the matched span in chat-local font pixels (inclusive).
    pub span_x_start: i32,
    /// End X coordinate of the matched span in chat-local font pixels (exclusive).
    pub span_x_end: i32,
    /// Mouse X coordinate transformed into chat-local font pixels.
    pub local_x: i32,
    /// Mouse Y coordinate transformed into chat-local font pixels (bottom-up).
    pub local_y: i32,
}

/// Exact 1-to-1 mirror of `GuiNewChat.getChatComponent(int mouseX, int mouseY)`.
///
/// `mouse_x_px` and `mouse_y_px` use LWJGL/OpenGL framebuffer coordinates (`x` left-to-right,
/// `y` bottom-to-top, matching `Mouse.getX()` and `Mouse.getY()` passed into `GuiNewChat`).
/// `drawn_lines` is ordered newest-first (`drawn_lines[0]` is the bottom-most line).
pub(super) fn hit_test_chat_component(
    drawn_lines: &[InteractiveChatLine],
    mouse_x_px: i32,
    mouse_y_px: i32,
    layout: &ChatHitTestLayout,
) -> Option<ChatComponentHitResult> {
    if !layout.chat_open {
        return None;
    }

    let scale_factor = layout.scale_factor.max(1);
    let chat_scale = layout.chat_scale.max(0.01);

    // Exact GuiNewChat.getChatComponent lines 188-191:
    //   int var6 = var1 / var4 - 3;
    //   int var7 = var2 / var4 - 27;
    //   var6 = MathHelper.floor_float(var6 / var5);
    //   var7 = MathHelper.floor_float(var7 / var5);
    let gui_x = mouse_x_px.div_euclid(scale_factor) - CHAT_HIT_X_OFFSET_GUI;
    let gui_y = mouse_y_px.div_euclid(scale_factor) - CHAT_HIT_Y_OFFSET_GUI;
    let local_x = (gui_x as f32 / chat_scale).floor() as i32;
    let local_y = (gui_y as f32 / chat_scale).floor() as i32;

    hit_test_chat_local(drawn_lines, local_x, local_y, layout)
}

/// Convenience wrapper for top-left window/GUI frameworks (e.g. `winit`): converts top-left
/// framebuffer `mouse_y_top_px` (`0` at top of window) to bottom-up LWJGL `mouse_y_px`
/// (`display_height_px - 1 - mouse_y_top_px`) before calling [`hit_test_chat_component`].
#[cfg(test)]
pub(super) fn hit_test_chat_component_top_left(
    drawn_lines: &[InteractiveChatLine],
    mouse_x_px: i32,
    mouse_y_top_px: i32,
    display_height_px: i32,
    layout: &ChatHitTestLayout,
) -> Option<ChatComponentHitResult> {
    let mouse_y_bottom_px = display_height_px - 1 - mouse_y_top_px;
    hit_test_chat_component(drawn_lines, mouse_x_px, mouse_y_bottom_px, layout)
}

/// Hit-tests already-transformed chat-local font pixel coordinates (`local_x >= 0`, `local_y >= 0`
/// measured upward from the bottom of line `0`) against `drawn_lines`.
pub(super) fn hit_test_chat_local(
    drawn_lines: &[InteractiveChatLine],
    local_x: i32,
    local_y: i32,
    layout: &ChatHitTestLayout,
) -> Option<ChatComponentHitResult> {
    if !layout.chat_open || local_x < 0 || local_y < 0 {
        return None;
    }

    let visible_count = layout.line_count().min(drawn_lines.len());
    if visible_count == 0 {
        return None;
    }

    if local_x > layout.effective_width() {
        return None;
    }

    let visible_row = (local_y / INTERACTIVE_FONT_HEIGHT) as usize;
    if visible_row >= visible_count {
        return None;
    }

    let line_index = visible_row.checked_add(layout.scroll_pos)?;
    let line = drawn_lines.get(line_index)?;

    let mut x_cursor = 0i32;
    for (span_index, span) in line.spans.iter().enumerate() {
        let span_width = measure_span_width(span) as i32;
        let next_x = x_cursor + span_width;
        // Exact GuiNewChat.getChatComponent line 205: `if (var11 > var6) return var13;`
        if next_x > local_x {
            return Some(ChatComponentHitResult {
                line_index,
                visible_row,
                span_index,
                span: span.clone(),
                span_x_start: x_cursor,
                span_x_end: next_x,
                local_x,
                local_y,
            });
        }
        x_cursor = next_x;
    }

    None
}

/// Resolved vanilla 1.8.9 click action returned by [`hit_test_visible_chat`] and
/// [`hit_test_visible_interactive_chat`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedChatClick {
    /// Open a validated `http://` or `https://` URL.
    OpenUrl(String),
    /// Open a trusted client-local file path (e.g. saved F2 screenshot; never parsed from JSON).
    OpenFile(String),
    /// Execute a command or send a chat message to the server.
    RunCommand(String),
    /// Replace the chat input box text with the suggested command/text.
    SuggestCommand(String),
    /// Jump to a 1-based written-book page number.
    ChangePage(i32),
}

/// Resolved vanilla 1.8.9 hover tooltip payload returned by [`hit_test_visible_chat`] and
/// [`hit_test_visible_interactive_chat`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ResolvedChatHover {
    /// Multi-line plain tooltip lines (split on `'\n'`).
    ShowText(Vec<String>),
    /// Raw SNBT compound describing an `ItemStack`.
    ShowItem(String),
    /// Achievement or statistic ID (e.g. `"achievement.mineWood"`).
    ShowAchievement(String),
    /// Raw SNBT compound describing an entity.
    ShowEntity(String),
}

/// Result of GUI-space bottom-up visible chat hit-testing (`GuiNewChat.getChatComponent`
/// adapted to top-left GUI coordinates).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatHitResult {
    /// 0-based index into the visible `messages` / `lines` slice (`0` = bottom-most line).
    pub message_index: usize,
    /// 0-based index of the hit span inside that line.
    pub span_index: usize,
    /// Exact text of the hit span.
    pub text: String,
    /// Resolved click action, if any.
    pub click: Option<ResolvedChatClick>,
    /// Resolved hover payload, if any.
    pub hover: Option<ResolvedChatHover>,
    /// Shift-click insertion text, if any (`GuiScreen.handleComponentClick` shift-click).
    pub insertion: Option<String>,
}

/// Converts a parsed [`ClickEvent`] into a [`ResolvedChatClick`], validating `open_url` schemes
/// (`http`/`https` only) and parsing `change_page` integers cleanly.
pub(super) fn resolve_click_event(click: &ClickEvent) -> Option<ResolvedChatClick> {
    match click {
        ClickEvent::OpenUrl(url) => validate_chat_url(url)
            .ok()
            .map(|u| ResolvedChatClick::OpenUrl(u.to_owned())),
        ClickEvent::OpenFile(path) if !path.is_empty() => {
            Some(ResolvedChatClick::OpenFile(path.clone()))
        }
        ClickEvent::OpenFile(_) => None,
        ClickEvent::RunCommand(cmd) => Some(ResolvedChatClick::RunCommand(cmd.clone())),
        ClickEvent::SuggestCommand(cmd) => Some(ResolvedChatClick::SuggestCommand(cmd.clone())),
        ClickEvent::ChangePage(page) => page
            .trim()
            .parse::<i32>()
            .ok()
            .map(ResolvedChatClick::ChangePage),
    }
}

/// Converts a parsed [`HoverEvent`] into a [`ResolvedChatHover`].
fn resolve_hover_event(hover: &HoverEvent) -> ResolvedChatHover {
    match hover {
        HoverEvent::ShowText(spans) => {
            let lines = split_spans_by_newline(spans)
                .into_iter()
                .map(|line| chat_spans_to_plain_text(&line))
                .collect();
            ResolvedChatHover::ShowText(lines)
        }
        HoverEvent::ShowItem(snbt) => ResolvedChatHover::ShowItem(snbt.clone()),
        HoverEvent::ShowAchievement(id) => ResolvedChatHover::ShowAchievement(id.clone()),
        HoverEvent::ShowEntity(snbt) => ResolvedChatHover::ShowEntity(snbt.clone()),
    }
}

fn locate_visible_chat_row(
    line_count: usize,
    chat_left_gui: f32,
    chat_bottom_gui: f32,
    line_height_gui: f32,
    chat_width_gui: f32,
    mouse_x_gui: f32,
    mouse_y_gui: f32,
) -> Option<(usize, f32)> {
    if line_count == 0
        || !chat_left_gui.is_finite()
        || !chat_bottom_gui.is_finite()
        || !line_height_gui.is_finite()
        || !chat_width_gui.is_finite()
        || !mouse_x_gui.is_finite()
        || !mouse_y_gui.is_finite()
        || line_height_gui <= 0.0
        || chat_width_gui <= 0.0
    {
        return None;
    }

    let rel_x = mouse_x_gui - chat_left_gui;
    if rel_x < 0.0 || rel_x >= chat_width_gui {
        return None;
    }

    for row in 0..line_count {
        let row_bottom = chat_bottom_gui - (row as f32) * line_height_gui;
        let row_top = row_bottom - line_height_gui;
        if mouse_y_gui >= row_top && mouse_y_gui < row_bottom {
            return Some((row, rel_x));
        }
    }

    None
}

fn detect_url_click_at_x(text: &str, bold: bool, span_local_x: f32) -> Option<ResolvedChatClick> {
    if !text.contains("://") || span_local_x < 0.0 {
        return None;
    }

    let mut x = 0.0f32;
    let mut chars = text.char_indices().peekable();
    while let Some(&(start_byte, ch)) = chars.peek() {
        if ch.is_whitespace() {
            x += ascii_char_width(ch, bold) as f32;
            chars.next();
            continue;
        }

        let token_start_x = x;
        let mut end_byte = start_byte;
        while let Some(&(idx, c)) = chars.peek() {
            if c.is_whitespace() {
                break;
            }
            x += ascii_char_width(c, bold) as f32;
            end_byte = idx + c.len_utf8();
            chars.next();
        }

        let raw_token = &text[start_byte..end_byte];
        let trimmed_start = raw_token.trim_start_matches(['(', '[', '{', '<', '"', '\'']);
        let leading_trimmed = &raw_token[..raw_token.len() - trimmed_start.len()];
        let candidate = trimmed_start.trim_end_matches(['.', ',', ';', ':', '!', '?', ')', ']', '}', '>', '"', '\'']);

        let url_start_x = token_start_x + measure_str_width(leading_trimmed, bold) as f32;
        let url_end_x = url_start_x + measure_str_width(candidate, bold) as f32;

        if span_local_x >= url_start_x
            && span_local_x < url_end_x
            && validate_chat_url(candidate).is_ok()
        {
            return Some(ResolvedChatClick::OpenUrl(candidate.to_owned()));
        }
    }

    None
}

/// Hit-tests visible [`crate::ChatMessage`] lines laid out bottom-up from `chat_bottom_gui`
/// (index `0` at `[chat_bottom_gui - line_height_gui, chat_bottom_gui)`), using exact vanilla
/// 1.8.9 [`ascii_char_width`] glyph metrics to identify the message row and horizontal span
/// under `(mouse_x_gui, mouse_y_gui)`, and detecting clickable `http`/`https` URLs within the hit span.
pub fn hit_test_visible_chat(
    messages: &[&crate::ChatMessage],
    chat_left_gui: f32,
    chat_bottom_gui: f32,
    line_height_gui: f32,
    chat_width_gui: f32,
    mouse_x_gui: f32,
    mouse_y_gui: f32,
) -> Option<ChatHitResult> {
    hit_test_chat_with_wings(messages,chat_left_gui,chat_bottom_gui,line_height_gui,
        chat_width_gui,mouse_x_gui,mouse_y_gui,0.,false)
}

pub fn hit_test_chat_with_wings(
    messages: &[&crate::ChatMessage],
    chat_left_gui:f32, chat_bottom_gui:f32, line_height_gui:f32, chat_width_gui:f32,
    mouse_x_gui:f32, mouse_y_gui:f32, inset:f32, show_heads:bool,
) -> Option<ChatHitResult> {
    let (message_index, rel_x) = locate_visible_chat_row(
        messages.len(),
        chat_left_gui,
        chat_bottom_gui,
        line_height_gui,
        chat_width_gui,
        mouse_x_gui,
        mouse_y_gui,
    )?;

    let message = messages[message_index];
    let rel_x = if message.client_wing {rel_x-inset} else {rel_x};
    let rel_x = if show_heads && message.player_head.is_some() {rel_x-10.} else {rel_x};
    if rel_x<0. {return None;}
    let mut x_cursor = 0.0f32;
    if !message.interactive_spans.is_empty() {
        for (span_index, span) in message.interactive_spans.iter().enumerate() {
            let span_w = measure_span_width(span) as f32;
            let next_x = x_cursor + span_w;
            if span_w > 0.0 && rel_x < next_x {
                let click = span
                    .click_event
                    .as_ref()
                    .and_then(resolve_click_event)
                    .or_else(|| detect_url_click_at_x(&span.text, span.style.bold, rel_x - x_cursor));
                let hover = span.hover_event.as_ref().map(resolve_hover_event);
                return Some(ChatHitResult {
                    message_index,
                    span_index,
                    text: span.text.clone(),
                    click,
                    hover,
                    insertion: span.insertion.clone(),
                });
            }
            x_cursor = next_x;
        }
        return None;
    }
    for (span_index, span) in message.spans.iter().enumerate() {
        let span_w = measure_str_width(&span.text, span.style.bold) as f32;
        let next_x = x_cursor + span_w;
        if span_w > 0.0 && rel_x < next_x {
            let click = detect_url_click_at_x(&span.text, span.style.bold, rel_x - x_cursor);
            return Some(ChatHitResult {
                message_index,
                span_index,
                text: span.text.clone(),
                click,
                hover: None,
                insertion: None,
            });
        }
        x_cursor = next_x;
    }

    None
}

/// Hit-tests visible [`InteractiveChatLine`]s (carrying full JSON `clickEvent` and `hoverEvent`
/// metadata on each [`ChatSpan`]) laid out bottom-up from `chat_bottom_gui`, using exact vanilla
/// 1.8.9 [`ascii_char_width`] glyph metrics.
#[cfg(test)]
pub(super) fn hit_test_visible_interactive_chat(
    lines: &[&InteractiveChatLine],
    chat_left_gui: f32,
    chat_bottom_gui: f32,
    line_height_gui: f32,
    chat_width_gui: f32,
    mouse_x_gui: f32,
    mouse_y_gui: f32,
) -> Option<ChatHitResult> {
    let (message_index, rel_x) = locate_visible_chat_row(
        lines.len(),
        chat_left_gui,
        chat_bottom_gui,
        line_height_gui,
        chat_width_gui,
        mouse_x_gui,
        mouse_y_gui,
    )?;

    let line = lines[message_index];
    let mut x_cursor = 0.0f32;
    for (span_index, span) in line.spans.iter().enumerate() {
        let span_w = measure_span_width(span) as f32;
        let next_x = x_cursor + span_w;
        if span_w > 0.0 && rel_x < next_x {
            let click = span
                .click_event
                .as_ref()
                .and_then(resolve_click_event)
                .or_else(|| detect_url_click_at_x(&span.text, span.style.bold, rel_x - x_cursor));
            let hover = span.hover_event.as_ref().map(resolve_hover_event);
            return Some(ChatHitResult {
                message_index,
                span_index,
                text: span.text.clone(),
                click,
                hover,
                insertion: span.insertion.clone(),
            });
        }
        x_cursor = next_x;
    }

    None
}
