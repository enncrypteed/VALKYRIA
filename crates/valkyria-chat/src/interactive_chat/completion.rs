//! Text editing and tab completion for the chat input.
use super::*;

pub use valkyria_core::BlockPos;

/// Clientbound tab-complete request matching `net.minecraft.network.play.client.C14PacketTabComplete` (`0x14`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct C14PacketTabComplete {
    /// Text prefix from index `0` up to the chat input cursor position.
    pub text: String,
    /// Block position currently under the player's crosshair, if `MovingObjectType.BLOCK`.
    pub target_block: Option<BlockPos>,
}

/// Serverbound tab-complete response matching `net.minecraft.network.play.server.S3APacketTabComplete` (`0x3A`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct S3APacketTabComplete(pub Vec<String>);

/// Suggestion list line emitted to `GuiNewChat` when multiple tab-complete candidates exist.
///
/// Mirrors `GuiNewChat.printChatMessageWithOptionalDeletion(new ChatComponentText(joined), 1)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionChatLine {
    /// Comma-separated candidate names (`"Alice, Bob, Charlie"`).
    pub text: String,
    /// Vanilla deletion/replacement ID (`1`, [`AUTOCOMPLETE_CHAT_LINE_ID`]).
    pub line_id: i32,
}

/// Result of pressing `Tab` in [`TabCompleteController::autocomplete_player_names`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabCompleteAction {
    /// Nothing to request (e.g., cursor is at index 0 / prefix is empty).
    None,
    /// Send this `C14PacketTabComplete` to the server and wait for `S3APacketTabComplete`.
    SendPacket(C14PacketTabComplete),
    /// Cycled locally to the next cached candidate without sending a new packet.
    Cycled {
        inserted: String,
        suggestion_chat_line: Option<SuggestionChatLine>,
    },
}

/// Result of handling an incoming `S3APacketTabComplete` in
/// [`TabCompleteController::on_autocomplete_response`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TabCompleteResponse {
    /// Ignored because `waiting_on_autocomplete` was `false` (e.g., user typed since pressing Tab).
    Ignored,
    /// Server returned no non-empty candidates.
    NoMatches,
    /// Server candidates shared a longer common prefix than the current partial word;
    /// expanded the word to that common prefix (exact `GuiChat.onAutocompleteResponse` behavior).
    ExpandedCommonPrefix { inserted: String },
    /// Applied the first match and entered cycling mode; includes comma-separated suggestion line
    /// when `matches.len() > 1`.
    Applied {
        inserted: String,
        suggestion_chat_line: Option<SuggestionChatLine>,
    },
}

/// UTF-8-safe chat text input buffer mirroring `GuiTextField` inside `GuiChat` (`max_length = 100`).
///
/// Cursor positions are stored as Unicode scalar (`char`) indices, matching Java `String` offsets
/// for BMP text while remaining panic-free on arbitrary UTF-8.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatInputState {
    text: String,
    cursor: usize,
    max_length: usize,
}

impl Default for ChatInputState {
    fn default() -> Self {
        Self::new()
    }
}

impl ChatInputState {
    /// Creates an empty chat input buffer with vanilla 1.8.9 `max_length = 100`.
    pub fn new() -> Self {
        Self {
            text: String::new(),
            cursor: 0,
            max_length: CHAT_INPUT_MAX_LEN,
        }
    }

    /// Creates a chat input buffer initialized with `initial` text and cursor at the end.
    pub fn with_text(initial: &str) -> Self {
        let mut state = Self::new();
        state.set_text(initial);
        state
    }

    /// Current text content.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Current cursor position as a `char` index (`0..=self.char_len()`).
    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Number of Unicode characters currently in the input field.
    pub fn char_len(&self) -> usize {
        self.text.chars().count()
    }

    /// Maximum allowed character length (default `100`).
    pub fn max_length(&self) -> usize {
        self.max_length
    }

    /// Sets the maximum allowed character length, truncating existing text if needed.
    pub fn set_max_length(&mut self, max_length: usize) {
        self.max_length = max_length;
        if self.char_len() > max_length {
            let cut = char_to_byte_index(&self.text, max_length);
            self.text.truncate(cut);
            self.cursor = self.cursor.min(max_length);
        }
    }

