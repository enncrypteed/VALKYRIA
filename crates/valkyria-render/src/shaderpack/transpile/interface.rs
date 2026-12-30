//! Varyings, interface blocks and fragment output locations.
use super::{BTreeMap, HashSet, VaryingDecl};

pub(super) fn collect_varyings(
    src: &str,
    is_vertex: bool,
    varyings: &mut BTreeMap<String, VaryingDecl>,
) -> HashSet<String> {
    let mut stage_names = HashSet::new();
    let mut brace_depth = 0i32;
    for raw_line in src.lines() {
        let trimmed = raw_line.trim();
        let at_top = brace_depth == 0;
        for ch in trimmed.chars() {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' {
                brace_depth -= 1;
            }
        }
        if !at_top
            || trimmed.is_empty()
            || trimmed.starts_with('#')
            || trimmed.starts_with("layout")
            || trimmed.contains('(')
            || !trimmed.ends_with(';')
        {
            continue;
        }
        if let Some((interp, ty, names)) = parse_varying_decl_line(trimmed, is_vertex) {
            for (name, arr) in names {
                stage_names.insert(name.clone());
                varyings.entry(name.clone()).or_insert_with(|| VaryingDecl {
                    interp: interp.clone(),
                    ty: ty.clone(),
                    name,
                    array_suffix: arr,
                    location: 0,
                });
            }
        }
    }
    stage_names
}

pub(super) fn parse_varying_decl_line(
    trimmed: &str,
    is_vertex: bool,
) -> Option<(String, String, Vec<(String, String)>)> {
    let body = trimmed.trim_end_matches(';').trim();
    let mut toks: Vec<&str> = body.split_whitespace().collect();
    if toks.len() < 3 {
        return None;
    }
    let mut interp = String::new();
    let mut idx = 0usize;
    while idx < toks.len()
        && matches!(
            toks[idx],
            "flat" | "noperspective" | "smooth" | "centroid" | "lowp" | "mediump" | "highp"
        )
    {
        if matches!(toks[idx], "flat" | "noperspective" | "smooth") {
            interp = toks[idx].to_string();
        }
        idx += 1;
    }
    if idx + 2 >= toks.len() {
        return None;
    }
    let qual = toks[idx];
    let is_varying = qual == "varying" || (is_vertex && qual == "out") || (!is_vertex && qual == "in");
    if !is_varying {
        return None;
    }
    idx += 1;
    while idx < toks.len() && matches!(toks[idx], "lowp" | "mediump" | "highp") {
        idx += 1;
    }
    if idx + 1 >= toks.len() {
        return None;
    }
    let ty = toks[idx].to_string();
    if !is_glsl_value_type(&ty) {
        return None;
    }
    let rest = toks.drain(idx + 1..).collect::<Vec<_>>().join(" ");
    let mut names = Vec::new();
    for part in rest.split(',') {
        let p = part.split('=').next().unwrap_or("").trim();
        if p.is_empty() {
            continue;
        }
        if let Some(br) = p.find('[') {
            let n = p[..br].trim();
            let arr = p[br..].trim();
            if is_ident(n) {
                names.push((n.to_string(), arr.to_string()));
            }
        } else if is_ident(p) {
            names.push((p.to_string(), String::new()));
        }
    }
    if names.is_empty() {
        None
    } else {
        Some((interp, ty, names))
    }
}

pub(super) fn is_glsl_value_type(ty: &str) -> bool {
    matches!(
        ty,
        "float"
            | "int"
            | "uint"
            | "bool"
            | "vec2"
            | "vec3"
            | "vec4"
            | "ivec2"
            | "ivec3"
            | "ivec4"
            | "uvec2"
            | "uvec3"
            | "uvec4"
            | "bvec2"
            | "bvec3"
            | "bvec4"
            | "mat2"
            | "mat3"
            | "mat4"
    )
}

pub(super) fn type_location_slots(ty: &str, arr: &str) -> u32 {
    let base = match ty {
        "mat2" => 2,
        "mat3" => 3,
        "mat4" => 4,
        _ => 1,
    };
    let count = arr
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim()
        .parse::<u32>()
        .unwrap_or(1)
        .max(1);
    base * count
}

