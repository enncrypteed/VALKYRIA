mod tooltips;
use tooltips::resolve_chat_hover;

use super::*;

// Tab-Complete Controller (`GuiChat.java`)

#[test]
fn tab_complete_empty_prefix_sends_nothing() {
    let mut ctrl = TabCompleteController::new();
    let mut input = ChatInputState::new();
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, Some(BlockPos::new(10, 64, -5))),
        TabCompleteAction::None
    );
    assert!(!ctrl.is_waiting());
    assert!(!ctrl.has_matches());
}

#[test]
fn tab_complete_extracts_prefix_up_to_cursor_with_target_block() {
    let mut ctrl = TabCompleteController::new();
    let mut input = ChatInputState::with_text("/setblock ~ ~ ~ sto extra_after_cursor");
    input.set_cursor(19); // right after "sto"

    let target = Some(BlockPos::new(100, 70, -42));
    let action = ctrl.autocomplete_player_names(&mut input, target);
    assert_eq!(
        action,
        TabCompleteAction::SendPacket(C14PacketTabComplete {
            text: "/setblock ~ ~ ~ sto".to_owned(),
            target_block: target,
        })
    );
    assert!(ctrl.is_waiting());

    // Single match expands via common prefix without printing a suggestion list
    let resp = ctrl.on_autocomplete_response(
        &S3APacketTabComplete(vec!["minecraft:stone".to_owned()]),
        &mut input,
    );
    assert_eq!(
        resp,
        TabCompleteResponse::ExpandedCommonPrefix {
            inserted: "minecraft:stone".to_owned()
        }
    );
    assert_eq!(input.text(), "/setblock ~ ~ ~ minecraft:stone extra_after_cursor");
    assert_eq!(input.cursor(), 31);
    assert!(!ctrl.is_waiting());
}

#[test]
fn tab_complete_common_prefix_then_cycle_and_print_suggestions() {
    let mut ctrl = TabCompleteController::new();
    let mut input = ChatInputState::with_text("/tp S");

    // 1st Tab: sends C14("/tp S")
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, None),
        TabCompleteAction::SendPacket(C14PacketTabComplete {
            text: "/tp S".to_owned(),
            target_block: None,
        })
    );

    // Server replies ["Steve", "Stewart"] -> common prefix "Ste" > "S" -> expands to "/tp Ste"
    assert_eq!(
        ctrl.on_autocomplete_response(
            &S3APacketTabComplete(vec!["Steve".to_owned(), "Stewart".to_owned()]),
            &mut input,
        ),
        TabCompleteResponse::ExpandedCommonPrefix {
            inserted: "Ste".to_owned(),
        }
    );
    assert_eq!(input.text(), "/tp Ste");
    assert!(!ctrl.has_matches());

    // 2nd Tab: sends C14("/tp Ste")
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, None),
        TabCompleteAction::SendPacket(C14PacketTabComplete {
            text: "/tp Ste".to_owned(),
            target_block: None,
        })
    );

    // Server replies ["Steve", "Stewart"] -> common prefix "Ste" == current word -> cycles.
    assert_eq!(
        ctrl.on_autocomplete_response(
            &S3APacketTabComplete(vec!["Steve".to_owned(), "Stewart".to_owned()]),
            &mut input,
        ),
        TabCompleteResponse::Applied {
            inserted: "Steve".to_owned(),
            suggestion_chat_line: Some(SuggestionChatLine {
                text: "Steve, Stewart".to_owned(),
                line_id: AUTOCOMPLETE_CHAT_LINE_ID,
            }),
        }
    );
    assert_eq!(input.text(), "/tp Steve");
    assert!(ctrl.has_matches());

    // 3rd Tab: cycles locally to "Stewart" without sending C14
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, None),
        TabCompleteAction::Cycled {
            inserted: "Stewart".to_owned(),
            suggestion_chat_line: Some(SuggestionChatLine {
                text: "Steve, Stewart".to_owned(),
                line_id: AUTOCOMPLETE_CHAT_LINE_ID,
            }),
        }
    );
    assert_eq!(input.text(), "/tp Stewart");

    // 4th Tab: wraps back to "Steve"
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, None),
        TabCompleteAction::Cycled {
            inserted: "Steve".to_owned(),
            suggestion_chat_line: Some(SuggestionChatLine {
                text: "Steve, Stewart".to_owned(),
                line_id: AUTOCOMPLETE_CHAT_LINE_ID,
            }),
        }
    );
    assert_eq!(input.text(), "/tp Steve");
}

