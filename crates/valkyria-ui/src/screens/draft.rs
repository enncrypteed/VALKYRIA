use super::{CHAT_MAX_LEN, ChatInputState, char_to_byte_idx};
use crate::{ScaledResolution, quad::measure_unicode_text};
use std::collections::VecDeque;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Editing {
    anchor: Option<usize>,
    first: usize,
    drag: bool,
    last_click: Option<(u64, usize, u8)>,
    last_typing: Option<u64>,
    undo: VecDeque<Snapshot>,
    redo: Vec<Snapshot>,
}

type Snapshot = (String, usize, Option<usize>);

impl ChatInputState {
    fn snapshot(&self) -> Snapshot {
        (self.text.clone(), self.cursor, self.edit.anchor)
    }
    fn restore(&mut self, (text, cursor, anchor): Snapshot) {
        self.text = text;
        self.cursor = cursor;
        self.edit.anchor = anchor;
        self.edit.drag = false;
        self.edit.last_typing = None;
        self.history_idx = None;
    }
    fn checkpoint(&mut self) {
        if self.edit.undo.len() >= 64 {
            self.edit.undo.pop_front();
        }
        self.edit.undo.push_back(self.snapshot());
        self.edit.redo.clear();
        self.edit.last_typing = None;
    }
    pub fn undo_edit(&mut self, redo: bool) {
        if redo {
            if let Some(next) = self.edit.redo.pop() {
                self.edit.undo.push_back(self.snapshot());
                self.restore(next);
            }
        } else if let Some(prev) = self.edit.undo.pop_back() {
            self.edit.redo.push(self.snapshot());
            self.restore(prev);
        }
    }
    pub fn selection(&self) -> Option<(usize, usize)> {
        let n = self.text.chars().count();
        let a = self.edit.anchor?.min(n);
        let b = self.cursor.min(n);
        (a != b).then_some((a.min(b), a.max(b)))
    }
    pub fn selected_text(&self) -> Option<&str> {
        let (a, b) = self.selection()?;
        Some(&self.text[char_to_byte_idx(&self.text, a)..char_to_byte_idx(&self.text, b)])
    }
    pub fn select_all(&mut self) {
        self.edit.last_typing = None;
        self.edit.anchor = Some(0);
        self.cursor = self.text.chars().count();
    }
    pub fn clear_selection(&mut self) {
        self.edit.anchor = None;
        self.edit.drag = false;
        self.edit.last_typing = None;
    }
    pub fn place_cursor(&mut self, pos: usize, extend: bool) {
        self.edit.last_typing = None;
        if extend {
            self.edit.anchor.get_or_insert(self.cursor);
        } else {
            self.edit.anchor = None;
        }
        self.cursor = pos.min(self.text.chars().count());
    }
    pub fn navigate(&mut self, right: bool, shift: bool, word: Option<usize>) {
        if !shift && let Some((a, b)) = self.selection() {
            self.place_cursor(if right { b } else { a }, false);
            return;
        }
        let target = word.unwrap_or_else(|| {
            if right {
                self.cursor.saturating_add(1)
            } else {
                self.cursor.saturating_sub(1)
            }
        });
        self.place_cursor(target, shift);
    }
    fn replace(&mut self, a: usize, b: usize, s: &str, merge: bool) {
        if a == b && s.is_empty() {
            return;
        }
        if !merge {
            self.checkpoint();
        }
        let range = char_to_byte_idx(&self.text, a)..char_to_byte_idx(&self.text, b);
        self.text.replace_range(range, s);
        self.cursor = a + s.chars().count();
        self.edit.anchor = None;
        self.history_idx = None;
    }
    pub fn delete_to(&mut self, target: usize) {
        let n = self.text.chars().count();
        let c = self.cursor.min(n);
        let t = target.min(n);
        let (a, b) = self.selection().unwrap_or((t.min(c), t.max(c)));
        self.replace(a, b, "", false);
    }
    pub fn backspace(&mut self) {
        self.delete_to(self.cursor.saturating_sub(1));
    }
    pub fn delete_forward(&mut self) {
        self.delete_to(self.cursor.saturating_add(1));
    }
    pub fn push_char(&mut self, ch: char) {
        self.insert_str(ch.encode_utf8(&mut [0; 4]));
    }
    pub fn insert_str(&mut self, s: &str) {
        self.insert_chars(s.chars(), None);
    }
    pub fn insert_chars(&mut self, chars: impl Iterator<Item = char>, when: Option<u64>) {
        let n = self.text.chars().count();
        let cursor = self.cursor.min(n);
        let (a, b) = self.selection().unwrap_or((cursor, cursor));
        let room = CHAT_MAX_LEN.saturating_sub(n - (b - a));
        let value: String = chars
            .filter(|&ch| !ch.is_control() && ch != '§')
            .take(room)
            .collect();
        if value.is_empty() {
            return;
        }
        let merge = a == b
            && self
                .edit
                .last_typing
                .zip(when)
                .is_some_and(|(t, now)| now.saturating_sub(t) < 650)
            && !value.starts_with(char::is_whitespace);
        self.replace(a, b, &value, merge);
        self.edit.last_typing = when;
    }
    pub fn paste(&mut self, s: &str) {
        // Chat packets are a single line. Joining lines never submits commands.
        let mut cr = false;
        self.insert_chars(
            s.chars().filter_map(|ch| {
                let skip = cr && ch == '\n';
                cr = ch == '\r';
                if skip {
                    None
                } else if matches!(ch, '\r' | '\n' | '\t' | '\u{2028}' | '\u{2029}') {
                    Some(' ')
                } else {
                    Some(ch)
                }
            }),
            None,
        );
    }
    pub fn complete_with(&mut self, text: &str, cursor: usize) {
        if self.text != text {
            self.checkpoint();
        }
        self.text = text.chars().take(CHAT_MAX_LEN).collect();
        self.clear_selection();
        self.cursor = cursor.min(self.text.chars().count());
    }
    pub fn view_start(&self) -> usize {
        self.edit.first
    }
    pub(super) fn visible_chars(&self, res: ScaledResolution) -> (usize, usize) {
        let width = (res.scaled_width as f32 - 14.).max(16.);
        let mut widths = [0.; CHAT_MAX_LEN + 1];
        let mut n = 0;
        for c in self.text.chars().take(CHAT_MAX_LEN) {
            widths[n + 1] = widths[n] + measure_unicode_text(1., c.encode_utf8(&mut [0; 4]));
            n += 1;
        }
        let cursor = self.cursor.min(n);
        let mut first = self.edit.first.min(cursor);
        while first < cursor && widths[cursor] - widths[first] > width {
            first += 1;
        }
        while first > 0 && widths[n] - widths[first - 1] <= width {
            first -= 1;
        }
        let mut end = first;
        while end < n && widths[end + 1] - widths[first] <= width {
            end += 1;
        }
        (first, end)
    }
    pub fn scroll_to_cursor(&mut self, res: ScaledResolution) {
        self.edit.first = self.visible_chars(res).0;
    }
    pub fn pointer(
        &mut self,
        res: ScaledResolution,
        xy: [f32; 2],
        press: bool,
        held: bool,
        shift: bool,
        now: u64,
    ) -> bool {
        let [x, y] = xy.map(|v| v / res.scale_factor.max(1) as f32);
        let h = res.scaled_height as f32;
        let w = res.scaled_width as f32;
        if press {
            self.edit.drag = (h - 14. ..h - 2.).contains(&y) && (2. ..w - 2.).contains(&x);
        }
        if !self.edit.drag {
            return false;
        }
        if !press && !held {
            self.edit.drag = false;
            return true;
        }
        let (first, end) = self.visible_chars(res);
        let mut pos = first;
        let mut at = 4.;
        for ch in self.text.chars().skip(first).take(end - first) {
            let advance = measure_unicode_text(1., ch.encode_utf8(&mut [0; 4]));
            if x < at + advance * 0.5 {
                break;
            }
            at += advance;
            pos += 1;
        }
        if !press && x < 4. {
            pos = first.saturating_sub(1);
        }
        if !press && x >= w - 10. {
            pos = end + 1;
        }
        if press {
            let clicks = self
                .edit
                .last_click
                .filter(|(t, p, _)| now.saturating_sub(*t) < 360 && p.abs_diff(pos) <= 1 && !shift)
                .map_or(1, |(_, _, count)| count % 3 + 1);
            self.edit.last_click = Some((now, pos, clicks));
            if clicks == 3 {
                self.select_all();
                self.edit.drag = false;
            } else if clicks == 2 && !self.text.is_empty() {
                let chars: Vec<_> = self.text.chars().collect();
                let mut a = pos.min(chars.len() - 1);
                let mut b = a + 1;
                let space = chars[a].is_whitespace();
                while a > 0 && chars[a - 1].is_whitespace() == space {
                    a -= 1;
                }
                while b < chars.len() && chars[b].is_whitespace() == space {
                    b += 1;
                }
                self.place_cursor(a, false);
                self.place_cursor(b, true);
                self.edit.drag = false;
            } else {
                self.place_cursor(pos, shift);
            }
        } else {
            self.place_cursor(pos, true);
        }
        self.edit.drag &= held;
        self.scroll_to_cursor(res);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replace_unicode_at_limit_and_undo_after_paste() {
        let mut d = ChatInputState::new();
        d.open_with(&"Ж".repeat(100));
        d.place_cursor(95, true);
        d.paste("hello world");
        assert_eq!(d.text, format!("{}hello", "Ж".repeat(95)));
        d.undo_edit(false);
        assert_eq!(d.selected_text(), Some("ЖЖЖЖЖ"));
        d.undo_edit(true);
        assert_eq!(d.cursor, 100);
        d.select_all();
        d.paste("hello\r\nПривет\tworld");
        assert_eq!(d.text, "hello Привет world");
        d.place_cursor(6, false);
        d.place_cursor(12, true);
        d.delete_forward();
        assert_eq!(d.text, "hello  world");
        d.undo_edit(false);
        d.insert_str("друг");
        d.undo_edit(true);
        assert_eq!(d.text, "hello друг world");
        d.submit();
        d.undo_edit(false);
        assert!(d.text.is_empty());
    }
    #[test]
    fn mouse_drag_word_line_and_scroll() {
        let res = ScaledResolution::new(640, 480, 2, false);
        let mut d = ChatInputState::new();
        d.open_with("One two three");
        let p = |v: &str| [(4. + measure_unicode_text(1., v)) * 2., 464.];
        assert!(!d.pointer(res, [12., 50.], true, true, false, 0));
        assert!(d.pointer(res, p("One two"), true, true, false, 300));
        d.pointer(res, p("One "), false, true, false, 340);
        d.pointer(res, p("One "), false, false, false, 380);
        assert_eq!(d.selected_text(), Some("two"));
        d.pointer(res, p("One t"), true, false, false, 1000);
        d.pointer(res, p("One t"), true, false, false, 1100);
        assert_eq!(d.selected_text(), Some("two"));
        d.pointer(res, p("One t"), true, false, false, 1200);
        assert_eq!(d.selected_text(), Some("One two three"));
        d.open_with(&"W".repeat(100));
        d.scroll_to_cursor(res);
        let first = d.view_start();
        assert!(first > 0);
        d.pointer(res, p(""), true, true, false, 2000);
        assert_eq!(d.cursor, first);
        d.pointer(res, [0., 464.], false, true, false, 2030);
        assert_eq!(d.view_start(), first - 1);
        assert_eq!(d.selected_text(), Some("W"));
    }
}
