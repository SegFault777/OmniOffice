// SPDX-License-Identifier: GPL-3.0-only
//! Spreadsheet editing operations: inserting and deleting rows/columns (with formula reference updates), merged cells,
//! cell notes, multi-key sort, remove duplicates, text to columns, goal seek, table styling, optimal column width and
//! the Korean NUMBERSTRING function.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Axis { Row, Col }
/// Where a row/column insertion or deletion happens: `at` is the first affected index, `n` how many.
#[derive(Clone, Copy, Debug)]
struct Edit { axis: Axis, at: u32, n: u32, insert: bool }
impl Edit {
    fn map(&self, i: u32) -> Option<u32> { if self.insert { Some(if i >= self.at { i + self.n } else { i }) } else if i < self.at { Some(i) } else if i < self.at + self.n { None } else { Some(i - self.n) } }
    /// Both ends of a range: a deletion shrinks it, an insertion inside it grows it. None when nothing is left.
    fn range(&self, a: u32, b: u32) -> Option<(u32, u32)> {
        if self.insert { return Some((self.map(a)?, self.map(b)?)); }
        let a2 = if a < self.at { a } else if a < self.at + self.n { self.at } else { a - self.n };
        let b2 = if b < self.at { b } else if b < self.at + self.n { if self.at == 0 { return None; } self.at - 1 } else { b - self.n };
        if a2 > b2 || (b < self.at + self.n && a >= self.at && b >= a && a2 > b2) { None } else { Some((a2, b2)) }
    }
}
fn parse_ref(tok: &str) -> Option<(bool, u32, bool, u32)> {
    let (ac, rest) = tok.strip_prefix('$').map_or((false, tok), |r| (true, r)); let l = rest.chars().take_while(|c| c.is_ascii_alphabetic()).count(); if l == 0 || l > 3 { return None; }
    let (cols, rest2) = rest.split_at(l); let (ar, digits) = rest2.strip_prefix('$').map_or((false, rest2), |r| (true, r));
    if digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) { return None; } let row: u32 = digits.parse().ok()?; if row == 0 { return None; }
    Some((ac, cols.to_ascii_uppercase().bytes().fold(0u32, |a, b| a * 26 + (b - b'A') as u32 + 1) - 1, ar, row - 1))
}
fn ref_text(r: (bool, u32, bool, u32)) -> String { format!("{}{}{}{}", if r.0 { "$" } else { "" }, col_name(r.1), if r.2 { "$" } else { "" }, r.3 + 1) }
/// Rewrites the references of a formula after a row/column insertion or deletion.
fn remap_formula(f: &str, e: Edit) -> String {
    let ch: Vec<char> = f.chars().collect(); let (mut o, mut i) = (String::new(), 0);
    let token = |i: &mut usize| -> String { let st = *i; while *i < ch.len() && (ch[*i].is_ascii_alphanumeric() || ch[*i] == '$' || ch[*i] == '_') { *i += 1; } ch[st..*i].iter().collect() };
    while i < ch.len() {
        if ch[i] == '"' { let st = i; i += 1; while i < ch.len() && ch[i] != '"' { i += 1; } i = (i + 1).min(ch.len()); o.extend(&ch[st..i]); continue; }
        if ch[i].is_ascii_alphabetic() || ch[i] == '$' {
            let tok = token(&mut i); let r = if ch.get(i) == Some(&'(') { None } else { parse_ref(&tok) };
            let Some(a) = r else { o.push_str(&tok); continue };
            let idx = |x: (bool, u32, bool, u32)| if e.axis == Axis::Row { x.3 } else { x.1 };
            let with = |x: (bool, u32, bool, u32), v: u32| if e.axis == Axis::Row { (x.0, x.1, x.2, v) } else { (x.0, v, x.2, x.3) };
            if ch.get(i) == Some(&':') { let save = i; i += 1; let t2 = token(&mut i); if let Some(b) = parse_ref(&t2) {
                // a range: both ends are mapped together on the axis being edited, the other axis stays
                match e.range(idx(a).min(idx(b)), idx(a).max(idx(b))) { Some((lo, hi)) => { let (first, second) = if idx(a) <= idx(b) { (a, b) } else { (b, a) }; o.push_str(&format!("{}:{}", ref_text(with(first, lo)), ref_text(with(second, hi)))); } None => o.push_str("#REF!") } continue; } i = save; }
            match e.map(idx(a)) { Some(v) => o.push_str(&ref_text(with(a, v))), None => o.push_str("#REF!") }
            continue;
        }
        o.push(ch[i]); i += 1;
    }
    o
}
fn cmp_values(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) { (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal), (Value::Num(_), _) => std::cmp::Ordering::Less, (_, Value::Num(_)) => std::cmp::Ordering::Greater, _ => a.show().to_lowercase().cmp(&b.show().to_lowercase()) }
}
fn num_repr(x: f64) -> String { if x.fract() == 0.0 && x.abs() < 1e15 { format!("{}", x as i64) } else { let s = format!("{:.12e}", x); let v: f64 = s.parse().unwrap_or(x); format!("{v}") } }