#[test]
fn tab_complete_after_trailing_space_preserves_space_and_resets_on_typing() {
    let mut ctrl = TabCompleteController::new();
    let mut input = ChatInputState::with_text("/msg ");

    // Trailing space: word_start == cursor (5), so "/msg " stays intact
    assert_eq!(input.word_start_before_cursor(), 5);
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, None),
        TabCompleteAction::SendPacket(C14PacketTabComplete {
            text: "/msg ".to_owned(),
            target_block: None,
        })
    );

    let resp = ctrl.on_autocomplete_response(
        &S3APacketTabComplete(vec!["Alex".to_owned(), "Bob".to_owned()]),
        &mut input,
    );
    assert_eq!(
        resp,
        TabCompleteResponse::Applied {
            inserted: "Alex".to_owned(),
            suggestion_chat_line: Some(SuggestionChatLine {
                text: "Alex, Bob".to_owned(),
                line_id: 1,
            }),
        }
    );
    assert_eq!(input.text(), "/msg Alex");

    // User types a space -> resets cycling cleanly
    assert!(ctrl.handle_typed_char(&mut input, ' '));
    assert_eq!(input.text(), "/msg Alex ");
    assert!(!ctrl.has_matches());
    assert!(!ctrl.is_waiting());

    // Next Tab sends a fresh C14 request for "/msg Alex "
    assert_eq!(
        ctrl.autocomplete_player_names(&mut input, None),
        TabCompleteAction::SendPacket(C14PacketTabComplete {
            text: "/msg Alex ".to_owned(),
            target_block: None,
        })
    );

    // User types 'h' BEFORE S3A arrives -> stale S3A is ignored.
    assert!(ctrl.handle_typed_char(&mut input, 'h'));
    assert!(!ctrl.is_waiting());
    assert_eq!(
        ctrl.on_autocomplete_response(
            &S3APacketTabComplete(vec!["stale".to_owned()]),
            &mut input,
        ),
        TabCompleteResponse::Ignored
    );
    assert_eq!(input.text(), "/msg Alex h");
}

#[test]
fn tab_complete_respects_100_char_cap_and_filters_disallowed_chars() {
    let mut input = ChatInputState::with_text(&"a".repeat(95));
    let inserted = input.write_text("§c1234567890\n");
    // '§' and '\n' filtered out, only 5 chars fit (`c1234`)
    assert_eq!(inserted, "c1234");
    assert_eq!(input.char_len(), CHAT_INPUT_MAX_LEN);
}

// Interactive JSON Chat Parser (`ClickEvent`, `HoverEvent`, inheritance)

#[test]
fn parse_interactive_json_extracts_all_click_and_hover_events_with_inheritance() {
    let json = r#"{
        "text": "[INFO] ",
        "color": "gold",
        "insertion": "@admin",
        "extra": [
            {
                "text": "Visit Site",
                "color": "aqua",
                "underlined": true,
                "clickEvent": { "action": "open_url", "value": "https://hypixel.net" },
                "hoverEvent": {
                    "action": "show_text",
                    "value": {
                        "text": "Line 1\n",
                        "color": "yellow",
                        "extra": [{ "text": "Line 2", "color": "gray" }]
                    }
                },
                "extra": [{ "text": " (now)" }]
            },
            {
                "text": " [Play]",
                "color": "green",
                "clickEvent": { "action": "run_command", "value": "/play bedwars" }
            },
            {
                "text": " [Msg]",
                "color": "yellow",
                "clickEvent": { "action": "suggest_command", "value": "/msg Notch " }
            },
            {
                "text": " [P2]",
                "clickEvent": { "action": "change_page", "value": "2" }
            },
            {
                "text": " [BlockedFile]",
                "clickEvent": { "action": "open_file", "value": "/etc/passwd" }
            }
        ]
    }"#;

    let spans = parse_interactive_chat_json(json);
    assert_eq!(
        chat_spans_to_plain_text(&spans),
        "[INFO] Visit Site (now) [Play] [Msg] [P2] [BlockedFile]"
    );

    // Span 0: "[INFO] "
    assert_eq!(spans[0].text, "[INFO] ");
    assert_eq!(spans[0].style.color, SpanColor::Gold);
    assert_eq!(spans[0].insertion.as_deref(), Some("@admin"));
    assert!(spans[0].click_event.is_none());

    // Span 1: "Visit Site (now)" (child inherited Aqua + Underlined + click + hover + insertion -> merged!)
    assert_eq!(spans[1].text, "Visit Site (now)");
    assert_eq!(spans[1].style.color, SpanColor::Aqua);
    assert!(spans[1].style.underlined);
    assert_eq!(
        spans[1].click_event,
        Some(ClickEvent::OpenUrl("https://hypixel.net".to_owned()))
    );
    assert_eq!(spans[1].insertion.as_deref(), Some("@admin"));
    match &spans[1].hover_event {
        Some(HoverEvent::ShowText(hover_spans)) => {
            assert_eq!(chat_spans_to_plain_text(hover_spans), "Line 1\nLine 2");
            assert_eq!(hover_spans[0].style.color, SpanColor::Yellow);
            assert_eq!(hover_spans[1].style.color, SpanColor::Gray);
        }
        other => panic!("expected ShowText, got {other:?}"),
    }

    // Span 2: " [Play]"
    assert_eq!(
        spans[2].click_event,
        Some(ClickEvent::RunCommand("/play bedwars".to_owned()))
    );

    // Span 3: " [Msg]"
    assert_eq!(
        spans[3].click_event,
        Some(ClickEvent::SuggestCommand("/msg Notch ".to_owned()))
    );

    // Span 4: " [P2]"
    assert_eq!(
        spans[4].click_event,
        Some(ClickEvent::ChangePage("2".to_owned()))
    );

    // Span 5: " [BlockedFile]" -> open_file is NOT allowed in chat JSON.
    assert_eq!(spans[5].text, " [BlockedFile]");
    assert_eq!(spans[5].click_event, None);
}

