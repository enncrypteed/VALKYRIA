//! Conditional branches shared by GLSL, shader properties and buffer directives.
use super::{split_line_comment, strip_pp_kw};
use std::collections::{HashMap, HashSet};

struct Branch {
    parent_active: bool,
    active: bool,
    taken: bool,
}

#[derive(Default)]
pub(super) struct Conditions(Vec<Branch>);

impl Conditions {
    pub(super) fn active(&self) -> bool {
        self.0.last().is_none_or(|branch| branch.active)
    }

    /// Consume a control directive even when its branch is disabled. Definitions
    /// and ordinary source lines are handled by the caller.
    pub(super) fn consume(&mut self, line: &str, defines: &HashMap<String, String>) -> bool {
        let parent_active = self.active();
        let defined = |expr: &str| {
            let code = split_line_comment(expr).0;
            defines.contains_key(code.split_whitespace().next().unwrap_or(""))
        };
        let eval = |expr: &str| eval_pp_if_expr(split_line_comment(expr).0, defines);
        let active = if let Some(expr) = strip_pp_kw(line, "ifdef") {
            parent_active && defined(expr)
        } else if let Some(expr) = strip_pp_kw(line, "ifndef") {
            parent_active && !defined(expr)
        } else if let Some(expr) = strip_pp_kw(line, "if") {
            parent_active && eval(expr)
        } else if let Some(expr) = strip_pp_kw(line, "elif") {
            if let Some(branch) = self.0.last_mut() {
                branch.active = branch.parent_active && !branch.taken && eval(expr);
                branch.taken |= branch.active;
            }
            return true;
        } else if strip_pp_kw(line, "else").is_some() {
            if let Some(branch) = self.0.last_mut() {
                branch.active = branch.parent_active && !branch.taken;
                branch.taken = true;
            }
            return true;
        } else if strip_pp_kw(line, "endif").is_some() {
            self.0.pop();
            return true;
        } else {
            return false;
        };
        self.0.push(Branch { parent_active, active, taken: active });
        true
    }
}

/// Evaluates standard GLSL `#if` / `#elif` constant expressions (`defined(X)`, `&&`, `||`, `!`,
/// `==`, `!=`, `<`, `<=`, `>`, `>=`, `+`, `-`, `*`, `/`, `( )`, integer/float literals, macros).
fn eval_pp_if_expr(expr: &str, defines: &HashMap<String, String>) -> bool {
    let mut visiting = HashSet::new();
    let toks = tokenize_pp_expr(expr, defines, &mut visiting);
    let mut pos = 0usize;
    let val = parse_pp_or(&toks, &mut pos);
    val != 0.0
}

#[derive(Clone, Debug, PartialEq)]
enum PpTok {
    Num(f64),
    LParen,
    RParen,
    Bang,
    Or,
    And,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Star,
    Slash,
}

