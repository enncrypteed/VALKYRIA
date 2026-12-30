//! Interactive chat spans, inherited JSON styles and click and hover actions.

mod completion;
mod json;
mod layout;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use json::{JsonParser, JsonValue};

pub use crate::formatting::{ChatColor as SpanColor, TextStyle as SpanStyle};
pub use completion::*;
pub use layout::*;

/// Chat line ID used by `GuiChat.autocompletePlayerNames` when printing multi-match
/// tab-completion lists (`printChatMessageWithOptionalDeletion(..., 1)`), so repeated
/// Tab presses replace the previous suggestion line instead of spamming chat.
pub const AUTOCOMPLETE_CHAT_LINE_ID: i32 = 1;

/// Maximum chat input length in characters (`GuiChat.initGui`: `inputField.setMaxStringLength(100)`).
pub const CHAT_INPUT_MAX_LEN: usize = 100;

/// Vanilla 1.8.9 `FontRenderer.FONT_HEIGHT` in GUI pixels.
pub const INTERACTIVE_FONT_HEIGHT: i32 = 9;

/// Horizontal pixel offset in `GuiNewChat.getChatComponent` (`mouseX / scaleFactor - 3`).
pub const CHAT_HIT_X_OFFSET_GUI: i32 = 3;

/// Vertical bottom-up pixel offset in `GuiNewChat.getChatComponent` (`mouseY / scaleFactor - 27`).
pub const CHAT_HIT_Y_OFFSET_GUI: i32 = 27;

/// Maximum pixel wrap width for achievement descriptions in `GuiScreen.handleComponentHover`
/// (`fontRendererObj.listFormattedStringToWidth(desc, 150)`).
pub const ACHIEVEMENT_TOOLTIP_WRAP_WIDTH: u32 = 150;

/// Legacy Minecraft formatting prefix (`§`, U+00A7).
pub const LEGACY_SECTION_SIGN: char = '\u{00A7}';

/// `FontRenderer.getCharWidth(char)` widths for printable ASCII `0x20..=0x7E`,
/// derived from `assets/minecraft/textures/font/ascii.png`.
const VANILLA_ASCII_WIDTHS: [u8; 95] = [
    4, 2, 5, 6, 6, 6, 6, 3, 5, 5, 5, 6, 2, 6, 2, 6, // ' ' .. '/'
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 2, 2, 5, 6, 5, 6, // '0' .. '?'
    7, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, // '@' .. 'O'
    6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 4, 6, 4, 6, 6, // 'P' .. '_'
    3, 6, 6, 6, 6, 6, 5, 6, 6, 2, 6, 5, 3, 6, 6, 6, // '`' .. 'o'
    6, 6, 6, 6, 4, 6, 6, 6, 6, 6, 6, 5, 2, 5, 7, // 'p' .. '~'
];

/// Returns the exact vanilla 1.8.9 `ascii.png` advance width of `c` in GUI pixels,
/// adding `+1` px when `bold` is `true` and `base > 0` (matching `FontRenderer.getStringWidth`).
pub fn ascii_char_width(c: char, bold: bool) -> u32 {
    let base = match c {
        LEGACY_SECTION_SIGN | '\n' | '\r' => 0,
        ' '..='~' => VANILLA_ASCII_WIDTHS[(c as usize) - 0x20] as u32,
        _ => 6,
    };
    if bold && base > 0 { base + 1 } else { base }
}

/// Measures the pixel width of `text` rendered with constant `bold` flag using vanilla `ascii.png` widths.
pub fn measure_str_width(text: &str, bold: bool) -> u32 {
    text.chars().map(|c| ascii_char_width(c, bold)).sum()
}

/// Measures the pixel width of a [`ChatSpan`] using vanilla `ascii.png` character widths.
pub fn measure_span_width(span: &ChatSpan) -> u32 {
    measure_str_width(&span.text, span.style.bold)
}