    /// Replaces the entire input text and moves the cursor to the end (`GuiTextField.setText`).
    pub fn set_text(&mut self, value: &str) {
        let truncated: String = value.chars().take(self.max_length).collect();
        self.cursor = truncated.chars().count();
        self.text = truncated;
    }

    /// Sets cursor position clamped to `0..=self.char_len()`.
    pub fn set_cursor(&mut self, pos: usize) {
        self.cursor = pos.min(self.char_len());
    }

    /// Returns the text slice from index `0` up to the cursor (`text.substring(0, cursorPosition)`).
    pub fn prefix_before_cursor(&self) -> &str {
        let byte_end = char_to_byte_index(&self.text, self.cursor);
        &self.text[..byte_end]
    }

    /// Exact mirror of `GuiTextField.func_146197_a(-1, cursorPosition, false)`.
    ///
    /// Walks backward from `cursor` while the preceding character is not `' '`.
    /// Note that because `skip_spaces = false`, if the cursor sits immediately after a space
    /// (e.g. `"/tp |"`), this returns `cursor` itself so the trailing space is preserved.
    pub fn word_start_before_cursor(&self) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let mut pos = self.cursor.min(chars.len());
        while pos > 0 && chars[pos - 1] != ' ' {
            pos -= 1;
        }
        pos
    }

    /// Returns the substring from `word_start_before_cursor()` to the end of the text,
    /// mirroring `GuiChat.onAutocompleteResponse`:
    /// `inputField.getText().substring(inputField.func_146197_a(-1, cursorPos, false))`.
    pub fn suffix_from_word_start(&self) -> &str {
        let start = char_to_byte_index(&self.text, self.word_start_before_cursor());
        &self.text[start..]
    }

    /// Deletes the characters in `[word_start_before_cursor()..cursor]` and places the cursor
    /// at `word_start`, matching `inputField.deleteFromCursor(wordStart - cursorPosition)`.
    pub fn delete_word_before_cursor(&mut self) {
        let word_start = self.word_start_before_cursor();
        if word_start < self.cursor {
            let start_b = char_to_byte_index(&self.text, word_start);
            let end_b = char_to_byte_index(&self.text, self.cursor);
            self.text.replace_range(start_b..end_b, "");
            self.cursor = word_start;
        }
    }

    /// Inserts `value` at the cursor after filtering through `ChatAllowedCharacters` and enforcing
    /// `max_length`, advancing the cursor by the number of characters written (`GuiTextField.writeText`).
    /// Returns the actual substring inserted.
    pub fn write_text(&mut self, value: &str) -> String {
        let filtered = filter_allowed_chat_chars(value);
        let remaining = self.max_length.saturating_sub(self.char_len());
        let to_insert: String = filtered.chars().take(remaining).collect();
        let inserted_chars = to_insert.chars().count();
        let cursor_b = char_to_byte_index(&self.text, self.cursor);
        self.text.insert_str(cursor_b, &to_insert);
        self.cursor += inserted_chars;
        to_insert
    }

    /// Types a single allowed character at the cursor. Returns `true` if inserted.
    pub fn type_char(&mut self, c: char) -> bool {
        if !is_allowed_chat_char(c) || self.char_len() >= self.max_length {
            return false;
        }
        let cursor_b = char_to_byte_index(&self.text, self.cursor);
        self.text.insert(cursor_b, c);
        self.cursor += 1;
        true
    }

    /// Deletes one character immediately before the cursor (Backspace). Returns `true` if deleted.
    pub fn backspace(&mut self) -> bool {
        if self.cursor == 0 {
            return false;
        }
        let start_b = char_to_byte_index(&self.text, self.cursor - 1);
        let end_b = char_to_byte_index(&self.text, self.cursor);
        self.text.replace_range(start_b..end_b, "");
        self.cursor -= 1;
        true
    }
}

fn char_to_byte_index(s: &str, char_idx: usize) -> usize {
    if char_idx == 0 {
        return 0;
    }
    s.char_indices()
        .nth(char_idx)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(s.len())
}

