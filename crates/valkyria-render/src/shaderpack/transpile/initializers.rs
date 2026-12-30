//! Find mutable GLSL globals and move non-constant initializers into main.
use super::{HashSet, find_matching_bracket, find_matching_paren};
use super::interface::{is_glsl_value_type, is_ident};

fn collect_ident_usage_and_mutations(
    src: &str,
) -> (HashSet<String>, std::collections::HashMap<String, usize>, HashSet<String>) {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out_param_fns: HashSet<String> = HashSet::new();

    // Pass 1: collect all user function names whose parameter list contains `out` or `inout`.
    let mut i = 0usize;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &src[start..i];
            let mut ws = i;
            while ws < len && matches!(bytes[ws], b' ' | b'\t' | b'\r' | b'\n') {
                ws += 1;
            }
            if ws < len
                && bytes[ws] == b'('
                && let Some(close_p) = find_matching_paren(bytes, ws)
            {
                let mut after = close_p + 1;
                while after < len && matches!(bytes[after], b' ' | b'\t' | b'\r' | b'\n') {
                    after += 1;
                }
                if after < len && matches!(bytes[after], b'{' | b';') {
                    let params = &src[ws + 1..close_p];
                    let has_out = params.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).any(|w| w == "out" || w == "inout");
                    if has_out && !matches!(ident, "if" | "for" | "while" | "switch" | "return") {
                        out_param_fns.insert(ident.to_string());
                    }
                }
            }
            continue;
        }
        i += 1;
    }

    // Pass 2: count identifier occurrences, assignments (`=` / compound / `++` / `--`), and calls to `out_param_fns`.
    let mut assign_count: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut occ_count: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut mutated: HashSet<String> = HashSet::new();
    let mut defined_macros: HashSet<String> = HashSet::new();

    i = 0;
    let mut at_line_start = true;
    while i < len {
        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            at_line_start = true;
            continue;
        }
        if at_line_start && bytes[i] == b'#' {
            let pp_start = i;
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            let line = src[pp_start..i].trim();
            if let Some(rest) = line.strip_prefix("#define")
                && let Some((mname, _)) = next_ident_token(rest.trim_start())
            {
                defined_macros.insert(mname.to_string());
            }
            // Still count identifiers in `#define` body so macro-referenced globals are never treated as dead.
            let mut j = pp_start + 1;
            while j < i {
                if bytes[j].is_ascii_alphabetic() || bytes[j] == b'_' {
                    let s = j;
                    j += 1;
                    while j < i && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                        j += 1;
                    }
                    *occ_count.entry(src[s..j].to_string()).or_insert(0) += 1;
                } else {
                    j += 1;
                }
            }
            at_line_start = true;
            continue;
        }
        let b = bytes[i];
        if b == b'\n' {
            at_line_start = true;
            i += 1;
            continue;
        }
        if matches!(b, b' ' | b'\t' | b'\r') {
            i += 1;
            continue;
        }
        at_line_start = false;

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &src[start..i];
            *occ_count.entry(ident.to_string()).or_insert(0) += 1;

            // Prefix `++id` / `--id`
            let mut prev = start;
            while prev > 0 && matches!(bytes[prev - 1], b' ' | b'\t') {
                prev -= 1;
            }
            if prev >= 2
                && ((bytes[prev - 2] == b'+' && bytes[prev - 1] == b'+')
                    || (bytes[prev - 2] == b'-' && bytes[prev - 1] == b'-'))
            {
                mutated.insert(ident.to_string());
            }

            // Skip chained `[...]` subscripts and `.field` accesses to inspect following operator
            let mut k = i;
            loop {
                while k < len && matches!(bytes[k], b' ' | b'\t' | b'\r' | b'\n') {
                    k += 1;
                }
                if k < len && bytes[k] == b'[' {
                    if let Some(cb) = find_matching_bracket(bytes, k) {
                        k = cb + 1;
                        continue;
                    }
                } else if k < len && bytes[k] == b'.' {
                    k += 1;
                    while k < len && (bytes[k].is_ascii_alphanumeric() || bytes[k] == b'_') {
                        k += 1;
                    }
                    continue;
                }
                break;
            }
            if k < len {
                let b0 = bytes[k];
                let b1 = bytes.get(k + 1).copied().unwrap_or(0);
                let b2 = bytes.get(k + 2).copied().unwrap_or(0);
                if b0 == b'=' && b1 != b'=' {
                    let c = assign_count.entry(ident.to_string()).or_insert(0);
                    *c += 1;
                    if *c > 1 || k != i {
                        mutated.insert(ident.to_string());
                    }
                } else if (matches!(b0, b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^')
                    && b1 == b'=')
                    || ((b0 == b'+' && b1 == b'+') || (b0 == b'-' && b1 == b'-'))
                    || ((b0 == b'<' && b1 == b'<' && b2 == b'=')
                        || (b0 == b'>' && b1 == b'>' && b2 == b'='))
                {
                    mutated.insert(ident.to_string());
                }
            }

            // If calling a function with `out`/`inout` params, mark bare/indexed/field arguments mutated
            let mut ws = i;
            while ws < len && matches!(bytes[ws], b' ' | b'\t' | b'\r' | b'\n') {
                ws += 1;
            }
            if ws < len
                && bytes[ws] == b'('
                && out_param_fns.contains(ident)
                && let Some(close_p) = find_matching_paren(bytes, ws)
            {
                for arg in split_top_level_commas(&src[ws + 1..close_p]) {
                    let at = arg.trim();
                    if let Some((arg_id, _)) = next_ident_token(at) {
                        mutated.insert(arg_id.to_string());
                    }
                }
            }
            continue;
        }
        i += 1;
    }
    (mutated, occ_count, defined_macros)
}