/// Returns `true` if `c` is allowed in vanilla 1.8.9 chat input (`ChatAllowedCharacters.isAllowedCharacter`).
pub const fn is_allowed_chat_char(c: char) -> bool {
    c != LEGACY_SECTION_SIGN && c >= ' ' && c != '\x7F'
}

/// Filters out disallowed characters from `input` (`ChatAllowedCharacters.filterAllowedCharacters`).
pub fn filter_allowed_chat_chars(input: &str) -> String {
    input.chars().filter(|&c| is_allowed_chat_char(c)).collect()
}

/// Vanilla 1.8.9 `ClickEvent` actions (`net.minecraft.event.ClickEvent`).
///
/// Per `ChatStyle.Serializer.deserialize`, only actions where `shouldAllowInChat() == true`
/// (`open_url`, `run_command`, `suggest_command`, `change_page`) are accepted from untrusted JSON;
/// `open_file` (`OpenFile`) may ONLY be constructed in-memory by trusted local client code
/// (such as `ScreenShotHelper.saveScreenshot`), and `twitch_user_info` is rejected from JSON.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClickEvent {
    /// `open_url`: opens an `http`/`https` link (with optional confirmation prompt).
    OpenUrl(String),
    /// `open_file`: trusted client-local file path (e.g. F2 screenshot link); never parsed from JSON.
    OpenFile(String),
    /// `run_command`: sends a command or chat message directly to the server.
    RunCommand(String),
    /// `suggest_command`: replaces the chat input field with the suggested text.
    SuggestCommand(String),
    /// `change_page`: jumps to the specified book page number string.
    ChangePage(String),
}

impl ClickEvent {
    /// Parses a chat-allowed click event from its canonical vanilla 1.8.9 action name and value.
    pub fn from_canonical(action: &str, value: String) -> Option<Self> {
        match action {
            "open_url" => Some(Self::OpenUrl(value)),
            "run_command" => Some(Self::RunCommand(value)),
            "suggest_command" => Some(Self::SuggestCommand(value)),
            "change_page" => Some(Self::ChangePage(value)),
            // `open_file` and `twitch_user_info` have `allowedInChat == false` in 1.8.9.
            _ => None,
        }
    }
}

/// Vanilla 1.8.9 `HoverEvent` actions (`net.minecraft.event.HoverEvent`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HoverEvent {
    /// `show_text`: nested chat component rendered as a multi-line tooltip (split on `'\n'`).
    ShowText(Vec<ChatSpan>),
    /// `show_item`: SNBT compound describing an `ItemStack`.
    ShowItem(String),
    /// `show_achievement`: vanilla achievement or statistic ID (e.g. `"achievement.openInventory"`).
    ShowAchievement(String),
    /// `show_entity`: SNBT compound describing an entity (shown when `advancedItemTooltips` is enabled).
    ShowEntity(String),
}

/// A single rendered run of text with resolved formatting, click event, hover event,
/// and shift-click insertion text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatSpan {
    pub text: String,
    pub style: SpanStyle,
    pub click_event: Option<ClickEvent>,
    pub hover_event: Option<HoverEvent>,
    pub insertion: Option<String>,
}

impl ChatSpan {
    /// Creates a plain white `ChatSpan` with no interactive events.
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: SpanStyle::plain(),
            click_event: None,
            hover_event: None,
            insertion: None,
        }
    }

    /// Creates a styled `ChatSpan` with no interactive events.
    pub fn styled(text: impl Into<String>, style: SpanStyle) -> Self {
        Self {
            text: text.into(),
            style,
            click_event: None,
            hover_event: None,
            insertion: None,
        }
    }

    /// Attaches a [`ClickEvent`] to this span.
    pub fn with_click(mut self, click: ClickEvent) -> Self {
        self.click_event = Some(click);
        self
    }

    /// Attaches a [`HoverEvent`] to this span.
    pub fn with_hover(mut self, hover: HoverEvent) -> Self {
        self.hover_event = Some(hover);
        self
    }

    /// Attaches shift-click `insertion` text to this span.
    pub fn with_insertion(mut self, insertion: impl Into<String>) -> Self {
        self.insertion = Some(insertion.into());
        self
    }

    fn shares_attributes(&self, other: &InheritedStyle) -> bool {
        self.style == other.style
            && self.click_event == other.click_event
            && self.hover_event == other.hover_event
            && self.insertion == other.insertion
    }
}

