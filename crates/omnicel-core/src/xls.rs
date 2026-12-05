// SPDX-License-Identifier: GPL-3.0-only
//! Excel 97-2003 workbooks (.xls: BIFF8 inside an OLE2 compound file).
//! Read: worksheets with text, numbers, booleans, errors and formula results (as values), column widths,
//! hidden rows, frozen panes, number formats (general, 0.00, percent, currency, thousands, date), bold and alignment.
//! Formulas made of numbers, text, cell references, operators and the functions OmniCel knows are read as formulas;
//! anything else is read as its saved result. Write: the same, with formulas stored as their current value. Not supported: charts, merged cells, colours,
//! conditional formats, BIFF5 (Excel 5/95) files and encrypted files.
use crate::{xlsx::num_from, CellFmt, NumFmt, Sheet, Workbook};
use omni_common::cfb::{self, Cfb};
use std::collections::HashMap;

const MAX_ROWS: u32 = 65_536;
const MAX_COLS: u32 = 256;
const MAX_CELLS: usize = 4_000_000;
fn r16(d: &[u8], o: usize) -> u16 { d.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn r32(d: &[u8], o: usize) -> u32 { d.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
fn r64(d: &[u8], o: usize) -> f64 { d.get(o..o + 8).map_or(0., |x| f64::from_le_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]])) }
fn num_text(n: f64) -> String { if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") } }

/// Records of a BIFF stream starting at `from`: (id, payload). Stops at the first truncated record.
fn records(d: &[u8], from: usize) -> Vec<(u16, &[u8])> {
    let (mut v, mut p) = (vec![], from);
    while p + 4 <= d.len() { let (id, len) = (r16(d, p), r16(d, p + 2) as usize); let Some(body) = d.get(p + 4..p + 4 + len) else { break }; v.push((id, body)); p += 4 + len; }
    v
}
/// Reader for the shared string table, which may continue in CONTINUE records (a continued string repeats its "wide" flag).
struct Segs<'a> { segs: Vec<&'a [u8]>, seg: usize, pos: usize }
impl<'a> Segs<'a> {
    fn byte(&mut self) -> Option<u8> { while self.pos >= self.segs.get(self.seg)?.len() { self.seg += 1; self.pos = 0; if self.seg >= self.segs.len() { return None; } } let b = self.segs[self.seg][self.pos]; self.pos += 1; Some(b) }
    fn u16(&mut self) -> Option<usize> { Some(self.byte()? as usize | (self.byte()? as usize) << 8) }
    fn u32(&mut self) -> Option<usize> { Some(self.u16()? | self.u16()? << 16) }
    fn skip(&mut self, mut n: usize) -> Option<()> { while n > 0 { let seg = self.segs.get(self.seg)?; let avail = seg.len() - self.pos.min(seg.len()); if avail == 0 { self.seg += 1; self.pos = 0; continue; } let k = avail.min(n); self.pos += k; n -= k; } Some(()) }
    fn string(&mut self) -> Option<String> {
        let cch = self.u16()?; let flags = self.byte()?; let (mut wide, rich, ext) = (flags & 1 != 0, flags & 8 != 0, flags & 4 != 0);
        let runs = if rich { self.u16()? } else { 0 }; let ext_len = if ext { self.u32()? } else { 0 };
        let (mut left, mut units): (usize, Vec<u16>) = (cch, Vec::with_capacity(cch.min(4096)));
        while left > 0 {
            let seg = *self.segs.get(self.seg)?; if self.pos >= seg.len() { // continued in the next record: first byte is the flag again
                self.seg += 1; self.pos = 0; let next = *self.segs.get(self.seg)?; wide = next.first()? & 1 != 0; self.pos = 1; continue; }
            let w = if wide { 2 } else { 1 }; let n = ((seg.len() - self.pos) / w).min(left); if n == 0 { self.pos = seg.len(); continue; }
            for k in 0..n { let o = self.pos + k * w; units.push(if wide { u16::from_le_bytes([seg[o], seg[o + 1]]) } else { seg[o] as u16 }); }
            self.pos += n * w; left -= n;
        }
        self.skip(runs * 4 + ext_len)?;
        Some(char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect())
    }
}
/// "Unicode string" with a 1 or 2 byte length (sheet names, FORMAT strings, LABEL and STRING records).
fn short_string(d: &[u8], o: usize, long: bool) -> (String, usize) {
    let (cch, hdr) = if long { (r16(d, o) as usize, 2) } else { (*d.get(o).unwrap_or(&0) as usize, 1) }; let flags = *d.get(o + hdr).unwrap_or(&0); let wide = flags & 1 != 0; let start = o + hdr + 1;
    let units: Vec<u16> = (0..cch).map_while(|k| if wide { d.get(start + 2 * k..start + 2 * k + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) } else { d.get(start + k).map(|&b| b as u16) }).collect();
    (char::decode_utf16(units).map(|r| r.unwrap_or('\u{FFFD}')).collect(), start + cch * if wide { 2 } else { 1 })
}
/// Worksheet function numbers (BIFF8) of the functions OmniCel can calculate: (number, name, fixed argument count if any).
const FUNCS: &[(u16, &str, Option<usize>)] = &[(0, "COUNT", None), (1, "IF", None), (4, "SUM", None), (5, "AVERAGE", None), (6, "MIN", None), (7, "MAX", None), (24, "ABS", Some(1)), (27, "ROUND", Some(2)), (32, "LEN", Some(1)), (36, "AND", None), (37, "OR", None),
    (38, "NOT", Some(1)), (112, "LOWER", Some(1)), (113, "UPPER", Some(1)), (169, "COUNTA", None), (227, "MEDIAN", None), (336, "CONCAT", None), (345, "SUMIF", None), (346, "COUNTIF", Some(2))];