impl Sheet {
    // ---------- notes ----------
    pub fn note(&self, r: u32, c: u32) -> Option<&str> { self.notes.get(&(r, c)).map(|s| s.as_str()) }
    pub fn set_note(&mut self, r: u32, c: u32, text: &str) { if text.trim().is_empty() { self.notes.remove(&(r, c)); } else { self.notes.insert((r, c), text.to_string()); } }
    pub fn notes_iter(&self) -> impl Iterator<Item = (&(u32, u32), &String)> { self.notes.iter() }
    // ---------- merged cells ----------
    pub fn merges(&self) -> &[(u32, u32, u32, u32)] { &self.merges }
    /// The merged range that contains the cell, if any.
    pub fn merge_at(&self, r: u32, c: u32) -> Option<(u32, u32, u32, u32)> { self.merges.iter().copied().find(|m| r >= m.0 && r <= m.2 && c >= m.1 && c <= m.3) }
    /// Merges a range into its top-left cell (other cells are emptied). False for a single cell.
    pub fn merge(&mut self, r1: u32, c1: u32, r2: u32, c2: u32) -> bool {
        let (ra, rb, ca, cb) = (r1.min(r2), r1.max(r2), c1.min(c2), c1.max(c2)); if ra == rb && ca == cb { return false; }
        self.merges.retain(|m| m.2 < ra || m.0 > rb || m.3 < ca || m.1 > cb); // overlapping merges are replaced
        for r in ra..=rb { for c in ca..=cb { if (r, c) != (ra, ca) { self.cells.remove(&(r, c)); self.notes.remove(&(r, c)); } } } self.merges.push((ra, ca, rb, cb)); true
    }
    pub fn unmerge(&mut self, r: u32, c: u32) -> bool { let n = self.merges.len(); self.merges.retain(|m| !(r >= m.0 && r <= m.2 && c >= m.1 && c <= m.3)); self.merges.len() != n }
    pub fn set_merges(&mut self, m: Vec<(u32, u32, u32, u32)>) { self.merges = m; }
    // ---------- inserting and deleting rows and columns ----------
    fn edit(&mut self, e: Edit) {
        let idx = |k: &(u32, u32)| if e.axis == Axis::Row { k.0 } else { k.1 }; let with = |k: &(u32, u32), v: u32| if e.axis == Axis::Row { (v, k.1) } else { (k.0, v) };
        let cells = std::mem::take(&mut self.cells); for (k, v) in cells { if let Some(n) = e.map(idx(&k)) { self.cells.insert(with(&k, n), if v.starts_with('=') { remap_formula(&v, e) } else { v }); } }
        let fmts = std::mem::take(&mut self.fmts); for (k, v) in fmts { if let Some(n) = e.map(idx(&k)) { self.fmts.insert(with(&k, n), v); } }
        let notes = std::mem::take(&mut self.notes); for (k, v) in notes { if let Some(n) = e.map(idx(&k)) { self.notes.insert(with(&k, n), v); } }
        if e.axis == Axis::Row { let h = std::mem::take(&mut self.hidden); self.hidden = h.into_iter().filter_map(|r| e.map(r)).collect(); }
        else { let w = std::mem::take(&mut self.col_w); self.col_w = w.into_iter().filter_map(|(c, w)| e.map(c).map(|n| (n, w))).collect(); }
        let merges = std::mem::take(&mut self.merges); self.merges = merges.into_iter().filter_map(|m| { let (a, b) = if e.axis == Axis::Row { (m.0, m.2) } else { (m.1, m.3) }; let (a2, b2) = e.range(a, b)?; let m2 = if e.axis == Axis::Row { (a2, m.1, b2, m.3) } else { (m.0, a2, m.2, b2) }; if m2.0 == m2.2 && m2.1 == m2.3 { None } else { Some(m2) } }).collect();
        let (fr, fc) = self.freeze; let adj = |f: u32| if e.insert { if e.at < f { f + e.n } else { f } } else { f - (f.min(e.at + e.n) - f.min(e.at)) };
        self.freeze = if e.axis == Axis::Row { (adj(fr), fc) } else { (fr, adj(fc)) };
        for k in &mut self.cond { let (a, b) = if e.axis == Axis::Row { (k.range.0, k.range.2) } else { (k.range.1, k.range.3) }; if let Some((a2, b2)) = e.range(a, b) { if e.axis == Axis::Row { k.range.0 = a2; k.range.2 = b2; } else { k.range.1 = a2; k.range.3 = b2; } } }
        // names, validations and the AutoFilter follow inserted / deleted rows and columns
        let mv = |e: Edit, r: (u32, u32, u32, u32)| -> Option<(u32, u32, u32, u32)> { let (a, b) = if e.axis == Axis::Row { (r.0, r.2) } else { (r.1, r.3) }; let (a2, b2) = e.range(a, b)?; Some(if e.axis == Axis::Row { (a2, r.1, b2, r.3) } else { (r.0, a2, r.2, b2) }) };
        let names = std::mem::take(&mut self.names); self.names = names.into_iter().filter_map(|(n, r)| mv(e, r).map(|r2| (n, r2))).collect();
        let vals = std::mem::take(&mut self.validations); self.validations = vals.into_iter().filter_map(|mut v| { v.range = mv(e, v.range)?; Some(v) }).collect();
        if let Some(mut f) = self.filter.take() { let old = f.hidden.clone(); self.hidden.retain(|r| !old.contains(r)); // the rows it hid are shown again and the criteria applied anew
            if let Some(r2) = mv(e, f.range) { f.range = r2; f.crit = std::mem::take(&mut f.crit).into_iter().filter_map(|(c, k)| if e.axis == Axis::Col { e.map(c).map(|c2| (c2, k)) } else { Some((c, k)) }).collect(); f.hidden.clear(); self.filter = Some(f); self.reapply_filter(); } }
        for k in &mut self.charts { let (a, b) = if e.axis == Axis::Row { (k.range.0, k.range.2) } else { (k.range.1, k.range.3) }; if let Some((a2, b2)) = e.range(a, b) { if e.axis == Axis::Row { k.range.0 = a2; k.range.2 = b2; } else { k.range.1 = a2; k.range.3 = b2; } }
            if let Some(v) = e.map(if e.axis == Axis::Row { k.at.0 } else { k.at.1 }) { if e.axis == Axis::Row { k.at.0 = v; } else { k.at.1 = v; } } }
    }
    pub fn insert_rows(&mut self, at: u32, n: u32) { if n > 0 { self.edit(Edit { axis: Axis::Row, at, n, insert: true }); } }
    pub fn delete_rows(&mut self, at: u32, n: u32) { if n > 0 { self.edit(Edit { axis: Axis::Row, at, n, insert: false }); } }
    pub fn insert_cols(&mut self, at: u32, n: u32) { if n > 0 { self.edit(Edit { axis: Axis::Col, at, n, insert: true }); } }
    pub fn delete_cols(&mut self, at: u32, n: u32) { if n > 0 { self.edit(Edit { axis: Axis::Col, at, n, insert: false }); } }
    /// True when a merged range touches the given rectangle (sorting and removing duplicates refuse such ranges, like Excel).
    pub fn has_merge_in(&self, r1: u32, c1: u32, r2: u32, c2: u32) -> bool { self.merges.iter().any(|m| m.2 >= r1.min(r2) && m.0 <= r1.max(r2) && m.3 >= c1.min(c2) && m.1 <= c1.max(c2)) }
    // ---------- sorting and cleaning ----------
    /// Sort the rows of a range by several columns: `keys` = (column, ascending), the first key wins.
    pub fn sort_multi(&mut self, r1: u32, c1: u32, r2: u32, c2: u32, keys: &[(u32, bool)]) {
        let (ra, rb, ca, cb) = (r1.min(r2), r1.max(r2), c1.min(c2), c1.max(c2)); if keys.is_empty() { return; }
        let mut rows: Vec<(Vec<Value>, Vec<String>, Vec<CellFmt>, u32)> = (ra..=rb).map(|r| (keys.iter().map(|k| self.eval(r, k.0)).collect(), (ca..=cb).map(|c| self.raw(r, c).to_string()).collect(), (ca..=cb).map(|c| self.fmt(r, c)).collect(), r)).collect();
        rows.sort_by(|a, b| { for (i, k) in keys.iter().enumerate() { let o = cmp_values(&a.0[i], &b.0[i]); if o != std::cmp::Ordering::Equal { return if k.1 { o } else { o.reverse() }; } } std::cmp::Ordering::Equal });
        for (i, (_, cells, fm, old)) in rows.into_iter().enumerate() { let dr = (ra + i as u32) as i32 - old as i32; for (j, v) in cells.iter().enumerate() { let v = if dr != 0 && v.starts_with('=') { shift_formula(v, dr, 0) } else { v.clone() }; self.set(ra + i as u32, ca + j as u32, &v); let (r, c) = (ra + i as u32, ca + j as u32); if fm[j] == CellFmt::default() { self.fmts.remove(&(r, c)); } else { self.fmts.insert((r, c), fm[j]); } } }
    }
    /// Removes rows whose key columns repeat an earlier row (case-insensitive, compared by shown value); later rows move up.
    /// `key_cols` empty = all columns of the range. Returns the number of removed rows.
    pub fn remove_duplicates(&mut self, r1: u32, c1: u32, r2: u32, c2: u32, key_cols: &[u32], header: bool) -> usize {
        let (ra, rb, ca, cb) = (r1.min(r2), r1.max(r2), c1.min(c2), c1.max(c2)); let first = if header { ra + 1 } else { ra }; if first > rb { return 0; }
        let keys: Vec<u32> = if key_cols.is_empty() { (ca..=cb).collect() } else { key_cols.to_vec() }; let mut seen = HashSet::new(); let mut keep: Vec<u32> = vec![];
        for r in first..=rb { let k: Vec<String> = keys.iter().map(|c| self.display(r, *c).to_lowercase()).collect(); if seen.insert(k) { keep.push(r); } }
        let removed = (rb - first + 1) as usize - keep.len(); if removed == 0 { return 0; }
        let data: Vec<(Vec<String>, Vec<CellFmt>, u32)> = keep.iter().map(|r| ((ca..=cb).map(|c| self.raw(*r, c).to_string()).collect(), (ca..=cb).map(|c| self.fmt(*r, c)).collect(), *r)).collect();
        for r in first..=rb { for c in ca..=cb { self.cells.remove(&(r, c)); self.fmts.remove(&(r, c)); } }
        for (i, (cells, fm, old)) in data.into_iter().enumerate() { let r = first + i as u32; let dr = r as i32 - old as i32; for (j, v) in cells.iter().enumerate() { let c = ca + j as u32; let v = if dr != 0 && v.starts_with('=') { shift_formula(v, dr, 0) } else { v.clone() }; self.set(r, c, &v); if fm[j] != CellFmt::default() { self.fmts.insert((r, c), fm[j]); } } }
        removed
    }
    /// Splits the text of column `c` (rows r1..=r2) into the columns to its right at every `delim` (double quotes protect delimiters).
    /// `merge` treats runs of delimiters as one. Returns the number of cells that were split.
    pub fn text_to_columns(&mut self, r1: u32, c: u32, r2: u32, delim: &str, merge: bool) -> usize {
        if delim.is_empty() { return 0; } let mut n = 0;
        for r in r1.min(r2)..=r1.max(r2) {
            let raw = self.raw(r, c).to_string(); if raw.is_empty() || raw.starts_with('=') || !raw.contains(delim) { continue; }
            let (mut parts, mut cur, mut q, mut i) = (vec![], String::new(), false, 0); let chars: Vec<char> = raw.chars().collect(); let d: Vec<char> = delim.chars().collect();
            while i < chars.len() { if chars[i] == '"' { q = !q; i += 1; continue; } if !q && chars[i..].starts_with(&d) { parts.push(std::mem::take(&mut cur)); i += d.len(); if merge { while chars[i..].starts_with(&d) { i += d.len(); } } continue; } cur.push(chars[i]); i += 1; }
            parts.push(cur); for (k, p) in parts.iter().enumerate() { self.set(r, c + k as u32, p.trim()); } n += 1;
        }
        n
    }
    /// Changes the number in `change` until the formula in `target` shows `goal`. Returns the new value; the sheet is left unchanged on failure.
    pub fn goal_seek(&mut self, target: (u32, u32), goal: f64, change: (u32, u32)) -> Result<f64, String> {
        if !self.raw(target.0, target.1).starts_with('=') { return Err("The target cell must contain a formula".into()); }
        let original = self.raw(change.0, change.1).to_string(); let x0 = original.trim().parse::<f64>().unwrap_or(0.);
        let f = |sh: &mut Sheet, x: f64| -> Option<f64> { sh.set(change.0, change.1, &num_repr(x)); match sh.eval(target.0, target.1) { Value::Num(v) if v.is_finite() => Some(v - goal), _ => None } };
        let tol = 1e-9 * goal.abs().max(1.);
        let solved = |sh: &mut Sheet, x: f64| -> Option<f64> { let x = num_repr(x).parse::<f64>().ok()?; let v = f(sh, x)?; if v.abs() <= tol * 10. { Some(x) } else { None } };
        let mut result = None; let (mut a, mut fa) = (x0, f(self, x0)); let mut b = x0 + (x0.abs() * 0.01).max(0.01); let mut fb = f(self, b);
        for _ in 0..80 { let (Some(va), Some(vb)) = (fa, fb) else { break }; if vb.abs() <= tol { result = Some(b); break; } if (vb - va).abs() < 1e-300 { break; } let c = b - vb * (b - a) / (vb - va); if !c.is_finite() { break; } a = b; fa = fb; b = c; fb = f(self, b); }
        if result.is_none() { // secant failed: look for a sign change around the start and bisect
            'outer: for k in 0..9 { let span = 10f64.powi(k); let (mut lo, mut hi) = (x0 - span, x0 + span); let (Some(mut flo), Some(fhi)) = (f(self, lo), f(self, hi)) else { continue }; if flo.signum() == fhi.signum() && flo != 0. { continue; }
                for _ in 0..200 { let mid = (lo + hi) / 2.; let Some(fm) = f(self, mid) else { continue 'outer }; if fm.abs() <= tol { result = Some(mid); break 'outer; } if fm.signum() == flo.signum() { lo = mid; flo = fm; } else { hi = mid; } } result = Some((lo + hi) / 2.); break; } }
        match result.and_then(|x| solved(self, x)) { Some(x) => { self.set(change.0, change.1, &num_repr(x)); Ok(x) } None => { self.set(change.0, change.1, &original); Err("Goal Seek could not find a solution".into()) } }
    }
    /// Gives a range a table look: styled header row and banded body rows.
    pub fn format_as_table(&mut self, r1: u32, c1: u32, r2: u32, c2: u32) {
        let (ra, rb, ca, cb) = (r1.min(r2), r1.max(r2), c1.min(c2), c1.max(c2));
        self.update_fmt(ra, ca, ra, cb, |f| { f.bold = true; f.fill = Some(0x1D6F42); f.color = Some(0xFFFFFF); });
        for r in ra + 1..=rb { let band = (r - ra) % 2 == 1; self.update_fmt(r, ca, r, cb, |f| { f.fill = if band { Some(0xE2EFDA) } else { None }; if f.color == Some(0xFFFFFF) { f.color = None; } }); }
    }
    /// Sets the width of column `c` to fit its widest cell; `measure(text, bold)` gives the text width in pixels. Returns the new width.
    pub fn autofit_col(&mut self, c: u32, measure: &dyn Fn(&str, bool) -> f32) -> f32 {
        let rows: Vec<u32> = self.cells.keys().filter(|k| k.1 == c).map(|k| k.0).collect(); let mut w = 0f32;
        for r in rows { if let Some(m) = self.merge_at(r, c) { if m.1 != m.3 { continue; } } w = w.max(measure(&self.display(r, c), self.fmt(r, c).bold)); }
        let w = (w + 16.).clamp(40., 600.); self.set_col_width(c, w); self.col_width(c)
    }
}
/// Korean number words (the NUMBERSTRING function): type 1 = Hanja (一千二百三十四), 2 = formal Hanja (壹阡貳百參拾肆), 3 = Hangul (천이백삼십사).
pub fn number_string(n: i64, ty: u8) -> Option<String> {
    if n < 0 || !(1..=3).contains(&ty) { return None; }
    if n == 0 { return Some(if ty == 3 { "영" } else { "零" }.into()); }
    let (dig, small, big): ([&str; 10], [&str; 4], [&str; 5]) = match ty {
        1 => (["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"], ["", "十", "百", "千"], ["", "萬", "億", "兆", "京"]),
        2 => (["零", "壹", "貳", "參", "肆", "伍", "陸", "漆", "捌", "玖"], ["", "拾", "百", "阡"], ["", "萬", "億", "兆", "京"]),
        _ => (["영", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"], ["", "십", "백", "천"], ["", "만", "억", "조", "경"]),
    };
    let mut groups: Vec<(usize, String)> = vec![]; let mut rest = n; let mut g = 0;
    while rest > 0 && g < 5 {
        let v = (rest % 10_000) as usize; rest /= 10_000;
        if v > 0 { let mut s = String::new(); for pos in (0..4).rev() { let d = v / 10usize.pow(pos as u32) % 10; if d == 0 { continue; } if !(ty == 3 && d == 1 && pos > 0) { s.push_str(dig[d]); } s.push_str(small[pos]); } if ty == 3 && v == 1 { s = "일".into(); } groups.push((g, s)); }
        g += 1;
    }
    if rest > 0 { return None; }
    Some(groups.iter().rev().map(|(g, s)| format!("{s}{}", big[*g])).collect())
}
#[cfg(test)]
mod tests { use super::*;
    fn sh(rows: &[&[&str]]) -> Sheet { let mut s = Sheet::default(); for (r, row) in rows.iter().enumerate() { for (c, v) in row.iter().enumerate() { s.set(r as u32, c as u32, v); } } s }
    #[test] fn insert_and_delete_update_formulas() {
        let mut s = sh(&[&["1"], &["2"], &["3"], &["=SUM(A1:A3)", "=A3*2", "=$A$2+A1"]]);
        s.insert_rows(1, 2); // two new rows before the old row 2
        assert_eq!((s.raw(0, 0), s.raw(1, 0), s.raw(3, 0), s.raw(4, 0)), ("1", "", "2", "3")); assert_eq!((s.raw(5, 0), s.raw(5, 1), s.raw(5, 2)), ("=SUM(A1:A5)", "=A5*2", "=$A$4+A1")); assert_eq!(s.display(5, 0), "6");
        s.delete_rows(3, 1); // removes the old "2"
        assert_eq!((s.raw(3, 0), s.raw(4, 0)), ("3", "=SUM(A1:A4)")); assert_eq!(s.raw(4, 1), "=A4*2"); assert_eq!(s.raw(4, 2), "=#REF!+A1");
        let mut t = sh(&[&["a", "b", "c"], &["=B1", "=C1", "=SUM(A1:C1)"]]); t.set_col_width(2, 200.); t.insert_cols(1, 1); assert_eq!((t.raw(0, 2), t.raw(1, 0), t.raw(1, 2), t.raw(1, 3), t.raw(1, 4)), ("b", "=C1", "=D1", "=SUM(A1:D1)", "")); assert_eq!(t.col_width(3), 200.); // the old column C (width 200) is now D
        t.delete_cols(0, 1); assert_eq!(t.raw(1, 2), "=SUM(A1:C1)", "a range loses the deleted column"); assert_eq!(t.raw(1, 1), "=C1"); let mut u = sh(&[&["x", "=A1+B1"]]); u.delete_cols(0, 1); assert_eq!(u.raw(0, 0), "=#REF!+A1", "a reference to the deleted column");
    }
    #[test] fn edits_move_merges_formats_notes_and_freeze() {
        let mut s = sh(&[&["h", "", ""], &["a", "b", "c"], &["d", "e", "f"]]); s.merge(0, 0, 0, 2); s.update_fmt(1, 0, 1, 0, |f| f.bold = true); s.set_note(2, 1, "note"); s.freeze = (1, 0); s.hidden.insert(2);
        s.insert_rows(0, 1); assert_eq!(s.merges(), &[(1, 0, 1, 2)]); assert!(s.fmt(2, 0).bold && s.note(3, 1) == Some("note") && s.freeze == (2, 0) && s.hidden.contains(&3));
        s.delete_rows(1, 1); assert!(s.merges().is_empty(), "the merged row is gone"); assert_eq!(s.freeze, (1, 0));
    }
    #[test] fn merge_unmerge() {
        let mut s = sh(&[&["a", "b"], &["c", "d"]]); assert!(!s.merge(0, 0, 0, 0)); assert!(s.merge(0, 0, 1, 1)); assert_eq!((s.raw(0, 0), s.raw(0, 1), s.raw(1, 1)), ("a", "", "")); assert_eq!(s.merge_at(1, 1), Some((0, 0, 1, 1)));
        assert!(s.merge(1, 1, 2, 2)); assert_eq!(s.merges(), &[(1, 1, 2, 2)], "overlapping merge replaces the old one"); assert!(s.unmerge(2, 2) && s.merges().is_empty() && !s.unmerge(0, 0));
    }
    #[test] fn multi_key_sort_and_duplicates() {
        let mut s = sh(&[&["b", "2"], &["a", "9"], &["b", "1"], &["a", "3"]]); s.sort_multi(0, 0, 3, 1, &[(0, true), (1, false)]);
        assert_eq!((0..4).map(|r| format!("{}{}", s.raw(r, 0), s.raw(r, 1))).collect::<Vec<_>>(), ["a9", "a3", "b2", "b1"]);
        let mut d = sh(&[&["Name", "Qty"], &["Pen", "1"], &["pen", "1"], &["Ink", "2"], &["Pen", "5"]]); d.update_fmt(3, 0, 3, 0, |f| f.bold = true);
        assert_eq!(d.remove_duplicates(0, 0, 4, 1, &[], true), 1); assert_eq!((d.raw(2, 0), d.raw(3, 0), d.raw(4, 0), d.raw(4, 1)), ("Ink", "Pen", "", "")); assert!(d.fmt(2, 0).bold);
        let mut e = sh(&[&["Name", "Qty"], &["Pen", "1"], &["pen", "2"], &["Ink", "3"]]); assert_eq!(e.remove_duplicates(0, 0, 3, 1, &[0], true), 1); assert_eq!(e.raw(2, 0), "Ink"); assert_eq!(e.remove_duplicates(0, 0, 3, 1, &[0], true), 0);
    }
    #[test] fn moved_rows_keep_their_formulas_relative() {
        let mut s = sh(&[&["b", "2", "=B1*10"], &["a", "9", "=B2*10"], &["c", "5", "=B3*10"]]); s.sort_multi(0, 0, 2, 2, &[(0, true)]);
        assert_eq!((s.raw(0, 2), s.raw(1, 2), s.raw(2, 2)), ("=B1*10", "=B2*10", "=B3*10")); assert_eq!((s.display(0, 2), s.display(1, 2), s.display(2, 2)), ("90".to_string(), "20".to_string(), "50".to_string()));
        let mut d = sh(&[&["x", "1", "=B1+1"], &["x", "1", "=B2+1"], &["y", "7", "=B3+1"]]); assert_eq!(d.remove_duplicates(0, 0, 2, 2, &[0], false), 1); assert_eq!((d.raw(1, 2), d.display(1, 2)), ("=B2+1", "8".to_string()));
        let mut e = sh(&[&["m", ""], &["a", "1"]]); e.merge(0, 0, 0, 1); assert!(e.has_merge_in(0, 0, 1, 1) && !e.has_merge_in(1, 0, 1, 1));
    }
    #[test] fn text_to_columns_splits() {
        let mut s = sh(&[&["a;b;\"c;d\"", "keep"], &["x", ""], &["1;;2", ""], &["=A1", ""]]); assert_eq!(s.text_to_columns(0, 0, 3, ";", false), 2);
        assert_eq!((s.raw(0, 0), s.raw(0, 1), s.raw(0, 2), s.raw(2, 0), s.raw(2, 1), s.raw(2, 2), s.raw(1, 0)), ("a", "b", "c;d", "1", "", "2", "x"));
        let mut t = sh(&[&["a  b   c"]]); t.text_to_columns(0, 0, 0, " ", true); assert_eq!((t.raw(0, 1), t.raw(0, 2)), ("b", "c"));
    }
    #[test] fn goal_seek_solves() {
        let mut s = sh(&[&["10", "=A1*3+4", "=A1*A1"]]);
        assert!((s.goal_seek((0, 1), 100., (0, 0)).unwrap() - 32.).abs() < 1e-6); assert_eq!(s.raw(0, 0), "32");
        let x = s.goal_seek((0, 2), 2., (0, 0)).unwrap(); assert!((x * x - 2.).abs() < 1e-6, "{x}");
        let mut t = sh(&[&["1", "=A1*0+5"]]); assert!(t.goal_seek((0, 1), 9., (0, 0)).is_err()); assert_eq!(t.raw(0, 0), "1", "unchanged on failure"); assert!(t.goal_seek((0, 0), 9., (0, 0)).is_err());
    }
    #[test] fn table_style_and_autofit() {
        let mut s = sh(&[&["H1", "H2"], &["a", "b"], &["c", "d"], &["e", "f"]]); s.format_as_table(0, 0, 3, 1);
        assert!(s.fmt(0, 0).bold && s.fmt(0, 0).fill == Some(0x1D6F42) && s.fmt(0, 0).color == Some(0xFFFFFF)); assert_eq!((s.fmt(1, 0).fill, s.fmt(2, 0).fill, s.fmt(3, 1).fill), (Some(0xE2EFDA), None, Some(0xE2EFDA)));
        let mut t = sh(&[&["short"], &["a much longer text value"]]); let w = t.autofit_col(0, &|s, _| s.chars().count() as f32 * 7.); assert!((w - (24. * 7. + 16.)).abs() < 1., "{w}"); assert_eq!(t.col_width(0), w);
    }
    #[test] fn korean_number_words() {
        assert_eq!(number_string(1234, 3).unwrap(), "천이백삼십사"); assert_eq!(number_string(10, 3).unwrap(), "십"); assert_eq!(number_string(10_000, 3).unwrap(), "일만"); assert_eq!(number_string(11_000, 3).unwrap(), "일만천"); assert_eq!(number_string(123_456_789, 3).unwrap(), "일억이천삼백사십오만육천칠백팔십구");
        assert_eq!(number_string(1234, 1).unwrap(), "一千二百三十四"); assert_eq!(number_string(1234, 2).unwrap(), "壹阡貳百參拾肆"); assert_eq!(number_string(0, 3).unwrap(), "영"); assert!(number_string(-1, 3).is_none() && number_string(5, 4).is_none());
        let mut s = Sheet::default(); s.set(0, 0, "=NUMBERSTRING(1234,3)"); s.set(0, 1, "=NUMBERSTRING(\"x\",3)"); assert_eq!((s.display(0, 0), s.display(0, 1)), ("천이백삼십사".to_string(), "#VALUE!".to_string()));
    }
    #[test] fn merges_survive_every_format() {
        let mut s = sh(&[&["head", "", "x"], &["a", "b", "c"], &["d", "e", "f"]]); s.merge(0, 0, 0, 1); s.merge(1, 2, 2, 2); let wb = Workbook { sheets: vec![("S".into(), s)] };
        for ext in ["omc", "xlsx", "xls", "ods"] { let (b, _) = crate::open::save(ext, &wb).unwrap(); let back = crate::open::load(ext, &b).unwrap(); let mut m = back.sheets[0].1.merges().to_vec(); m.sort(); assert_eq!(m, [(0, 0, 0, 1), (1, 2, 2, 2)], "{ext}"); assert_eq!(back.sheets[0].1.raw(0, 0), "head", "{ext}"); }
        let (_, w) = crate::open::save("xls", &Workbook { sheets: vec![("S".into(), { let mut t = Sheet::default(); t.set_note(0, 0, "n"); t })] }).unwrap(); assert!(w.iter().any(|x| x.contains("notes")), "{w:?}");
    }
    #[test] fn won_format_and_notes_persist() {
        let mut s = sh(&[&["1234567.6", "-1500"]]); s.update_fmt(0, 0, 0, 1, |f| f.num = NumFmt::Won); assert_eq!((s.display(0, 0), s.display(0, 1)), ("₩1,234,568".to_string(), "-₩1,500".to_string()));
        s.set_note(0, 1, "line one\nback\\slash, comma"); s.merge(1, 0, 2, 1); let back = Workbook::from_omc(&Workbook { sheets: vec![("S".into(), s)] }.to_omc()).unwrap(); let b = &back.sheets[0].1;
        assert_eq!(b.note(0, 1), Some("line one\nback\\slash, comma")); assert_eq!(b.merges(), &[(1, 0, 2, 1)]); assert_eq!(b.fmt(0, 0).num, NumFmt::Won);
    }
}
