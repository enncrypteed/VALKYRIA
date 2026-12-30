//! Lower combined sampler parameters to Vulkan textures and samplers.
use super::{GlslTok, TokKind, tokenize_glsl};

fn optifine_sampler_tex_and_samp(
    name: &str,
    want_shadow: bool,
    stage_custom_mask: u16,
) -> (&'static str, &'static str) {
    let ct_samp = |idx: u8| {
        if (stage_custom_mask & (1u16 << idx)) != 0 {
            "_of_s_repeat"
        } else {
            "_of_s_linear"
        }
    };
    let (tex, default_samp) = match name {
        "gtexture" | "texture" | "tex" => ("_of_t_gtexture", "_of_s_nearest"),
        "lightmap" => ("_of_t_lightmap", "_of_s_linear"),
        "normals" => ("_of_t_normals", "_of_s_nearest"),
        "specular" => ("_of_t_specular", "_of_s_nearest"),
        "noisetex" => ("_of_t_noisetex", "_of_s_repeat"),
        "shadowtex0" | "shadow" => ("_of_t_shadowtex0", "_of_s_nearest"),
        "shadowtex1" | "watershadow" => ("_of_t_shadowtex1", "_of_s_nearest"),
        "shadowcolor0" | "shadowcolor" => ("_of_t_shadowcolor0", "_of_s_linear"),
        "shadowcolor1" => ("_of_t_shadowcolor1", "_of_s_linear"),
        "depthtex0" | "gdepthtex" => ("_of_t_depthtex0", "_of_s_nearest"),
        "depthtex1" => ("_of_t_depthtex1", "_of_s_nearest"),
        "depthtex2" => ("_of_t_depthtex2", "_of_s_nearest"),
        "colortex0" | "gcolor" => ("_of_t_colortex0", ct_samp(0)),
        "colortex1" | "gdepth" => ("_of_t_colortex1", ct_samp(1)),
        "colortex2" | "gnormal" => ("_of_t_colortex2", ct_samp(2)),
        "colortex3" | "composite" => ("_of_t_colortex3", ct_samp(3)),
        "colortex4" | "gaux1" => ("_of_t_colortex4", ct_samp(4)),
        "colortex5" | "gaux2" => ("_of_t_colortex5", ct_samp(5)),
        "colortex6" | "gaux3" => ("_of_t_colortex6", ct_samp(6)),
        "colortex7" | "gaux4" => ("_of_t_colortex7", ct_samp(7)),
        "colortex8" => ("_of_t_colortex8", ct_samp(8)),
        "colortex9" => ("_of_t_colortex9", ct_samp(9)),
        "colortex10" => ("_of_t_colortex10", ct_samp(10)),
        "colortex11" => ("_of_t_colortex11", ct_samp(11)),
        "colortex12" => ("_of_t_colortex12", ct_samp(12)),
        "colortex13" => ("_of_t_colortex13", ct_samp(13)),
        "colortex14" => ("_of_t_colortex14", ct_samp(14)),
        "colortex15" => ("_of_t_colortex15", ct_samp(15)),
        _ => ("_of_t_colortex0", ct_samp(0)),
    };
    let samp = if want_shadow {
        "_of_s_shadow"
    } else {
        default_samp
    };
    (tex, samp)
}