#[test]
fn parse_interactive_json_item_and_achievement_translate_components() {
    let json = r#"{
        "translate": "chat.type.achievement",
        "with": [
            "Steve",
            {
                "translate": "chat.square_brackets",
                "color": "green",
                "hoverEvent": {
                    "action": "show_achievement",
                    "value": "achievement.mineWood"
                },
                "with": ["Getting Wood"]
            }
        ]
    }"#;

    let spans = parse_interactive_chat_json(json);
    assert_eq!(
        chat_spans_to_plain_text(&spans),
        "Steve has just earned the achievement [Getting Wood]"
    );
    assert!(spans[0].hover_event.is_none());
    assert_eq!(spans[1].text, "[Getting Wood]");
    assert_eq!(
        spans[1].hover_event,
        Some(HoverEvent::ShowAchievement("achievement.mineWood".to_owned()))
    );

    let item_json = r#"{
        "text": "[Excalibur]",
        "color": "aqua",
        "hoverEvent": {
            "action": "show_item",
            "value": "{id:\"minecraft:diamond_sword\",Count:1b,tag:{display:{Name:\"§bExcalibur\",Lore:[0:\"§7Sharpness V\",1:\"§6Mythic\"]}}}"
        }
    }"#;
    let item_spans = parse_interactive_chat_json(item_json);
    assert_eq!(item_spans.len(), 1);
    assert!(matches!(item_spans[0].hover_event, Some(HoverEvent::ShowItem(_))));
}

// Chat Hit-Testing (`GuiNewChat.getChatComponent`)

#[test]
fn hit_test_exact_vanilla_ascii_widths_and_span_boundaries() {
    // Build line 0: "ii" (2+2=4px), " " (4px), "@W" (7+6=13px, bold => 8+7=15px)
    let spans = vec![
        ChatSpan::plain("ii").with_click(ClickEvent::RunCommand("/one".to_owned())),
        ChatSpan::plain(" "),
        ChatSpan::styled(
            "@W",
            SpanStyle {
                bold: true,
                ..SpanStyle::plain()
            },
        )
        .with_click(ClickEvent::OpenUrl("https://example.com".to_owned())),
    ];
    assert_eq!(measure_span_width(&spans[0]), 4);
    assert_eq!(measure_span_width(&spans[1]), 4);
    assert_eq!(measure_span_width(&spans[2]), 15);

    let lines = vec![InteractiveChatLine::new(spans)];
    let layout = ChatHitTestLayout {
        chat_open: true,
        scale_factor: 1,
        chat_scale: 1.0,
        chat_width: 320,
        chat_height: 180,
        scroll_pos: 0,
    };

    // Origin in LWJGL bottom-up pixels at scale_factor=1 is (3, 27).
    // local_x = 0..=3 -> span 0 ("ii")
    let hit0 = hit_test_chat_component(&lines, 3 + 0, 27 + 0, &layout).unwrap();
    assert_eq!(hit0.span_index, 0);
    assert_eq!(hit0.span.text, "ii");
    assert_eq!((hit0.span_x_start, hit0.span_x_end), (0, 4));

    let hit0_last = hit_test_chat_component(&lines, 3 + 3, 27 + 8, &layout).unwrap();
    assert_eq!(hit0_last.span_index, 0);

    // local_x = 4..=7 -> span 1 (" ")
    let hit1 = hit_test_chat_component(&lines, 3 + 4, 27 + 4, &layout).unwrap();
    assert_eq!(hit1.span_index, 1);
    assert_eq!(hit1.span.text, " ");

    // local_x = 8..=22 -> span 2 ("@W" bold, width 15)
    let hit2_first = hit_test_chat_component(&lines, 3 + 8, 27 + 4, &layout).unwrap();
    assert_eq!(hit2_first.span_index, 2);
    assert_eq!(hit2_first.span.text, "@W");
    assert_eq!((hit2_first.span_x_start, hit2_first.span_x_end), (8, 23));

    let hit2_last = hit_test_chat_component(&lines, 3 + 22, 27 + 4, &layout).unwrap();
    assert_eq!(hit2_last.span_index, 2);

    // local_x = 23 -> past end of text -> None
    assert!(hit_test_chat_component(&lines, 3 + 23, 27 + 4, &layout).is_none());

    // Below chat box (mouse_y = 26 -> local_y = -1) -> None
    assert!(hit_test_chat_component(&lines, 3 + 0, 26, &layout).is_none());

    // Left of chat box (mouse_x = 2 -> local_x = -1) -> None
    assert!(hit_test_chat_component(&lines, 2, 27, &layout).is_none());

    // Above line 0 when only 1 line exists (mouse_y = 27 + 9 -> row 1 >= 1) -> None
    assert!(hit_test_chat_component(&lines, 3 + 0, 27 + 9, &layout).is_none());

    // Closed chat always returns None
    let closed = ChatHitTestLayout {
        chat_open: false,
        ..layout
    };
    assert!(hit_test_chat_component(&lines, 3 + 0, 27 + 0, &closed).is_none());
}

