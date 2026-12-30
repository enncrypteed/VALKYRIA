//! Identify discard conditions that are inactive on solid surfaces.
use super::{BufferConfig, ShaderProgramId, collect_defined_macro_names, find_matching_paren, strip_block_comments_preserve_newlines};
use super::preamble::build_shared_preamble;

/// Checks whether `cond` inside `if (<cond>) discard;` is a pure alpha-test discard (e.g.
/// `color.a <= 0.00001`, `albedo.a < 0.1`, `col.a < alphaTestRef`), which is provably dead on
/// `RenderLayer::Solid` opaque geometry where every texel has `alpha == 1.0`.
fn is_pure_alpha_test_cond(cond: &str) -> bool {
    let c = cond.trim();
    if c.is_empty() || c.contains("&&") || c.contains("||") || c.contains("dither") {
        return false;
    }
    let Some((lhs, rhs)) = c.split_once("<=").or_else(|| c.split_once('<')) else {
        return false;
    };
    let lhs = lhs.trim().trim_start_matches('(').trim_end_matches(')').trim();
    let rhs = rhs.trim().trim_start_matches('(').trim_end_matches(')').trim();
    let is_alpha_lhs = lhs.ends_with(".a") || lhs.ends_with(".w");
    if !is_alpha_lhs || rhs.is_empty() {
        return false;
    }
    // RHS must be a numeric literal <= 0.99 or `alphaTestRef` (so alpha == 1.0 can never trigger).
    if rhs == "alphaTestRef" {
        return true;
    }
    if let Ok(v) = rhs.trim_end_matches(['f', 'F']).parse::<f32>() {
        return v < 0.99;
    }
    false
}

