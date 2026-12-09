// SPDX-License-Identifier: GPL-3.0-only
//! Data tools of build 202650a: data validation, named ranges, AutoFilter, pivot summary (grouped sums / counts / averages written as live formulas),
//! fill series and transposing clipboard text.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VKind { /** comma separated list in p1 */ List, /** whole number between p1 and p2 */ Whole, /** number between p1 and p2 */ Decimal, /** text length between p1 and p2 */ TextLen }
impl VKind { pub fn code(self) -> u8 { self as u8 } pub fn from_code(c: u8) -> VKind { [VKind::List, VKind::Whole, VKind::Decimal, VKind::TextLen].get(c as usize).copied().unwrap_or(VKind::List) } }
/// A validation rule for a range; an empty p1 / p2 of the numeric kinds means "no lower / upper bound".
#[derive(Clone, Debug, PartialEq)]
pub struct Validation { pub range: (u32, u32, u32, u32), pub kind: VKind, pub p1: String, pub p2: String }

/// AutoFilter on a range whose first row holds the headings; `hidden` are the rows currently hidden by the criteria.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AutoFilter { pub range: (u32, u32, u32, u32), pub crit: BTreeMap<u32, String>, pub hidden: BTreeSet<u32> }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Agg { Sum, Count, Average }
impl Agg { pub fn label(self) -> &'static str { match self { Agg::Sum => "Sum", Agg::Count => "Count", Agg::Average => "Average" } } }

pub fn in_range(r: (u32, u32, u32, u32), row: u32, col: u32) -> bool { row >= r.0.min(r.2) && row <= r.0.max(r.2) && col >= r.1.min(r.3) && col <= r.1.max(r.3) }
fn addr(r: u32, c: u32) -> String { format!("{}{}", col_name(c), r + 1) }
fn abs_col(r1: u32, r2: u32, c: u32) -> String { format!("${}${}:${}${}", col_name(c), r1 + 1, col_name(c), r2 + 1) }
fn cmp_values(a: &Value, b: &Value) -> std::cmp::Ordering {
    match (a, b) { (Value::Num(x), Value::Num(y)) => x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal), (Value::Num(_), _) => std::cmp::Ordering::Less, (_, Value::Num(_)) => std::cmp::Ordering::Greater, _ => a.show().to_lowercase().cmp(&b.show().to_lowercase()) }
}

/// Swap rows and columns of tab-separated text (rows end with a newline).
pub fn transpose_tsv(s: &str) -> String {
    let norm = s.replace("\r\n", "\n"); let rows: Vec<Vec<&str>> = norm.trim_end_matches('\n').split('\n').map(|l| l.split('\t').collect()).collect();
    let w = rows.iter().map(|r| r.len()).max().unwrap_or(0); let mut o = String::new();
    for c in 0..w { for (i, r) in rows.iter().enumerate() { if i > 0 { o.push('\t'); } o.push_str(r.get(c).copied().unwrap_or("")); } o.push('\n'); }
    o
}

const CYCLES: &[&[&str]] = &[&["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"], &["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"],
    &["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"], &["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"], &["월", "화", "수", "목", "금", "토", "일"], &["월요일", "화요일", "수요일", "목요일", "금요일", "토요일", "일요일"],
    &["1월", "2월", "3월", "4월", "5월", "6월", "7월", "8월", "9월", "10월", "11월", "12월"]];
fn cycle_pos(s: &str) -> Option<(usize, usize)> { CYCLES.iter().enumerate().find_map(|(i, c)| c.iter().position(|x| x.eq_ignore_ascii_case(s)).map(|p| (i, p))) }
/// "Item009" -> ("Item", 9, 3 digits)
fn split_number(s: &str) -> Option<(String, i64, usize)> { let d = s.chars().rev().take_while(|c| c.is_ascii_digit()).count(); if d == 0 || d > 15 { return None; } let cut = s.len() - d; Some((s[..cut].to_string(), s[cut..].parse().ok()?, if s[cut..].starts_with('0') { d } else { 0 })) }