/// Concatenates the unformatted plain text of a slice of [`ChatSpan`]s.
fn chat_spans_to_plain_text(spans: &[ChatSpan]) -> String {
    let total: usize = spans.iter().map(|s| s.text.len()).sum();
    let mut out = String::with_capacity(total);
    for span in spans {
        out.push_str(&span.text);
    }
    out
}

/// Serializes a slice of [`ChatSpan`]s into a legacy `§`-formatted string (matching `IChatComponent.getFormattedText`).
fn chat_spans_to_formatted_text(spans: &[ChatSpan]) -> String {
    let mut out = String::new();
    for span in spans {
        let prefix = span.style.to_legacy_prefix();
        if !prefix.is_empty() {
            out.push_str(&prefix);
        }
        out.push_str(&span.text);
        if !prefix.is_empty() {
            out.push(LEGACY_SECTION_SIGN);
            out.push('r');
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
struct InheritedStyle {
    style: SpanStyle,
    click_event: Option<ClickEvent>,
    hover_event: Option<HoverEvent>,
    insertion: Option<String>,
}

/// Parses a vanilla 1.8.9 JSON chat component into interactive [`ChatSpan`]s, preserving
/// formatting, `clickEvent`, `hoverEvent`, `insertion`, `extra` inheritance, `translate`/`with`,
/// `score`, `selector`, and inline legacy `§` codes.
///
/// Falls back to legacy `§` parsing if `input` is not valid JSON.
#[cfg(test)]
pub(crate) fn parse_interactive_chat_json(input: &str) -> Vec<ChatSpan> {
    parse_interactive_chat_json_with_lookup(input, None)
}

/// Parses a 1.8.9 JSON chat component with an optional trait-object translation lookup.
#[cfg(test)]
fn parse_interactive_chat_json_with_lookup<'a>(
    input: &str,
    lookup: Option<&dyn Fn(&str) -> Option<&'a str>>,
) -> Vec<ChatSpan> {
    parse_interactive_chat_json_with_context(input, lookup, None)
}

/// Parses a 1.8.9 JSON chat component with an optional translation lookup and an optional
/// [`crate::scoreboard::Scoreboard`] for resolving `"score"` components whose `"value"` is absent
/// or empty (matching `ChatComponentScore.getUnformattedTextForChat`), while preserving full
/// `ClickEvent`, `HoverEvent`, and `insertion` metadata.
pub fn parse_interactive_chat_json_with_context<'a>(
    input: &str,
    lookup: Option<&dyn Fn(&str) -> Option<&'a str>>,
    scoreboard: Option<&crate::scoreboard::Scoreboard>,
) -> Vec<ChatSpan> {
    let Ok(value) = JsonParser::parse(input) else {
        return parse_legacy_interactive(input, &InheritedStyle::default());
    };
    let mut out = Vec::new();
    flatten_json_component(
        &value,
        &InheritedStyle::default(),
        lookup,
        scoreboard,
        &mut out,
    );
    out
}

fn push_interactive_span(out: &mut Vec<ChatSpan>, text: &str, inherited: &InheritedStyle) {
    if text.is_empty() {
        return;
    }
    if let Some(last) = out.last_mut() {
        if last.shares_attributes(inherited) {
            last.text.push_str(text);
            return;
        }
    }
    out.push(ChatSpan {
        text: text.to_owned(),
        style: inherited.style,
        click_event: inherited.click_event.clone(),
        hover_event: inherited.hover_event.clone(),
        insertion: inherited.insertion.clone(),
    });
}

fn append_legacy_interactive(input: &str, base: &InheritedStyle, out: &mut Vec<ChatSpan>) {
    let mut current = base.clone();
    let mut buf = String::new();
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if c == LEGACY_SECTION_SIGN {
            if let Some(&next) = chars.peek() {
                if SpanStyle::is_valid_legacy_code(next) {
                    chars.next();
                    if !buf.is_empty() {
                        push_interactive_span(out, &buf, &current);
                        buf.clear();
                    }
                    current.style.apply_legacy_code(next);
                    continue;
                }
            }
        }
        buf.push(c);
    }

    if !buf.is_empty() {
        push_interactive_span(out, &buf, &current);
    }
}