fn cell_ref(row: u16, col: u16) -> String { format!("{}{}", crate::col_name((col & 0x3FFF) as u32), row as u32 + 1) }
/// Decodes a BIFF8 formula (token list) into OmniCel syntax; None for anything we cannot express (other sheets, names, arrays, shared formulas).
fn decode_formula(t: &[u8]) -> Option<String> {
    let (mut st, mut i): (Vec<String>, usize) = (vec![], 0); let bin = |st: &mut Vec<String>, op: &str| -> Option<()> { let b = st.pop()?; let a = st.pop()?; st.push(format!("{a}{op}{b}")); Some(()) };
    while i < t.len() {
        let p = t[i]; i += 1; let class = p & 0x1F | if p >= 0x20 { 0x20 } else { 0 }; let _ = class;
        match p {
            0x03 => bin(&mut st, "+")?, 0x04 => bin(&mut st, "-")?, 0x05 => bin(&mut st, "*")?, 0x06 => bin(&mut st, "/")?, 0x07 => bin(&mut st, "^")?, 0x08 => bin(&mut st, "&")?,
            0x09 => bin(&mut st, "<")?, 0x0A => bin(&mut st, "<=")?, 0x0B => bin(&mut st, "=")?, 0x0C => bin(&mut st, ">=")?, 0x0D => bin(&mut st, ">")?, 0x0E => bin(&mut st, "<>")?,
            0x12 => {} 0x13 => { let a = st.pop()?; st.push(format!("-{a}")); } 0x14 => { let a = st.pop()?; st.push(format!("{a}%")); } 0x15 => { let a = st.pop()?; st.push(format!("({a})")); }
            0x16 => st.push(String::new()),
            0x17 => { let n = *t.get(i)? as usize; let wide = t.get(i + 1)? & 1 != 0; let (s, used) = { let (s, end) = short_string(&t[i..], 0, false); (s, end) }; let _ = (n, wide); i += used; st.push(format!("\"{}\"", s.replace('"', "\"\""))); }
            0x19 => { let ty = *t.get(i)?; i += 1; match ty { 0x01 | 0x02 | 0x08 | 0x40 | 0x41 => i += 2, 0x04 => { let n = r16(t, i) as usize; i += 2 + (n + 1) * 2; } 0x10 => { i += 2; let a = st.pop()?; st.push(format!("SUM({a})")); } _ => return None } }
            0x1C => return None, 0x1D => { st.push(if *t.get(i)? != 0 { "TRUE" } else { "FALSE" }.into()); i += 1; } 0x1E => { st.push(r16(t, i).to_string()); i += 2; } 0x1F => { st.push(num_text(r64(t, i))); i += 8; }
            0x24 | 0x44 | 0x64 => { st.push(cell_ref(r16(t, i), r16(t, i + 2))); i += 4; }
            0x25 | 0x45 | 0x65 => { st.push(format!("{}:{}", cell_ref(r16(t, i), r16(t, i + 4)), cell_ref(r16(t, i + 2), r16(t, i + 6)))); i += 8; }
            0x21 | 0x41 | 0x61 => { let f = FUNCS.iter().find(|f| f.0 == r16(t, i))?; i += 2; let n = f.2?; if st.len() < n { return None; } let args = st.split_off(st.len() - n); st.push(format!("{}({})", f.1, args.join(","))); }
            0x22 | 0x42 | 0x62 => { let n = (*t.get(i)? & 0x7F) as usize; let f = FUNCS.iter().find(|f| f.0 == r16(t, i + 1))?; i += 3; if st.len() < n { return None; } let args = st.split_off(st.len() - n); st.push(format!("{}({})", f.1, args.join(","))); }
            _ => return None,
        }
        if st.len() > 4096 { return None; }
    }
    if st.len() == 1 { Some(format!("={}", st.pop()?)) } else { None }
}
fn rk(v: u32) -> f64 { let x = if v & 2 != 0 { ((v as i32) >> 2) as f64 } else { f64::from_bits(((v & 0xFFFF_FFFC) as u64) << 32) }; if v & 1 != 0 { x / 100. } else { x } }
fn err_text(code: u8) -> &'static str { match code { 0x00 => "#NULL!", 0x07 => "#DIV/0!", 0x0F => "#VALUE!", 0x17 => "#REF!", 0x1D => "#NAME?", 0x24 => "#NUM!", 0x2A => "#N/A", _ => "#ERR!" } }