fn tokenize_pp_expr(
    expr: &str,
    defines: &HashMap<String, String>,
    visiting: &mut HashSet<String>,
) -> Vec<PpTok> {
    let bytes = expr.as_bytes();
    let mut i = 0usize;
    let mut out = Vec::new();
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            if let Some(end) = expr[i + 2..].find("*/") {
                i += 2 + end + 2;
                continue;
            } else {
                break;
            }
        }
        if b == b'(' { out.push(PpTok::LParen); i += 1; continue; }
        if b == b')' { out.push(PpTok::RParen); i += 1; continue; }
        if b == b'|' && i + 1 < bytes.len() && bytes[i + 1] == b'|' { out.push(PpTok::Or); i += 2; continue; }
        if b == b'&' && i + 1 < bytes.len() && bytes[i + 1] == b'&' { out.push(PpTok::And); i += 2; continue; }
        if b == b'=' && i + 1 < bytes.len() && bytes[i + 1] == b'=' { out.push(PpTok::Eq); i += 2; continue; }
        if b == b'!' && i + 1 < bytes.len() && bytes[i + 1] == b'=' { out.push(PpTok::Ne); i += 2; continue; }
        if b == b'<' && i + 1 < bytes.len() && bytes[i + 1] == b'=' { out.push(PpTok::Le); i += 2; continue; }
        if b == b'>' && i + 1 < bytes.len() && bytes[i + 1] == b'=' { out.push(PpTok::Ge); i += 2; continue; }
        if b == b'!' { out.push(PpTok::Bang); i += 1; continue; }
        if b == b'<' { out.push(PpTok::Lt); i += 1; continue; }
        if b == b'>' { out.push(PpTok::Gt); i += 1; continue; }
        if b == b'+' { out.push(PpTok::Plus); i += 1; continue; }
        if b == b'-' { out.push(PpTok::Minus); i += 1; continue; }
        if b == b'*' { out.push(PpTok::Star); i += 1; continue; }
        if b == b'/' { out.push(PpTok::Slash); i += 1; continue; }

        if b.is_ascii_digit() || (b == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.')
            {
                i += 1;
            }
            let s = expr[start..i].trim_end_matches(['u', 'U', 'f', 'F', 'l', 'L']);
            let num = if let Some(hex) = s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
                i64::from_str_radix(hex, 16).unwrap_or(0) as f64
            } else {
                s.parse::<f64>().unwrap_or(0.0)
            };
            out.push(PpTok::Num(num));
            continue;
        }

        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let ident = &expr[start..i];
            if ident == "defined" {
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                let has_paren = i < bytes.len() && bytes[i] == b'(';
                if has_paren {
                    i += 1;
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                }
                let ns = i;
                while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                    i += 1;
                }
                let target = &expr[ns..i];
                if has_paren {
                    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                        i += 1;
                    }
                    if i < bytes.len() && bytes[i] == b')' {
                        i += 1;
                    }
                }
                out.push(PpTok::Num(if defines.contains_key(target) { 1.0 } else { 0.0 }));
            } else if ident == "true" {
                out.push(PpTok::Num(1.0));
            } else if ident == "false" {
                out.push(PpTok::Num(0.0));
            } else if let Some(val) = defines.get(ident) {
                let v = val.trim();
                let v_clean = v.trim_end_matches(['u', 'U', 'f', 'F']);
                if v_clean.eq_ignore_ascii_case("true") {
                    out.push(PpTok::Num(1.0));
                } else if v_clean.eq_ignore_ascii_case("false") {
                    out.push(PpTok::Num(0.0));
                } else if let Ok(n) = v_clean.parse::<f64>() {
                    out.push(PpTok::Num(n));
                } else if visiting.len() < 16 && visiting.insert(ident.to_string()) {
                    // Recursively expand chained/expression macros like
                    // `#define COLORED_LIGHTING_INTERNAL COLORED_LIGHTING` or `#define X (A + B)`.
                    let sub_toks = tokenize_pp_expr(v, defines, visiting);
                    visiting.remove(ident);
                    if sub_toks.is_empty() {
                        out.push(PpTok::Num(0.0));
                    } else {
                        out.push(PpTok::LParen);
                        out.extend(sub_toks);
                        out.push(PpTok::RParen);
                    }
                } else {
                    out.push(PpTok::Num(0.0));
                }
            } else {
                out.push(PpTok::Num(0.0));
            }
            continue;
        }
        i += 1;
    }
    out
}

fn parse_pp_or(toks: &[PpTok], pos: &mut usize) -> f64 {
    let mut lhs = parse_pp_and(toks, pos);
    while toks.get(*pos) == Some(&PpTok::Or) {
        *pos += 1;
        let rhs = parse_pp_and(toks, pos);
        lhs = if lhs != 0.0 || rhs != 0.0 { 1.0 } else { 0.0 };
    }
    lhs
}