/// Returns `true` iff `expr` is guaranteed to be a pure GLSL 450 compile-time constant expression
/// accepted by `naga::front::glsl` (numeric/bool literals, GLSL type/array constructors, arithmetic
/// operators, and optional `known_consts`).
fn is_pure_glsl_const_expr(expr: &str, known_consts: Option<&HashSet<String>>) -> bool {
    let bytes = expr.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut saw_token = false;
    while i < len {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if i + 1 < len && b == b'/' && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b.is_ascii_digit()
            || (b == b'.' && i + 1 < len && bytes[i + 1].is_ascii_digit())
        {
            saw_token = true;
            if b == b'0' && i + 1 < len && matches!(bytes[i + 1], b'x' | b'X') {
                i += 2;
                while i < len && bytes[i].is_ascii_hexdigit() {
                    i += 1;
                }
                if i < len && matches!(bytes[i], b'u' | b'U') {
                    i += 1;
                }
            } else {
                while i < len && (bytes[i].is_ascii_digit() || bytes[i] == b'.') {
                    i += 1;
                }
                if i < len && matches!(bytes[i], b'e' | b'E') {
                    i += 1;
                    if i < len && matches!(bytes[i], b'+' | b'-') {
                        i += 1;
                    }
                    while i < len && bytes[i].is_ascii_digit() {
                        i += 1;
                    }
                }
                if i < len && matches!(bytes[i], b'f' | b'F' | b'u' | b'U') {
                    i += 1;
                }
            }
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            saw_token = true;
            let start = i;
            i += 1;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if matches!(ident, "true" | "false") {
                continue;
            }
            if is_glsl_value_type(ident) {
                let mut ws = i;
                while ws < len && bytes[ws].is_ascii_whitespace() {
                    ws += 1;
                }
                if ws < len && matches!(bytes[ws], b'(' | b'[') {
                    continue;
                }
                return false;
            }
            if let Some(kc) = known_consts
                && kc.contains(ident)
            {
                // Reject function calls on known_consts or member swizzles if uncertain (swizzles on const vec are valid)
                let mut ws = i;
                while ws < len && bytes[ws].is_ascii_whitespace() {
                    ws += 1;
                }
                if ws < len && bytes[ws] == b'(' {
                    return false;
                }
                continue;
            }
            return false;
        }
        if matches!(b, b'+' | b'-' | b'*' | b'/' | b'(' | b')' | b'[' | b']' | b',' | b'.') {
            i += 1;
            continue;
        }
        return false;
    }
    saw_token
}