impl Sheet {
    // ---------- data validation ----------
    pub fn validation_at(&self, r: u32, c: u32) -> Option<&Validation> { self.validations.iter().rev().find(|v| in_range(v.range, r, c)) }
    pub fn add_validation(&mut self, range: (u32, u32, u32, u32), kind: VKind, p1: &str, p2: &str) {
        self.validations.retain(|v| v.range != range); self.validations.push(Validation { range, kind, p1: p1.trim().to_string(), p2: p2.trim().to_string() });
    }
    pub fn clear_validation(&mut self, range: (u32, u32, u32, u32)) { self.validations.retain(|v| !(in_range(range, v.range.0, v.range.1) && in_range(range, v.range.2, v.range.3))); }
    /// Is `raw` allowed in (r, c)? Empty input and formulas are always accepted. The error text says what is expected.
    pub fn check_input(&self, r: u32, c: u32, raw: &str) -> Result<(), String> {
        if raw.is_empty() || raw.starts_with('=') { return Ok(()); } let Some(v) = self.validation_at(r, c) else { return Ok(()) };
        let bound = |s: &str| s.parse::<f64>().ok();
        let range_txt = |what: &str| match (bound(&v.p1), bound(&v.p2)) { (Some(a), Some(b)) => format!("{what} between {a} and {b}"), (Some(a), None) => format!("{what} of at least {a}"), (None, Some(b)) => format!("{what} of at most {b}"), _ => what.to_string() };
        let within = |x: f64| bound(&v.p1).map_or(true, |a| x >= a) && bound(&v.p2).map_or(true, |b| x <= b);
        match v.kind {
            VKind::List => { let items: Vec<&str> = v.p1.split(',').map(str::trim).filter(|x| !x.is_empty()).collect(); if items.iter().any(|i| i.eq_ignore_ascii_case(raw.trim())) { Ok(()) } else { Err(format!("Value must be one of: {}", items.join(", "))) } }
            VKind::Whole => match raw.trim().parse::<f64>() { Ok(x) if x.fract() == 0. && within(x) => Ok(()), _ => Err(format!("Enter a {}", range_txt("whole number"))) },
            VKind::Decimal => match raw.trim().parse::<f64>() { Ok(x) if within(x) => Ok(()), _ => Err(format!("Enter a {}", range_txt("number"))) },
            VKind::TextLen => if within(raw.chars().count() as f64) { Ok(()) } else { Err(format!("Text length must be {}", range_txt("a length").replace("a length ", ""))) },
        }
    }
    /// Cells that currently hold a value the rule of their cell does not allow (for "circle invalid data").
    pub fn invalid_cells(&self) -> Vec<(u32, u32)> { self.cells.iter().filter(|((r, c), v)| self.check_input(*r, *c, v).is_err()).map(|(k, _)| *k).collect() }

    // ---------- named ranges ----------
    pub fn valid_name(n: &str) -> bool {
        let mut cs = n.chars(); let first = cs.next(); n.len() <= 64 && matches!(first, Some(c) if c.is_alphabetic() || c == '_') && n.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
            && parse_ref(n).is_none() && !matches!(n.to_ascii_uppercase().as_str(), "TRUE" | "FALSE") && !{ let u = n.to_ascii_uppercase(); (u.starts_with('R') || u.starts_with('C')) && u.chars().skip(1).all(|c| c.is_ascii_digit()) } // R, C, R1, C2 are reserved like in Excel
    }
    pub fn define_name(&mut self, name: &str, range: (u32, u32, u32, u32)) -> Result<(), String> {
        if !Self::valid_name(name) { return Err(format!("\"{name}\" is not a valid name (letters, digits, _ and . ; must not look like a cell reference)")); }
        self.names.insert(name.to_uppercase(), (range.0.min(range.2), range.1.min(range.3), range.0.max(range.2), range.1.max(range.3))); Ok(())
    }
    pub fn delete_name(&mut self, name: &str) -> bool { self.names.remove(&name.to_uppercase()).is_some() }
    pub fn name_range(&self, name: &str) -> Option<(u32, u32, u32, u32)> { self.names.get(&name.to_uppercase()).copied() }
    /// The A1 text of a range ("B2:C9", or "B2" for one cell).
    pub fn range_text(r: (u32, u32, u32, u32)) -> String { if r.0 == r.2 && r.1 == r.3 { addr(r.0, r.1) } else { format!("{}:{}", addr(r.0, r.1), addr(r.2, r.3)) } }