fn parse_pp_and(toks: &[PpTok], pos: &mut usize) -> f64 {
    let mut lhs = parse_pp_eq(toks, pos);
    while toks.get(*pos) == Some(&PpTok::And) {
        *pos += 1;
        let rhs = parse_pp_eq(toks, pos);
        lhs = if lhs != 0.0 && rhs != 0.0 { 1.0 } else { 0.0 };
    }
    lhs
}

fn parse_pp_eq(toks: &[PpTok], pos: &mut usize) -> f64 {
    let mut lhs = parse_pp_rel(toks, pos);
    loop {
        match toks.get(*pos) {
            Some(PpTok::Eq) => {
                *pos += 1;
                let rhs = parse_pp_rel(toks, pos);
                lhs = if (lhs - rhs).abs() < 1e-9 { 1.0 } else { 0.0 };
            }
            Some(PpTok::Ne) => {
                *pos += 1;
                let rhs = parse_pp_rel(toks, pos);
                lhs = if (lhs - rhs).abs() >= 1e-9 { 1.0 } else { 0.0 };
            }
            _ => break,
        }
    }
    lhs
}

fn parse_pp_rel(toks: &[PpTok], pos: &mut usize) -> f64 {
    let mut lhs = parse_pp_add(toks, pos);
    loop {
        match toks.get(*pos) {
            Some(PpTok::Lt) => { *pos += 1; let r = parse_pp_add(toks, pos); lhs = if lhs < r { 1.0 } else { 0.0 }; }
            Some(PpTok::Le) => { *pos += 1; let r = parse_pp_add(toks, pos); lhs = if lhs <= r { 1.0 } else { 0.0 }; }
            Some(PpTok::Gt) => { *pos += 1; let r = parse_pp_add(toks, pos); lhs = if lhs > r { 1.0 } else { 0.0 }; }
            Some(PpTok::Ge) => { *pos += 1; let r = parse_pp_add(toks, pos); lhs = if lhs >= r { 1.0 } else { 0.0 }; }
            _ => break,
        }
    }
    lhs
}

fn parse_pp_add(toks: &[PpTok], pos: &mut usize) -> f64 {
    let mut lhs = parse_pp_mul(toks, pos);
    loop {
        match toks.get(*pos) {
            Some(PpTok::Plus) => { *pos += 1; lhs += parse_pp_mul(toks, pos); }
            Some(PpTok::Minus) => { *pos += 1; lhs -= parse_pp_mul(toks, pos); }
            _ => break,
        }
    }
    lhs
}

fn parse_pp_mul(toks: &[PpTok], pos: &mut usize) -> f64 {
    let mut lhs = parse_pp_unary(toks, pos);
    loop {
        match toks.get(*pos) {
            Some(PpTok::Star) => { *pos += 1; lhs *= parse_pp_unary(toks, pos); }
            Some(PpTok::Slash) => {
                *pos += 1;
                let r = parse_pp_unary(toks, pos);
                lhs = if r.abs() > 1e-12 { lhs / r } else { 0.0 };
            }
            _ => break,
        }
    }
    lhs
}

fn parse_pp_unary(toks: &[PpTok], pos: &mut usize) -> f64 {
    match toks.get(*pos) {
        Some(PpTok::Bang) => { *pos += 1; if parse_pp_unary(toks, pos) == 0.0 { 1.0 } else { 0.0 } }
        Some(PpTok::Minus) => { *pos += 1; -parse_pp_unary(toks, pos) }
        Some(PpTok::Plus) => { *pos += 1; parse_pp_unary(toks, pos) }
        Some(PpTok::LParen) => {
            *pos += 1;
            let v = parse_pp_or(toks, pos);
            if toks.get(*pos) == Some(&PpTok::RParen) {
                *pos += 1;
            }
            v
        }
        Some(PpTok::Num(n)) => {
            let v = *n;
            *pos += 1;
            v
        }
        _ => 0.0,
    }
}