fn try_promote_local_const_array_stmt(stmt: &str, mutated: &HashSet<String>) -> Option<String> {
    if !stmt.contains('[') || !stmt.contains('=') {
        return None;
    }
    let lead_len = stmt.len() - stmt.trim_start().len();
    let lead = &stmt[..lead_len];
    let body = stmt[lead_len..].trim_end();
    let body_no_semi = body.strip_suffix(';')?.trim_end();
    if body_no_semi.is_empty() || body_no_semi.contains('{') || body_no_semi.contains('}') {
        return None;
    }
    let (ty, after_ty) = next_ident_token(body_no_semi)?;
    if ty == "const" || !is_glsl_value_type(ty) {
        return None;
    }
    let mut ty_array_suffix = "";
    let mut rest = after_ty.trim_start();
    if rest.starts_with('[')
        && let Some(cb) = find_matching_bracket(rest.as_bytes(), 0)
    {
        ty_array_suffix = &rest[..=cb];
        rest = rest[cb + 1..].trim_start();
    }
    let (lhs, rhs) = split_top_level_assign(rest)?;
    let lhs_t = lhs.trim();
    let rhs_t = rhs.trim();
    let (var_name, var_arr_suffix) = if let Some(br) = lhs_t.find('[') {
        (lhs_t[..br].trim(), lhs_t[br..].trim())
    } else {
        (lhs_t, "")
    };
    let combined_arr = if !var_arr_suffix.is_empty() {
        var_arr_suffix
    } else {
        ty_array_suffix
    };
    if combined_arr.is_empty() || !is_ident(var_name) || mutated.contains(var_name) {
        return None;
    }
    let (resolved_arr, resolved_rhs) = if combined_arr.contains("[]") {
        let (n, sized_rhs) = infer_unsized_array_ctor(rhs_t)?;
        (format!("[{n}]"), sized_rhs)
    } else {
        (combined_arr.to_string(), rhs_t.to_string())
    };
    if !is_pure_glsl_const_expr(&resolved_rhs, None) {
        return None;
    }
    Some(format!(
        "{lead}const {ty} {var_name}{resolved_arr} = {resolved_rhs};"
    ))
}