fn parse_legacy_interactive(input: &str, base: &InheritedStyle) -> Vec<ChatSpan> {
    let mut out = Vec::new();
    append_legacy_interactive(input, base, &mut out);
    out
}

fn resolve_object_inherited<'a>(
    obj: &BTreeMap<String, JsonValue>,
    parent: &InheritedStyle,
    lookup: Option<&dyn Fn(&str) -> Option<&'a str>>,
    scoreboard: Option<&crate::scoreboard::Scoreboard>,
) -> InheritedStyle {
    let mut next = parent.clone();

    if let Some(color_str) = obj.get("color").and_then(JsonValue::as_str) {
        let norm: String = color_str
            .chars()
            .filter(|c| c.is_ascii_alphabetic())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        if norm == "reset" {
            next.style.color = SpanColor::White;
        } else if let Some(color) = SpanColor::from_name(color_str) {
            next.style.color = color;
        }
    }

    if let Some(b) = obj.get("bold").and_then(JsonValue::as_bool_loose) {
        next.style.bold = b;
    }
    if let Some(b) = obj.get("italic").and_then(JsonValue::as_bool_loose) {
        next.style.italic = b;
    }
    if let Some(b) = obj.get("underlined").and_then(JsonValue::as_bool_loose) {
        next.style.underlined = b;
    }
    if let Some(b) = obj.get("strikethrough").and_then(JsonValue::as_bool_loose) {
        next.style.strikethrough = b;
    }
    if let Some(b) = obj.get("obfuscated").and_then(JsonValue::as_bool_loose) {
        next.style.obfuscated = b;
    }

    if let Some(ins) = obj.get("insertion").and_then(JsonValue::as_string_loose) {
        next.insertion = Some(ins);
    }

    if let Some(click_obj) = obj.get("clickEvent").and_then(JsonValue::as_object) {
        let action = click_obj.get("action").and_then(JsonValue::as_str);
        let value = click_obj.get("value").and_then(JsonValue::as_string_loose);
        if let (Some(action), Some(value)) = (action, value) {
            if let Some(ev) = ClickEvent::from_canonical(action, value) {
                next.click_event = Some(ev);
            }
        }
    }

    if let Some(hover_obj) = obj.get("hoverEvent").and_then(JsonValue::as_object) {
        if let (Some(action), Some(val_node)) = (
            hover_obj.get("action").and_then(JsonValue::as_str),
            hover_obj.get("value"),
        ) {
            let mut hover_spans = Vec::new();
            flatten_json_component(
                val_node,
                &InheritedStyle::default(),
                lookup,
                scoreboard,
                &mut hover_spans,
            );
            let hover_ev = match action {
                "show_text" => Some(HoverEvent::ShowText(hover_spans)),
                "show_item" => Some(HoverEvent::ShowItem(chat_spans_to_plain_text(&hover_spans))),
                "show_achievement" => Some(HoverEvent::ShowAchievement(chat_spans_to_plain_text(
                    &hover_spans,
                ))),
                "show_entity" => Some(HoverEvent::ShowEntity(chat_spans_to_plain_text(
                    &hover_spans,
                ))),
                _ => None,
            };
            if let Some(ev) = hover_ev {
                next.hover_event = Some(ev);
            }
        }
    }

    next
}