/// Evaluates `if (mat < N)` / `if (mat == N)` / `if (entityId > 0)` scope guards while scanning
/// a preprocessed fragment shader line-by-line, returning a zero-discard variant ONLY when EVERY
/// active `discard` statement is provably unreachable on opaque solid terrain.
fn try_strip_dead_solid_discards(
    active_fsh: &str,
    block_id_table: Option<&[i32; 32]>,
    assume_entity_id_zero: bool,
) -> Option<String> {
    if !active_fsh.contains("discard") {
        return None;
    }
    #[derive(Clone, Copy, Debug)]
    enum ScopeGuard {
        Other,
        MatRange(i32, i32), // inclusive lo, exclusive hi
        EntityNonZero,
    }
    fn parse_guard_cond(cond: &str) -> ScopeGuard {
        let c = cond.trim();
        let lead = c.split("&&").next().unwrap_or(c).trim();
        if lead == "entityId > 0" || lead == "entityId != 0" || lead == "entityId >= 1" {
            return ScopeGuard::EntityNonZero;
        }
        if let Some(rest) = lead.strip_prefix("currentRenderedItemId") {
            let r = rest.trim();
            if r == "> 0"
                || r == "!= 0"
                || r == ">= 1"
                || r.strip_prefix("==")
                    .and_then(|s| s.trim().parse::<i32>().ok())
                    .is_some_and(|n| n > 0)
            {
                return ScopeGuard::EntityNonZero;
            }
        }
        if let Some(rest) = c.strip_prefix("mat") {
            let r = rest.trim();
            if let Some(num) = r.strip_prefix("<=").and_then(|s| s.trim().parse::<i32>().ok()) {
                return ScopeGuard::MatRange(i32::MIN, num.saturating_add(1));
            }
            if let Some(num) = r.strip_prefix('<').and_then(|s| s.trim().parse::<i32>().ok()) {
                return ScopeGuard::MatRange(i32::MIN, num);
            }
            if let Some(num) = r.strip_prefix("==").and_then(|s| s.trim().parse::<i32>().ok()) {
                return ScopeGuard::MatRange(num, num.saturating_add(1));
            }
            if let Some(num) = r.strip_prefix(">=").and_then(|s| s.trim().parse::<i32>().ok()) {
                return ScopeGuard::MatRange(num, i32::MAX);
            }
            if let Some(num) = r.strip_prefix('>').and_then(|s| s.trim().parse::<i32>().ok()) {
                return ScopeGuard::MatRange(num.saturating_add(1), i32::MAX);
            }
        }
        ScopeGuard::Other
    }
    fn extract_if_cond(s: &str) -> Option<&str> {
        let trimmed = s.trim_start();
        let after_if = trimmed
            .strip_prefix("else")
            .map(str::trim_start)
            .unwrap_or(trimmed)
            .strip_prefix("if")?;
        let r = after_if.trim_start();
        if !r.starts_with('(') {
            return None;
        }
        let close = find_matching_paren(r.as_bytes(), 0)?;
        Some(&r[1..close])
    }
    fn scope_is_provably_dead(
        stack: &[(ScopeGuard, i32)],
        block_id_table: Option<&[i32; 32]>,
        assume_entity_id_zero: bool,
    ) -> bool {
        let mut lo = i32::MIN;
        let mut hi = i32::MAX;
        let mut has_mat_bound = false;
        for &(g, _) in stack {
            match g {
                ScopeGuard::EntityNonZero if assume_entity_id_zero => return true,
                ScopeGuard::MatRange(a, b) => {
                    lo = lo.max(a);
                    hi = hi.min(b);
                    has_mat_bound = true;
                }
                _ => {}
            }
        }
        if has_mat_bound && let Some(tbl) = block_id_table {
            if lo >= hi {
                return true;
            }
            if !tbl.iter().any(|&id| id >= lo && id < hi) {
                return true;
            }
        }
        false
    }

    let mut out = String::with_capacity(active_fsh.len() + 64);
    let mut scope_stack: Vec<(ScopeGuard, i32)> = Vec::new();
    let mut brace_depth = 0i32;
    let mut last_closed_guard: Option<(i32, ScopeGuard)> = None;
    let mut pending_single_stmt_guard: Option<ScopeGuard> = None;
    let mut stripped_any = false;

    for raw_line in active_fsh.lines() {
        let (code, comment) = match raw_line.find("//") {
            Some(pos) => (&raw_line[..pos], &raw_line[pos..]),
            None => (raw_line, ""),
        };
        let mut trimmed = code.trim();

        // Process any leading closing braces (`} else {`, `} else if (...) {`, `}`) BEFORE
        // parsing `else`/`if` guards so same-line `} else {` gets the inverted sibling guard.
        let mut leading_closes = 0usize;
        while let Some(rest) = trimmed.strip_prefix('}') {
            if let Some((g, d)) = scope_stack.last().copied()
                && d == brace_depth
            {
                scope_stack.pop();
                last_closed_guard = Some((brace_depth - 1, g));
            }
            brace_depth -= 1;
            leading_closes += 1;
            trimmed = rest.trim_start();
        }

        // Track brace-delimited `if (...) { ... } else { ... }` guards
        let mut line_guard_pushed = false;
        if let Some(cond) = extract_if_cond(trimmed) {
            let g = parse_guard_cond(cond);
            if trimmed.contains('{') || !trimmed.contains("discard") {
                pending_single_stmt_guard = Some(g);
            }
        } else if trimmed.starts_with("else") && !trimmed.contains("if") {
            if let Some((d, prev_g)) = last_closed_guard
                && d == brace_depth
            {
                let inv = match prev_g {
                    ScopeGuard::MatRange(i32::MIN, hi) => ScopeGuard::MatRange(hi, i32::MAX),
                    ScopeGuard::MatRange(lo, i32::MAX) => ScopeGuard::MatRange(i32::MIN, lo),
                    _ => ScopeGuard::Other,
                };
                pending_single_stmt_guard = Some(inv);
            }
        }

        // Check for `discard` token in active code
        let has_discard = {
            let bytes = code.as_bytes();
            let mut found = false;
            let mut i = 0usize;
            while i + 7 <= bytes.len() {
                if &bytes[i..i + 7] == b"discard" {
                    let prev_ok = i == 0
                        || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_');
                    let next_ok = i + 7 == bytes.len()
                        || !(bytes[i + 7].is_ascii_alphanumeric() || bytes[i + 7] == b'_');
                    if prev_ok && next_ok {
                        found = true;
                        break;
                    }
                }
                i += 1;
            }
            found
        };

        let mut emitted_line = raw_line.to_string();
        if has_discard {
            let dead_by_scope =
                scope_is_provably_dead(&scope_stack, block_id_table, assume_entity_id_zero);
            let dead_by_inline_if = extract_if_cond(trimmed).is_some_and(|c| {
                is_pure_alpha_test_cond(c)
                    || (assume_entity_id_zero
                        && matches!(parse_guard_cond(c), ScopeGuard::EntityNonZero))
            });
            if !dead_by_scope && !dead_by_inline_if {
                return None;
            }
            // Replace `discard` with empty statement `;` preserving braces/formatting.
            emitted_line = format!("{}{}", code.replace("discard;", ";").replace("discard", ""), comment);
            stripped_any = true;
        }

        // Update remaining brace depth and scope stack (skipping already-processed leading `}`)
        let mut skipped_closes = 0usize;
        for ch in code.chars() {
            if ch == '{' {
                brace_depth += 1;
                let g = pending_single_stmt_guard.take().unwrap_or(ScopeGuard::Other);
                scope_stack.push((g, brace_depth));
                line_guard_pushed = true;
            } else if ch == '}' {
                if skipped_closes < leading_closes {
                    skipped_closes += 1;
                    continue;
                }
                if let Some((g, d)) = scope_stack.last().copied()
                    && d == brace_depth
                {
                    scope_stack.pop();
                    last_closed_guard = Some((brace_depth - 1, g));
                }
                brace_depth -= 1;
            }
        }
        if !line_guard_pushed && trimmed.ends_with(';') && !trimmed.starts_with("if") && !trimmed.starts_with("else") {
            pending_single_stmt_guard = None;
        }
        out.push_str(&emitted_line);
        out.push('\n');
    }

    if stripped_any { Some(out) } else { None }
}