pub(super) fn hoist_non_const_global_initializers(src: &str) -> (String, usize) {
    let (mutated, occ_count, defined_macros) = collect_ident_usage_and_mutations(src);
    let mut known_consts: HashSet<String> = HashSet::new();
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 1024);
    let mut i = 0usize;
    let mut brace_depth = 0i32;
    let mut paren_depth = 0i32;
    let mut bracket_depth = 0i32;
    let mut stmt_start = 0usize;
    let mut ginit_count = 0usize;
    let mut at_line_start = true;

    while i < len {
        // Pass preprocessor lines through untouched (including `\` line continuations)
        if at_line_start && paren_depth == 0 && bracket_depth == 0 {
            let mut ws = i;
            while ws < len && matches!(bytes[ws], b' ' | b'\t') {
                ws += 1;
            }
            if ws < len && bytes[ws] == b'#' {
                if stmt_start < i {
                    out.push_str(&src[stmt_start..i]);
                }
                let pp_start = i;
                loop {
                    while i < len && bytes[i] != b'\n' {
                        i += 1;
                    }
                    let line_end = i;
                    if i < len && bytes[i] == b'\n' {
                        i += 1;
                    }
                    let trimmed_end = src[pp_start..line_end].trim_end_matches(['\r', ' ', '\t']);
                    if !trimmed_end.ends_with('\\') || i >= len {
                        break;
                    }
                }
                let pp_slice = &src[pp_start..i];
                if let Some(rest) = pp_slice.trim_start().strip_prefix("#define")
                    && let Some((mname, _)) = next_ident_token(rest.trim_start())
                {
                    known_consts.remove(mname);
                }
                out.push_str(pp_slice);
                stmt_start = i;
                at_line_start = true;
                continue;
            }
        }

        let b = bytes[i];
        match b {
            b'{' => {
                brace_depth += 1;
                if paren_depth == 0 && bracket_depth == 0 {
                    out.push_str(&src[stmt_start..=i]);
                    stmt_start = i + 1;
                }
                at_line_start = false;
            }
            b'}' => {
                brace_depth -= 1;
                at_line_start = false;
                if paren_depth == 0 && bracket_depth == 0 {
                    out.push_str(&src[stmt_start..=i]);
                    stmt_start = i + 1;
                }
            }
            b'(' => {
                paren_depth += 1;
                at_line_start = false;
            }
            b')' => {
                paren_depth -= 1;
                at_line_start = false;
            }
            b'[' => {
                bracket_depth += 1;
                at_line_start = false;
            }
            b']' => {
                bracket_depth -= 1;
                at_line_start = false;
            }
            b';' if brace_depth == 0 && paren_depth == 0 && bracket_depth == 0 => {
                let stmt = &src[stmt_start..=i];
                if let Some((rewritten_stmt, emitted_ginit)) = try_hoist_global_decl_stmt(
                    stmt,
                    ginit_count,
                    &mutated,
                    &occ_count,
                    &defined_macros,
                    &mut known_consts,
                ) {
                    out.push_str(&rewritten_stmt);
                    if emitted_ginit {
                        ginit_count += 1;
                    }
                } else {
                    out.push_str(stmt);
                }
                stmt_start = i + 1;
                at_line_start = false;
            }
            b';' if brace_depth > 0 && paren_depth == 0 && bracket_depth == 0 => {
                let stmt = &src[stmt_start..=i];
                if let Some(promoted) = try_promote_local_const_array_stmt(stmt, &mutated) {
                    out.push_str(&promoted);
                } else {
                    out.push_str(stmt);
                }
                stmt_start = i + 1;
                at_line_start = false;
            }
            b'\n' => {
                at_line_start = true;
            }
            b' ' | b'\t' | b'\r' => {}
            _ => {
                at_line_start = false;
            }
        }
        i += 1;
    }
    if stmt_start < len {
        out.push_str(&src[stmt_start..len]);
    }
    (out, ginit_count)
}