/// Lowers user-defined functions with `sampler2D` or `sampler2DShadow` parameters into separate
/// Vulkan GLSL 450 `(texture2D, sampler / samplerShadow)` parameter pairs and updates all call
/// sites (including nested/chained helper calls and parameters that shadow uniform macros like
/// `sampler2D tex` or `sampler2D shadow`).
pub(super) fn lower_sampler_function_params(src: &str, stage_custom_mask: u16) -> String {
    if !src.contains("sampler2D") {
        return src.to_string();
    }
    let toks = tokenize_glsl(src);
    let next_sig = |toks: &[GlslTok], mut idx: usize| -> Option<usize> {
        while idx < toks.len() {
            let t = &toks[idx];
            if t.kind != TokKind::Other || (!t.is_pp_line && !t.text.trim().is_empty()) {
                return Some(idx);
            }
            idx += 1;
        }
        None
    };
    let prev_sig = |toks: &[GlslTok], mut idx: usize| -> Option<usize> {
        while idx > 0 {
            idx -= 1;
            let t = &toks[idx];
            if t.kind != TokKind::Other || (!t.is_pp_line && !t.text.trim().is_empty()) {
                return Some(idx);
            }
        }
        None
    };
    let find_close_paren = |toks: &[GlslTok], open_i: usize| -> Option<usize> {
        let mut pd = 1i32;
        let mut k = open_i + 1;
        while k < toks.len() {
            if !toks[k].is_pp_line && toks[k].kind == TokKind::Punct {
                if toks[k].text == "(" {
                    pd += 1;
                } else if toks[k].text == ")" {
                    pd -= 1;
                    if pd == 0 {
                        return Some(k);
                    }
                }
            }
            k += 1;
        }
        None
    };
    let split_top_commas = |toks: &[GlslTok], start: usize, end: usize| -> Vec<(usize, usize)> {
        let mut segs = Vec::new();
        let mut seg_s = start;
        let mut d = 0i32;
        let mut k = start;
        while k <= end {
            let is_sep = k == end
                || (d == 0 && !toks[k].is_pp_line && toks[k].kind == TokKind::Punct && toks[k].text == ",");
            if k < end && !toks[k].is_pp_line && toks[k].kind == TokKind::Punct {
                if toks[k].text == "(" || toks[k].text == "[" {
                    d += 1;
                } else if toks[k].text == ")" || toks[k].text == "]" {
                    d -= 1;
                }
            }
            if is_sep {
                segs.push((seg_s, k));
                seg_s = k + 1;
            }
            k += 1;
        }
        segs
    };

    // Pass 1: discover every top-level function `(name, param_count)` with sampler params.
    // Maps `(fn_name, param_count) -> Vec<(param_idx, is_shadow)>`.
    let mut fn_sigs: std::collections::HashMap<(String, usize), Vec<(usize, bool)>> =
        std::collections::HashMap::new();
    let mut brace_depth = 0i32;
    let mut paren_depth = 0i32;
    let mut i = 0usize;
    while i < toks.len() {
        if toks[i].is_pp_line {
            i += 1;
            continue;
        }
        if toks[i].kind == TokKind::Punct {
            match toks[i].text.as_str() {
                "{" => brace_depth += 1,
                "}" => brace_depth = (brace_depth - 1).max(0),
                "(" if brace_depth == 0 && paren_depth == 0 => {
                    let fn_ident = prev_sig(&toks, i).and_then(|fn_idx| {
                        if toks[fn_idx].kind == TokKind::Ident {
                            prev_sig(&toks, fn_idx).and_then(|ret_idx| {
                                if toks[ret_idx].kind == TokKind::Ident
                                    && !matches!(
                                        toks[ret_idx].text.as_str(),
                                        "if" | "else" | "for" | "while" | "return" | "struct"
                                    )
                                {
                                    Some(toks[fn_idx].text.clone())
                                } else {
                                    None
                                }
                            })
                        } else {
                            None
                        }
                    });
                    if let (Some(fn_name), Some(close)) = (fn_ident, find_close_paren(&toks, i)) {
                        let follows_hdr = next_sig(&toks, close + 1).is_some_and(|ni| {
                            toks[ni].kind == TokKind::Punct
                                && matches!(toks[ni].text.as_str(), "{" | ";")
                        });
                        if follows_hdr {
                            let segs = split_top_commas(&toks, i + 1, close);
                            let mut sp_list = Vec::new();
                            for (pi, &(s, e)) in segs.iter().enumerate() {
                                let idents: Vec<&str> = (s..e)
                                    .filter(|&ti| !toks[ti].is_pp_line && toks[ti].kind == TokKind::Ident)
                                    .map(|ti| toks[ti].text.as_str())
                                    .collect();
                                if idents.len() >= 2 {
                                    if idents.contains(&"sampler2DShadow") {
                                        sp_list.push((pi, true));
                                    } else if idents.contains(&"sampler2D") {
                                        sp_list.push((pi, false));
                                    }
                                }
                            }
                            if !sp_list.is_empty() {
                                fn_sigs.insert((fn_name, segs.len()), sp_list);
                            }
                            i = close + 1;
                            continue;
                        }
                    }
                    paren_depth += 1;
                }
                "(" => paren_depth += 1,
                ")" => paren_depth = (paren_depth - 1).max(0),
                _ => {}
            }
        }
        i += 1;
    }

    if fn_sigs.is_empty() {
        return src.to_string();
    }

    // Pass 2: rewrite headers, bodies, and call sites recursively.
    #[allow(clippy::too_many_arguments)]
    fn emit_range(
        toks: &[GlslTok],
        start: usize,
        end: usize,
        fn_sigs: &std::collections::HashMap<(String, usize), Vec<(usize, bool)>>,
        active_params: &std::collections::HashMap<String, (bool, String, String)>,
        stage_custom_mask: u16,
        out: &mut String,
    ) {
        let next_sig = |mut idx: usize| -> Option<usize> {
            while idx < end {
                let t = &toks[idx];
                if t.kind != TokKind::Other || (!t.is_pp_line && !t.text.trim().is_empty()) {
                    return Some(idx);
                }
                idx += 1;
            }
            None
        };
        let prev_sig = |mut idx: usize| -> Option<usize> {
            while idx > start {
                idx -= 1;
                let t = &toks[idx];
                if t.kind != TokKind::Other || (!t.is_pp_line && !t.text.trim().is_empty()) {
                    return Some(idx);
                }
            }
            None
        };
        let find_close = |open_i: usize| -> Option<usize> {
            let mut pd = 1i32;
            let mut k = open_i + 1;
            while k < end {
                if !toks[k].is_pp_line && toks[k].kind == TokKind::Punct {
                    if toks[k].text == "(" {
                        pd += 1;
                    } else if toks[k].text == ")" {
                        pd -= 1;
                        if pd == 0 {
                            return Some(k);
                        }
                    }
                }
                k += 1;
            }
            None
        };
        let split_commas = |s: usize, e: usize| -> Vec<(usize, usize)> {
            let mut segs = Vec::new();
            let mut seg_s = s;
            let mut d = 0i32;
            let mut k = s;
            while k <= e {
                let is_sep = k == e
                    || (d == 0
                        && !toks[k].is_pp_line
                        && toks[k].kind == TokKind::Punct
                        && toks[k].text == ",");
                if k < e && !toks[k].is_pp_line && toks[k].kind == TokKind::Punct {
                    if toks[k].text == "(" || toks[k].text == "[" {
                        d += 1;
                    } else if toks[k].text == ")" || toks[k].text == "]" {
                        d -= 1;
                    }
                }
                if is_sep {
                    segs.push((seg_s, k));
                    seg_s = k + 1;
                }
                k += 1;
            }
            segs
        };

        let mut i = start;
        while i < end {
            if toks[i].is_pp_line {
                out.push_str(&toks[i].text);
                i += 1;
                continue;
            }
            if toks[i].kind == TokKind::Ident {
                let after_dot = prev_sig(i)
                    .is_some_and(|pi| toks[pi].kind == TokKind::Punct && toks[pi].text == ".");
                if !after_dot {
                    // Check for function call `fnName(...)` targeting a lowered sampler-param function.
                    if let Some(open_i) = next_sig(i + 1)
                        && toks[open_i].kind == TokKind::Punct
                        && toks[open_i].text == "("
                        && let Some(close_i) = find_close(open_i)
                    {
                        let args = split_commas(open_i + 1, close_i);
                        if let Some(sp_list) = fn_sigs.get(&(toks[i].text.clone(), args.len())) {
                            // Emit `fnName(`
                            out.push_str(&toks[i].text);
                            out.push('(');
                            for (ai, &(as_, ae)) in args.iter().enumerate() {
                                if ai > 0 {
                                    out.push_str(", ");
                                }
                                if let Some(&(_, want_shadow)) =
                                    sp_list.iter().find(|&&(pi, _)| pi == ai)
                                {
                                    let arg_ident = (as_..ae)
                                        .filter(|&ti| !toks[ti].is_pp_line && toks[ti].kind == TokKind::Ident)
                                        .map(|ti| toks[ti].text.as_str())
                                        .next()
                                        .unwrap_or("colortex0");
                                    if let Some((_is_sh, tp, sp)) = active_params.get(arg_ident) {
                                        let sp_use = if want_shadow { "_of_s_shadow" } else { sp.as_str() };
                                        out.push_str(tp);
                                        out.push_str(", ");
                                        out.push_str(sp_use);
                                    } else {
                                        let (tex_n, samp_n) = optifine_sampler_tex_and_samp(
                                            arg_ident,
                                            want_shadow,
                                            stage_custom_mask,
                                        );
                                        out.push_str(tex_n);
                                        out.push_str(", ");
                                        out.push_str(samp_n);
                                    }
                                } else {
                                    emit_range(
                                        toks,
                                        as_,
                                        ae,
                                        fn_sigs,
                                        active_params,
                                        stage_custom_mask,
                                        out,
                                    );
                                }
                            }
                            out.push(')');
                            i = close_i + 1;
                            continue;
                        }
                    }

                    // Inside a lowered function body: expand sampler param reference -> `sampler2D(tp, sp)`
                    if let Some((is_sh, tp, sp)) = active_params.get(&toks[i].text) {
                        if *is_sh {
                            out.push_str("sampler2DShadow(");
                        } else {
                            out.push_str("sampler2D(");
                        }
                        out.push_str(tp);
                        out.push_str(", ");
                        out.push_str(sp);
                        out.push(')');
                        i += 1;
                        continue;
                    }
                }
            }
            out.push_str(&toks[i].text);
            i += 1;
        }
    }

    let mut out = String::with_capacity(src.len() + 512);
    let mut active_params: std::collections::HashMap<String, (bool, String, String)> =
        std::collections::HashMap::new();
    let mut brace_depth = 0i32;
    let mut body_end_depth: Option<i32> = None;
    i = 0;
    while i < toks.len() {
        if toks[i].is_pp_line {
            out.push_str(&toks[i].text);
            i += 1;
            continue;
        }
        // Detect top-level header of a sampler-param function and rewrite its signature + body
        if brace_depth == 0
            && toks[i].kind == TokKind::Ident
            && let Some(open_i) = next_sig(&toks, i + 1)
            && toks[open_i].kind == TokKind::Punct
            && toks[open_i].text == "("
            && let Some(close_i) = find_close_paren(&toks, open_i)
        {
            let segs = split_top_commas(&toks, open_i + 1, close_i);
            let follows = next_sig(&toks, close_i + 1);
            let is_def = follows
                .is_some_and(|ni| toks[ni].kind == TokKind::Punct && toks[ni].text == "{");
            let is_proto = follows
                .is_some_and(|ni| toks[ni].kind == TokKind::Punct && toks[ni].text == ";");
            if (is_def || is_proto)
                && let Some(sp_list) = fn_sigs.get(&(toks[i].text.clone(), segs.len()))
            {
                out.push_str(&toks[i].text);
                out.push('(');
                let mut next_body_params = std::collections::HashMap::new();
                for (pi, &(s, e)) in segs.iter().enumerate() {
                    if pi > 0 {
                        out.push_str(", ");
                    }
                    if let Some(&(_, is_sh)) = sp_list.iter().find(|&&(idx, _)| idx == pi) {
                        let pname = (s..e)
                            .filter(|&ti| !toks[ti].is_pp_line && toks[ti].kind == TokKind::Ident)
                            .last()
                            .map(|ti| toks[ti].text.as_str())
                            .unwrap_or("tex");
                        let tp = format!("_of_tp_{pname}");
                        let sp = format!("_of_sp_{pname}");
                        let sp_ty = if is_sh { "samplerShadow" } else { "sampler" };
                        out.push_str(&format!("texture2D {tp}, {sp_ty} {sp}"));
                        if is_def {
                            next_body_params.insert(pname.to_string(), (is_sh, tp, sp));
                        }
                    } else {
                        for t in &toks[s..e] {
                            out.push_str(&t.text);
                        }
                    }
                }
                out.push(')');
                if is_def {
                    let brace_open = follows.unwrap();
                    // Find matching `}` of the function body
                    let mut bd = 1i32;
                    let mut k = brace_open + 1;
                    while k < toks.len() && bd > 0 {
                        if !toks[k].is_pp_line && toks[k].kind == TokKind::Punct {
                            if toks[k].text == "{" {
                                bd += 1;
                            } else if toks[k].text == "}" {
                                bd -= 1;
                                if bd == 0 {
                                    break;
                                }
                            }
                        }
                        k += 1;
                    }
                    out.push_str(" {");
                    emit_range(
                        &toks,
                        brace_open + 1,
                        k,
                        &fn_sigs,
                        &next_body_params,
                        stage_custom_mask,
                        &mut out,
                    );
                    if k < toks.len() {
                        out.push('}');
                        i = k + 1;
                    } else {
                        i = k;
                    }
                    continue;
                } else {
                    i = close_i + 1;
                    continue;
                }
            }
        }

        // Inside any other function body (e.g., `main()` or non-sampler helpers), lower calls to
        // sampler-param functions.
        if brace_depth > 0
            && toks[i].kind == TokKind::Ident
            && let Some(open_i) = next_sig(&toks, i + 1)
            && toks[open_i].kind == TokKind::Punct
            && toks[open_i].text == "("
            && let Some(close_i) = find_close_paren(&toks, open_i)
        {
            let args = split_top_commas(&toks, open_i + 1, close_i);
            if fn_sigs.contains_key(&(toks[i].text.clone(), args.len())) {
                emit_range(
                    &toks,
                    i,
                    close_i + 1,
                    &fn_sigs,
                    &active_params,
                    stage_custom_mask,
                    &mut out,
                );
                i = close_i + 1;
                continue;
            }
        }

        if toks[i].kind == TokKind::Punct {
            if toks[i].text == "{" {
                brace_depth += 1;
            } else if toks[i].text == "}" {
                brace_depth = (brace_depth - 1).max(0);
                if body_end_depth == Some(brace_depth) {
                    active_params.clear();
                    body_end_depth = None;
                }
            }
        }
        out.push_str(&toks[i].text);
        i += 1;
    }
    out
}