/// Synthesizes a zero-discard Early-Z `gbuffers_terrain_solid` fragment shader from
/// `gbuffers_terrain` when a pack does not ship an explicit `gbuffers_terrain_solid` stage
/// and every active `discard` in `gbuffers_terrain.fsh` is provably unreachable on opaque
/// `RenderLayer::Solid` geometry (restoring full HW Early-Z on Complementary, BSL, Sildur's, etc.).
pub(in super::super) fn synthesize_solid_no_discard_fsh(
    pp_fsh: &str,
    block_id_table: &[i32; 32],
    config: &BufferConfig,
) -> Option<String> {
    let f_raw = strip_block_comments_preserve_newlines(pp_fsh);
    let preamble_fs = build_shared_preamble(ShaderProgramId::GbuffersTerrain, config, false);
    let f_preamble_macros = collect_defined_macro_names(&preamble_fs);
    let f_macro_refs: Vec<&str> = f_preamble_macros.iter().map(String::as_str).collect();
    let f_clean = super::super::preprocess::evaluate_pp_conditionals_and_redefines(&f_raw, &f_macro_refs);
    try_strip_dead_solid_discards(&f_clean, Some(block_id_table), true)
}

/// Synthesizes a zero-discard Early-Z solid-terrain fragment shader from `shadow.fsh` for
/// colored-shadow packs (`uses_shadowcolor == true`) when every active `discard` in `shadow.fsh`
/// is provably unreachable on opaque solid terrain (`entityId == 0`, `alpha == 1.0`).
pub(super) fn synthesize_shadow_terrain_no_discard_fsh(
    pp_fsh: &str,
    config: &BufferConfig,
) -> Option<String> {
    let f_raw = strip_block_comments_preserve_newlines(pp_fsh);
    let preamble_fs = build_shared_preamble(ShaderProgramId::Shadow, config, false);
    let f_preamble_macros = collect_defined_macro_names(&preamble_fs);
    let f_macro_refs: Vec<&str> = f_preamble_macros.iter().map(String::as_str).collect();
    let f_clean = super::super::preprocess::evaluate_pp_conditionals_and_redefines(&f_raw, &f_macro_refs);
    try_strip_dead_solid_discards(&f_clean, None, true)
}