fn try_hoist_global_decl_stmt(
    stmt: &str,
    ginit_idx: usize,
    mutated: &HashSet<String>,
    occ_count: &std::collections::HashMap<String, usize>,
    defined_macros: &HashSet<String>,
    known_consts: &mut HashSet<String>,
) -> Option<(String, bool)> {
    // Keep leading whitespace/newlines intact for line alignment
    let lead_len = stmt.len() - stmt.trim_start().len();
    let lead = &stmt[..lead_len];
    let body = stmt[lead_len..].trim_end();
    let body_no_semi = body.strip_suffix(';')?.trim_end();
    if body_no_semi.is_empty() || body_no_semi.contains('{') || body_no_semi.contains('}') {
        return None;
    }

    // Parse optional `const` + precision qualifier + type name (+ optional type-side `[N]`/`[]`)
    let mut cur = body_no_semi;
    let mut is_const = false;
    let mut prefix = String::new();
    let mut first = next_ident_token(cur)?;
    if first.0 == "const" {
        is_const = true;
        prefix.push_str("const ");
        cur = first.1.trim_start();
        first = next_ident_token(cur)?;
    }
    let (ty, mut after_ty) = if matches!(first.0, "highp" | "mediump" | "lowp") {
        prefix.push_str(first.0);
        prefix.push(' ');
        cur = first.1.trim_start();
        let second = next_ident_token(cur)?;
        (second.0, second.1)
    } else {
        (first.0, first.1)
    };

    // Never touch `uniform`, `in`, `out`, `layout`, `struct`, `void`, `precision`, etc.
    if matches!(
        ty,
        "uniform"
            | "in"
            | "out"
            | "inout"
            | "layout"
            | "varying"
            | "attribute"
            | "struct"
            | "void"
            | "precision"
            | "invariant"
            | "precise"
            | "flat"
            | "smooth"
            | "noperspective"
            | "centroid"
            | "patch"
            | "sample"
            | "buffer"
            | "shared"
            | "coherent"
            | "volatile"
            | "restrict"
            | "readonly"
            | "writeonly"
            | "subroutine"
            | "return"
    ) {
        return None;
    }

    // Optional GLSL 430+ array brackets attached to the type (`vec3[] arr = vec3[](...);`)
    let mut ty_array_suffix = "";
    let after_ty_trim = after_ty.trim_start();
    if after_ty_trim.starts_with('[')
        && let Some(close_br) = find_matching_bracket(after_ty_trim.as_bytes(), 0)
    {
        ty_array_suffix = &after_ty_trim[..=close_br];
        after_ty = &after_ty_trim[close_br + 1..];
    }

    let decl_list = after_ty.trim_start();
    if decl_list.is_empty() {
        return None;
    }
    // Skip function prototypes (`vec3 foo(...);`) — first identifier is followed immediately by `(`.
    let first_var = next_ident_token(decl_list)?;
    if first_var.1.trim_start().starts_with('(') {
        return None;
    }

    // Split top-level comma-separated declarators
    let declarators = split_top_level_commas(decl_list);
    let mut decl_parts: Vec<String> = Vec::with_capacity(declarators.len());
    let mut init_stmts: Vec<String> = Vec::new();
    let mut any_init = false;
    let mut fixed_const_parts: Vec<String> = Vec::new();
    let mut promoted_const_parts: Vec<String> = Vec::new();
    let mut dropped_dead = false;
    let value_ty = is_glsl_value_type(ty);

    for d in declarators {
        let dt = d.trim();
        if dt.is_empty() {
            continue;
        }
        if let Some((lhs, rhs)) = split_top_level_assign(dt) {
            let lhs_t = lhs.trim();
            let rhs_t = rhs.trim();
            if lhs_t.is_empty() || rhs_t.is_empty() {
                return None;
            }
            // Extract bare identifier name (stripping optional `[N]` array suffix)
            let (var_name, var_arr_suffix) = if let Some(br) = lhs_t.find('[') {
                (lhs_t[..br].trim(), lhs_t[br..].trim())
            } else {
                (lhs_t, "")
            };
            if !is_ident(var_name) {
                return None;
            }
            let combined_arr = if !var_arr_suffix.is_empty() {
                var_arr_suffix
            } else {
                ty_array_suffix
            };
            let (resolved_arr, resolved_rhs) = if combined_arr.contains("[]") {
                let (n, sized_rhs) = infer_unsized_array_ctor(rhs_t)?;
                (format!("[{n}]"), sized_rhs)
            } else {
                (combined_arr.to_string(), rhs_t.to_string())
            };
            if is_const {
                if !defined_macros.contains(var_name) && combined_arr.is_empty() {
                    known_consts.insert(var_name.to_string());
                }
                fixed_const_parts.push(format!("{var_name}{resolved_arr} = {resolved_rhs}"));
            } else if value_ty
                && !mutated.contains(var_name)
                && !defined_macros.contains(var_name)
                && is_pure_glsl_const_expr(&resolved_rhs, Some(known_consts))
            {
                // Promote read-only pure-constant global (especially LUT arrays like `quality[12]`,
                // `neighbourhoodOffsets[8]`, `weight[7]`, `jitterOffsets[8]`) to `const` so naga
                // emits `OpConstantComposite` instead of per-pixel Private local-memory spills.
                if combined_arr.is_empty() {
                    known_consts.insert(var_name.to_string());
                }
                promoted_const_parts.push(format!("{var_name}{resolved_arr} = {resolved_rhs}"));
            } else if !mutated.contains(var_name)
                && occ_count.get(var_name).copied().unwrap_or(2) <= 1
                && !resolved_rhs.contains("image")
                && !resolved_rhs.contains("atomic")
                && !resolved_rhs.contains("++")
                && !resolved_rhs.contains("--")
                && !resolved_rhs.contains('=')
            {
                // Dead global variable never referenced anywhere in this stage: skip global & `_of_ginit`.
                dropped_dead = true;
            } else {
                decl_parts.push(format!("{var_name}{resolved_arr}"));
                init_stmts.push(format!("    {var_name} = {resolved_rhs};"));
            }
            any_init = true;
        } else {
            let suffix = if !ty_array_suffix.is_empty() && !dt.contains('[') {
                ty_array_suffix
            } else {
                ""
            };
            if is_const {
                fixed_const_parts.push(format!("{dt}{suffix}"));
            } else {
                decl_parts.push(format!("{dt}{suffix}"));
            }
        }
    }

    if !any_init {
        return None;
    }

    if is_const {
        if ty_array_suffix != "[]" && !decl_list.contains("[]") {
            return None;
        }
        return Some((
            format!("{lead}{prefix}{ty} {};", fixed_const_parts.join(", ")),
            false,
        ));
    }

    if init_stmts.is_empty() && promoted_const_parts.is_empty() && decl_parts.is_empty() && dropped_dead {
        return Some((lead.to_string(), false));
    }

    let mut res = String::with_capacity(stmt.len() + 64);
    res.push_str(lead);
    if !promoted_const_parts.is_empty() {
        res.push_str("const ");
        res.push_str(&prefix);
        res.push_str(ty);
        res.push(' ');
        res.push_str(&promoted_const_parts.join(", "));
        res.push(';');
        if !decl_parts.is_empty() {
            res.push('\n');
        }
    }
    if !decl_parts.is_empty() {
        res.push_str(&prefix);
        res.push_str(ty);
        res.push(' ');
        res.push_str(&decl_parts.join(", "));
        res.push(';');
    }
    let emitted_ginit = !init_stmts.is_empty();
    if emitted_ginit {
        res.push_str("\nvoid _of_ginit_");
        res.push_str(&ginit_idx.to_string());
        res.push_str("() {\n");
        for s in init_stmts {
            res.push_str(&s);
            res.push('\n');
        }
        res.push('}');
    }
    Some((res, emitted_ginit))
}