    // ---------- AutoFilter ----------
    /// Turn the AutoFilter on for a range (first row = headings). An existing filter is cleared first.
    pub fn set_filter(&mut self, range: (u32, u32, u32, u32)) -> Result<(), String> {
        let r = (range.0.min(range.2), range.1.min(range.3), range.0.max(range.2), range.1.max(range.3)); if r.2 <= r.0 { return Err("Select a heading row and at least one data row".into()); }
        self.clear_filter(); self.filter = Some(AutoFilter { range: r, ..Default::default() }); Ok(())
    }
    /// Criterion of one column in `crit_match` syntax ("x", ">10", "<>y"); an empty text removes the criterion of that column.
    pub fn set_filter_criterion(&mut self, col: u32, crit: &str) -> Result<(), String> {
        let Some(f) = self.filter.as_mut() else { return Err("No AutoFilter on this sheet".into()) }; if col < f.range.1 || col > f.range.3 { return Err("Column is outside the filter range".into()); }
        if crit.trim().is_empty() { f.crit.remove(&col); } else { f.crit.insert(col, crit.trim().to_string()); } self.reapply_filter(); Ok(())
    }
    pub fn reapply_filter(&mut self) {
        let Some(f) = self.filter.clone() else { return }; self.hidden.retain(|r| !f.hidden.contains(r)); let mut hid = BTreeSet::new();
        for r in f.range.0 + 1..=f.range.2 { if f.crit.iter().any(|(c, k)| !crit_match(&self.eval(r, *c), &Value::Text(k.clone()))) { hid.insert(r); } }
        self.hidden.extend(hid.iter().copied()); if let Some(f) = self.filter.as_mut() { f.hidden = hid; }
    }
    /// Remove the AutoFilter and show the rows it hid.
    pub fn clear_filter(&mut self) { if let Some(f) = self.filter.take() { self.hidden.retain(|r| !f.hidden.contains(r)); } }
    /// Distinct shown values of a column of the filter range (the list a filter drop-down offers), in sheet order.
    pub fn filter_values(&self, col: u32) -> Vec<String> {
        let Some(f) = &self.filter else { return vec![] }; let mut seen = vec![]; for r in f.range.0 + 1..=f.range.2 { let v = self.eval(r, col).show(); if !seen.contains(&v) { seen.push(v); } } seen
    }
    pub fn filtered_row_count(&self) -> Option<(usize, usize)> { self.filter.as_ref().map(|f| ((f.range.2 - f.range.0) as usize - f.hidden.len(), (f.range.2 - f.range.0) as usize)) }