#[test]
fn hit_test_scroll_offset_scale_factor_chat_scale_and_top_left_conversion() {
    // 5 lines newest-first: line 0 is newest ("L0"), line 4 is oldest ("L4")
    let lines: Vec<InteractiveChatLine> = (0..5)
        .map(|i| {
            InteractiveChatLine::new(vec![
                ChatSpan::plain(format!("Line{i}"))
                    .with_click(ClickEvent::RunCommand(format!("/cmd{i}"))),
            ])
        })
        .collect();

    // scale_factor = 2, chat_scale = 0.5, scroll_pos = 2
    // Visible rows: row 0 -> line_index 2 ("Line2"), row 1 -> line_index 3 ("Line3")
    let layout = ChatHitTestLayout {
        chat_open: true,
        scale_factor: 2,
        chat_scale: 0.5,
        chat_width: 320,
        chat_height: 27, // 3 visible rows (27 / 9 = 3)
        scroll_pos: 2,
    };

    // Want local_x = 6, local_y = 10 (row 1 -> line_index 1 + 2 = 3 = "Line3"):
    // gui_x = 3 + 6*0.5 = 6 -> fb_x = 6 * 2 = 12
    // gui_y = 27 + 10*0.5 = 32 -> fb_y_bottom = 32 * 2 = 64
    let hit = hit_test_chat_component(&lines, 12, 64, &layout).unwrap();
    assert_eq!(hit.visible_row, 1);
    assert_eq!(hit.line_index, 3);
    assert_eq!(hit.span.text, "Line3");
    assert_eq!(
        hit.span.click_event,
        Some(ClickEvent::RunCommand("/cmd3".to_owned()))
    );

    // Equivalent top-left coordinate on a 720px tall display:
    // y_top = 720 - 1 - 64 = 655
    let hit_top = hit_test_chat_component_top_left(&lines, 12, 655, 720, &layout).unwrap();
    assert_eq!(hit_top, hit);
}

#[test]
fn wrap_interactive_spans_preserves_events_for_hit_testing() {
    let json = r#"{
        "text": "Prefix ",
        "extra": [{
            "text": "Click this very long link text",
            "color": "aqua",
            "clickEvent": { "action": "open_url", "value": "https://example.org" },
            "hoverEvent": { "action": "show_text", "value": "Go!" }
        }]
    }"#;
    let spans = parse_interactive_chat_json(json);
    let wrapped = wrap_interactive_spans(&spans, 80);
    assert!(wrapped.len() >= 2);

    // Push newest-first into drawn_lines like GuiNewChat.setChatLine
    let mut drawn_lines = Vec::new();
    for line in wrapped {
        drawn_lines.insert(0, line);
    }

    let layout = ChatHitTestLayout {
        chat_width: 80,
        ..Default::default()
    };
    // Bottom-most wrapped line (row 0) still carries the ClickEvent & HoverEvent
    let hit = hit_test_chat_local(&drawn_lines, 5, 2, &layout).unwrap();
    assert_eq!(
        hit.span.click_event,
        Some(ClickEvent::OpenUrl("https://example.org".to_owned()))
    );
    assert!(matches!(hit.span.hover_event, Some(HoverEvent::ShowText(_))));
}

// Click & Hover Action Resolver (`GuiScreen.java`)

