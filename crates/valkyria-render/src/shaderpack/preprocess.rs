//! Recursive `#include` preprocessor, OptiFine/Iris option discovery & patching, and
//! buffer/shadow directive scanner (`DRAWBUFFERS`, `RENDERTARGETS`, `shadowMapResolution`,
//! `shadowDistance`, `colortexNFormat`, `colortexNClear`, etc.).

mod conditions;

use conditions::Conditions;
use super::loader::{VirtualShaderFs, normalize_rel_path};
use super::{BufferConfig, ColortexFormat, ShaderOptionKind, ShaderPackOption, ShaderProgramId};
use std::collections::{HashMap, HashSet};

/// Computes a deterministic hash of active option overrides for SPIR-V disk caching.
pub fn hash_overrides(overrides: &HashMap<String, String>) -> u64 {
    let mut pairs: Vec<(&String, &String)> = overrides.iter().collect();
    pairs.sort_by(|a, b| a.0.cmp(b.0));
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for (k, v) in pairs {
        for &b in k.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= b'=' as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
        for &b in v.as_bytes() {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= b'\n' as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Scans all `.vsh`, `.fsh`, and `.glsl` files in the pack for configurable OptiFine/Iris options:
/// - `#define OPTION_NAME VALUE // comment [v0 v1 v2]`
/// - `//#define TOGGLE_NAME // comment`
/// - `const int/float OPTION_NAME = VALUE; // comment [v0 v1 v2]`
pub fn discover_options(
    vfs: &VirtualShaderFs,
    lang: &HashMap<String, String>,
) -> Vec<ShaderPackOption> {
    let mut seen: HashSet<String> = HashSet::new();
    let mut options: Vec<ShaderPackOption> = Vec::new();

    for path in vfs.paths() {
        let is_shader = path.ends_with(".vsh")
            || path.ends_with(".fsh")
            || path.ends_with(".glsl")
            || path.ends_with(".inc")
            || path.ends_with(".h")
            || path.ends_with(".lib");
        if !is_shader {
            continue;
        }
        let Some(text) = vfs.read_text(path) else {
            continue;
        };
        for raw_line in text.lines() {
            let trimmed = raw_line.trim();
            if let Some(opt) = parse_option_line(trimmed, lang)
                && seen.insert(opt.name.clone())
            {
                options.push(opt);
            }
        }
    }
    options
}

fn parse_option_line(
    trimmed: &str,
    lang: &HashMap<String, String>,
) -> Option<ShaderPackOption> {
    // 1. Commented-out boolean toggle: `//#define FOO // comment`
    if let Some(rest) = trimmed.strip_prefix("//") {
        let r = rest.trim_start();
        if let Some(after_def) = r.strip_prefix("#define ") {
            let (code, comment) = split_line_comment(after_def);
            let mut toks = code.split_whitespace();
            let name = toks.next()?;
            if !is_valid_option_ident(name) || toks.next().is_some() {
                return None;
            }
            // Only expose toggles that carry a comment or lang entry (matches OptiFine convention)
            if comment.is_empty() && !lang.contains_key(&format!("option.{name}")) {
                return None;
            }
            let display_name = lang
                .get(&format!("option.{name}"))
                .cloned()
                .unwrap_or_else(|| humanize_option_name(name));
            return Some(ShaderPackOption {
                name: name.to_string(),
                display_name,
                comment: comment.to_string(),
                kind: ShaderOptionKind::BoolToggle,
                default_value: "false".to_string(),
                current_value: "false".to_string(),
                values: vec!["false".to_string(), "true".to_string()],
                is_const: false,
            });
        }
        return None;
    }

    // 2. Active `#define NAME [VAL] // [v0 v1 ...]`
    if let Some(after_def) = trimmed.strip_prefix("#define ") {
        let (code, comment) = split_line_comment(after_def);
        let mut toks = code.split_whitespace();
        let name = toks.next()?;
        if !is_valid_option_ident(name) || name.contains('(') {
            return None;
        }
        let val_opt = toks.next();
        if toks.next().is_some() {
            return None; // Skip multi-token expression macros
        }
        let bracket_vals = extract_bracket_values(comment);
        if let Some(val) = val_opt {
            if bracket_vals.is_empty() && !lang.contains_key(&format!("option.{name}")) {
                return None;
            }
            let mut values = bracket_vals;
            if values.is_empty() {
                values.push(val.to_string());
            } else if !values.iter().any(|v| v == val) {
                values.insert(0, val.to_string());
            }
            let display_name = lang
                .get(&format!("option.{name}"))
                .cloned()
                .unwrap_or_else(|| humanize_option_name(name));
            return Some(ShaderPackOption {
                name: name.to_string(),
                display_name,
                comment: strip_bracket_values(comment),
                kind: ShaderOptionKind::ValueList,
                default_value: val.to_string(),
                current_value: val.to_string(),
                values,
                is_const: false,
            });
        } else {
            if comment.is_empty() && !lang.contains_key(&format!("option.{name}")) {
                return None;
            }
            let display_name = lang
                .get(&format!("option.{name}"))
                .cloned()
                .unwrap_or_else(|| humanize_option_name(name));
            return Some(ShaderPackOption {
                name: name.to_string(),
                display_name,
                comment: comment.to_string(),
                kind: ShaderOptionKind::BoolToggle,
                default_value: "true".to_string(),
                current_value: "true".to_string(),
                values: vec!["false".to_string(), "true".to_string()],
                is_const: false,
            });
        }
    }

    // 3. `const int/float/bool NAME = VALUE; // [v0 v1 ...]`
    if let Some(after_const) = trimmed.strip_prefix("const ") {
        let (code, comment) = split_line_comment(after_const);
        let bracket_vals = extract_bracket_values(comment);
        let code_semi = code.trim().trim_end_matches(';').trim();
        let (lhs, rhs) = code_semi.split_once('=')?;
        let mut lhs_toks = lhs.split_whitespace();
        let ty = lhs_toks.next()?;
        if !matches!(ty, "int" | "float" | "bool") {
            return None;
        }
        let name = lhs_toks.next()?;
        if !is_valid_option_ident(name) {
            return None;
        }
        if bracket_vals.is_empty() && !lang.contains_key(&format!("option.{name}")) {
            return None;
        }
        let val = rhs.trim();
        let display_name = lang
            .get(&format!("option.{name}"))
            .cloned()
            .unwrap_or_else(|| humanize_option_name(name));
        if ty == "bool" {
            return Some(ShaderPackOption {
                name: name.to_string(),
                display_name,
                comment: strip_bracket_values(comment),
                kind: ShaderOptionKind::BoolToggle,
                default_value: val.to_string(),
                current_value: val.to_string(),
                values: vec!["false".to_string(), "true".to_string()],
                is_const: true,
            });
        }
        let mut values = bracket_vals;
        if values.is_empty() {
            values.push(val.to_string());
        } else if !values.iter().any(|v| v == val) {
            values.insert(0, val.to_string());
        }
        return Some(ShaderPackOption {
            name: name.to_string(),
            display_name,
            comment: strip_bracket_values(comment),
            kind: ShaderOptionKind::ValueList,
            default_value: val.to_string(),
            current_value: val.to_string(),
            values,
            is_const: true,
        });
    }
    None
}

fn is_valid_option_ident(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('_')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !matches!(
            s,
            "MC_VERSION"
                | "MC_GL_VERSION"
                | "MC_GLSL_VERSION"
                | "MC_OS_WINDOWS"
                | "MC_RENDER_QUALITY"
                | "MC_SHADOW_QUALITY"
        )
}

fn split_line_comment(s: &str) -> (&str, &str) {
    if let Some(pos) = s.find("//") {
        (s[..pos].trim(), s[pos + 2..].trim())
    } else {
        (s.trim(), "")
    }
}

fn extract_bracket_values(comment: &str) -> Vec<String> {
    let Some(l) = comment.find('[') else {
        return Vec::new();
    };
    let Some(r_rel) = comment[l + 1..].find(']') else {
        return Vec::new();
    };
    comment[l + 1..l + 1 + r_rel]
        .split_whitespace()
        .map(|s| s.to_string())
        .collect()
}

fn strip_bracket_values(comment: &str) -> String {
    if let Some(l) = comment.find('[')
        && let Some(r_rel) = comment[l + 1..].find(']')
    {
        let mut out = String::new();
        out.push_str(comment[..l].trim());
        let tail = comment[l + 2 + r_rel..].trim();
        if !tail.is_empty() {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(tail);
        }
        return out;
    }
    comment.trim().to_string()
}

fn humanize_option_name(name: &str) -> String {
    name.split('_')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let mut ch = p.chars();
            match ch.next() {
                Some(first) => {
                    let mut s = first.to_uppercase().to_string();
                    s.push_str(&ch.as_str().to_ascii_lowercase());
                    s
                }
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Expands recursive `#include` directives and patches `#define` / `const` options cleanly.
pub fn preprocess_source(
    vfs: &VirtualShaderFs,
    dimension: i8,
    current_rel: &str,
    source: &str,
    overrides: &HashMap<String, String>,
) -> String {
    let mut include_stack: Vec<String> = vec![normalize_rel_path(current_rel)];
    let expanded = expand_includes_rec(vfs, dimension, current_rel, source, &mut include_stack, 0);
    if overrides.is_empty() {
        return expanded;
    }
    apply_option_overrides(&expanded, overrides)
}

fn expand_includes_rec(
    vfs: &VirtualShaderFs,
    dimension: i8,
    current_rel: &str,
    source: &str,
    stack: &mut Vec<String>,
    depth: usize,
) -> String {
    if depth > 24 {
        return source.to_string();
    }
    let parent_dir = current_rel
        .rsplit_once('/')
        .map(|(d, _)| d)
        .unwrap_or("");
    let mut out = String::with_capacity(source.len() + 256);
    for line in source.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed
            .strip_prefix('#')
            .and_then(|r| strip_pp_kw(r.trim_start(), "include"))
        {
            let rest = rest.trim();
            let path_opt = rest
                .strip_prefix('"')
                .and_then(|s| s.split('"').next())
                .or_else(|| rest.strip_prefix('<').and_then(|s| s.split('>').next()));
            if let Some(inc_path) = path_opt {
                let target_rel = if let Some(rooted) = inc_path.strip_prefix('/') {
                    normalize_rel_path(rooted)
                } else if parent_dir.is_empty() {
                    normalize_rel_path(inc_path)
                } else {
                    normalize_rel_path(&format!("{parent_dir}/{inc_path}"))
                };
                if !stack.iter().any(|s| s == &target_rel)
                    && let Some(inc_text) = vfs.read_dim_text(dimension, &target_rel)
                {
                    stack.push(target_rel.clone());
                    let sub = expand_includes_rec(
                        vfs,
                        dimension,
                        &target_rel,
                        &inc_text,
                        stack,
                        depth + 1,
                    );
                    stack.pop();
                    out.push_str(&sub);
                    out.push('\n');
                    continue;
                } else {
                    // Comment out unresolved optional/guarded `#include` so `naga` never errors
                    // on a raw `#include` directive inside an inactive `#ifdef` branch.
                    out.push_str("// Unresolved include: ");
                    out.push_str(inc_path);
                    out.push('\n');
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn apply_option_overrides(source: &str, overrides: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(source.len() + 128);
    for line in source.lines() {
        let trimmed = line.trim();
        // Commented toggle `//#define NAME`
        if let Some(rest) = trimmed.strip_prefix("//") {
            let r = rest.trim_start();
            if let Some(after_def) = r.strip_prefix("#define ") {
                let (code, _) = split_line_comment(after_def);
                let mut toks = code.split_whitespace();
                if let Some(name) = toks.next()
                    && toks.next().is_none()
                    && let Some(val) = overrides.get(name)
                {
                    if val.eq_ignore_ascii_case("true") {
                        out.push_str("#define ");
                        out.push_str(name);
                        out.push('\n');
                    } else if val.eq_ignore_ascii_case("false") {
                        out.push_str("//#define ");
                        out.push_str(name);
                        out.push('\n');
                    } else {
                        out.push_str("#define ");
                        out.push_str(name);
                        out.push(' ');
                        out.push_str(val);
                        out.push('\n');
                    }
                    continue;
                }
            }
        }
        // Active `#define NAME [VAL]`
        if let Some(after_def) = trimmed.strip_prefix("#define ") {
            let (code, _) = split_line_comment(after_def);
            let mut toks = code.split_whitespace();
            if let Some(name) = toks.next()
                && let Some(val) = overrides.get(name)
            {
                let has_old_val = toks.next().is_some();
                if !has_old_val && val.eq_ignore_ascii_case("false") {
                    out.push_str("//#define ");
                    out.push_str(name);
                    out.push('\n');
                    continue;
                } else if !has_old_val && val.eq_ignore_ascii_case("true") {
                    out.push_str("#define ");
                    out.push_str(name);
                    out.push('\n');
                    continue;
                } else if has_old_val {
                    out.push_str("#define ");
                    out.push_str(name);
                    out.push(' ');
                    out.push_str(val);
                    out.push('\n');
                    continue;
                }
            }
        }
        // `const int/float/bool NAME = VALUE;`
        if let Some(after_const) = trimmed.strip_prefix("const ") {
            let (code, _) = split_line_comment(after_const);
            let code_semi = code.trim().trim_end_matches(';').trim();
            if let Some((lhs, _)) = code_semi.split_once('=') {
                let mut lhs_toks = lhs.split_whitespace();
                if let (Some(ty), Some(name)) = (lhs_toks.next(), lhs_toks.next())
                    && matches!(ty, "int" | "float" | "bool")
                    && let Some(val) = overrides.get(name)
                {
                    out.push_str(&format!("const {ty} {name} = {val};\n"));
                    continue;
                }
            }
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// Keep the active GLSL branches and explicitly undefine repeated macros for Naga.
pub fn evaluate_pp_conditionals_and_redefines(
    src: &str,
    preamble_macros: &[&str],
) -> String {
    let mut defines: HashMap<String, String> = default_builtin_defines();
    let mut active_pp_names: HashSet<String> = preamble_macros
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    for k in defines.keys() {
        active_pp_names.insert(k.clone());
    }

    // Join `\` line continuations ONLY on preprocessor directive lines while preserving
    // clean newline structure for normal GLSL lines.
    let raw_lines: Vec<&str> = src.lines().collect();
    let mut out = String::with_capacity(src.len() + 256);
    let mut conditions = Conditions::default();

    let mut idx = 0usize;
    while idx < raw_lines.len() {
        let raw_line = raw_lines[idx];
        let trimmed_start = raw_line.trim_start();
        if trimmed_start.starts_with('#') {
            let mut full = std::borrow::Cow::Borrowed(raw_line);
            let mut joined_lines = 0usize;
            while full.trim_end().ends_with('\\') && idx + 1 < raw_lines.len() {
                if let Some(bs) = full.rfind('\\') {
                    full.to_mut().truncate(bs);
                }
                idx += 1;
                joined_lines += 1;
                full.to_mut().push(' ');
                full.to_mut().push_str(raw_lines[idx].trim_start());
            }
            let trimmed = full.trim();
            let r = trimmed.strip_prefix('#').unwrap_or("").trim_start();

            if conditions.consume(r, &defines) || !conditions.active() {
                idx += 1;
                continue;
            }

            if let Some(after_def) = strip_pp_kw(r, "define") {
                let (code, _) = split_line_comment(after_def);
                // Macro name ends at first whitespace or `(` (for function-like macros `#define F(x)`).
                let name_end = code
                    .find(|c: char| c.is_ascii_whitespace() || c == '(')
                    .unwrap_or(code.len());
                let macro_name = &code[..name_end];
                let is_fn_like = code.as_bytes().get(name_end) == Some(&b'(');
                if !macro_name.is_empty() {
                    if !is_fn_like {
                        let rhs = code[name_end..].trim();
                        let v = if rhs.is_empty() {
                            "1".to_string()
                        } else {
                            rhs.to_string()
                        };
                        defines.insert(macro_name.to_string(), v);
                    } else {
                        defines.insert(macro_name.to_string(), "1".to_string());
                    }
                    if !active_pp_names.insert(macro_name.to_string()) {
                        out.push_str("#undef ");
                        out.push_str(macro_name);
                        out.push('\n');
                    }
                }
                // Preserve original continuations for the shader compiler.
                for line in &raw_lines[idx - joined_lines..=idx] {
                    out.push_str(line);
                    out.push('\n');
                }
                idx += 1;
                continue;
            } else if let Some(after_undef) = strip_pp_kw(r, "undef") {
                let ident = split_line_comment(after_undef)
                    .0
                    .split_whitespace()
                    .next()
                    .unwrap_or("");
                if !ident.is_empty() {
                    defines.remove(ident);
                    active_pp_names.remove(ident);
                }
                out.push_str(raw_line);
                out.push('\n');
                idx += 1;
                continue;
            } else if strip_pp_kw(r, "error").is_some()
                || strip_pp_kw(r, "pragma").is_some()
                || strip_pp_kw(r, "line").is_some()
            {
                // Keep `#pragma`/`#line` benignly stripped so `pp-rs` never chokes on vendor pragmas.
                idx += 1;
                continue;
            }
        }

        if conditions.active() {
            out.push_str(raw_line);
            out.push('\n');
        }
        idx += 1;
    }
    out
}

fn default_builtin_defines() -> HashMap<String, String> {
    let mut defines = HashMap::new();
    defines.insert("MC_VERSION".to_string(), "10809".to_string());
    defines.insert("MC_GL_VERSION".to_string(), "450".to_string());
    defines.insert("MC_GLSL_VERSION".to_string(), "450".to_string());
    defines.insert("MC_OS_WINDOWS".to_string(), "1".to_string());
    defines.insert("MC_RENDER_QUALITY".to_string(), "1".to_string());
    defines.insert("MC_SHADOW_QUALITY".to_string(), "1".to_string());
    defines.insert("MC_HAND_DEPTH".to_string(), "0.125".to_string());
    defines.insert("gl_MaxDrawBuffers".to_string(), "8".to_string());
    defines
}

/// Evaluate property branches using pack options and the built-in shader macros.
pub(super) fn filter_properties_conditionals(
    text: &str,
    option_values: &HashMap<String, String>,
) -> String {
    let mut defines = default_builtin_defines();
    // Signal modern Iris buffer-sizing support inside `shaders.properties` so packs like
    // Complementary enable half-res reflection targets (`size.buffer.colortex1/7 = REFLECTION_RES`).
    defines.insert(
        "IRIS_FEATURE_BLOCK_EMISSION_ATTRIBUTE".to_string(),
        "1".to_string(),
    );
    for (k, v) in option_values {
        let vt = v.trim();
        if vt.eq_ignore_ascii_case("false") {
            defines.remove(k);
        } else if vt.eq_ignore_ascii_case("true") {
            defines.insert(k.clone(), "1".to_string());
        } else {
            defines.insert(k.clone(), vt.to_string());
        }
    }
    let mut conditions = Conditions::default();
    let mut out = String::with_capacity(text.len());
    for raw_line in text.lines() {
        let trimmed = raw_line.trim();
        if let Some(after_hash) = trimmed.strip_prefix('#') {
            let r = after_hash.trim_start();
            if conditions.consume(r, &defines) {
                continue;
            }
            if let Some(after_def) = strip_pp_kw(r, "define") {
                if conditions.active() {
                    let (code, _) = split_line_comment(after_def);
                    let mut toks = code.split_whitespace();
                    if let Some(name) = toks.next() {
                        let rest = code[name.len()..].trim();
                        let val = if rest.is_empty() { "1" } else { rest };
                        defines.insert(name.to_string(), val.to_string());
                    }
                }
                continue;
            } else if let Some(after_undef) = strip_pp_kw(r, "undef") {
                if conditions.active() {
                    let ident = split_line_comment(after_undef)
                        .0
                        .split_whitespace()
                        .next()
                        .unwrap_or("");
                    if !ident.is_empty() {
                        defines.remove(ident);
                    }
                }
                continue;
            }
        }
        if conditions.active() {
            out.push_str(raw_line);
            out.push('\n');
        }
    }
    out
}

/// Only active branches may change render targets, shadows or texture formats.
pub fn harvest_directives(
    vsh: &str,
    fsh: &str,
    stage: ShaderProgramId,
    config: &mut BufferConfig,
) -> (Vec<u8>, u16) {
    let mut draw_buffers: Option<Vec<u8>> = None;
    let mut stage_mipmap_mask: u16 = 0;

    for src in [vsh, fsh] {
        // Active macro table initialized with standard OptiFine/Iris built-in preprocessor macros.
        let mut defines: HashMap<String, String> = default_builtin_defines();

        let mut conditions = Conditions::default();

        for raw_line in src.lines() {
            let trimmed = raw_line.trim();

            if let Some(rest) = trimmed.strip_prefix('#') {
                let r = rest.trim_start();
                if conditions.consume(r, &defines) || !conditions.active() {
                    continue;
                }

                if let Some(after_def) = strip_pp_kw(r, "define") {
                    let (code, _) = split_line_comment(after_def);
                    let mut toks = code.split_whitespace();
                    if let Some(k) = toks.next()
                        && !k.contains('(')
                    {
                        let rest_val: Vec<&str> = toks.collect();
                        let v = if rest_val.is_empty() {
                            "1".to_string()
                        } else {
                            rest_val.join(" ")
                        };
                        defines.insert(k.to_string(), v);
                    }
                    continue;
                } else if let Some(after_undef) = strip_pp_kw(r, "undef") {
                    let ident = split_line_comment(after_undef)
                        .0
                        .split_whitespace()
                        .next()
                        .unwrap_or("");
                    defines.remove(ident);
                    continue;
                }
            }

            if !conditions.active() {
                continue;
            }

            // A buffer directive inside a line comment is inactive.
            let line_no_sl = match raw_line.find("//") {
                Some(idx) => &raw_line[..idx],
                None => raw_line,
            };

            // 2. Parse `/* DRAWBUFFERS:012 */`, `/* RENDERTARGETS:0,1,2 */`, `/* colortex0Format:... */`
            let mut cursor = line_no_sl;
            while let Some(cstart) = cursor.find("/*") {
                let after = &cursor[cstart + 2..];
                let Some(cend) = after.find("*/") else {
                    break;
                };
                let body = after[..cend].trim();
                if let Some((tag, rest)) = body.split_once(':') {
                    let tag_trim = tag.trim();
                    if tag_trim == "DRAWBUFFERS" {
                        let mut list = Vec::new();
                        for ch in rest.trim().chars() {
                            if let Some(d) = ch.to_digit(16)
                                && d < super::MAX_COLORTEX as u32
                            {
                                list.push(d as u8);
                            }
                        }
                        if !list.is_empty() {
                            draw_buffers = Some(list);
                        }
                    } else if tag_trim == "RENDERTARGETS" {
                        let mut list = Vec::new();
                        for part in rest.trim().split(',') {
                            if let Ok(n) = part.trim().parse::<u8>()
                                && (n as usize) < super::MAX_COLORTEX
                            {
                                list.push(n);
                            }
                        }
                        if !list.is_empty() {
                            draw_buffers = Some(list);
                        }
                    } else {
                        parse_colortex_format_comment(body, config);
                    }
                }
                cursor = &after[cend + 2..];
            }

            // 3. Parse `const int/float/bool ...` OptiFine configuration directives
            //    (also supports OptiFine single-line block-commented `/* const int ...; */`!)
            let mut active_trimmed = line_no_sl.trim();
            if let Some(inner) = active_trimmed
                .strip_prefix("/*")
                .and_then(|s| s.strip_suffix("*/"))
            {
                let inner_t = inner.trim();
                if inner_t.starts_with("const ") {
                    active_trimmed = inner_t;
                }
            }
            if !active_trimmed.starts_with("const ") {
                continue;
            }
            let code = active_trimmed.trim_start_matches("const ").trim();
            let Some((lhs, rhs)) = code.trim_end_matches(';').split_once('=') else {
                continue;
            };
            let mut toks = lhs.split_whitespace();
            let Some(_ty) = toks.next() else { continue };
            let Some(name) = toks.next() else { continue };
            let raw_val = rhs.trim();
            let val = defines.get(raw_val).map(String::as_str).unwrap_or(raw_val);
            match name {
                "shadowMapResolution" => {
                    if let Ok(r) = val.parse::<u32>() {
                        config.shadow_map_resolution = r.clamp(256, 4096);
                    }
                }
                "shadowDistance" => {
                    if let Ok(d) = val.trim_end_matches(['f', 'F']).parse::<f32>() {
                        config.shadow_distance = d.clamp(16.0, 512.0);
                    }
                }
                "shadowIntervalSize" => {
                    if let Ok(s) = val.trim_end_matches(['f', 'F']).parse::<f32>() {
                        config.shadow_interval_size = s.clamp(0.1, 32.0);
                    }
                }
                "sunPathRotation" => {
                    if let Ok(deg) = val.trim_end_matches(['f', 'F']).parse::<f32>() {
                        config.sun_path_rotation = deg;
                    }
                }
                "noiseTextureResolution" => {
                    if let Ok(n) = val.parse::<u32>() {
                        config.noise_texture_resolution = n.clamp(16, 512);
                    }
                }
                "ambientOcclusionLevel" => {
                    if let Ok(a) = val.trim_end_matches(['f', 'F']).parse::<f32>() {
                        config.ambient_occlusion_level = a.clamp(0.0, 1.0);
                    }
                }
                "centerDepthHalflife" => {
                    if let Ok(h) = val.trim_end_matches(['f', 'F']).parse::<f32>() {
                        config.center_depth_halflife = h.clamp(0.01, 20.0);
                    }
                }
                "shadowHardwareFiltering"
                | "shadowHardwareFiltering0"
                | "shadowHardwareFiltering1" => {
                    config.shadow_hw_filtering = val.eq_ignore_ascii_case("true");
                }
                _ => {
                    if let Some(idx) = colortex_format_const_index(name) {
                        config.colortex_formats[idx] = ColortexFormat::from_optifine_name(val);
                    } else if let Some(idx) = colortex_clear_const_index(name) {
                        config.colortex_clear[idx] = val.eq_ignore_ascii_case("true");
                    } else if let Some(idx) = colortex_mipmap_const_index(name) {
                        let enabled = val.eq_ignore_ascii_case("true");
                        config.colortex_mipmap[idx] = enabled;
                        if enabled {
                            stage_mipmap_mask |= 1u16 << idx;
                        }
                    } else if let Some(idx) = colortex_clear_color_const_index(name)
                        && let Some(rgba) = parse_vec4_literal(raw_val)
                    {
                        config.colortex_clear_color[idx] = rgba;
                    }
                }
            }
        }
    }

    let mut bufs = draw_buffers.unwrap_or_else(|| vec![0]);
    if stage == ShaderProgramId::Final {
        bufs = vec![0];
    } else if stage == ShaderProgramId::Shadow {
        bufs.retain(|&b| b < 2);
        if bufs.is_empty() {
            bufs.push(0);
        }
    } else {
        for &b in &bufs {
            if (b as usize) + 1 > config.colortex_used_count {
                config.colortex_used_count = ((b as usize) + 1).min(super::MAX_COLORTEX);
            }
        }
    }
    (bufs, stage_mipmap_mask)
}

fn strip_pp_kw<'a>(s: &'a str, kw: &str) -> Option<&'a str> {
    let rest = s.strip_prefix(kw)?;
    match rest.as_bytes().first() {
        None => Some(""),
        Some(b) if b.is_ascii_whitespace() || *b == b'(' || *b == b'!' || *b == b'/' => Some(rest.trim_start()),
        _ => None,
    }
}

fn parse_colortex_format_comment(body: &str, config: &mut BufferConfig) {
    // Handles both `/* GAUX4FORMAT:RGBA16F */`, `/* GAUX4FORMAT: RGBA16F */`, and
    // multi-entry `/* GNORMALFORMAT:RGB16 GAUX4FORMAT:RGBA16F */` (case-insensitive!).
    let toks: Vec<&str> = body.split_whitespace().collect();
    let mut i = 0usize;
    while i < toks.len() {
        let tok = toks[i];
        if let Some((k, v)) = tok.split_once(':') {
            let val = if !v.is_empty() {
                v
            } else if i + 1 < toks.len() {
                i += 1;
                toks[i]
            } else {
                ""
            };
            if !val.is_empty()
                && let Some(idx) = colortex_format_const_index(k.trim())
            {
                config.colortex_formats[idx] = ColortexFormat::from_optifine_name(val.trim());
            }
        }
        i += 1;
    }
}

fn colortex_prefix_index(prefix: &str) -> Option<usize> {
    match prefix.to_ascii_lowercase().as_str() {
        "gcolor" => Some(0),
        "gdepth" => Some(1),
        "gnormal" => Some(2),
        "composite" => Some(3),
        "gaux1" => Some(4),
        "gaux2" => Some(5),
        "gaux3" => Some(6),
        "gaux4" => Some(7),
        other => other
            .strip_prefix("colortex")
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|&i| i < super::MAX_COLORTEX),
    }
}

fn colortex_format_const_index(name: &str) -> Option<usize> {
    let low = name.to_ascii_lowercase();
    let prefix = low.strip_suffix("format")?;
    colortex_prefix_index(prefix)
}

fn colortex_clear_const_index(name: &str) -> Option<usize> {
    let prefix = name.strip_suffix("Clear")?;
    colortex_prefix_index(prefix)
}

fn colortex_mipmap_const_index(name: &str) -> Option<usize> {
    let prefix = name.strip_suffix("MipmapEnabled")?;
    colortex_prefix_index(prefix)
}

fn colortex_clear_color_const_index(name: &str) -> Option<usize> {
    let prefix = name.strip_suffix("ClearColor")?;
    colortex_prefix_index(prefix)
}

fn parse_vec4_literal(raw: &str) -> Option<[f32; 4]> {
    let s = raw.trim().strip_prefix("vec4")?.trim();
    let inner = s.strip_prefix('(')?.strip_suffix(')')?;
    let vals: Vec<f32> = inner
        .split(',')
        .filter_map(|p| p.trim().trim_end_matches(['f', 'F']).parse::<f32>().ok())
        .collect();
    match vals.as_slice() {
        [a] => Some([*a, *a, *a, *a]),
        [r, g, b, a] => Some([*r, *g, *b, *a]),
        _ => None,
    }
}

#[test]
fn nested_branches_match_across_source_properties_and_buffer_selection() {
    let source = "#if 0
#ifdef MC_VERSION
/* DRAWBUFFERS:3 */
#else
/* DRAWBUFFERS:4 */
#endif
#elif MC_VERSION >= 10809
/* DRAWBUFFERS:02 */
#elif 1
/* DRAWBUFFERS:5 */
#else
/* DRAWBUFFERS:6 */
#endif";
    let expected = "/* DRAWBUFFERS:02 */\n";
    assert_eq!(evaluate_pp_conditionals_and_redefines(source, &[]), expected);
    assert_eq!(filter_properties_conditionals(source, &HashMap::new()), expected);
    let mut config = BufferConfig::default();
    let (targets, _) = harvest_directives("", source, ShaderProgramId::GbuffersTerrain, &mut config);
    assert_eq!(targets, [0, 2]);
}