    // ---------- pivot summary ----------
    /// Summarise `src` (first row = headings) grouped by column `row_col` (and, for a cross table, by `col_col`) into `dest`, as live formulas
    /// (SUMIF / COUNTIF / AVERAGEIF or their ...IFS versions). Returns (rows, columns) written. The destination must not overlap the source.
    pub fn pivot(&mut self, src: (u32, u32, u32, u32), row_col: u32, col_col: Option<u32>, val_col: u32, agg: Agg, dest: (u32, u32)) -> Result<(u32, u32), String> {
        let (r1, c1, r2, c2) = (src.0.min(src.2), src.1.min(src.3), src.0.max(src.2), src.1.max(src.3)); if r2 <= r1 { return Err("Select a heading row and at least one data row".into()); }
        for c in [Some(row_col), col_col, Some(val_col)].into_iter().flatten() { if c < c1 || c > c2 { return Err("Pivot columns must be inside the selected range".into()); } }
        if row_col == val_col { return Err("Group column and value column must differ".into()); }
        let (n_r, n_c) = (r2 - r1 + 1, 0u32); let _ = (n_r, n_c);
        let keys = |c: u32| -> Vec<Value> { let mut v: Vec<Value> = vec![]; for r in r1 + 1..=r2 { let x = self.eval(r, c); if !matches!(&x, Value::Text(t) if t.is_empty()) && !v.iter().any(|y| y == &x) { v.push(x); } } v.sort_by(cmp_values); v };
        let (rk, ck) = (keys(row_col), col_col.map(keys)); let (d0, e0) = dest; let (vals, rcol) = (abs_col(r1 + 1, r2, val_col), abs_col(r1 + 1, r2, row_col));
        let cell = |a: Option<&str>, key: &str| -> String { // formula of one group; `key` is the reference to the group key cell
            let _ = a; match agg { Agg::Sum => format!("=SUMIF({rcol},{key},{vals})"), Agg::Count => format!("=COUNTIF({rcol},{key})"), Agg::Average => format!("=AVERAGEIF({rcol},{key},{vals})") } };
        let head = self.eval(r1, row_col).show(); let vhead = self.eval(r1, val_col).show();
        let mut lines = 0u32; let mut cols = 2u32;
        if let (Some(cc), Some(cks)) = (col_col, ck.as_ref()) {
            let ccol = abs_col(r1 + 1, r2, cc); self.set(d0, e0, &format!("{} of {}", agg.label(), vhead)); self.set(d0 + 1, e0, &head);
            for (j, k) in cks.iter().enumerate() { self.set_key(d0 + 1, e0 + 1 + j as u32, k); } cols = cks.len() as u32 + 2; self.set(d0 + 1, e0 + cols - 1, "Grand Total");
            let f2 = |s: &Sheet, rk_ref: &str, ck_ref: &str| -> String { let _ = s; match agg { Agg::Sum => format!("=SUMIFS({vals},{rcol},{rk_ref},{ccol},{ck_ref})"), Agg::Count => format!("=COUNTIFS({rcol},{rk_ref},{ccol},{ck_ref})"), Agg::Average => format!("=IFERROR(AVERAGEIFS({vals},{rcol},{rk_ref},{ccol},{ck_ref}),\"\")") } };
            for (i, k) in rk.iter().enumerate() { let row = d0 + 2 + i as u32; self.set_key(row, e0, k);
                for j in 0..cks.len() { let f = f2(self, &format!("${}{}", col_name(e0), row + 1), &format!("{}${}", col_name(e0 + 1 + j as u32), d0 + 2)); self.set(row, e0 + 1 + j as u32, &f); }
                let f = cell(None, &format!("${}{}", col_name(e0), row + 1)); self.set(row, e0 + cols - 1, &f); }
            let tr = d0 + 2 + rk.len() as u32; self.set(tr, e0, "Grand Total");
            for j in 0..cks.len() { let key = format!("{}${}", col_name(e0 + 1 + j as u32), d0 + 2); let f = match agg { Agg::Sum => format!("=SUMIF({ccol},{key},{vals})"), Agg::Count => format!("=COUNTIF({ccol},{key})"), Agg::Average => format!("=AVERAGEIF({ccol},{key},{vals})") }; self.set(tr, e0 + 1 + j as u32, &f); }
            self.set(tr, e0 + cols - 1, &match agg { Agg::Sum => format!("=SUM({vals})"), Agg::Count => format!("=COUNTA({rcol})"), Agg::Average => format!("=AVERAGE({vals})") }); lines = rk.len() as u32 + 3;
        } else {
            self.set(d0, e0, &head); self.set(d0, e0 + 1, &format!("{} of {}", agg.label(), vhead));
            for (i, k) in rk.iter().enumerate() { let row = d0 + 1 + i as u32; self.set_key(row, e0, k); let f = cell(None, &format!("${}{}", col_name(e0), row + 1)); self.set(row, e0 + 1, &f); }
            let tr = d0 + 1 + rk.len() as u32; self.set(tr, e0, "Grand Total"); self.set(tr, e0 + 1, &match agg { Agg::Sum => format!("=SUM({vals})"), Agg::Count => format!("=COUNTA({rcol})"), Agg::Average => format!("=AVERAGE({vals})") }); lines = rk.len() as u32 + 2;
        }
        for r in 0..lines.min(if col_col.is_some() { 2 } else { 1 }) { self.update_fmt(d0 + r, e0, d0 + r, e0 + cols - 1, |x| x.bold = true); } self.update_fmt(d0 + lines - 1, e0, d0 + lines - 1, e0 + cols - 1, |x| x.bold = true);
        Ok((lines, cols))
    }
    fn set_key(&mut self, r: u32, c: u32, v: &Value) { let t = v.show(); self.set(r, c, &if matches!(v, Value::Text(_)) && (t.starts_with('=') || t.parse::<f64>().is_ok()) { format!("'{t}") } else { t }); }