#[test]
fn click_resolver_handles_commands_urls_security_and_shift_insertion() {
    let opts = ChatClickOptions::default();

    // RunCommand -> SendChat
    let run = ChatSpan::plain("Play").with_click(ClickEvent::RunCommand("/play".to_owned()));
    assert_eq!(
        resolve_chat_click(&run, opts),
        ChatClickOutcome::SendChat("/play".to_owned())
    );

    // SuggestCommand -> FillChatInput
    let suggest =
        ChatSpan::plain("Msg").with_click(ClickEvent::SuggestCommand("/msg Steve ".to_owned()));
    assert_eq!(
        resolve_chat_click(&suggest, opts),
        ChatClickOutcome::FillChatInput("/msg Steve ".to_owned())
    );

    // ChangePage -> ChangePage(3)
    let page = ChatSpan::plain("Next").with_click(ClickEvent::ChangePage("3".to_owned()));
    assert_eq!(resolve_chat_click(&page, opts), ChatClickOutcome::ChangePage(3));

    // Shift-click insertion takes priority over ClickEvent
    let shift_span = ChatSpan::plain("Steve")
        .with_click(ClickEvent::RunCommand("/profile Steve".to_owned()))
        .with_insertion("Steve");
    assert_eq!(
        resolve_chat_click(
            &shift_span,
            ChatClickOptions {
                shift_held: true,
                ..opts
            }
        ),
        ChatClickOutcome::InsertChatInput("Steve".to_owned())
    );

    // Valid HTTP & HTTPS (case-insensitive scheme)
    let https = ChatSpan::plain("Link")
        .with_click(ClickEvent::OpenUrl("HTTPS://Hypixel.net/play?a=1#top".to_owned()));
    assert_eq!(
        resolve_chat_click(&https, opts),
        ChatClickOutcome::PromptOpenUrl("HTTPS://Hypixel.net/play?a=1#top".to_owned())
    );
    assert_eq!(
        resolve_chat_click(
            &https,
            ChatClickOptions {
                chat_links_prompt: false,
                ..opts
            }
        ),
        ChatClickOutcome::OpenUrlDirect("HTTPS://Hypixel.net/play?a=1#top".to_owned())
    );
    assert_eq!(
        resolve_chat_click(
            &https,
            ChatClickOptions {
                chat_links_enabled: false,
                ..opts
            }
        ),
        ChatClickOutcome::None
    );

    // Security check rejects non-http/https schemes and malformed URLs
    let unsafe_cases = [
        ("file:///C:/Windows/System32/calc.exe", UrlRejectReason::UnsupportedProtocol("file".to_owned())),
        ("javascript:alert(1)", UrlRejectReason::UnsupportedProtocol("javascript".to_owned())),
        ("ftp://files.example.com/a", UrlRejectReason::UnsupportedProtocol("ftp".to_owned())),
        ("example.com/no-scheme", UrlRejectReason::MissingProtocol),
        ("http://", UrlRejectReason::InvalidSyntax),
        ("https://example.com/has space", UrlRejectReason::InvalidSyntax),
    ];
    for (bad_url, expected_reason) in unsafe_cases {
        let span = ChatSpan::plain("Bad").with_click(ClickEvent::OpenUrl(bad_url.to_owned()));
        assert_eq!(
            resolve_chat_click(&span, opts),
            ChatClickOutcome::RejectedUrl {
                url: bad_url.to_owned(),
                reason: expected_reason,
            }
        );
    }
}

