// SPDX-License-Identifier: GPL-3.0-only
//! OpenDocument spreadsheets (.ods). Read and write: sheets, text, numbers, percentages, currency, dates, booleans,
//! formulas (converted between OpenFormula and OmniCel syntax), bold / alignment / colours, column widths,
//! hidden rows and frozen panes. Not kept: charts, merged cells, conditional formats, images, cross-sheet references.
use crate::{civil_from_days, CellFmt, NumFmt, Sheet, Value, Workbook};
use omni_common::xml::{self, attr, esc, Ev};
use omni_common::zipio;
use std::collections::HashMap;

const MAX_COLS: u32 = 1024;
const MAX_REPEAT: u32 = 1000;
const MAX_CELLS: usize = 4_000_000;
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 { let y = y - (m <= 2) as i64; let era = y.div_euclid(400); let yoe = y.rem_euclid(400); let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as i64 + 2) / 5 + d as i64 - 1; let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy; era * 146097 + doe - 719468 }
fn serial_text(n: f64) -> String { if n.fract() == 0.0 && n.abs() < 1e15 { format!("{}", n as i64) } else { format!("{n}") } }
fn iso_to_serial(s: &str) -> Option<f64> {
    let (date, time) = s.split_once('T').map_or((s, None), |(a, b)| (a, Some(b))); let mut it = date.splitn(3, '-'); let (y, m, d): (i64, u32, u32) = (it.next()?.parse().ok()?, it.next()?.parse().ok()?, it.next()?.parse().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; } let mut v = (days_from_civil(y, m, d) + 25569) as f64;
    if let Some(t) = time { let p: Vec<f64> = t.split(':').filter_map(|x| x.trim_end_matches('Z').parse().ok()).collect(); if p.len() >= 2 { v += (p[0] * 3600. + p[1] * 60. + p.get(2).copied().unwrap_or(0.)) / 86400.; } } Some(v)
}
fn duration_fraction(s: &str) -> Option<f64> { // PT12H30M15S
    let t = s.strip_prefix("PT")?; let (mut v, mut n) = (0.0, String::new()); for c in t.chars() { match c { 'H' => { v += n.parse::<f64>().ok()? * 3600.; n.clear(); } 'M' => { v += n.parse::<f64>().ok()? * 60.; n.clear(); } 'S' => { v += n.parse::<f64>().ok()?; n.clear(); } c => n.push(c) } } Some(v / 86400.)
}
fn length_px(s: &str) -> Option<f32> { let t = s.trim(); let (n, u) = t.split_at(t.find(|c: char| c.is_alphabetic()).unwrap_or(t.len())); let v: f32 = n.trim().parse().ok()?; Some(match u { "cm" => v * 37.795, "mm" => v * 3.7795, "in" => v * 96., "pt" => v * 4. / 3., "px" => v, _ => return None }) }
fn color_of(s: &str) -> Option<u32> { s.strip_prefix('#').and_then(|h| u32::from_str_radix(h, 16).ok()).filter(|_| s.len() == 7) }