    // ---------- fill series ----------
    /// Extend a series over the range: numbers continue by the step of the first two cells (or 1), "Item1", months, weekdays (English and Korean) continue the pattern,
    /// formulas are copied with relative references; anything else is repeated. `vertical` fills downwards, otherwise to the right.
    pub fn fill_series_dir(&mut self, r1: u32, c1: u32, r2: u32, c2: u32, vertical: bool) {
        let (ra, rb, ca, cb) = (r1.min(r2), r1.max(r2), c1.min(c2), c1.max(c2));
        let lines: Vec<u32> = if vertical { (ca..=cb).collect() } else { (ra..=rb).collect() }; let len = if vertical { rb - ra + 1 } else { cb - ca + 1 };
        for l in lines {
            let at = |s: &Sheet, i: u32| -> String { let (r, c) = if vertical { (ra + i, l) } else { (l, ca + i) }; s.raw(r, c).to_string() };
            let (s0, s1) = (at(self, 0), at(self, 1)); if s0.is_empty() { continue; }
            let two = len >= 3 && !s1.is_empty(); let mut out: Vec<String> = vec![];
            if s0.starts_with('=') { for i in 1..len { let (dr, dc) = if vertical { (i as i32, 0) } else { (0, i as i32) }; out.push(shift_formula(&s0, dr, dc)); } }
            else if let Ok(a) = s0.trim().parse::<f64>() { let step = if two { s1.trim().parse::<f64>().map_or(1., |b| b - a) } else { 1. }; for i in 1..len { out.push(Value::Num(a + step * i as f64).show()); } }
            else if let Some((i0, p0)) = cycle_pos(&s0) { let step = if two { cycle_pos(&s1).filter(|(i, _)| *i == i0).map_or(1, |(_, p)| p as i64 - p0 as i64) } else { 1 }; let cy = CYCLES[i0];
                for i in 1..len { out.push(cy[(p0 as i64 + step * i as i64).rem_euclid(cy.len() as i64) as usize].to_string()); } }
            else if let Some((pre, n0, w)) = split_number(&s0) { let step = if two { split_number(&s1).filter(|x| x.0 == pre).map_or(1, |x| x.1 - n0) } else { 1 }; for i in 1..len { let n = n0 + step * i as i64; out.push(format!("{pre}{}", if w > 0 { format!("{n:0w$}") } else { n.to_string() })); } }
            else { for _ in 1..len { out.push(s0.clone()); } }
            let start = if two && !out.is_empty() { 2 } else { 1 }; // cells 0 and 1 are the seeds when two are given
            for (k, v) in out.into_iter().enumerate() { let i = k as u32 + 1; if i < start { continue; } let (r, c) = if vertical { (ra + i, l) } else { (l, ca + i) }; self.set(r, c, &v); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fill(rows: &[&[&str]]) -> Sheet { let mut s = Sheet::default(); for (r, row) in rows.iter().enumerate() { for (c, v) in row.iter().enumerate() { s.set(r as u32, c as u32, v); } } s }
    fn col(s: &Sheet, c: u32, n: u32) -> Vec<String> { (0..n).map(|r| s.raw(r, c).to_string()).collect() }
    #[test] fn validation_rules() {
        let mut s = Sheet::default(); s.add_validation((0, 0, 9, 0), VKind::List, "red, green ,blue", ""); s.add_validation((0, 1, 9, 1), VKind::Whole, "1", "10"); s.add_validation((0, 2, 9, 2), VKind::Decimal, "", "0.5"); s.add_validation((0, 3, 9, 3), VKind::TextLen, "", "3");
        assert!(s.check_input(2, 0, "GREEN").is_ok()); assert_eq!(s.check_input(2, 0, "pink").unwrap_err(), "Value must be one of: red, green, blue");
        assert!(s.check_input(0, 1, "10").is_ok() && s.check_input(0, 1, "11").is_err() && s.check_input(0, 1, "2.5").is_err() && s.check_input(0, 1, "abc").is_err());
        assert!(s.check_input(0, 2, "0.25").is_ok() && s.check_input(0, 2, "0.75").is_err()); assert!(s.check_input(0, 3, "abc").is_ok() && s.check_input(0, 3, "abcd").is_err());
        assert!(s.check_input(0, 1, "").is_ok() && s.check_input(0, 1, "=A1").is_ok() && s.check_input(20, 1, "99").is_ok(), "empty, formulas and cells outside the rule are accepted");
        s.set(1, 1, "50"); assert_eq!(s.invalid_cells(), vec![(1, 1)]); s.clear_validation((0, 1, 9, 1)); assert!(s.invalid_cells().is_empty());
    }
    #[test] fn named_ranges_in_formulas() {
        let mut s = fill(&[&["Price", "Qty"], &["2", "3"], &["4", "5"]]); assert!(s.define_name("qty_all", (1, 1, 2, 1)).is_ok() && s.define_name("Tax", (0, 3, 0, 3)).is_ok());
        for bad in ["A1", "1abc", "has space", "R1", "TRUE", ""] { assert!(s.define_name(bad, (0, 0, 0, 0)).is_err(), "{bad}"); }
        s.set(0, 3, "0.5"); s.set(5, 0, "=SUM(Qty_All)*Tax"); s.set(5, 1, "=Tax+1"); s.set(5, 2, "=VLOOKUP(4,A2:B3,2,0)+MAX(qty_all)"); s.set(5, 3, "=nope+1");
        assert_eq!(s.eval(5, 0), Value::Num(4.)); assert_eq!(s.eval(5, 1), Value::Num(1.5)); assert_eq!(s.eval(5, 2), Value::Num(10.)); assert_eq!(s.eval(5, 3), Value::Err("#NAME?")); assert_eq!(Sheet::range_text((1, 1, 2, 1)), "B2:B3");
    }
    #[test] fn autofilter_hides_and_restores() {
        let mut s = fill(&[&["name", "qty"], &["pen", "3"], &["ink", "8"], &["pad", "12"], &["pen", "20"]]); s.hidden.insert(0); // a manually hidden row stays hidden
        s.set_filter((0, 0, 4, 1)).unwrap(); s.set_filter_criterion(1, ">5").unwrap(); assert_eq!(s.hidden.iter().copied().collect::<Vec<_>>(), vec![0, 1]); assert_eq!(s.filtered_row_count(), Some((3, 4)));
        s.set_filter_criterion(0, "pen").unwrap(); assert_eq!(s.hidden.iter().copied().collect::<Vec<_>>(), vec![0, 1, 2, 3]); assert_eq!(s.filter_values(0), vec!["pen", "ink", "pad"]);
        s.set_filter_criterion(1, "").unwrap(); assert_eq!(s.hidden.iter().copied().collect::<Vec<_>>(), vec![0, 2, 3]); s.clear_filter(); assert_eq!(s.hidden.iter().copied().collect::<Vec<_>>(), vec![0]);
        assert!(s.set_filter_criterion(0, "x").is_err() && s.set_filter((0, 0, 0, 1)).is_err());
    }
    #[test] fn pivot_tables() {
        let mut s = fill(&[&["region", "item", "amount"], &["east", "pen", "10"], &["west", "ink", "5"], &["east", "ink", "7"], &["east", "pen", "3"], &["west", "pen", "8"]]);
        assert_eq!(s.pivot((0, 0, 5, 2), 0, None, 2, Agg::Sum, (0, 5)).unwrap(), (4, 2)); assert_eq!(s.eval(0, 6).show(), "Sum of amount");
        assert_eq!((s.eval(1, 5).show(), s.eval(1, 6).show(), s.eval(2, 5).show(), s.eval(2, 6).show(), s.eval(3, 5).show(), s.eval(3, 6).show()), ("east".into(), "20".into(), "west".into(), "13".into(), "Grand Total".into(), "33".into()));
        s.pivot((0, 0, 5, 2), 0, None, 2, Agg::Average, (10, 5)).unwrap(); assert_eq!(s.eval(11, 6).show(), "6.666666666666667"); s.pivot((0, 0, 5, 2), 0, None, 2, Agg::Count, (20, 5)).unwrap(); assert_eq!(s.eval(21, 6).show(), "3");
        let (r, c) = s.pivot((0, 0, 5, 2), 0, Some(1), 2, Agg::Sum, (0, 10)).unwrap(); assert_eq!((r, c), (5, 4));
        // header row: item, ink, pen, Grand Total ; east: ink 7, pen 13 ; west: ink 5, pen 8
        let row = |r: u32| (10..14).map(|c| s.eval(r, c).show()).collect::<Vec<_>>(); assert_eq!(row(1), vec!["region", "ink", "pen", "Grand Total"]); assert_eq!(row(2), vec!["east", "7", "13", "20"]); assert_eq!(row(3), vec!["west", "5", "8", "13"]); assert_eq!(row(4), vec!["Grand Total", "12", "21", "33"]);
        assert!(s.pivot((0, 0, 5, 2), 0, None, 0, Agg::Sum, (0, 20)).is_err() && s.pivot((0, 0, 5, 2), 0, None, 9, Agg::Sum, (0, 20)).is_err());
    }
    #[test] fn series_fill() {
        let mut s = fill(&[&["1"], &["3"], &[""], &[""]]); s.fill_series_dir(0, 0, 3, 0, true); assert_eq!(col(&s, 0, 4), vec!["1", "3", "5", "7"]);
        let mut s = fill(&[&["Item009"], &[""], &[""]]); s.fill_series_dir(0, 0, 2, 0, true); assert_eq!(col(&s, 0, 3), vec!["Item009", "Item010", "Item011"]);
        let mut s = fill(&[&["Nov"], &[""], &[""]]); s.fill_series_dir(0, 0, 2, 0, true); assert_eq!(col(&s, 0, 3), vec!["Nov", "Dec", "Jan"]);
        let mut s = fill(&[&["월", "7"], &["수"], &[""]]); s.fill_series_dir(0, 0, 2, 0, true); assert_eq!(col(&s, 0, 3), vec!["월", "수", "금"]);
        let mut s = fill(&[&["5", "", "", ""]]); s.fill_series_dir(0, 0, 0, 3, false); assert_eq!((0..4).map(|c| s.raw(0, c).to_string()).collect::<Vec<_>>(), vec!["5", "6", "7", "8"]);
        let mut s = fill(&[&["=B1*2"], &[""], &[""]]); s.set(0, 1, "4"); s.set(1, 1, "5"); s.set(2, 1, "6"); s.fill_series_dir(0, 0, 2, 0, true); assert_eq!(col(&s, 0, 3), vec!["=B1*2", "=B2*2", "=B3*2"]); assert_eq!(s.eval(2, 0), Value::Num(12.));
        let mut s = fill(&[&["x"], &[""], &[""]]); s.fill_series_dir(0, 0, 2, 0, true); assert_eq!(col(&s, 0, 3), vec!["x", "x", "x"]);
    }
    fn rich() -> Sheet { let mut s = fill(&[&["name", "qty"], &["pen", "3"], &["ink", "8"], &["pad", "12"]]); s.define_name("Qty", (1, 1, 3, 1)).unwrap(); s.add_validation((1, 1, 3, 1), VKind::Whole, "1", "100"); s.add_validation((1, 0, 3, 0), VKind::List, "pen,ink,pad", "");
        s.set_filter((0, 0, 3, 1)).unwrap(); s.set_filter_criterion(1, ">5").unwrap(); s }
    #[test] fn omc_round_trip() { let s = rich(); let b = Sheet::from_omc(&s.to_omc()).unwrap(); assert_eq!(b.names, s.names); assert_eq!(b.validations, s.validations); assert_eq!(b.filter, s.filter); assert_eq!(b.hidden, s.hidden); }
    #[test] fn row_and_column_edits_move_everything() {
        let mut s = rich(); s.insert_rows(0, 2); assert_eq!(s.name_range("qty"), Some((3, 1, 5, 1))); assert_eq!(s.filter.as_ref().unwrap().range, (2, 0, 5, 1)); assert!(s.validation_at(4, 1).is_some() && s.validation_at(1, 1).is_none());
        assert_eq!(s.hidden.iter().copied().collect::<Vec<_>>(), vec![1 + 2], "the row hidden by the filter moved with the data"); // pen (qty 3) is hidden
        s.insert_cols(0, 1); assert_eq!(s.name_range("qty"), Some((3, 2, 5, 2))); assert_eq!(s.filter.as_ref().unwrap().crit.keys().copied().collect::<Vec<_>>(), vec![2]);
        s.delete_rows(3, 3); assert!(s.name_range("qty").is_none(), "a name whose rows are all deleted goes away");
    }
    #[test] fn transpose() { assert_eq!(transpose_tsv("a\tb\tc\n1\t2\t3\n"), "a\t1\nb\t2\nc\t3\n"); assert_eq!(transpose_tsv("a\tb\n1\n"), "a\t1\nb\t\n"); }
}