/// Computes the longest common prefix across `items`, matching Apache Commons Lang 3
/// `StringUtils.getCommonPrefix(String[])` used by `GuiChat.onAutocompleteResponse`.
pub fn longest_common_prefix(items: &[String]) -> String {
    let Some((first, rest)) = items.split_first() else {
        return String::new();
    };
    if rest.is_empty() {
        return first.clone();
    }

    let first_chars: Vec<char> = first.chars().collect();
    let mut prefix_len = first_chars.len();

    for item in rest {
        let mut matched = 0usize;
        for (a, b) in first_chars.iter().take(prefix_len).zip(item.chars()) {
            if *a == b {
                matched += 1;
            } else {
                break;
            }
        }
        prefix_len = matched;
        if prefix_len == 0 {
            return String::new();
        }
    }

    first_chars.into_iter().take(prefix_len).collect()
}

/// Exact 1-to-1 vanilla 1.8.9 `GuiChat` tab-completion state machine.
///
/// Mirrors:
/// - `GuiChat.keyTyped` (clearing `waitingOnAutocomplete` on every keypress, clearing
///   `playerNamesFound` on non-Tab keypresses)
/// - `GuiChat.autocompletePlayerNames` (requesting `C14PacketTabComplete`, cycling candidates,
///   emitting comma-separated suggestion line with `line_id = 1`)
/// - `GuiChat.sendAutocompleteRequest` (sending `C14PacketTabComplete { text, target_block }`
///   only when prefix length >= 1)
/// - `GuiChat.onAutocompleteResponse` (common-prefix expansion vs. immediate cycle entry)
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TabCompleteController {
    player_names_found: bool,
    waiting_on_autocomplete: bool,
    autocomplete_index: usize,
    found_player_names: Vec<String>,
}

impl TabCompleteController {
    /// Creates a fresh idle `TabCompleteController`.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if a `C14PacketTabComplete` is currently in flight waiting for `S3A`.
    pub fn is_waiting(&self) -> bool {
        self.waiting_on_autocomplete
    }

    /// Returns `true` if the controller currently has active cached candidates to cycle on Tab.
    pub fn has_matches(&self) -> bool {
        self.player_names_found
    }

    /// Currently cached tab-completion candidates.
    pub fn matches(&self) -> &[String] {
        &self.found_player_names
    }

    /// Index of the next candidate that will be inserted on the next Tab press.
    pub fn autocomplete_index(&self) -> usize {
        self.autocomplete_index
    }

    /// Resets tab-complete state cleanly when the user types any non-Tab character or key.
    ///
    /// Mirrors `GuiChat.keyTyped` when `keyCode != 15`:
    /// `this.waitingOnAutocomplete = false; this.playerNamesFound = false;`
    pub fn on_non_tab_key(&mut self) {
        self.waiting_on_autocomplete = false;
        self.player_names_found = false;
        self.autocomplete_index = 0;
        self.found_player_names.clear();
    }

    /// Alias for [`Self::on_non_tab_key`] for clarity when resetting on screen close or edit.
    pub fn reset(&mut self) {
        self.on_non_tab_key();
    }

    /// Convenience helper mirroring `GuiChat.keyTyped` for a normal typed character:
    /// resets tab-complete state and inserts the character into `input`.
    pub fn handle_typed_char(&mut self, input: &mut ChatInputState, c: char) -> bool {
        self.on_non_tab_key();
        input.type_char(c)
    }

    /// Convenience helper for Backspace in chat: resets tab-complete state and deletes one char.
    pub fn handle_backspace(&mut self, input: &mut ChatInputState) -> bool {
        self.on_non_tab_key();
        input.backspace()
    }

    /// Handles a `Tab` press (`keyCode == 15`), mirroring `GuiChat.keyTyped` +
    /// `GuiChat.autocompletePlayerNames`.
    ///
    /// - If cached matches are already active (`player_names_found == true`), deletes the
    ///   previous word before the cursor, wraps `autocomplete_index` back to `0` if needed,
    ///   builds the comma-separated chat suggestion line (when `matches.len() > 1`), and writes
    ///   the next match.
    /// - Otherwise, clears cached matches, resets `autocomplete_index = 0`, extracts the prefix
    ///   up to the cursor (`text[..cursor]`), and builds `C14PacketTabComplete { text, target_block }`.
    pub fn autocomplete_player_names(
        &mut self,
        input: &mut ChatInputState,
        target_block: Option<BlockPos>,
    ) -> TabCompleteAction {
        // `GuiChat.keyTyped` always clears `waitingOnAutocomplete` before invoking `autocompletePlayerNames`.
        self.waiting_on_autocomplete = false;

        if self.player_names_found {
            if self.found_player_names.is_empty() {
                self.player_names_found = false;
                return TabCompleteAction::None;
            }
            let (inserted, suggestion_chat_line) = self.apply_next_cycle(input);
            return TabCompleteAction::Cycled {
                inserted,
                suggestion_chat_line,
            };
        }

        self.found_player_names.clear();
        self.autocomplete_index = 0;

        let prefix = input.prefix_before_cursor().to_owned();
        match self.send_autocomplete_request(&prefix, target_block) {
            Some(packet) => TabCompleteAction::SendPacket(packet),
            None => TabCompleteAction::None,
        }
    }