// ---- formulas ----
/// OpenFormula ("of:=SUM([.B2:.B3];1)") -> OmniCel ("=SUM(B2:B3,1)"); None when it uses something we cannot express (other sheets, external links).
fn formula_in(f: &str) -> Option<String> {
    let f = f.split_once(':').filter(|(p, _)| ["of", "oooc", "msoxl"].contains(p)).map_or(f, |x| x.1); let f = f.strip_prefix('=')?; let mut out = String::from("="); let (mut in_str, mut in_ref) = (false, false); let mut last: Option<char> = None; // last character of the reference seen so far
    for c in f.chars() {
        if in_str { out.push(c); if c == '"' { in_str = false; } continue; }
        match c {
            '"' => { in_str = true; out.push(c); }
            '[' => { in_ref = true; last = None; } ']' => in_ref = false,
            '$' if in_ref => {}
            // a dot may only start a cell (".A1"); "Sheet2.A1" names another sheet, which OmniCel formulas cannot express
            '.' if in_ref => { if !matches!(last, None | Some(':')) { return None; } }
            ';' => out.push(','), '#' | '\'' if in_ref => return None,
            c => { if in_ref { if !(c.is_ascii_alphanumeric() || c == ':') { return None; } last = Some(c); } out.push(c) }
        }
    }
    if in_str || in_ref || out.contains('!') { None } else { Some(out) }
}
/// OmniCel formula -> OpenFormula text (without the "of:" prefix).
fn formula_out(f: &str) -> String {
    let ch: Vec<char> = f.chars().collect(); let mut out = String::new(); let mut i = 0; let mut in_str = false;
    let is_ref = |i: usize| -> Option<usize> { // cell reference starting at i: letters then digits, not part of a longer word, not a function call
        if i > 0 && (ch[i - 1].is_alphanumeric() || ch[i - 1] == '_' || ch[i - 1] == '.') { return None; } let mut j = i; while ch.get(j) == Some(&'$') { j += 1; } let l = j; while ch.get(j).map_or(false, |c| c.is_ascii_alphabetic()) { j += 1; } if j == l || j - l > 3 { return None; }
        if ch.get(j) == Some(&'$') { j += 1; } let d = j; while ch.get(j).map_or(false, |c| c.is_ascii_digit()) { j += 1; } if j == d || ch.get(j).map_or(false, |c| c.is_alphanumeric() || *c == '(' || *c == '_') { return None; } Some(j) };
    while i < ch.len() {
        let c = ch[i]; if in_str { out.push(c); if c == '"' { in_str = false; } i += 1; continue; }
        if c == '"' { in_str = true; out.push(c); i += 1; continue; }
        if c == ',' { out.push(';'); i += 1; continue; }
        if let Some(j) = is_ref(i) { let a: String = ch[i..j].iter().collect(); out.push_str(&format!("[.{a}")); i = j; if ch.get(i) == Some(&':') { if let Some(k) = is_ref(i + 1) { let b: String = ch[i + 1..k].iter().collect(); out.push_str(&format!(":.{b}")); i = k; } } out.push(']'); continue; }
        out.push(c); i += 1;
    }
    out
}