fn resolve_root_inherited<'a>(
    value: &JsonValue,
    parent: &InheritedStyle,
    lookup: Option<&dyn Fn(&str) -> Option<&'a str>>,
    scoreboard: Option<&crate::scoreboard::Scoreboard>,
) -> InheritedStyle {
    match value {
        JsonValue::Object(obj) => resolve_object_inherited(obj, parent, lookup, scoreboard),
        JsonValue::Array(items) => match items.first() {
            Some(first) => resolve_root_inherited(first, parent, lookup, scoreboard),
            None => parent.clone(),
        },
        _ => parent.clone(),
    }
}

fn flatten_json_component<'a>(
    value: &JsonValue,
    parent: &InheritedStyle,
    lookup: Option<&dyn Fn(&str) -> Option<&'a str>>,
    scoreboard: Option<&crate::scoreboard::Scoreboard>,
    out: &mut Vec<ChatSpan>,
) {
    match value {
        JsonValue::String(s) => append_legacy_interactive(s, parent, out),
        JsonValue::Number(n) => append_legacy_interactive(n, parent, out),
        JsonValue::Bool(b) => append_legacy_interactive(if *b { "true" } else { "false" }, parent, out),
        JsonValue::Null => {}
        JsonValue::Array(items) => {
            let Some((first, rest)) = items.split_first() else {
                return;
            };
            let sibling_parent = resolve_root_inherited(first, parent, lookup, scoreboard);
            flatten_json_component(first, parent, lookup, scoreboard, out);
            for item in rest {
                flatten_json_component(item, &sibling_parent, lookup, scoreboard, out);
            }
        }
        JsonValue::Object(obj) => {
            let resolved = resolve_object_inherited(obj, parent, lookup, scoreboard);

            if let Some(text) = obj.get("text").and_then(JsonValue::as_string_loose) {
                append_legacy_interactive(&text, &resolved, out);
            } else if let Some(key) = obj.get("translate").and_then(JsonValue::as_str) {
                let fmt = lookup
                    .and_then(|f| f(key))
                    .or_else(|| builtin_translation(key))
                    .unwrap_or(key);
                let args: &[JsonValue] = obj
                    .get("with")
                    .and_then(JsonValue::as_array)
                    .map(Vec::as_slice)
                    .unwrap_or(&[]);
                flatten_interactive_translation(fmt, args, &resolved, lookup, scoreboard, out);
            } else if let Some(score_obj) = obj.get("score").and_then(JsonValue::as_object) {
                if let Some(val) = score_obj
                    .get("value")
                    .and_then(JsonValue::as_string_loose)
                    .filter(|s| !s.is_empty())
                {
                    append_legacy_interactive(&val, &resolved, out);
                } else if let (Some(sb), Some(name), Some(objective)) = (
                    scoreboard,
                    score_obj.get("name").and_then(JsonValue::as_str),
                    score_obj.get("objective").and_then(JsonValue::as_str),
                ) {
                    if let Some(points) = sb.get_score(name, objective) {
                        append_legacy_interactive(&points.to_string(), &resolved, out);
                    }
                }
            } else if let Some(selector) = obj.get("selector").and_then(JsonValue::as_str) {
                append_legacy_interactive(selector, &resolved, out);
            }

            if let Some(extra) = obj.get("extra").and_then(JsonValue::as_array) {
                for child in extra {
                    flatten_json_component(child, &resolved, lookup, scoreboard, out);
                }
            }
        }
    }
}