#[test]
fn hover_resolver_show_text_show_item_show_achievement_and_show_entity() {
    let opts = ChatHoverOptions::default();

    // 1. ShowText with newlines & formatting + vanilla tooltip geometry
    let text_span = ChatSpan::plain("Hover").with_hover(HoverEvent::ShowText(
        parse_interactive_chat_json(r#"{"text":"§6Title\n§7Detail\n\n§aFooter"}"#),
    ));
    let tip = resolve_chat_hover(&text_span, opts).unwrap();
    assert_eq!(tip.plain_lines, vec!["Title", "Detail", "", "Footer"]);
    assert_eq!(tip.lines[0][0].style.color, SpanColor::Gold);
    assert_eq!(tip.lines[1][0].style.color, SpanColor::Gray);
    assert!(tip.lines[2].is_empty());
    assert_eq!(tip.lines[3][0].style.color, SpanColor::Green);
    // Height for 4 lines: 8 + 2 + 3 * 10 = 40
    assert_eq!(tip.height_px, 40);
    // Near right edge clamps left by (28 + width)
    let (x, y) = tip.position_on_screen(310, 170, 320, 180);
    assert!(x < 310);
    assert!(y + tip.height_px as i32 + 6 <= 180);

    // 2. ShowItem with custom Name, indexed 1.8.9 Lore, and advanced tooltip footer
    let item_span = ChatSpan::plain("[Sword]").with_hover(HoverEvent::ShowItem(
        r#"{id:"minecraft:diamond_sword",Count:1b,tag:{display:{Name:"§bExcalibur",Lore:[0:"§7Sharpness V",1:"§6Mythic"]}}}"#.to_owned(),
    ));
    let item_tip = resolve_chat_hover(
        &item_span,
        ChatHoverOptions {
            advanced_item_tooltips: true,
        },
    )
    .unwrap();
    assert_eq!(
        item_tip.plain_lines,
        vec!["Excalibur", "Sharpness V", "Mythic", "minecraft:diamond_sword"]
    );

    // Invalid ShowItem SNBT -> exact vanilla red error line
    let bad_item = ChatSpan::plain("[Broken]").with_hover(HoverEvent::ShowItem("{not valid".to_owned()));
    let bad_item_tip = resolve_chat_hover(&bad_item, opts).unwrap();
    assert_eq!(bad_item_tip.plain_lines, vec!["Invalid Item!"]);
    assert_eq!(bad_item_tip.lines[0][0].style.color, SpanColor::Red);

    // 3. ShowAchievement (special purple achievement + 150px wrapped description)
    let ach_span = ChatSpan::plain("[Sniper Duel]").with_hover(HoverEvent::ShowAchievement(
        "achievement.snipeSkeleton".to_owned(),
    ));
    let ach_tip = resolve_chat_hover(&ach_span, opts).unwrap();
    assert_eq!(ach_tip.plain_lines[0], "Sniper Duel");
    assert_eq!(ach_tip.lines[0][0].style.color, SpanColor::DarkPurple);
    assert_eq!(ach_tip.plain_lines[1], "Achievement");
    assert!(ach_tip.lines[1][0].style.italic);
    // Description is wrapped to <= 150px per line
    assert!(ach_tip.lines.len() >= 3);
    for desc_line in &ach_tip.lines[2..] {
        let line_w: u32 = desc_line.iter().map(measure_span_width).sum();
        assert!(line_w <= ACHIEVEMENT_TOOLTIP_WRAP_WIDTH);
    }

    // Unknown achievement -> exact vanilla red error line
    let bad_ach = ChatSpan::plain("[?]").with_hover(HoverEvent::ShowAchievement("achievement.nope".to_owned()));
    let bad_ach_tip = resolve_chat_hover(&bad_ach, opts).unwrap();
    assert_eq!(bad_ach_tip.plain_lines, vec!["Invalid statistic/achievement!"]);
    assert_eq!(bad_ach_tip.lines[0][0].style.color, SpanColor::Red);

    // 4. ShowEntity (hidden without advanced tooltips, shown with advanced tooltips)
    let ent_span = ChatSpan::plain("Zombie").with_hover(HoverEvent::ShowEntity(
        r#"{name:"Bob",type:"Zombie",id:"550e8400-e29b-41d4-a716-446655440000"}"#.to_owned(),
    ));
    assert!(resolve_chat_hover(&ent_span, opts).is_none());
    let ent_tip = resolve_chat_hover(
        &ent_span,
        ChatHoverOptions {
            advanced_item_tooltips: true,
        },
    )
    .unwrap();
    assert_eq!(
        ent_tip.plain_lines,
        vec!["Bob", "Type: Zombie", "550e8400-e29b-41d4-a716-446655440000"]
    );
}

#[test]
fn hit_test_visible_chat_bottom_up_ascii_widths_and_urls() {
    // Row 0 (bottom): "ii" (4px) + " " (4px) + bold "@W" (15px)
    // Row 1 (above):  "Visit " (26px) + "https://hypixel.net/play" + "!"
    let msg0 = crate::ChatMessage::new(
        vec![
            crate::StyledSpan::plain("ii"),
            crate::StyledSpan::plain(" "),
            crate::StyledSpan::new(
                "@W",
                crate::TextStyle {
                    bold: true,
                    ..crate::TextStyle::plain()
                },
            ),
        ],
        100,
    );
    let msg1 = crate::ChatMessage::new(
        vec![
            crate::StyledSpan::plain("Visit "),
            crate::StyledSpan::new(
                "https://hypixel.net/play",
                crate::TextStyle::with_color(crate::ChatColor::Aqua),
            ),
            crate::StyledSpan::plain("!"),
        ],
        90,
    );
    let visible = [&msg0, &msg1];

    let left = 2.0;
    let bottom = 200.0;
    let line_h = 9.0;
    let width = 320.0;

    // Row 0 spans: [0..4) "ii", [4..8) " ", [8..23) "@W"
    // Row 0 vertically: [191.0, 200.0)
    let hit_r0_s0 = hit_test_visible_chat(&visible, left, bottom, line_h, width, left + 3.5, 195.0)
        .expect("hit row 0 span 0");
    assert_eq!(
        hit_r0_s0,
        ChatHitResult {
            message_index: 0,
            span_index: 0,
            text: "ii".to_owned(),
            click: None,
            hover: None,
            insertion: None,
        }
    );

    let hit_r0_s2 = hit_test_visible_chat(&visible, left, bottom, line_h, width, left + 22.5, 191.0)
        .expect("hit row 0 bold span 2");
    assert_eq!(hit_r0_s2.message_index, 0);
    assert_eq!(hit_r0_s2.span_index, 2);
    assert_eq!(hit_r0_s2.text, "@W");

    // Past end of row 0 text (x = 23.0) -> None
    assert!(hit_test_visible_chat(&visible, left, bottom, line_h, width, left + 23.0, 195.0).is_none());

    // Row 1 vertically: [182.0, 191.0); "Visit " width = 6+2+6+2+4+4 = 24px
    let visit_w = measure_str_width("Visit ", false) as f32;
    assert_eq!(visit_w, 24.0);
    let hit_url = hit_test_visible_chat(
        &visible,
        left,
        bottom,
        line_h,
        width,
        left + visit_w + 5.0,
        186.0,
    )
    .expect("hit URL span in row 1");
    assert_eq!(
        hit_url,
        ChatHitResult {
            message_index: 1,
            span_index: 1,
            text: "https://hypixel.net/play".to_owned(),
            click: Some(ResolvedChatClick::OpenUrl("https://hypixel.net/play".to_owned())),
            hover: None,
            insertion: None,
        }
    );

    // Out-of-bounds checks: below bottom, above top line, left of box, past chat_width
    assert!(hit_test_visible_chat(&visible, left, bottom, line_h, width, left + 1.0, 200.0).is_none());
    assert!(hit_test_visible_chat(&visible, left, bottom, line_h, width, left + 1.0, 181.9).is_none());
    assert!(hit_test_visible_chat(&visible, left, bottom, line_h, width, left - 0.1, 195.0).is_none());
    assert!(hit_test_visible_chat(&visible, left, bottom, line_h, width, left + width, 195.0).is_none());
}

#[test]
fn hit_test_visible_interactive_chat_resolves_all_click_and_hover_variants() {
    let json0 = r#"{
        "text": "Go ",
        "extra": [
            {
                "text": "[Web]",
                "color": "aqua",
                "clickEvent": { "action": "open_url", "value": "https://example.org" },
                "hoverEvent": { "action": "show_text", "value": "§eLine 1\n§7Line 2" }
            },
            {
                "text": "[Run]",
                "clickEvent": { "action": "run_command", "value": "/hub" },
                "hoverEvent": { "action": "show_item", "value": "{id:\"minecraft:stone\"}" }
            },
            {
                "text": "[Msg]",
                "clickEvent": { "action": "suggest_command", "value": "/msg Alex " },
                "hoverEvent": { "action": "show_achievement", "value": "achievement.mineWood" }
            },
            {
                "text": "[P4]",
                "clickEvent": { "action": "change_page", "value": "4" },
                "hoverEvent": { "action": "show_entity", "value": "{name:\"Bob\",type:\"Zombie\",id:\"1\"}" }
            }
        ]
    }"#;

    let line0 = InteractiveChatLine::new(parse_interactive_chat_json(json0));
    let lines = [&line0];

    let left = 2.0;
    let bottom = 180.0;
    let line_h = 9.0;
    let width = 320.0;

    let w0 = measure_span_width(&line0.spans[0]) as f32;
    let w1 = measure_span_width(&line0.spans[1]) as f32;
    let w2 = measure_span_width(&line0.spans[2]) as f32;
    let w3 = measure_span_width(&line0.spans[3]) as f32;

    // Span 1: OpenUrl + ShowText
    let h1 = hit_test_visible_interactive_chat(&lines, left, bottom, line_h, width, left + w0 + 1.0, 175.0)
        .expect("hit [Web]");
    assert_eq!(h1.message_index, 0);
    assert_eq!(h1.span_index, 1);
    assert_eq!(h1.text, "[Web]");
    assert_eq!(h1.click, Some(ResolvedChatClick::OpenUrl("https://example.org".to_owned())));
    assert_eq!(
        h1.hover,
        Some(ResolvedChatHover::ShowText(vec!["Line 1".to_owned(), "Line 2".to_owned()]))
    );

    // Span 2: RunCommand + ShowItem
    let h2 = hit_test_visible_interactive_chat(&lines, left, bottom, line_h, width, left + w0 + w1 + 1.0, 175.0)
        .expect("hit [Run]");
    assert_eq!(h2.click, Some(ResolvedChatClick::RunCommand("/hub".to_owned())));
    assert_eq!(
        h2.hover,
        Some(ResolvedChatHover::ShowItem("{id:\"minecraft:stone\"}".to_owned()))
    );

    // Span 3: SuggestCommand + ShowAchievement
    let h3 = hit_test_visible_interactive_chat(&lines, left, bottom, line_h, width, left + w0 + w1 + w2 + 1.0, 175.0)
        .expect("hit [Msg]");
    assert_eq!(h3.click, Some(ResolvedChatClick::SuggestCommand("/msg Alex ".to_owned())));
    assert_eq!(
        h3.hover,
        Some(ResolvedChatHover::ShowAchievement("achievement.mineWood".to_owned()))
    );

    // Span 4: ChangePage + ShowEntity
    let h4 = hit_test_visible_interactive_chat(&lines, left, bottom, line_h, width, left + w0 + w1 + w2 + w3 + 1.0, 175.0)
        .expect("hit [P4]");
    assert_eq!(h4.click, Some(ResolvedChatClick::ChangePage(4)));
    assert_eq!(
        h4.hover,
        Some(ResolvedChatHover::ShowEntity("{name:\"Bob\",type:\"Zombie\",id:\"1\"}".to_owned()))
    );

    // Unsafe open_url scheme is rejected cleanly by resolve_click_event
    assert_eq!(
        resolve_click_event(&ClickEvent::OpenUrl("file:///etc/passwd".to_owned())),
        None
    );
}