#[derive(Default)]
struct Globals { xfs: Vec<CellFmt>, formats: HashMap<u16, String>, bold_fonts: Vec<bool>, sst: Vec<String>, sheets: Vec<(String, usize, u8)> }
fn read_globals(d: &[u8]) -> Result<Globals, String> {
    let recs = records(d, 0); let mut g = Globals::default(); let mut sst_segs: Vec<&[u8]> = vec![]; let mut in_sst = false; let mut xf_raw: Vec<(u16, u16, u8)> = vec![];
    match recs.first() { Some((0x809, b)) if r16(b, 0) == 0x0600 && r16(b, 2) == 0x0005 => {} Some((0x809, b)) if r16(b, 0) < 0x0600 => return Err("XLS: Excel 5/95 (BIFF5) files are not supported".into()), _ => return Err("XLS: workbook stream does not start with a BIFF8 header".into()) }
    for (id, b) in recs.iter().skip(1) {
        if in_sst && *id != 0x3C { in_sst = false; }
        match *id {
            0x2F => return Err("XLS: encrypted workbooks are not supported".into()),
            0x31 => g.bold_fonts.push(r16(b, 6) >= 700 || r16(b, 2) & 1 != 0), // FONT: weight or the old bold flag
            0x41E => { let (s, _) = short_string(b, 2, true); g.formats.insert(r16(b, 0), s); }
            0xE0 => xf_raw.push((r16(b, 0), r16(b, 2), b.get(6).copied().unwrap_or(0) & 7)), // XF: font, format, horizontal alignment
            0x85 => { let (name, _) = short_string(b, 6, false); if g.sheets.len() < 255 { g.sheets.push((name, r32(b, 0) as usize, b.get(5).copied().unwrap_or(0))); } }
            0xFC => { sst_segs.push(b); in_sst = true; }
            0x3C if in_sst => sst_segs.push(b),
            0x0A => break,
            _ => {}
        }
    }
    // font indexes skip number 4
    let bold = |f: u16| { let i = if f > 4 { f as usize - 1 } else { f as usize }; g.bold_fonts.get(i).copied().unwrap_or(false) };
    g.xfs = xf_raw.iter().map(|&(font, fmt, al)| CellFmt { bold: bold(font), align: match al { 1 => 1, 2 => 2, 3 => 3, _ => 0 }, num: num_from(fmt as u32, g.formats.get(&fmt)), ..Default::default() }).collect();
    if let Some(first) = sst_segs.first() {
        let total = r32(first, 4) as usize; let mut s = Segs { segs: sst_segs.clone(), seg: 0, pos: 8 };
        for _ in 0..total.min(5_000_000) { match s.string() { Some(t) => g.sst.push(t), None => break } }
    }
    Ok(g)
}
fn read_sheet(d: &[u8], at: usize, g: &Globals) -> Sheet {
    let mut sh = Sheet::default(); let (mut depth, mut cells, mut pane, mut frozen) = (0i32, 0usize, None::<(u16, u16)>, false); let mut last_formula: Option<(u32, u32)> = None; let (mut fcache, mut decoded_string): (Vec<(usize, usize, String)>, bool) = (vec![], false);
    let fmt_of = |ix: u16| g.xfs.get(ix as usize).copied().unwrap_or_default();
    let mut put = |sh: &mut Sheet, r: usize, c: usize, ix: u16, text: String, is_num: bool| {
        if r as u32 >= MAX_ROWS || c as u32 >= MAX_COLS || cells >= MAX_CELLS { return; } cells += 1; sh.set(r as u32, c as u32, &text);
        let f = fmt_of(ix); if f != CellFmt::default() && (f.bold || f.align != 0 || is_num) { sh.update_fmt(r as u32, c as u32, r as u32, c as u32, |x| { x.bold = f.bold; x.align = f.align; if is_num { x.num = f.num; } }); }
    };
    for (id, b) in records(d, at) {
        match id {
            0x809 => depth += 1, 0x0A => { depth -= 1; if depth <= 0 { break; } }
            _ if depth != 1 => {}
            0x27E => { let (r, c, ix) = (r16(b, 0) as usize, r16(b, 2) as usize, r16(b, 4)); put(&mut sh, r, c, ix, num_text(rk(r32(b, 6))), true); }
            0xBD => { let (r, c0) = (r16(b, 0) as usize, r16(b, 2) as usize); let n = b.len().saturating_sub(6) / 6; for k in 0..n { put(&mut sh, r, c0 + k, r16(b, 4 + k * 6), num_text(rk(r32(b, 6 + k * 6))), true); } }
            0x203 => { let (r, c, ix) = (r16(b, 0) as usize, r16(b, 2) as usize, r16(b, 4)); put(&mut sh, r, c, ix, num_text(r64(b, 6)), true); }
            0xFD => { let (r, c, ix) = (r16(b, 0) as usize, r16(b, 2) as usize, r16(b, 4)); if let Some(t) = g.sst.get(r32(b, 6) as usize) { put(&mut sh, r, c, ix, t.clone(), false); } }
            0x204 => { let (r, c, ix) = (r16(b, 0) as usize, r16(b, 2) as usize, r16(b, 4)); let (t, _) = short_string(b, 6, true); put(&mut sh, r, c, ix, t, false); }
            0x205 => { let (r, c, ix) = (r16(b, 0) as usize, r16(b, 2) as usize, r16(b, 4)); let v = b.get(6).copied().unwrap_or(0); let t = if b.get(7) == Some(&1) { err_text(v).to_string() } else if v != 0 { "TRUE".into() } else { "FALSE".into() }; put(&mut sh, r, c, ix, t, false); }
            0x06 => { // formula: decode the token list; the saved result is kept as a fallback
                let (r, c, ix) = (r16(b, 0) as usize, r16(b, 2) as usize, r16(b, 4)); let res = b.get(6..14).unwrap_or(&[0; 8]); let cce = r16(b, 20) as usize;
                let formula = b.get(22..22 + cce).and_then(decode_formula);
                if res[6] == 0xFF && res[7] == 0xFF { match res[0] {
                    0 => { match formula { Some(f) => { put(&mut sh, r, c, ix, f, false); fcache.push((r, c, String::new())); decoded_string = true; } None => decoded_string = false } last_formula = Some((r as u32, c as u32)); }
                    1 => { let v = if res[2] != 0 { "TRUE" } else { "FALSE" }; match formula { Some(f) => { put(&mut sh, r, c, ix, f, false); fcache.push((r, c, v.into())); } None => put(&mut sh, r, c, ix, v.into(), false) } }
                    2 => { let v = err_text(res[2]); match formula { Some(f) => { put(&mut sh, r, c, ix, f, false); fcache.push((r, c, v.into())); } None => put(&mut sh, r, c, ix, v.into(), false) } }
                    _ => if let Some(f) = formula { put(&mut sh, r, c, ix, f, false); } } } // empty result: the formula alone
                else { let v = num_text(r64(b, 6)); match formula { Some(f) => { put(&mut sh, r, c, ix, f, true); fcache.push((r, c, v)); } None => put(&mut sh, r, c, ix, v, true) } }
            }
            0x207 => if let Some((r, c)) = last_formula.take() { let (t, _) = short_string(b, 0, true);
                if decoded_string { if let Some(e) = fcache.iter_mut().rev().find(|e| e.0 == r as usize && e.1 == c as usize) { e.2 = t; } } else { put(&mut sh, r as usize, c as usize, 0, t, false); } }
            0x7D => { let (c0, c1, w) = (r16(b, 0) as u32, r16(b, 2) as u32, r16(b, 4) as f32); if w > 0. { for c in c0..=c1.min(c0 + MAX_COLS).min(MAX_COLS - 1) { sh.set_col_width(c, (w / 256. * 7. + 5.).max(24.)); } } }
            0x208 => if r32(b, 12) & 0x20 != 0 && (r16(b, 0) as u32) < MAX_ROWS { sh.hidden.insert(r16(b, 0) as u32); },
            0xE5 => { let n = r16(b, 0) as usize; let m: Vec<(u32, u32, u32, u32)> = (0..n.min(10_000)).filter_map(|k| { let o = 2 + k * 8; if o + 8 > b.len() { return None; } Some((r16(b, o) as u32, r16(b, o + 4) as u32, r16(b, o + 2) as u32, r16(b, o + 6) as u32)) }).filter(|m| m.2 >= m.0 && m.3 >= m.1).collect(); sh.set_merges(m); }
            0x41 => pane = Some((r16(b, 0), r16(b, 2))),
            0x23E => frozen = r16(b, 0) & 0x08 != 0,
            _ => {}
        }
    }
    if let (true, Some((x, y))) = (frozen, pane) { sh.freeze = (y as u32, x as u32); }
    for (r, c, cached) in fcache { if !cached.is_empty() && matches!(sh.eval(r as u32, c as u32), crate::Value::Err(e) if e != cached) { sh.set(r as u32, c as u32, &cached); } } // we cannot calculate it but Excel could: keep the saved result (a genuine error such as #DIV/0! stays a formula)
    sh
}