fn flatten_interactive_translation<'a>(
    format_str: &str,
    args: &[JsonValue],
    inherited: &InheritedStyle,
    lookup: Option<&dyn Fn(&str) -> Option<&'a str>>,
    scoreboard: Option<&crate::scoreboard::Scoreboard>,
    out: &mut Vec<ChatSpan>,
) {
    let bytes = format_str.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut literal_start = 0usize;
    let mut next_seq_arg = 0usize;

    while i < len {
        if bytes[i] != b'%' {
            i += 1;
            continue;
        }
        if i + 1 < len && bytes[i + 1] == b'%' {
            if i > literal_start {
                append_legacy_interactive(&format_str[literal_start..i], inherited, out);
            }
            push_interactive_span(out, "%", inherited);
            i += 2;
            literal_start = i;
            continue;
        }

        let mut cursor = i + 1;
        let digits_start = cursor;
        while cursor < len && bytes[cursor].is_ascii_digit() {
            cursor += 1;
        }
        let has_positional = cursor > digits_start && cursor < len && bytes[cursor] == b'$';
        let spec_pos = if has_positional { cursor + 1 } else { i + 1 };

        if spec_pos < len && bytes[spec_pos] == b's' {
            if i > literal_start {
                append_legacy_interactive(&format_str[literal_start..i], inherited, out);
            }
            let arg_idx = if has_positional {
                format_str[digits_start..cursor]
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1))
            } else {
                let idx = next_seq_arg;
                next_seq_arg += 1;
                Some(idx)
            };
            if let Some(idx) = arg_idx {
                if let Some(arg_val) = args.get(idx) {
                    flatten_json_component(arg_val, inherited, lookup, scoreboard, out);
                }
            }
            i = spec_pos + 1;
            literal_start = i;
        } else {
            i += 1;
        }
    }

    if literal_start < len {
        append_legacy_interactive(&format_str[literal_start..], inherited, out);
    }
}

fn builtin_translation(key: &str) -> Option<&'static str> {
    crate::component::default_translation(key)
}

/// Reason a `ClickEvent::OpenUrl` target was rejected by the vanilla 1.8.9 URL security check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UrlRejectReason {
    /// URI has no protocol scheme (e.g. `"example.com"` or `"/etc/passwd"`).
    MissingProtocol,
    /// Protocol scheme is not `"http"` or `"https"` (e.g. `"file"`, `"javascript"`, `"ftp"`).
    UnsupportedProtocol(String),
    /// Malformed URI syntax (whitespace, control characters, empty authority/host).
    InvalidSyntax,
}

/// Validates a URL exactly like `GuiScreen.handleComponentClick`:
/// - Must contain no whitespace or control characters.
/// - Must specify a valid RFC 3986 scheme.
/// - Scheme (case-insensitive) MUST be `"http"` or `"https"` (`GuiScreen.PROTOCOLS`).
/// - Must include `"://"` followed by a non-empty host/authority.
pub fn validate_chat_url(url: &str) -> Result<&str, UrlRejectReason> {
    if url.is_empty()
        || url
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '<' || c == '>')
    {
        return Err(UrlRejectReason::InvalidSyntax);
    }

    let Some(colon_idx) = url.find(':') else {
        return Err(UrlRejectReason::MissingProtocol);
    };

    let scheme = &url[..colon_idx];
    if scheme.is_empty() {
        return Err(UrlRejectReason::MissingProtocol);
    }

    let mut scheme_chars = scheme.chars();
    let Some(first) = scheme_chars.next() else {
        return Err(UrlRejectReason::MissingProtocol);
    };
    if !first.is_ascii_alphabetic()
        || !scheme_chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return Err(UrlRejectReason::InvalidSyntax);
    }

    let scheme_lower = scheme.to_ascii_lowercase();
    if scheme_lower != "http" && scheme_lower != "https" {
        return Err(UrlRejectReason::UnsupportedProtocol(scheme_lower));
    }

    let after_colon = &url[colon_idx + 1..];
    let Some(after_slashes) = after_colon.strip_prefix("//") else {
        return Err(UrlRejectReason::InvalidSyntax);
    };

    // Authority ends at first '/', '?', or '#'; host must be non-empty.
    let authority_end = after_slashes
        .find(['/', '?', '#'])
        .unwrap_or(after_slashes.len());
    let authority = &after_slashes[..authority_end];
    let host_port = authority
        .rsplit_once('@')
        .map(|(_, h)| h)
        .unwrap_or(authority);
    let host = if host_port.starts_with('[') {
        // IPv6 literal `[::1]` or `[::1]:8080`
        match host_port.find(']') {
            Some(end) if end > 1 => &host_port[1..end],
            _ => return Err(UrlRejectReason::InvalidSyntax),
        }
    } else {
        host_port.split(':').next().unwrap_or("")
    };

    if host.is_empty() {
        return Err(UrlRejectReason::InvalidSyntax);
    }

    Ok(url)
}