#[test]
fn wave1b_show_item_tooltip_enchants_rarity_unbreakable_attributes_and_hide_flags() {
    let snbt = r#"{id:"minecraft:diamond_sword",Count:1b,tag:{Unbreakable:1b,ench:[{id:16s,lvl:5s},{id:33s,lvl:1s}],AttributeModifiers:[{AttributeName:"generic.attackDamage",Name:"dmg",Amount:7d,Operation:0}]}}"#;
    let span = ChatSpan::plain("[Sword]").with_hover(HoverEvent::ShowItem(snbt.to_owned()));
    let tip = resolve_chat_hover(&span, ChatHoverOptions::default()).unwrap();
    assert_eq!(tip.lines[0][0].style.color, SpanColor::Aqua, "enchanted item upgrades to Rare (Aqua)");
    assert!(tip.plain_lines.contains(&"Sharpness V".to_owned()));
    assert!(tip.plain_lines.contains(&"Silk Touch".to_owned()));
    assert!(tip.plain_lines.contains(&"+7 Attack Damage".to_owned()));
    assert!(tip.plain_lines.contains(&"Unbreakable".to_owned()));

    // HideFlags = 1 | 2 | 4 = 7 hides enchants, AttributeModifiers, and Unbreakable.
    let hidden_snbt = r#"{id:"minecraft:diamond_sword",Count:1b,tag:{HideFlags:7,Unbreakable:1b,ench:[{id:16s,lvl:5s}],AttributeModifiers:[{AttributeName:"generic.attackDamage",Name:"dmg",Amount:7d,Operation:0}]}}"#;
    let hidden_span = ChatSpan::plain("[Hidden]").with_hover(HoverEvent::ShowItem(hidden_snbt.to_owned()));
    let hidden_tip = resolve_chat_hover(&hidden_span, ChatHoverOptions::default()).unwrap();
    assert_eq!(hidden_tip.plain_lines, vec!["Diamond Sword"]);

    // Enchanted book StoredEnchantments + Uncommon (Yellow) rarity.
    let book_snbt = r#"{id:"minecraft:enchanted_book",Count:1b,tag:{StoredEnchantments:[{id:48s,lvl:5s}]}}"#;
    let book_span = ChatSpan::plain("[Book]").with_hover(HoverEvent::ShowItem(book_snbt.to_owned()));
    let book_tip = resolve_chat_hover(&book_span, ChatHoverOptions::default()).unwrap();
    assert_eq!(book_tip.lines[0][0].style.color, SpanColor::Yellow);
    assert_eq!(book_tip.plain_lines, vec!["Enchanted Book", "Power V"]);
}