// ---- formula encoder (the byte layout follows what xlwt/Excel write for the same formulas) ----
#[derive(Clone, Debug, PartialEq)]
enum Tk { Num(f64), Str(String), Ref { row: u16, col: u16, ar: bool, ac: bool }, Id(String), Op(&'static str), LP, RP, Comma, Colon }
fn lex(f: &str) -> Option<Vec<Tk>> {
    let ch: Vec<char> = f.chars().collect(); let (mut v, mut i) = (vec![], 0);
    while i < ch.len() {
        let c = ch[i];
        if c.is_whitespace() { i += 1; continue; }
        if c == '"' { let mut s = String::new(); i += 1; loop { match ch.get(i)? { '"' => { if ch.get(i + 1) == Some(&'"') { s.push('"'); i += 2; } else { i += 1; break; } } x => { s.push(*x); i += 1; } } } v.push(Tk::Str(s)); continue; }
        if c.is_ascii_digit() || (c == '.' && ch.get(i + 1).map_or(false, |d| d.is_ascii_digit())) { let st = i; while ch.get(i).map_or(false, |d| d.is_ascii_digit() || *d == '.') { i += 1; } if matches!(ch.get(i), Some('e') | Some('E')) && ch.get(i + 1).map_or(false, |d| d.is_ascii_digit() || *d == '-' || *d == '+') { i += 2; while ch.get(i).map_or(false, |d| d.is_ascii_digit()) { i += 1; } } v.push(Tk::Num(ch[st..i].iter().collect::<String>().parse().ok()?)); continue; }
        if c.is_ascii_alphabetic() || c == '$' || c == '_' {
            let st = i; while ch.get(i).map_or(false, |d| d.is_ascii_alphanumeric() || *d == '$' || *d == '_' || *d == '.') { i += 1; } let tok: String = ch[st..i].iter().collect();
            if ch.get(i) != Some(&'(') { if let Some(r) = cell_token(&tok) { v.push(r); continue; } } v.push(Tk::Id(tok.to_ascii_uppercase())); continue;
        }
        let two: String = ch[i..(i + 2).min(ch.len())].iter().collect();
        let op = match two.as_str() { "<=" => Some("<="), ">=" => Some(">="), "<>" => Some("<>"), _ => None };
        if let Some(o) = op { v.push(Tk::Op(o)); i += 2; continue; }
        v.push(match c { '+' => Tk::Op("+"), '-' => Tk::Op("-"), '*' => Tk::Op("*"), '/' => Tk::Op("/"), '^' => Tk::Op("^"), '&' => Tk::Op("&"), '=' => Tk::Op("="), '<' => Tk::Op("<"), '>' => Tk::Op(">"), '%' => Tk::Op("%"), '(' => Tk::LP, ')' => Tk::RP, ',' => Tk::Comma, ':' => Tk::Colon, _ => return None }); i += 1;
    }
    Some(v)
}
fn cell_token(t: &str) -> Option<Tk> {
    let (ac, rest) = t.strip_prefix('$').map_or((true, t), |r| (false, r)); // ac = column is relative
    let l = rest.chars().take_while(|c| c.is_ascii_alphabetic()).count(); if l == 0 || l > 2 { return None; } let (cols, rest2) = rest.split_at(l);
    let (ar, digits) = rest2.strip_prefix('$').map_or((true, rest2), |r| (false, r)); if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) { return None; }
    let col = cols.to_ascii_uppercase().bytes().fold(0u32, |a, b| a * 26 + (b - b'A') as u32 + 1) - 1; let row: u32 = digits.parse().ok()?; if row == 0 || row > 65_536 || col > 255 { return None; }
    Some(Tk::Ref { row: (row - 1) as u16, col: col as u16, ar, ac })
}
struct Enc { t: Vec<Tk>, i: usize, out: Vec<u8> }
impl Enc {
    fn peek(&self) -> Option<&Tk> { self.t.get(self.i) }
    fn op(&self, ops: &[&str]) -> Option<&'static str> { if let Some(Tk::Op(o)) = self.peek() { if ops.contains(o) { return Some(o); } } None }
    fn colword(col: u16, ar: bool, ac: bool) -> u16 { col | if ac { 0x4000 } else { 0 } | if ar { 0x8000 } else { 0 } }
    fn cmp(&mut self, top: bool) -> Option<()> { self.concat(top)?; while let Some(o) = self.op(&["=", "<>", "<", ">", "<=", ">="]) { self.i += 1; self.concat(false)?; self.out.push(match o { "<" => 0x09, "<=" => 0x0A, "=" => 0x0B, ">=" => 0x0C, ">" => 0x0D, _ => 0x0E }); } Some(()) }
    fn concat(&mut self, top: bool) -> Option<()> { self.add(top)?; while self.op(&["&"]).is_some() { self.i += 1; self.add(false)?; self.out.push(0x08); } Some(()) }
    fn add(&mut self, top: bool) -> Option<()> { self.mul(top)?; while let Some(o) = self.op(&["+", "-"]) { self.i += 1; self.mul(false)?; self.out.push(if o == "+" { 0x03 } else { 0x04 }); } Some(()) }
    fn mul(&mut self, top: bool) -> Option<()> { self.pow(top)?; while let Some(o) = self.op(&["*", "/"]) { self.i += 1; self.pow(false)?; self.out.push(if o == "*" { 0x05 } else { 0x06 }); } Some(()) }
    fn pow(&mut self, top: bool) -> Option<()> { self.unary(top)?; while self.op(&["^"]).is_some() { self.i += 1; self.unary(false)?; self.out.push(0x07); } Some(()) }
    fn unary(&mut self, top: bool) -> Option<()> {
        if self.op(&["-"]).is_some() { self.i += 1; self.unary(false)?; if self.op(&["^"]).is_some() { return None; } /* Excel and OmniCel rank -x^2 differently */ self.out.push(0x13); return Some(()); }
        if self.op(&["+"]).is_some() { return None; } self.postfix(top)
    }
    fn postfix(&mut self, top: bool) -> Option<()> { self.primary(top)?; while self.op(&["%"]).is_some() { self.i += 1; self.out.push(0x14); } Some(()) }
    fn primary(&mut self, top: bool) -> Option<()> {
        let t = self.t.get(self.i)?.clone(); self.i += 1;
        match t {
            Tk::Num(n) => { if n.fract() == 0.0 && (0.0..=65535.0).contains(&n) && !(n == 0.0 && n.is_sign_negative()) { self.out.push(0x1E); self.out.extend((n as u16).to_le_bytes()); } else { self.out.push(0x1F); self.out.extend(n.to_le_bytes()); } }
            Tk::Str(s) => { if s.chars().count() > 255 { return None; } let wide = !s.chars().all(|c| (c as u32) < 256); self.out.push(0x17); self.out.push(s.chars().count() as u8); self.out.push(wide as u8); if wide { for u in s.encode_utf16() { self.out.extend(u.to_le_bytes()); } } else { self.out.extend(s.chars().map(|c| c as u8)); } }
            Tk::Ref { row, col, ar, ac } => { if self.peek() == Some(&Tk::Colon) { return None; } /* a range outside a function call */ self.out.push(0x44); self.out.extend(row.to_le_bytes()); self.out.extend(Self::colword(col, ar, ac).to_le_bytes()); }
            Tk::LP => { self.cmp(false)?; if self.peek() != Some(&Tk::RP) { return None; } self.i += 1; self.out.push(0x15); }
            Tk::Id(name) if self.peek() == Some(&Tk::LP) => { self.i += 1; self.call(&name, top)?; }
            Tk::Id(name) if name == "TRUE" || name == "FALSE" => { self.out.extend([0x1D, (name == "TRUE") as u8]); }
            _ => return None,
        }
        Some(())
    }
    fn arg(&mut self) -> Option<()> {
        if let (Some(Tk::Ref { row: r1, col: c1, ar: a1, ac: b1 }), Some(Tk::Colon), Some(Tk::Ref { row: r2, col: c2, ar: a2, ac: b2 })) = (self.t.get(self.i).cloned(), self.t.get(self.i + 1), self.t.get(self.i + 2).cloned()) {
            if matches!(self.t.get(self.i + 3), Some(Tk::Comma) | Some(Tk::RP)) { self.i += 3; self.out.push(0x25); for v in [r1.min(r2), r1.max(r2), Self::colword(c1.min(c2), a1, b1), Self::colword(c1.max(c2), a2, b2)] { self.out.extend(v.to_le_bytes()); } return Some(()); }
        }
        self.cmp(false)
    }
    fn call(&mut self, name: &str, top: bool) -> Option<()> {
        let name = if name == "CONCATENATE" { "CONCAT" } else { name }; let f = FUNCS.iter().find(|f| f.1 == name)?;
        let mut parts: Vec<Vec<u8>> = vec![];
        if self.peek() == Some(&Tk::RP) { return None; } // functions without arguments are not supported
        loop { let keep = std::mem::take(&mut self.out); self.arg()?; parts.push(std::mem::replace(&mut self.out, keep)); match self.peek()? { Tk::Comma => self.i += 1, Tk::RP => { self.i += 1; break; } _ => return None } if parts.len() > 30 { return None; } }
        let n = parts.len();
        match (name, f.2) {
            ("IF", _) => { if n != 3 || !top { return None; } // short-circuit layout Excel uses for IF: attrIf, true branch, attrGoto, false branch, attrGoto, function
                self.out.extend(&parts[0]); self.out.extend([0x19, 0x02]); self.out.extend(((parts[1].len() + 4) as u16).to_le_bytes()); self.out.extend(&parts[1]);
                self.out.extend([0x19, 0x08]); self.out.extend(((parts[2].len() + 4 + 4 - 1) as u16).to_le_bytes()); self.out.extend(&parts[2]); self.out.extend([0x19, 0x08, 3, 0]); self.out.extend([0x22, 3]); self.out.extend(f.0.to_le_bytes()); }
            (_, Some(k)) => { if n != k { return None; } for p in &parts { self.out.extend(p); } self.out.push(0x41); self.out.extend(f.0.to_le_bytes()); }
            ("SUM", None) if n == 1 => { self.out.extend(&parts[0]); self.out.extend([0x19, 0x10, 0, 0]); }
            (_, None) => { for p in &parts { self.out.extend(p); } self.out.extend([0x42, n as u8]); self.out.extend(f.0.to_le_bytes()); }
        }
        Some(())
    }
}
/// Encodes the text after the "=" of a formula; None when it uses anything outside the supported, verified subset.
fn encode_formula(f: &str) -> Option<Vec<u8>> {
    let mut e = Enc { t: lex(f)?, i: 0, out: vec![] }; if e.t.is_empty() { return None; } e.cmp(true)?; if e.i != e.t.len() || e.out.len() > 1000 { return None; } Some(e.out)
}
/// Test hook for the interop script: the encoder's bytes for a formula (without the leading '=').
#[doc(hidden)]
pub fn encode_for_test(f: &str) -> Option<Vec<u8>> { encode_formula(f) }
/// Opens an .xls file. Chart sheets and macro sheets are skipped.
pub fn read(d: &[u8]) -> Result<Workbook, String> {
    let c = Cfb::open(d).map_err(|e| format!("XLS: {e}"))?;
    let wb = c.stream("Workbook").ok_or("XLS: no Workbook stream (Excel 5/95 files are not supported)")?;
    let g = read_globals(&wb)?; let mut sheets = vec![];
    for (name, at, kind) in &g.sheets { if *kind & 0x0F != 0 { continue; } sheets.push((if name.is_empty() { format!("Sheet{}", sheets.len() + 1) } else { name.clone() }, read_sheet(&wb, *at, &g))); }
    if sheets.is_empty() { return Err("XLS: no worksheets found".into()); }
    Ok(Workbook { sheets })
}

// ---------------------------------------------------------------- writer
fn rec(out: &mut Vec<u8>, id: u16, body: &[u8]) { out.extend(id.to_le_bytes()); out.extend((body.len() as u16).to_le_bytes()); out.extend(body); }
fn xl_string(s: &str, long: bool) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect(); let wide = !s.chars().all(|c| (c as u32) < 256);
    let mut v = if long { (units.len() as u16).to_le_bytes().to_vec() } else { vec![units.len() as u8] }; v.push(wide as u8);
    if wide { v.extend(units.iter().flat_map(|u| u.to_le_bytes())); } else { v.extend(units.iter().map(|u| *u as u8)); } v
}
fn builtin_fmt(n: NumFmt) -> u16 { match n { NumFmt::General => 0, NumFmt::Fixed2 => 2, NumFmt::Percent => 10, NumFmt::Currency => 164, NumFmt::Thousands => 3, NumFmt::Date => 14, NumFmt::Won => 165 } }
fn xf(font: u16, fmt: u16, style: bool, align: u8) -> Vec<u8> {
    let mut v = vec![]; v.extend(font.to_le_bytes()); v.extend(fmt.to_le_bytes());
    v.extend(if style { 0xFFF5u16 } else { 0x0001u16 }.to_le_bytes()); v.push(0x20 | (align & 7)); v.push(0); v.push(0);
    v.push(if style { 0xF4 } else { 0x1C }); v.extend([0u8; 8]); v.extend(0x20C0u16.to_le_bytes()); v
}
fn error_code(t: &str) -> u8 { match t { "#NULL!" => 0, "#DIV/0!" => 0x07, "#REF!" => 0x17, "#NAME?" => 0x1D, "#NUM!" => 0x24, "#N/A" => 0x2A, _ => 0x0F } }
fn sheet_name(n: &str, taken: &[String]) -> String {
    let mut s: String = n.chars().map(|c| if "[]:*?/\\".contains(c) { '_' } else { c }).take(31).collect(); if s.trim().is_empty() { s = "Sheet".into(); }
    let base = s.clone(); let mut k = 2; while taken.iter().any(|t| t.eq_ignore_ascii_case(&s)) { let suf = format!("_{k}"); s = format!("{}{}", base.chars().take(31 - suf.len()).collect::<String>(), suf); k += 1; } s
}
/// Writes an .xls file. Returns the bytes and a list of things that could not be kept (shown to the user).
pub fn write(book: &Workbook) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut warn: Vec<String> = vec![]; let (mut formulas, mut dropped, mut formulas_kept) = (0usize, 0usize, 0usize);
    // style table: XF 0..14 are style XFs, 15 the default cell XF, then one per distinct (bold, align, number format)
    let mut xf_keys: Vec<(bool, u8, NumFmt)> = vec![]; let mut xf_of = |f: CellFmt| -> u16 { let k = (f.bold, f.align, f.num); if k == (false, 0, NumFmt::General) { return 15; } 16 + xf_keys.iter().position(|x| *x == k).unwrap_or_else(|| { xf_keys.push(k); xf_keys.len() - 1 }) as u16 };
    let mut sst: Vec<String> = vec![]; let mut sst_ix: HashMap<String, u32> = HashMap::new(); let mut sst_refs = 0u32;
    struct Out { name: String, body: Vec<u8> }
    let mut names: Vec<String> = vec![]; let mut sheets: Vec<Out> = vec![];
    for (name, sh) in &book.sheets {
        let nm = sheet_name(name, &names); names.push(nm.clone()); let mut b = vec![];
        let (rows, cols) = sh.dims(); let (nr, nc) = (rows.min(MAX_ROWS), cols.min(MAX_COLS));
        rec(&mut b, 0x809, &[0, 6, 0x10, 0, 0xBB, 0x0D, 0xCC, 0x07, 0, 0, 0, 0, 6, 0, 0, 0]);
        let mut d = vec![]; d.extend(0u32.to_le_bytes()); d.extend(nr.to_le_bytes()); d.extend(0u16.to_le_bytes()); d.extend((nc as u16).to_le_bytes()); d.extend(0u16.to_le_bytes()); rec(&mut b, 0x200, &d);
        for (c, w) in sh.col_widths().filter(|(c, _)| **c < MAX_COLS) { let mut x = vec![]; for v in [*c as u16, *c as u16, (((w - 5.) / 7.).max(1.) * 256.) as u16, 15, 0, 0] { x.extend(v.to_le_bytes()); } rec(&mut b, 0x7D, &x); }
        // rows (ROW records first, then cells, as Excel expects)
        let mut by_row: std::collections::BTreeMap<u32, Vec<u32>> = Default::default();
        for ((r, c), _) in sh.cells_iter() { if *r < MAX_ROWS && *c < MAX_COLS { by_row.entry(*r).or_default().push(*c); } else { dropped += 1; } }
        for r in sh.hidden.iter().filter(|r| **r < MAX_ROWS) { by_row.entry(*r).or_default(); }
        for (r, cs) in &by_row { let mut x = vec![]; for v in [*r as u16, cs.first().copied().unwrap_or(0) as u16, cs.last().map_or(0, |c| *c as u16 + 1), 0x00FF, 0, 0] { x.extend(v.to_le_bytes()); } x.extend((0x100u32 | if sh.hidden.contains(r) { 0x20 } else { 0 }).to_le_bytes()); rec(&mut b, 0x208, &x); }
        for (r, cs) in &by_row { for c in cs {
            let raw = sh.raw(*r, *c); let ix = xf_of(sh.fmt(*r, *c));
            let mut head = vec![]; for v in [*r as u16, *c as u16, ix] { head.extend(v.to_le_bytes()); }
            // formulas made of supported parts are saved as formulas (with their current result), the others as values
            if raw.starts_with('=') { if let Some(rgce) = encode_formula(&raw[1..]) {
                let v = sh.eval(*r, *c); let mut rec_body = head.clone(); let mut text = None;
                match &v { crate::Value::Num(n) => rec_body.extend(n.to_le_bytes()), crate::Value::Text(t) => { rec_body.extend([0, 0, 0, 0, 0, 0, 0xFF, 0xFF]); text = Some(t.clone()); } crate::Value::Err(e) => rec_body.extend([2, 0, error_code(e), 0, 0, 0, 0xFF, 0xFF]) }
                rec_body.extend(0x0002u16.to_le_bytes()); rec_body.extend(0u32.to_le_bytes()); rec_body.extend((rgce.len() as u16).to_le_bytes()); rec_body.extend(&rgce); rec(&mut b, 0x06, &rec_body);
                if let Some(t) = text { rec(&mut b, 0x207, &xl_string(&t, true)); } formulas_kept += 1; continue; } formulas += 1; }
            match sh.eval(*r, *c) {
                crate::Value::Num(n) => { head.extend(n.to_le_bytes()); rec(&mut b, 0x203, &head); }
                crate::Value::Text(t) => { let id = *sst_ix.entry(t.clone()).or_insert_with(|| { sst.push(t.clone()); sst.len() as u32 - 1 }); sst_refs += 1; head.extend(id.to_le_bytes()); rec(&mut b, 0xFD, &head); }
                crate::Value::Err(e) => { head.push(error_code(e)); head.push(1); rec(&mut b, 0x205, &head); }
            }
        } }
        if !sh.merges().is_empty() { for chunk in sh.merges().chunks(1000) { let mut x = (chunk.len() as u16).to_le_bytes().to_vec(); for m in chunk { for v in [m.0 as u16, m.2 as u16, m.1 as u16, m.3 as u16] { x.extend(v.to_le_bytes()); } } rec(&mut b, 0xE5, &x); } }
        // window: frozen panes
        let (fr, fc) = sh.freeze; let frozen = (fr > 0 || fc > 0) && fr < MAX_ROWS && fc < MAX_COLS;
        let mut w2 = vec![]; w2.extend((0x06B6u16 | if frozen { 0x0108 } else { 0 }).to_le_bytes()); w2.extend([0, 0, 0, 0]); w2.extend(0x40u32.to_le_bytes()); w2.extend([0, 0, 0, 0, 0, 0, 0, 0]); rec(&mut b, 0x23E, &w2);
        if frozen { let mut p = vec![]; for v in [fc as u16, fr as u16, fr as u16, fc as u16] { p.extend(v.to_le_bytes()); } p.push(if fr > 0 && fc > 0 { 0 } else if fr > 0 { 2 } else { 1 }); rec(&mut b, 0x41, &p); }
        rec(&mut b, 0x0A, &[]); sheets.push(Out { name: nm, body: b });
    }
    // workbook globals
    let mut g = vec![]; rec(&mut g, 0x809, &[0, 6, 5, 0, 0xBB, 0x0D, 0xCC, 0x07, 0, 0, 0, 0, 6, 0, 0, 0]);
    rec(&mut g, 0x42, &1200u16.to_le_bytes()); rec(&mut g, 0x22, &0u16.to_le_bytes());
    for bold in [false, true, false, false, false].iter() { let name = b"Arial"; let mut f = vec![]; f.extend(200u16.to_le_bytes()); f.extend((*bold as u16).to_le_bytes()); /* old readers take bold from this flag */ f.extend(0x7FFFu16.to_le_bytes()); f.extend((if *bold { 700u16 } else { 400 }).to_le_bytes()); f.extend(0u16.to_le_bytes()); f.extend([0, 0, 0, 0]); f.push(name.len() as u8); f.push(0); f.extend(name); rec(&mut g, 0x31, &f); }
    let mut f164 = 164u16.to_le_bytes().to_vec(); f164.extend(xl_string("\"$\"#,##0.00", true)); rec(&mut g, 0x41E, &f164); let mut f165 = 165u16.to_le_bytes().to_vec(); f165.extend(xl_string("\"\u{20A9}\"#,##0", true)); rec(&mut g, 0x41E, &f165);
    for _ in 0..15 { rec(&mut g, 0xE0, &xf(0, 0, true, 0)); } rec(&mut g, 0xE0, &xf(0, 0, false, 0));
    for (bold, align, num) in &xf_keys { rec(&mut g, 0xE0, &xf(if *bold { 1 } else { 0 }, builtin_fmt(*num), false, *align)); }
    rec(&mut g, 0x293, &[0, 0x80, 0, 0xFF]);
    // shared strings, split into CONTINUE records at 8224 bytes
    { let mut body = vec![]; body.extend(sst_refs.to_le_bytes()); body.extend((sst.len() as u32).to_le_bytes()); let mut first = true; let mut parts: Vec<(bool, Vec<u8>)> = vec![]; let mut cur = std::mem::take(&mut body);
        let flush = |parts: &mut Vec<(bool, Vec<u8>)>, cur: &mut Vec<u8>, first: &mut bool| { parts.push((*first, std::mem::take(cur))); *first = false; };
        for s in &sst { let units: Vec<u16> = s.encode_utf16().take(32_767).collect(); let wide = !s.chars().all(|c| (c as u32) < 256); let w = if wide { 2 } else { 1 };
            if cur.len() + 4 > 8224 { flush(&mut parts, &mut cur, &mut first); } // header would not fit
            cur.extend((units.len() as u16).to_le_bytes()); cur.push(wide as u8); let mut left = &units[..];
            loop { let room = 8224usize.saturating_sub(cur.len()) / w; let n = room.min(left.len()); for u in &left[..n] { if wide { cur.extend(u.to_le_bytes()); } else { cur.push(*u as u8); } } left = &left[n..];
                if left.is_empty() { break; } flush(&mut parts, &mut cur, &mut first); cur.push(wide as u8); } }
        flush(&mut parts, &mut cur, &mut first); for (i, (_, p)) in parts.iter().enumerate() { rec(&mut g, if i == 0 { 0xFC } else { 0x3C }, p); } }
    // `g` holds everything up to the shared strings: split it, put the BOUNDSHEET records between the parts and fix the offsets
    let sst_start = { let mut p = 0; let mut found = g.len(); while p + 4 <= g.len() { if r16(&g, p) == 0xFC { found = p; break; } p += 4 + r16(&g, p + 2) as usize; } found };
    let (pre, post) = g.split_at(sst_start);
    let bounds_len: usize = sheets.iter().map(|s| 4 + 6 + xl_string(&s.name, false).len()).sum(); let mut offset = pre.len() + bounds_len + post.len() + 4; // + the closing EOF record
    let mut wbk = pre.to_vec(); for s in &sheets { let mut x = (offset as u32).to_le_bytes().to_vec(); x.extend([0, 0]); x.extend(xl_string(&s.name, false)); rec(&mut wbk, 0x85, &x); offset += s.body.len(); }
    wbk.extend(post); rec(&mut wbk, 0x0A, &[]);
    for s in &sheets { wbk.extend(&s.body); }
    let _ = formulas_kept; if formulas > 0 { warn.push(format!("{formulas} formulas were saved as their current values (not supported in .xls yet)")); }
    if dropped > 0 { warn.push(format!("{dropped} cells outside the 65536 x 256 limit of .xls were not saved")); }
    if book.sheets.iter().any(|(_, s)| !s.charts.is_empty() || !s.cond.is_empty()) { warn.push("charts and conditional formats are not saved in .xls".into()); }
    if book.sheets.iter().any(|(_, s)| s.notes_iter().next().is_some()) { warn.push("cell notes are not saved in .xls".into()); }
    Ok((cfb::write(&[("Workbook", wbk)])?, warn))
}
#[cfg(test)]
mod tests { use super::*;
    fn sample() -> Workbook {
        let mut a = Sheet::default();
        for (r, row) in [["Name", "Qty", "Rate", "When"], ["한글 pen", "2", "0.255", "45000"], ["ink", "3", "10", "45001"], ["Sum", "=SUM(B2:B3)", "=B2*C2", ""]].iter().enumerate() { for (c, v) in row.iter().enumerate() { a.set(r as u32, c as u32, v); } }
        a.update_fmt(0, 0, 0, 3, |f| f.bold = true); a.update_fmt(1, 2, 2, 2, |f| f.num = NumFmt::Percent); a.update_fmt(1, 3, 2, 3, |f| f.num = NumFmt::Date); a.update_fmt(1, 1, 2, 1, |f| f.align = 2);
        a.set_col_width(0, 150.); a.hidden.insert(2); a.freeze = (1, 1);
        let mut b = Sheet::default(); b.set(0, 0, "second"); b.set(3, 2, "=1/0"); b.set(1, 0, &"long text ".repeat(900));
        Workbook { sheets: vec![("Data".into(), a), ("Second: sheet".into(), b)] }
    }
    #[test] fn roundtrip() {
        let (bytes, warn) = write(&sample()).unwrap(); assert!(warn.is_empty(), "all three formulas of the sample can be encoded: {warn:?}");
        let back = read(&bytes).unwrap(); assert_eq!(back.sheets.len(), 2); assert_eq!(back.sheets[1].0, "Second_ sheet");
        let a = &back.sheets[0].1; assert_eq!((a.raw(0, 0), a.raw(1, 0), a.raw(1, 1), a.raw(1, 2)), ("Name", "한글 pen", "2", "0.255"));
        assert_eq!((a.raw(3, 1), a.raw(3, 2)), ("=SUM(B2:B3)", "=B2*C2"), "formulas are saved as formulas"); assert_eq!((a.display(3, 1), a.display(3, 2)), ("5".to_string(), "0.51".to_string())); assert!(a.fmt(0, 1).bold && !a.fmt(1, 1).bold);
        assert_eq!((a.fmt(1, 2).num, a.fmt(1, 3).num, a.fmt(1, 1).align), (NumFmt::Percent, NumFmt::Date, 2)); assert_eq!(a.display(1, 3), "2023-03-15");
        assert_eq!((a.freeze, a.hidden.iter().copied().collect::<Vec<_>>(), a.col_width(0).round()), ((1, 1), vec![2], 150.));
        let b = &back.sheets[1].1; assert_eq!(b.raw(0, 0), "second"); assert_eq!((b.raw(3, 2), b.display(3, 2)), ("=1/0", "#DIV/0!".to_string())); assert_eq!(b.raw(1, 0).len(), 9000, "text longer than one record survives CONTINUE");
    }
    #[test] fn encoder_matches_reference_bytes_and_refuses_the_rest() {
        let hex = |f: &str| encode_formula(f).map(|v| v.iter().map(|b| format!("{b:02x}")).collect::<String>());
        assert_eq!(hex("SUM(A1:B1)*2").unwrap(), "250000000000c001c0191000001e020005"); assert_eq!(hex("A2&\"!\"").unwrap(), "44010000c01701002108"); assert_eq!(hex("-A1+B1^2").unwrap(), "44000000c01344000001c01e02000703");
        assert_eq!(hex("IF(A1>1,\"yes\",\"no\")").unwrap(), "44000000c01e01000d19020a0017030079657319080c001702006e6f1908030022030100");
        for bad in ["", "SUM(", "NOSUCH(A1)", "Sheet2!A1", "A1:B2*2", "-A1^2", "+A1", "IF(A1,1)", "1+IF(A1,1,2)", "A1 B1", "NOW()", "IW1", "A70000", "\"unterminated"] { assert!(encode_formula(bad).is_none(), "{bad}"); }
        // everything the encoder produces must decode back to the same formula
        for f in ["SUM(A1:B2)", "IF(A1>1,\"a\",\"b\")", "ROUND(A1/3,2)", "COUNTIF(A1:A9,\">5\")", "SUMIF(A1:A3,\">1\",B1:B3)", "(A1+B1)*3", "UPPER(A2)&\"x\"", "-A1+B1^2", "50%", "$A$1+B$2", "AND(A1>1,B1<10)", "MAX(A1:B1)-MIN(A1:B1)", "1+2*3-4/5", "2.5*3", "CONCAT(A1,\"é한\")"] {
            let t = encode_formula(f).unwrap_or_else(|| panic!("{f}")); let back = decode_formula(&t).unwrap_or_else(|| panic!("decode {f}")); assert_eq!(back, format!("={f}").replace("$", "").replace("CONCAT(A1,\"é한\")", "CONCAT(A1,\"é한\")"), "{f}"); }
    }
    #[test] fn formula_tokens() {
        // SUM(A1:B2)*2 : area, attrSum-less function call (ptgFuncVar SUM, 1 arg), int, multiply
        let t = [0x25, 0, 0, 1, 0, 0, 0, 1, 0, 0x22, 1, 4, 0, 0x1E, 2, 0, 0x05]; assert_eq!(decode_formula(&t).as_deref(), Some("=SUM(A1:B2)*2"));
        assert_eq!(decode_formula(&[0x44, 0, 0, 0, 0xC0, 0x44, 1, 0, 1, 0xC0, 0x03, 0x15]).as_deref(), Some("=(A1+B2)"));
        assert_eq!(decode_formula(&[0x01, 0, 0, 0, 0, 0, 0]), None, "shared formulas keep the saved result"); assert_eq!(decode_formula(&[0x3A, 0, 0, 0, 0, 0, 0, 0]), None, "other sheets");
        assert_eq!(decode_formula(&[0x03]), None, "operator without operands"); assert_eq!(decode_formula(&[]), None);
        use std::time::Duration; omni_common::fuzz::check(&t, 5, 20000, Duration::from_secs(1), |d| { let _ = decode_formula(d); }).unwrap();
    }
    #[test] fn robust() {
        let (bytes, _) = write(&sample()).unwrap(); use std::time::Duration;
        omni_common::fuzz::check(&bytes, 202648, 3000, Duration::from_secs(3), |d| { if let Ok(w) = read(d) { for (_, s) in &w.sheets { let _ = s.dims(); } } }).unwrap();
        for d in [&b""[..], b"x", &[0u8; 600][..]] { assert!(read(d).is_err()); }
    }
}