/// Settings and modifier state controlling [`resolve_chat_click`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatClickOptions {
    /// Mirrors `gameSettings.chatLinks` (default: `true`).
    pub chat_links_enabled: bool,
    /// Mirrors `gameSettings.chatLinksPrompt` (default: `true`).
    pub chat_links_prompt: bool,
    /// Mirrors `GuiScreen.isShiftKeyDown()` (default: `false`).
    pub shift_held: bool,
}

impl Default for ChatClickOptions {
    fn default() -> Self {
        Self {
            chat_links_enabled: true,
            chat_links_prompt: true,
            shift_held: false,
        }
    }
}

/// Action outcome produced by [`resolve_chat_click`] (`GuiScreen.handleComponentClick`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChatClickOutcome {
    /// No click action triggered (or `chat_links_enabled == false` on an `OpenUrl`).
    None,
    /// `run_command`: send this command/message to the server without adding to sent history.
    SendChat(String),
    /// `suggest_command`: replace the chat input text (`setText(text, true)`).
    FillChatInput(String),
    /// Shift-click with `insertion`: insert at cursor without replacing (`setText(text, false)`).
    InsertChatInput(String),
    /// `open_url` (validated `http`/`https`) with `chat_links_prompt == true`: show confirmation UI.
    PromptOpenUrl(String),
    /// `open_url` (validated `http`/`https`) with `chat_links_prompt == false`: open browser directly.
    OpenUrlDirect(String),
    /// `open_file`: trusted client-local file path (e.g. saved F2 screenshot).
    OpenFile(String),
    /// `change_page`: jump to the 1-based book page number.
    ChangePage(i32),
    /// `open_url` rejected by the vanilla `http`/`https`-only security check.
    RejectedUrl {
        url: String,
        reason: UrlRejectReason,
    },
}

/// Resolves a left-click on `span`, matching `GuiScreen.handleComponentClick(IChatComponent)` 1-to-1.
#[cfg(test)]
fn resolve_chat_click(span: &ChatSpan, options: ChatClickOptions) -> ChatClickOutcome {
    // Exact vanilla priority (`GuiScreen.java` lines 259-263):
    // When Shift is held, ONLY `insertion` is processed; clickEvent is skipped.
    if options.shift_held {
        return match &span.insertion {
            Some(text) => ChatClickOutcome::InsertChatInput(text.clone()),
            None => ChatClickOutcome::None,
        };
    }

    let Some(click) = &span.click_event else {
        return ChatClickOutcome::None;
    };

    match click {
        ClickEvent::OpenUrl(url) => {
            if !options.chat_links_enabled {
                return ChatClickOutcome::None;
            }
            match validate_chat_url(url) {
                Ok(_) if options.chat_links_prompt => ChatClickOutcome::PromptOpenUrl(url.clone()),
                Ok(_) => ChatClickOutcome::OpenUrlDirect(url.clone()),
                Err(reason) => ChatClickOutcome::RejectedUrl {
                    url: url.clone(),
                    reason,
                },
            }
        }
        ClickEvent::OpenFile(path) => ChatClickOutcome::OpenFile(path.clone()),
        ClickEvent::RunCommand(cmd) => ChatClickOutcome::SendChat(cmd.clone()),
        ClickEvent::SuggestCommand(text) => ChatClickOutcome::FillChatInput(text.clone()),
        ClickEvent::ChangePage(page_str) => match page_str.trim().parse::<i32>() {
            Ok(page) => ChatClickOutcome::ChangePage(page),
            Err(_) => ChatClickOutcome::None,
        },
    }
}