#[test]
fn pass37_interactive_chat_history_click_hover_insertion_and_trusted_open_file() {
    // 1. Untrusted JSON strictly rejects `open_file` and `twitch_user_info` (`ClickEvent.java:52`).
    assert_eq!(
        ClickEvent::from_canonical("open_file", "/tmp/x.png".to_owned()),
        None
    );
    assert_eq!(
        ClickEvent::from_canonical("twitch_user_info", "user".to_owned()),
        None
    );
    let untrusted_spans = parse_interactive_chat_json(
        r#"{"text":"fake","clickEvent":{"action":"open_file","value":"C:\\evil.exe"}}"#,
    );
    assert_eq!(untrusted_spans.len(), 1);
    assert_eq!(untrusted_spans[0].click_event, None);

    // 2. Scoreboard-backed `score` + `clickEvent` + `hoverEvent` + `insertion` survive `ChatHistory`
    // wrapping and resolve via `hit_test_visible_chat`.
    let mut sb = crate::scoreboard::Scoreboard::new();
    sb.handle_s3b_objective("pts", 0, Some("Points"), None);
    sb.handle_s3c_update_score("Steve", 0, "pts", 99);
    let json = r#"{
        "text": "Score ",
        "extra": [
            {
                "score": { "name": "Steve", "objective": "pts" },
                "color": "gold",
                "insertion": "Steve",
                "clickEvent": { "action": "run_command", "value": "/say hi" },
                "hoverEvent": { "action": "show_text", "value": "Click to greet" }
            }
        ]
    }"#;
    let spans = parse_interactive_chat_json_with_context(json, None, Some(&sb));
    let mut hist = crate::ChatHistory::new();
    hist.push_wrapped_interactive_spans(&spans, 10, 320, 0, true, 10);
    let vis = hist.visible_messages(10, true, 10);
    let refs: Vec<&crate::ChatMessage> = vis.iter().map(|v| v.message).collect();
    assert_eq!(refs[0].plain_text, "Score 99");
    let w_prefix = measure_str_width("Score ", false) as f32;
    let hit = hit_test_visible_chat(&refs, 2.0, 200.0, 9.0, 320.0, 2.0 + w_prefix + 2.0, 195.0)
        .expect("must hit interactive score span");
    assert_eq!(hit.text, "99");
    assert_eq!(hit.click, Some(ResolvedChatClick::RunCommand("/say hi".to_owned())));
    assert_eq!(
        hit.hover,
        Some(ResolvedChatHover::ShowText(vec!["Click to greet".to_owned()]))
    );
    assert_eq!(hit.insertion, Some("Steve".to_owned()));

    // 3. Trusted in-memory `ClickEvent::OpenFile` (F2 screenshot link) resolves cleanly.
    let mut link_style = SpanStyle::plain();
    link_style.underlined = true;
    let shot_spans = vec![
        ChatSpan::plain("Saved screenshot as "),
        ChatSpan::styled("2026-12-09.png", link_style)
            .with_click(ClickEvent::OpenFile("C:/shots/2026-12-09.png".to_owned())),
    ];
    hist.push_wrapped_interactive_spans(&shot_spans, 11, 320, 0, true, 10);
    let vis2 = hist.visible_messages(11, true, 10);
    let refs2: Vec<&crate::ChatMessage> = vis2.iter().map(|v| v.message).collect();
    let w_shot_prefix = measure_str_width("Saved screenshot as ", false) as f32;
    let shot_hit = hit_test_visible_chat(
        &refs2,
        2.0,
        200.0,
        9.0,
        320.0,
        2.0 + w_shot_prefix + 4.0,
        195.0,
    )
    .expect("must hit screenshot filename");
    assert_eq!(
        shot_hit.click,
        Some(ResolvedChatClick::OpenFile("C:/shots/2026-12-09.png".to_owned()))
    );
}