/// Infers fixed length `N` for GLSL 430+ unsized array constructors like `vec3[](a, b, c)`
/// and rewrites them to explicit-size GLSL 450 `vec3[N](a, b, c)` required by `naga`.
fn infer_unsized_array_ctor(rhs: &str) -> Option<(usize, String)> {
    let br_pos = rhs.find("[]")?;
    let after_br = &rhs[br_pos + 2..];
    let ws = after_br.len() - after_br.trim_start().len();
    let open_p = br_pos + 2 + ws;
    if rhs.as_bytes().get(open_p) != Some(&b'(') {
        return None;
    }
    let close_p = find_matching_paren(rhs.as_bytes(), open_p)?;
    let inner = &rhs[open_p + 1..close_p];
    let elems = split_top_level_commas(inner)
        .into_iter()
        .filter(|e| !e.trim().is_empty())
        .count();
    if elems == 0 {
        return None;
    }
    let mut sized = String::with_capacity(rhs.len() + 8);
    sized.push_str(&rhs[..br_pos + 1]);
    sized.push_str(&elems.to_string());
    sized.push_str(&rhs[br_pos + 1..]);
    Some((elems, sized))
}

fn next_ident_token(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    if bytes.is_empty() || !(bytes[0].is_ascii_alphabetic() || bytes[0] == b'_') {
        return None;
    }
    let mut i = 1usize;
    while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
        i += 1;
    }
    Some((&s[..i], &s[i..]))
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut start = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b',' if depth == 0 => {
                out.push(&s[start..idx]);
                start = idx + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn split_top_level_assign(s: &str) -> Option<(&str, &str)> {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    for (idx, &b) in bytes.iter().enumerate() {
        match b {
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth -= 1,
            b'=' if depth == 0 => {
                let prev = idx.checked_sub(1).and_then(|k| bytes.get(k)).copied();
                let next = bytes.get(idx + 1).copied();
                if next != Some(b'=')
                    && !matches!(prev, Some(b'=' | b'!' | b'<' | b'>' | b'+' | b'-' | b'*' | b'/'))
                {
                    return Some((&s[..idx], &s[idx + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}