/// Options controlling hover tooltip generation (`GuiScreen.handleComponentHover`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ChatHoverOptions {
    /// Mirrors `gameSettings.advancedItemTooltips` (`F3+H`).
    /// Required for `HoverEvent::ShowEntity` and adds item ID footer to `HoverEvent::ShowItem`.
    pub advanced_item_tooltips: bool,
}

/// Resolved tooltip ready for `GuiScreen.drawHoveringText`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatHoverTooltip {
    /// Styled spans per tooltip line.
    pub lines: Vec<Vec<ChatSpan>>,
    /// Legacy `§`-formatted string per tooltip line.
    pub formatted_lines: Vec<String>,
    /// Unformatted plain text per tooltip line.
    pub plain_lines: Vec<String>,
    /// Maximum line pixel width using vanilla `ascii.png` widths.
    pub max_width_px: u32,
    /// Total interior tooltip height in GUI pixels (`8`, or `8 + 2 + (n - 1) * 10` for `n > 1`).
    pub height_px: u32,
}

impl ChatHoverTooltip {
    /// Builds a [`ChatHoverTooltip`] from styled lines, computing exact vanilla box metrics.
    pub fn from_styled_lines(lines: Vec<Vec<ChatSpan>>) -> Self {
        let formatted_lines: Vec<String> = lines
            .iter()
            .map(|l| chat_spans_to_formatted_text(l))
            .collect();
        let plain_lines: Vec<String> = lines.iter().map(|l| chat_spans_to_plain_text(l)).collect();
        let max_width_px = lines
            .iter()
            .map(|l| l.iter().map(measure_span_width).sum::<u32>())
            .max()
            .unwrap_or(0);
        let height_px = if lines.len() > 1 {
            8 + 2 + ((lines.len() - 1) as u32) * 10
        } else if lines.len() == 1 {
            8
        } else {
            0
        };
        Self {
            lines,
            formatted_lines,
            plain_lines,
            max_width_px,
            height_px,
        }
    }

    /// Computes clamped `(x, y)` tooltip origin in top-left GUI pixels, matching
    /// `GuiScreen.drawHoveringText` lines 137–150.
    pub fn position_on_screen(
        &self,
        mouse_x: i32,
        mouse_y: i32,
        screen_width: i32,
        screen_height: i32,
    ) -> (i32, i32) {
        let mut x = mouse_x + 12;
        let mut y = mouse_y - 12;
        let w = self.max_width_px as i32;
        let h = self.height_px as i32;
        if x + w > screen_width {
            x -= 28 + w;
        }
        if y + h + 6 > screen_height {
            y = screen_height - h - 6;
        }
        (x, y)
    }
}

/// Metadata for a vanilla 1.8.9 achievement or statistic used by `HoverEvent::ShowAchievement`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AchievementStatInfo {
    pub name: String,
    pub description: Option<String>,
    pub is_achievement: bool,
    pub is_special: bool,
}

/// Splits a sequence of [`ChatSpan`]s on literal `'\n'` characters into tooltip lines,
/// matching Guava `Splitter.on('\n').splitToList(...)` in `GuiScreen.handleComponentHover`.
fn split_spans_by_newline(spans: &[ChatSpan]) -> Vec<Vec<ChatSpan>> {
    if spans.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<Vec<ChatSpan>> = vec![Vec::new()];
    for span in spans {
        let mut parts = span.text.split('\n');
        if let Some(first) = parts.next() {
            if !first.is_empty() {
                let mut s = span.clone();
                s.text = first.to_owned();
                lines.last_mut().unwrap().push(s);
            }
        }
        for part in parts {
            lines.push(Vec::new());
            if !part.is_empty() {
                let mut s = span.clone();
                s.text = part.to_owned();
                lines.last_mut().unwrap().push(s);
            }
        }
    }
    lines
}