    /// Exact mirror of `GuiChat.sendAutocompleteRequest(String prefix, String word)`.
    ///
    /// Only emits a [`C14PacketTabComplete`] when `prefix.len() >= 1`, marking
    /// `waiting_on_autocomplete = true`.
    pub fn send_autocomplete_request(
        &mut self,
        prefix: &str,
        target_block: Option<BlockPos>,
    ) -> Option<C14PacketTabComplete> {
        if prefix.is_empty() {
            return None;
        }
        self.waiting_on_autocomplete = true;
        Some(C14PacketTabComplete {
            text: prefix.to_owned(),
            target_block,
        })
    }

    /// Exact mirror of `GuiChat.onAutocompleteResponse(String[] matches)`.
    ///
    /// - If `waiting_on_autocomplete` is `false`, ignores the stale packet.
    /// - Filters out empty strings into `found_player_names`.
    /// - Computes `common = StringUtils.getCommonPrefix(matches)` and compares it
    ///   case-insensitively against the current partial word (`input.suffix_from_word_start()`):
    ///   - If `common` is non-empty and differs (case-insensitively) from the current partial word,
    ///     replaces the word before cursor with `common` without entering cycle mode yet.
    ///   - Otherwise, if `found_player_names` is non-empty, enters cycle mode
    ///     (`player_names_found = true`) and immediately applies candidate `0` (emitting the
    ///     comma-separated suggestion line when `found_player_names.len() > 1`).
    pub fn on_autocomplete_response(
        &mut self,
        packet: &S3APacketTabComplete,
        input: &mut ChatInputState,
    ) -> TabCompleteResponse {
        if !self.waiting_on_autocomplete {
            return TabCompleteResponse::Ignored;
        }

        self.waiting_on_autocomplete = false;
        self.player_names_found = false;
        self.autocomplete_index = 0;
        self.found_player_names.clear();

        for candidate in &packet.0 {
            if !candidate.is_empty() {
                self.found_player_names.push(candidate.clone());
            }
        }

        let current_word = input.suffix_from_word_start().to_owned();
        let common_prefix = longest_common_prefix(&packet.0);

        if !common_prefix.is_empty() && !current_word.eq_ignore_ascii_case(&common_prefix) {
            input.delete_word_before_cursor();
            let inserted = input.write_text(&common_prefix);
            return TabCompleteResponse::ExpandedCommonPrefix { inserted };
        }

        if !self.found_player_names.is_empty() {
            self.player_names_found = true;
            let (inserted, suggestion_chat_line) = self.apply_next_cycle(input);
            return TabCompleteResponse::Applied {
                inserted,
                suggestion_chat_line,
            };
        }

        TabCompleteResponse::NoMatches
    }

    fn apply_next_cycle(&mut self, input: &mut ChatInputState) -> (String, Option<SuggestionChatLine>) {
        input.delete_word_before_cursor();

        if self.autocomplete_index >= self.found_player_names.len() {
            self.autocomplete_index = 0;
        }

        let suggestion_chat_line = if self.found_player_names.len() > 1 {
            Some(SuggestionChatLine {
                text: self.found_player_names.join(", "),
                line_id: AUTOCOMPLETE_CHAT_LINE_ID,
            })
        } else {
            None
        };

        let candidate = self.found_player_names[self.autocomplete_index].clone();
        self.autocomplete_index += 1;
        let inserted = input.write_text(&candidate);
        (inserted, suggestion_chat_line)
    }
}