// ---- reader ----
#[derive(Clone, Default)]
struct CStyle { bold: bool, align: u8, color: Option<u32>, fill: Option<u32> }
/// Opens an .ods file.
pub fn read(d: &[u8]) -> Result<Workbook, String> {
    let x = zipio::read(d, "content.xml")?.ok_or("ODS: no content.xml (not an OpenDocument file)")?; let x = String::from_utf8_lossy(&x);
    if let Some(m) = zipio::read(d, "mimetype")? { if !String::from_utf8_lossy(&m).contains("spreadsheet") { return Err("ODS: this OpenDocument file is not a spreadsheet".into()); } }
    let (mut col_px, mut cstyles): (HashMap<String, f32>, HashMap<String, CStyle>) = (HashMap::new(), HashMap::new()); let (mut cur_style, mut cur_fam) = (String::new(), String::new());
    let mut sheets: Vec<(String, Sheet)> = vec![]; let mut sh: Option<Sheet> = None; let mut name = String::new(); let (mut row, mut col) = (0u32, 0u32);
    let (mut row_rep, mut row_hidden, mut col_ix, mut cells) = (1u32, false, 0u32, 0usize);
    struct Cell { cspan: u32, rspan: u32, currency: String, vt: String, val: String, formula: String, style: String, rep: u32, text: String, paras: u32, other: String } let mut cell: Option<Cell> = None; let mut in_p = false; let (mut in_annot, mut annot) = (false, String::new()); let mut row_notes: Vec<(u32, String)> = vec![]; let mut row_merges: Vec<(u32, u32, u32, u32)> = vec![]; let mut row_cells: Vec<(u32, String, CellFmt, String)> = vec![]; // (col, raw, fmt, cached text for formulas)
    for ev in xml::parse(&x) { match ev {
        Ev::Start(n, a) => match n.as_str() {
            "style" => { cur_style = attr(&a, "name").unwrap_or("").to_string(); cur_fam = attr(&a, "family").unwrap_or("").to_string(); }
            "table-column-properties" => if let Some(w) = attr(&a, "column-width").and_then(length_px) { col_px.insert(cur_style.clone(), w); },
            "text-properties" if cur_fam == "table-cell" => { let e = cstyles.entry(cur_style.clone()).or_default(); if attr(&a, "font-weight") == Some("bold") { e.bold = true; } if let Some(c) = attr(&a, "color").and_then(color_of) { e.color = Some(c); } }
            "paragraph-properties" if cur_fam == "table-cell" => { let al = match attr(&a, "text-align") { Some("start") | Some("left") => 1, Some("center") => 2, Some("end") | Some("right") => 3, _ => 0 }; if al != 0 { cstyles.entry(cur_style.clone()).or_default().align = al; } }
            "table-cell-properties" if cur_fam == "table-cell" => if let Some(c) = attr(&a, "background-color").and_then(color_of) { cstyles.entry(cur_style.clone()).or_default().fill = Some(c); },
            "table" => { name = attr(&a, "name").unwrap_or("Sheet").to_string(); sh = Some(Sheet::default()); row = 0; col_ix = 0; cells = 0; }
            "table-column" if sh.is_some() => { let rep = attr(&a, "number-columns-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).min(MAX_COLS); if let (Some(s), Some(w)) = (sh.as_mut(), attr(&a, "style-name").and_then(|n| col_px.get(n))) { for c in col_ix..(col_ix + rep).min(MAX_COLS) { s.set_col_width(c, *w); } } col_ix = (col_ix + rep).min(MAX_COLS); }
            "table-row" if sh.is_some() => { row_rep = attr(&a, "number-rows-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1); row_hidden = matches!(attr(&a, "visibility"), Some("collapse") | Some("filter")); col = 0; row_cells.clear(); row_notes.clear(); row_merges.clear(); }
            "table-cell" | "covered-table-cell" if sh.is_some() => { cell = Some(Cell { cspan: attr(&a, "number-columns-spanned").and_then(|v| v.parse().ok()).unwrap_or(1), rspan: attr(&a, "number-rows-spanned").and_then(|v| v.parse().ok()).unwrap_or(1), currency: attr(&a, "currency").unwrap_or("").to_string(), vt: attr(&a, "value-type").unwrap_or("").to_string(), val: attr(&a, "value").or_else(|| attr(&a, "date-value")).or_else(|| attr(&a, "time-value")).or_else(|| attr(&a, "boolean-value")).or_else(|| attr(&a, "string-value")).unwrap_or("").to_string(), formula: attr(&a, "formula").unwrap_or("").to_string(), style: attr(&a, "style-name").unwrap_or("").to_string(), rep: attr(&a, "number-columns-repeated").and_then(|v| v.parse::<u32>().ok()).unwrap_or(1).max(1), text: String::new(), paras: 0, other: attr(&a, "string-value").unwrap_or("").to_string() }); }
            "annotation" if cell.is_some() => { in_annot = true; annot.clear(); }
            "p" if cell.is_some() && in_annot => { in_p = true; if !annot.is_empty() { annot.push('\n'); } }
            "p" if cell.is_some() => { in_p = true; if let Some(c) = cell.as_mut() { if c.paras > 0 { c.text.push('\n'); } c.paras += 1; } }
            _ => {} },
        Ev::Text(t) if in_p => if in_annot { annot.push_str(&t); } else if let Some(c) = cell.as_mut() { c.text.push_str(&t); },
        Ev::End(n) => match n.as_str() {
            "p" => in_p = false,
            "annotation" => in_annot = false,
            "table-cell" | "covered-table-cell" => if let Some(c) = cell.take() {
                let st = cstyles.get(&c.style).cloned().unwrap_or_default(); let mut f = CellFmt { bold: st.bold, align: st.align, color: st.color, fill: st.fill, ..Default::default() };
                let (raw, cached): (String, String) = match c.vt.as_str() {
                    "float" | "percentage" | "currency" => { f.num = match c.vt.as_str() { "percentage" => NumFmt::Percent, "currency" if c.currency == "KRW" => NumFmt::Won, "currency" => NumFmt::Currency, _ => NumFmt::General }; let v = c.val.parse::<f64>().ok().map(serial_text).unwrap_or_else(|| c.text.clone()); (v.clone(), v) }
                    "date" => { f.num = NumFmt::Date; let v = iso_to_serial(&c.val).map(serial_text).unwrap_or_else(|| c.text.clone()); (v.clone(), v) }
                    "time" => { let v = duration_fraction(&c.val).map(serial_text).unwrap_or_else(|| c.text.clone()); (v.clone(), v) }
                    "boolean" => { let v = if c.val == "true" { "TRUE" } else { "FALSE" }.to_string(); (v.clone(), v) }
                    "string" => { let v = if c.text.is_empty() { c.other.clone() } else { c.text.clone() }; (v.clone(), v) }
                    _ => (c.text.clone(), c.text.clone()),
                };
                if !annot.trim().is_empty() { row_notes.push((col, std::mem::take(&mut annot))); } else { annot.clear(); }
                if c.cspan > 1 || c.rspan > 1 { row_merges.push((col, c.cspan.max(1), c.rspan.max(1), 0)); }
                let formula = if c.formula.is_empty() { None } else { formula_in(&c.formula) };
                if !raw.is_empty() || formula.is_some() { for k in 0..c.rep.min(MAX_REPEAT) { if col + k < MAX_COLS && cells < MAX_CELLS { cells += 1; row_cells.push((col + k, formula.clone().unwrap_or_else(|| raw.clone()), f, if formula.is_some() { cached.clone() } else { String::new() })); } } }
                col = (col + c.rep).min(MAX_COLS + MAX_REPEAT);
            },
            "table-row" => if let Some(s) = sh.as_mut() {
                for k in 0..row_rep.min(if row_cells.is_empty() && !row_hidden { 1 } else { MAX_REPEAT }) { let r = row + k; if r >= 1_048_576 { break; }
                    for (c, raw, f, cached) in &row_cells { s.set(r, *c, raw); if *f != CellFmt::default() { let f = *f; s.update_fmt(r, *c, r, *c, move |x| *x = f); }
                        if raw.starts_with('=') && !cached.is_empty() && matches!(s.eval(r, *c), Value::Err(_)) { s.set(r, *c, cached); } } // a function we do not know: keep the saved result
                    if row_hidden { s.hidden.insert(r); } }
                for (c, t) in &row_notes { s.set_note(row, *c, t); }
                { let mut m = s.merges().to_vec(); for (c, cs, rs, _) in &row_merges { m.push((row, *c, row + rs - 1, c + cs - 1)); } s.set_merges(m); }
                row = row.saturating_add(row_rep); row_cells.clear();
            },
            "table" => if let Some(s) = sh.take() { sheets.push((std::mem::take(&mut name), s)); },
            _ => {} },
        _ => {} } }
    if sheets.is_empty() { return Err("ODS: no sheets found".into()); }
    // frozen panes live in settings.xml
    if let Some(st) = zipio::read(d, "settings.xml")? { let st = String::from_utf8_lossy(&st); let (mut table, mut item, mut in_tables) = (String::new(), String::new(), false); let mut vals: HashMap<(String, String), i64> = HashMap::new();
        for ev in xml::parse(&st) { match ev {
            Ev::Start(n, a) if n == "config-item-map-named" => if attr(&a, "name") == Some("Tables") { in_tables = true; },
            Ev::Start(n, a) if n == "config-item-map-entry" && in_tables => if let Some(nm) = attr(&a, "name") { table = nm.to_string(); },
            Ev::Start(n, a) if n == "config-item" => item = attr(&a, "name").unwrap_or("").to_string(),
            Ev::Text(t) if !item.is_empty() && in_tables && !table.is_empty() => { if let Ok(v) = t.trim().parse::<i64>() { vals.insert((table.clone(), item.clone()), v); } }
            Ev::End(n) if n == "config-item" => item.clear(),
            Ev::End(n) if n == "config-item-map-entry" => table.clear(),
            Ev::End(n) if n == "config-item-map-named" => in_tables = false,
            _ => {} } }
        for (n, s) in sheets.iter_mut() { let g = |k: &str| vals.get(&(n.clone(), k.to_string())).copied().unwrap_or(0); let (hm, vm) = (g("HorizontalSplitMode"), g("VerticalSplitMode")); if hm == 2 || vm == 2 { s.freeze = (if vm == 2 { g("VerticalSplitPosition").max(0) as u32 } else { 0 }, if hm == 2 { g("HorizontalSplitPosition").max(0) as u32 } else { 0 }); } } }
    Ok(Workbook { sheets })
}

// ---- writer ----
fn hex(c: u32) -> String { format!("#{:06x}", c & 0xFFFFFF) }
/// Writes an .ods file; the second value lists what could not be kept.
pub fn write(book: &Workbook) -> Result<(Vec<u8>, Vec<String>), String> {
    let mut warn = vec![]; let mut styles: Vec<CellFmt> = vec![]; let mut widths: Vec<f32> = vec![];
    let mut style_of = |f: CellFmt| -> Option<usize> { if f == CellFmt::default() { None } else { Some(styles.iter().position(|x| *x == f).unwrap_or_else(|| { styles.push(f); styles.len() - 1 })) } };
    let mut body = String::new();
    for (name, sh) in &book.sheets {
        let (rows, cols) = sh.dims(); let mut max_w = 0; // notes and merged ranges may reach beyond the last cell with content
        let rows = rows.max(sh.notes_iter().map(|(k, _)| k.0 + 1).max().unwrap_or(0)).max(sh.merges().iter().map(|m| m.2 + 1).max().unwrap_or(0)); let cols = cols.max(sh.notes_iter().map(|(k, _)| k.1 + 1).max().unwrap_or(0)).max(sh.merges().iter().map(|m| m.3 + 1).max().unwrap_or(0)).max(1);
        body.push_str(&format!("<table:table table:name=\"{}\">", esc(&name.chars().map(|c| if "[]:*?/\\'".contains(c) { '_' } else { c }).collect::<String>())));
        // columns
        let mut c = 0u32; while c < cols { let w = sh.col_width(c); let wi = widths.iter().position(|x| (x - w).abs() < 0.5).unwrap_or_else(|| { widths.push(w); widths.len() - 1 }); let mut n = 1; while c + n < cols && (sh.col_width(c + n) - w).abs() < 0.5 { n += 1; } max_w = max_w.max(wi);
            body.push_str(&format!("<table:table-column table:style-name=\"co{wi}\"{}/>", if n > 1 { format!(" table:number-columns-repeated=\"{n}\"") } else { String::new() })); c += n; }
        let mut r = 0u32; while r < rows {
            let plain = |r: u32, c: u32| sh.raw(r, c).is_empty() && sh.note(r, c).is_none() && sh.merge_at(r, c).is_none(); // nothing to write for this cell
            let hidden = sh.hidden.contains(&r); let empty = (0..cols).all(|c| plain(r, c));
            if empty { let mut n = 1; while r + n < rows && sh.hidden.contains(&(r + n)) == hidden && (0..cols).all(|c| plain(r + n, c)) { n += 1; } body.push_str(&format!("<table:table-row{}{}><table:table-cell table:number-columns-repeated=\"{cols}\"/></table:table-row>", if n > 1 { format!(" table:number-rows-repeated=\"{n}\"") } else { String::new() }, if hidden { " table:visibility=\"collapse\"" } else { "" })); r += n; continue; }
            body.push_str(&format!("<table:table-row{}>", if hidden { " table:visibility=\"collapse\"" } else { "" }));
            let mut c = 0u32; while c < cols {
                // merged ranges: the first cell carries the spans, the others are "covered"
                let merge = sh.merge_at(r, c); if let Some(m) = merge { if (r, c) != (m.0, m.1) { body.push_str("<table:covered-table-cell/>"); c += 1; continue; } }
                let spans = merge.map_or(String::new(), |m| format!(" table:number-columns-spanned=\"{}\" table:number-rows-spanned=\"{}\"", m.3 - m.1 + 1, m.2 - m.0 + 1));
                let annot = sh.note(r, c).map_or(String::new(), |t| format!("<office:annotation>{}</office:annotation>", t.lines().map(|l| format!("<text:p>{}</text:p>", esc(l))).collect::<String>()));
                let raw = sh.raw(r, c); if raw.is_empty() && (!spans.is_empty() || !annot.is_empty()) { body.push_str(&format!("<table:table-cell{spans}>{annot}</table:table-cell>")); c += 1; continue; }
                if raw.is_empty() { let mut n = 1; while c + n < cols && plain(r, c + n) { n += 1; } body.push_str(&format!("<table:table-cell{}/>", if n > 1 { format!(" table:number-columns-repeated=\"{n}\"") } else { String::new() })); c += n; continue; }
                let f = sh.fmt(r, c); let st = style_of(f).map_or(String::new(), |i| format!(" table:style-name=\"ce{i}\"")); let formula = if raw.starts_with('=') { format!(" table:formula=\"of:{}\"", esc(&formula_out(raw))) } else { String::new() };
                let v = sh.eval(r, c);
                let cell = match v {
                    Value::Num(n) => match f.num { NumFmt::Percent => format!("<table:table-cell{st}{formula} office:value-type=\"percentage\" office:value=\"{n}\"><text:p>{}</text:p></table:table-cell>", esc(&sh.display(r, c))),
                        NumFmt::Won => format!("<table:table-cell{st}{formula} office:value-type=\"currency\" office:currency=\"KRW\" office:value=\"{n}\"><text:p>{}</text:p></table:table-cell>", esc(&sh.display(r, c))),
                        NumFmt::Currency => format!("<table:table-cell{st}{formula} office:value-type=\"currency\" office:currency=\"USD\" office:value=\"{n}\"><text:p>{}</text:p></table:table-cell>", esc(&sh.display(r, c))),
                        NumFmt::Date => { let (y, m, d) = civil_from_days(n.floor() as i64 - 25569); format!("<table:table-cell{st}{formula} office:value-type=\"date\" office:date-value=\"{y:04}-{m:02}-{d:02}\"><text:p>{}</text:p></table:table-cell>", esc(&sh.display(r, c))) }
                        _ => format!("<table:table-cell{st}{formula} office:value-type=\"float\" office:value=\"{n}\"><text:p>{}</text:p></table:table-cell>", esc(&sh.display(r, c))) },
                    Value::Text(t) => format!("<table:table-cell{st}{formula} office:value-type=\"string\"><text:p>{}</text:p></table:table-cell>", esc(&t).replace('\n', "</text:p><text:p>")),
                    Value::Err(e) => format!("<table:table-cell{st}{formula} office:value-type=\"string\" office:string-value=\"{e}\"><text:p>{e}</text:p></table:table-cell>"),
                };
                let cell = if spans.is_empty() { cell } else { cell.replacen("<table:table-cell", &format!("<table:table-cell{spans}"), 1) };
                let cell = if annot.is_empty() { cell } else { cell.replacen('>', &format!(">{annot}"), 1) };
                body.push_str(&cell); c += 1; }
            body.push_str("</table:table-row>"); r += 1; }
        body.push_str("</table:table>");
        if !sh.charts.is_empty() || !sh.cond.is_empty() { warn.push("charts and conditional formats are not saved in .ods".into()); }
    }
    warn.dedup();
    let mut auto = String::new();
    for (i, w) in widths.iter().enumerate() { auto.push_str(&format!("<style:style style:name=\"co{i}\" style:family=\"table-column\"><style:table-column-properties style:column-width=\"{:.3}cm\"/></style:style>", w / 37.795)); }
    auto.push_str("<number:number-style style:name=\"N2\"><number:number number:decimal-places=\"2\" number:min-integer-digits=\"1\"/></number:number-style><number:number-style style:name=\"N4\"><number:number number:decimal-places=\"0\" number:min-integer-digits=\"1\" number:grouping=\"true\"/></number:number-style>");
    auto.push_str("<number:percentage-style style:name=\"N10\"><number:number number:decimal-places=\"2\" number:min-integer-digits=\"1\"/><number:text>%</number:text></number:percentage-style><number:currency-style style:name=\"N7\"><number:currency-symbol number:language=\"en\" number:country=\"US\">$</number:currency-symbol><number:number number:decimal-places=\"2\" number:min-integer-digits=\"1\" number:grouping=\"true\"/></number:currency-style>");
    auto.push_str("<number:currency-style style:name=\"N8\"><number:currency-symbol number:language=\"ko\" number:country=\"KR\">â©</number:currency-symbol><number:number number:decimal-places=\"0\" number:min-integer-digits=\"1\" number:grouping=\"true\"/></number:currency-style>");
    auto.push_str("<number:date-style style:name=\"N37\"><number:year number:style=\"long\"/><number:text>-</number:text><number:month number:style=\"long\"/><number:text>-</number:text><number:day number:style=\"long\"/></number:date-style>");
    for (i, f) in styles.iter().enumerate() {
        let dn = match f.num { NumFmt::General => String::new(), NumFmt::Fixed2 => " style:data-style-name=\"N2\"".into(), NumFmt::Percent => " style:data-style-name=\"N10\"".into(), NumFmt::Currency => " style:data-style-name=\"N7\"".into(), NumFmt::Thousands => " style:data-style-name=\"N4\"".into(), NumFmt::Date => " style:data-style-name=\"N37\"".into(), NumFmt::Won => " style:data-style-name=\"N8\"".into() };
        auto.push_str(&format!("<style:style style:name=\"ce{i}\" style:family=\"table-cell\" style:parent-style-name=\"Default\"{dn}>"));
        if f.fill.is_some() { auto.push_str(&format!("<style:table-cell-properties fo:background-color=\"{}\"/>", hex(f.fill.unwrap()))); }
        if f.align != 0 { auto.push_str(&format!("<style:paragraph-properties fo:text-align=\"{}\"/>", match f.align { 1 => "start", 2 => "center", _ => "end" })); }
        if f.bold || f.color.is_some() { auto.push_str(&format!("<style:text-properties{}{}/>", if f.bold { " fo:font-weight=\"bold\"" } else { "" }, f.color.map_or(String::new(), |c| format!(" fo:color=\"{}\"", hex(c))))); }
        auto.push_str("</style:style>");
    }
    let ns = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" xmlns:number=\"urn:oasis:names:tc:opendocument:xmlns:datastyle:1.0\" xmlns:config=\"urn:oasis:names:tc:opendocument:xmlns:config:1.0\" xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\"";
    let content = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-content {ns} office:version=\"1.2\"><office:automatic-styles>{auto}</office:automatic-styles><office:body><office:spreadsheet>{body}</office:spreadsheet></office:body></office:document-content>");
    let mut tables = String::new();
    for (name, sh) in &book.sheets { let (fr, fc) = sh.freeze; let n = esc(&name.chars().map(|c| if "[]:*?/\\'".contains(c) { '_' } else { c }).collect::<String>());
        let item = |k: &str, t: &str, v: i64| format!("<config:config-item config:name=\"{k}\" config:type=\"{t}\">{v}</config:config-item>");
        tables.push_str(&format!("<config:config-item-map-entry config:name=\"{n}\">{}{}{}{}</config:config-item-map-entry>", item("HorizontalSplitMode", "short", if fc > 0 { 2 } else { 0 }), item("VerticalSplitMode", "short", if fr > 0 { 2 } else { 0 }), item("HorizontalSplitPosition", "int", fc as i64), item("VerticalSplitPosition", "int", fr as i64))); }
    let settings = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><office:document-settings {ns} office:version=\"1.2\"><office:settings><config:config-item-set config:name=\"ooo:view-settings\"><config:config-item-map-indexed config:name=\"Views\"><config:config-item-map-entry><config:config-item-map-named config:name=\"Tables\">{tables}</config:config-item-map-named></config:config-item-map-entry></config:config-item-map-indexed></config:config-item-set></office:settings></office:document-settings>");
    let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?><manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.2\"><manifest:file-entry manifest:full-path=\"/\" manifest:media-type=\"application/vnd.oasis.opendocument.spreadsheet\"/><manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/><manifest:file-entry manifest:full-path=\"settings.xml\" manifest:media-type=\"text/xml\"/></manifest:manifest>";
    let mut z = zipio::Writer::new(); z.add("mimetype", b"application/vnd.oasis.opendocument.spreadsheet"); z.add("content.xml", content.as_bytes()); z.add("settings.xml", settings.as_bytes()); z.add("META-INF/manifest.xml", manifest.as_bytes());
    Ok((z.finish(), warn))
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn formula_conversion() {
        assert_eq!(formula_in("of:=SUM([.B2:.B3];1)+[.$A$1]").as_deref(), Some("=SUM(B2:B3,1)+A1")); assert_eq!(formula_in("of:=IF([.A1]>1;\"a;b\";\"c\")").as_deref(), Some("=IF(A1>1,\"a;b\",\"c\")") /* text inside quotes is left alone */);
        assert_eq!(formula_in("of:=[$Sheet2.A1]"), None); assert_eq!(formula_in("of:=['file.ods'#$Sheet1.A1]"), None); assert_eq!(formula_in("no formula"), None);
        assert_eq!(formula_out("=SUM(B2:B3,1)+A1"), "=SUM([.B2:.B3];1)+[.A1]"); assert_eq!(formula_out("=IF(A1>1,\"A1,b\",\"c\")"), "=IF([.A1]>1;\"A1,b\";\"c\")"); assert_eq!(formula_out("=LOG10(2)+ab12c"), "=LOG10(2)+ab12c");
    }
    /// LibreOffice reports Err:510 for every formula when the `of` prefix of `of:=...` is not declared as a namespace.
    #[test] fn formula_namespace_is_declared() {
        let mut w = crate::Workbook::default(); w.sheets[0].1.set(0, 0, "1"); w.sheets[0].1.set(0, 1, "=A1*2");
        let (b, _) = write(&w).unwrap(); let c = String::from_utf8(omni_common::zipio::read(&b, "content.xml").unwrap().unwrap()).unwrap();
        assert!(c.contains("xmlns:of=\"urn:oasis:names:tc:opendocument:xmlns:of:1.2\"") && c.contains("table:formula=\"of:="), "{}", &c[..200.min(c.len())]);
    }
    #[test] fn dates() { assert_eq!(iso_to_serial("2023-03-15"), Some(45000.)); assert_eq!(iso_to_serial("1970-01-01"), Some(25569.)); assert!((iso_to_serial("2023-03-15T12:00:00").unwrap() - 45000.5).abs() < 1e-9); assert_eq!(iso_to_serial("2023-13-01"), None); assert!((duration_fraction("PT12H30M").unwrap() - 0.5208333).abs() < 1e-6); }
    fn sample() -> Workbook {
        let mut a = Sheet::default();
        for (r, row) in [["Name", "Qty", "Rate", "When"], ["한글 <pen> & co", "2", "0.255", "45000"], ["ink", "3", "10", "45001"], ["Sum", "=SUM(B2:B3)", "=B2*C2", ""], ["", "", "", ""], ["after gap", "TRUE", "multi\nline", ""]].iter().enumerate() { for (c, v) in row.iter().enumerate() { a.set(r as u32, c as u32, v); } }
        a.update_fmt(0, 0, 0, 3, |f| { f.bold = true; f.fill = Some(0xFFEB9C); }); a.update_fmt(1, 2, 1, 2, |f| f.num = NumFmt::Percent); a.update_fmt(1, 3, 2, 3, |f| f.num = NumFmt::Date); a.update_fmt(2, 2, 2, 2, |f| f.num = NumFmt::Currency); a.update_fmt(1, 1, 2, 1, |f| { f.align = 3; f.color = Some(0xC00000); });
        a.set_col_width(0, 150.); a.set_col_width(1, 150.); a.hidden.insert(2); a.freeze = (1, 1); a.set(7, 0, "merged title"); a.merge(7, 0, 8, 2); a.set_note(1, 1, "first line\nsecond"); a.set_note(9, 4, "note on an empty cell");
        let mut b = Sheet::default(); b.set(0, 0, "second"); b.set(2, 1, "=1/0"); Workbook { sheets: vec![("Data".into(), a), ("Second".into(), b)] }
    }
    #[test] fn roundtrip() {
        let (bytes, warn) = write(&sample()).unwrap(); assert!(warn.is_empty(), "{warn:?}"); let back = read(&bytes).unwrap(); let (a, b) = (&back.sheets[0].1, &back.sheets[1].1);
        assert_eq!(back.sheets.iter().map(|s| s.0.as_str()).collect::<Vec<_>>(), ["Data", "Second"]);
        assert_eq!((a.raw(0, 0), a.raw(1, 0), a.raw(1, 1), a.raw(1, 2), a.raw(3, 1), a.raw(3, 2)), ("Name", "한글 <pen> & co", "2", "0.255", "=SUM(B2:B3)", "=B2*C2"));
        assert_eq!((a.raw(5, 0), a.raw(5, 1), a.raw(5, 2)), ("after gap", "TRUE", "multi\nline")); assert!(a.raw(4, 0).is_empty());
        assert!(a.fmt(0, 0).bold && a.fmt(0, 0).fill == Some(0xFFEB9C) && !a.fmt(1, 0).bold); assert_eq!((a.fmt(1, 2).num, a.fmt(1, 3).num, a.fmt(2, 2).num), (NumFmt::Percent, NumFmt::Date, NumFmt::Currency));
        assert_eq!((a.fmt(1, 1).align, a.fmt(1, 1).color), (3, Some(0xC00000))); assert_eq!(a.display(1, 3), "2023-03-15"); assert_eq!(a.eval(3, 1), Value::Num(5.));
        assert_eq!((a.freeze, a.hidden.iter().copied().collect::<Vec<_>>(), a.col_width(0).round(), a.col_width(1).round()), ((1, 1), vec![2], 150., 150.));
        assert_eq!(b.display(2, 1), "#DIV/0!"); assert_eq!(b.raw(0, 0), "second");
        assert_eq!(a.merges(), &[(7, 0, 8, 2)]); assert_eq!((a.raw(7, 0), a.note(1, 1), a.note(9, 4), a.note(2, 1)), ("merged title", Some("first line\nsecond"), Some("note on an empty cell"), None));
    }
    #[test] fn robust() {
        use std::time::Duration; let (bytes, _) = write(&sample()).unwrap();
        omni_common::fuzz::check(&bytes, 202648, 3000, Duration::from_secs(3), |d| { if let Ok(w) = read(d) { for (_, s) in &w.sheets { let _ = s.dims(); } } }).unwrap();
        for d in [&b""[..], b"PK", &[0u8; 100][..]] { assert!(read(d).is_err()); }
        // repeated rows / columns with huge counts must not explode
        let x = format!("<office:document-content xmlns:office=\"o\" xmlns:table=\"t\" xmlns:text=\"x\"><office:body><office:spreadsheet><table:table table:name=\"S\"><table:table-row table:number-rows-repeated=\"1048576\"><table:table-cell table:number-columns-repeated=\"16384\" office:value-type=\"float\" office:value=\"1\"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>");
        let mut z = zipio::Writer::new(); z.add("content.xml", x.as_bytes()); let t = std::time::Instant::now(); let w = read(&z.finish()).unwrap(); assert!(t.elapsed() < Duration::from_secs(5)); assert!(w.sheets[0].1.cells_iter().count() <= 1_000_000);
    }
}