pub(super) fn is_ident(s: &str) -> bool {
    let mut b = s.bytes();
    let Some(first) = b.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == b'_')
        && b.all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

pub(super) fn has_explicit_layout_out(fsh: &str) -> bool {
    let mut brace_depth = 0i32;
    for l in fsh.lines() {
        let t = l.trim();
        let at_top = brace_depth == 0;
        for ch in t.chars() {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' {
                brace_depth -= 1;
            }
        }
        if !at_top || !t.ends_with(';') {
            continue;
        }
        if t.starts_with("layout") && t.contains("location") && t.contains(" out ") {
            return true;
        }
        if !t.contains('(') && is_bare_frag_out_decl(t) {
            return true;
        }
    }
    false
}

pub(super) fn is_bare_frag_out_decl(trimmed: &str) -> bool {
    let Some(rest) = trimmed.strip_prefix("out ") else {
        return false;
    };
    let mut toks = rest.trim_end_matches(';').split_whitespace();
    let mut ty = toks.next().unwrap_or("");
    while matches!(ty, "highp" | "mediump" | "lowp") {
        ty = toks.next().unwrap_or("");
    }
    is_glsl_value_type(ty) && toks.next().is_some()
}

pub(super) fn find_max_frag_data_index(fsh: &str) -> usize {
    let mut max_idx = 0usize;
    let mut cur = fsh;
    while let Some(pos) = cur.find("gl_FragData[") {
        let rest = &cur[pos + "gl_FragData[".len()..];
        if let Some(end) = rest.find(']')
            && let Ok(n) = rest[..end].trim().parse::<usize>()
        {
            max_idx = max_idx.max(n.min(7));
        }
        cur = rest;
    }
    max_idx
}

pub(super) fn parse_interface_block_header(trimmed: &str, is_vertex: bool) -> Option<String> {
    if trimmed.starts_with("layout") || trimmed.contains('(') || trimmed.ends_with(';') {
        return None;
    }
    let qual = if is_vertex { "out " } else { "in " };
    let rest = trimmed.strip_prefix(qual)?;
    let block_name = rest.split(['{', ' ', '\t']).next()?.trim();
    if is_ident(block_name) && !is_glsl_value_type(block_name) {
        Some(block_name.to_string())
    } else {
        None
    }
}

pub(super) fn collect_interface_blocks(
    src: &str,
    is_vertex: bool,
    blocks: &mut BTreeMap<String, u32>,
    next_loc: &mut u32,
) {
    let lines: Vec<&str> = src.lines().collect();
    let mut brace_depth = 0i32;
    let mut idx = 0usize;
    while idx < lines.len() {
        let trimmed = lines[idx].trim();
        let at_top = brace_depth == 0;
        if at_top && let Some(bname) = parse_interface_block_header(trimmed, is_vertex) {
            let has_brace = trimmed.contains('{')
                || lines
                    .get(idx + 1)
                    .is_some_and(|nl| nl.trim().starts_with('{'));
            if has_brace {
                // Count member location slots until matching `}`
                let mut slots = 0u32;
                let mut k = idx;
                let mut bd = 0i32;
                let mut entered = false;
                while k < lines.len() {
                    let lt = lines[k].trim();
                    for ch in lt.chars() {
                        if ch == '{' {
                            bd += 1;
                            entered = true;
                        } else if ch == '}' {
                            bd -= 1;
                        }
                    }
                    if entered && bd >= 1 && lt.ends_with(';') {
                        let toks: Vec<&str> = lt.trim_end_matches(';').split_whitespace().collect();
                        for &t in &toks {
                            if is_glsl_value_type(t) {
                                slots += type_location_slots(t, "");
                                break;
                            }
                        }
                    }
                    if entered && bd == 0 {
                        break;
                    }
                    k += 1;
                }
                blocks.entry(bname).or_insert_with(|| {
                    let loc = *next_loc;
                    *next_loc += slots.max(1);
                    loc
                });
            }
        }
        for ch in trimmed.chars() {
            if ch == '{' {
                brace_depth += 1;
            } else if ch == '}' {
                brace_depth -= 1;
            }
        }
        idx += 1;
    }
}
