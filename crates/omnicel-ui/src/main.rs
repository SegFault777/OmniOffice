// SPDX-License-Identifier: GPL-3.0-only
//! OmniCel: spreadsheet UI (ribbon, formula bar, formatted grid, charts, selection statistics).
use omni_common::config;
use omni_shell::chrome::{self, Chrome, Item, Out};
use omni_shell::ribbon::{self, Btn, Colors, Group, Tab};
use omni_shell::*;
use omnicel_core::data::{Agg, VKind};
use omnicel_core::{col_name, parse_cond, xls, xlsx, Chart, ChartKind, CondRule, NumFmt, Sheet, Value, Workbook};
use std::path::PathBuf;

const GREEN: u32 = 0x1D6F42; const RH: f32 = 24.; const HW: f32 = 48.;
const PALETTE: [u32; 6] = [0x2B7FFF, 0xED7D31, 0x4CAF50, 0xFFC000, 0x9C27B0, 0x00ACC1];
struct Cmd { id: &'static str, label: &'static str, icon: &'static str, tab: &'static str, group: &'static str }
const fn c(id: &'static str, label: &'static str, icon: &'static str, tab: &'static str, group: &'static str) -> Cmd { Cmd { id, label, icon, tab, group } }
const TABS: [&str; 5] = ["File", "Home", "Insert", "Data", "View"];
const QAT_OPTIONS: [&str; 5] = ["file.new", "file.open", "file.save", "edit.undo", "edit.redo"];
/// Rows become columns and the other way round (tab separated text).
fn transpose_tsv(t: &str) -> String {
    let t = t.replace("\r\n", "\n"); let rows: Vec<Vec<&str>> = t.trim_end_matches('\n').split('\n').map(|l| l.split('\t').collect()).collect(); let n = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    (0..n).map(|c| rows.iter().map(|r| *r.get(c).unwrap_or(&"")).collect::<Vec<_>>().join("\t")).collect::<Vec<_>>().join("\n")
}
/// Column letters ("B", "aa") to a 0-based column index.
fn col_index(s: &str) -> Option<u32> { let s = s.trim(); if s.is_empty() || s.len() > 3 || !s.chars().all(|c| c.is_ascii_alphabetic()) { return None; } Some(s.to_ascii_uppercase().bytes().fold(0u32, |a, b| a * 26 + (b - b'A') as u32 + 1) - 1) }
/// File dialog whose type list starts with "Documents" (every supported extension) followed by one entry per format.
fn file_dialog(save: bool) -> rfd::FileDialog {
    let all = if save { omnicel_core::open::write_exts() } else { omnicel_core::open::read_exts() }; let mut d = rfd::FileDialog::new().add_filter("Documents", &all);
    for (ext, name, writable) in omnicel_core::open::FORMATS { if save && !*writable { continue; } d = d.add_filter(*name, &[*ext]); } d
}
fn cmd(id: &str) -> Option<&'static Cmd> { CMDS.iter().find(|c| c.id == id) }
/// Commands as the shared chrome sees them (quick access toolbar buttons, command palette).
fn items() -> Vec<Item> { CMDS.iter().map(|c| Item { id: c.id, label: c.label, icon: c.icon, tab: c.tab }).collect() }
const CMDS: &[Cmd] = &[
    c("file.new", "New", "note_add", "File", "File"), c("file.open", "Open", "folder_open", "File", "File"), c("file.save", "Save", "save", "File", "File"), c("file.saveas", "Save As", "save_as", "File", "File"), c("file.pdf", "Export PDF", "pdf", "File", "Export"),
    c("edit.undo", "Undo", "undo", "Home", "Undo"), c("edit.redo", "Redo", "redo", "Home", "Undo"),
    c("edit.cut", "Cut", "content_cut", "Home", "Clipboard"), c("edit.copy", "Copy", "content_copy", "Home", "Clipboard"), c("edit.paste", "Paste", "content_paste", "Home", "Clipboard"),
    c("fmt.bold", "Bold", "bold", "Home", "Font"), c("color.black", "Black", "text_color", "Home", "Font"), c("color.red", "Red", "text_color", "Home", "Font"), c("color.blue", "Blue", "text_color", "Home", "Font"),
    c("fill.none", "No Fill", "fill", "Home", "Fill"), c("fill.yellow", "Yellow", "fill", "Home", "Fill"), c("fill.green", "Green", "fill", "Home", "Fill"), c("fill.blue", "Blue", "fill", "Home", "Fill"), c("fill.red", "Red", "fill", "Home", "Fill"),
    c("align.left", "Left", "format_align_left", "Home", "Alignment"), c("align.center", "Center", "format_align_center", "Home", "Alignment"), c("align.right", "Right", "format_align_right", "Home", "Alignment"),
    c("num.general", "General", "decimal", "Home", "Number"), c("num.fixed", "0.00", "decimal", "Home", "Number"), c("num.percent", "Percent", "percent", "Home", "Number"), c("num.currency", "Currency", "currency", "Home", "Number"), c("num.thousands", "1,000", "decimal", "Home", "Number"), c("num.won", "Won", "won", "Home", "Number"), c("num.date", "Date", "date", "Home", "Number"),
    c("edit.pastevalues", "Paste Values", "paste_special", "Home", "Clipboard"), c("edit.pastetranspose", "Transpose", "transpose", "Home", "Clipboard"),
    c("cond.add", "Highlight Rule", "cond", "Home", "Styles"), c("cond.clear", "Clear Rules", "delete", "Home", "Styles"),
    c("find.open", "Find", "find", "Home", "Find"), c("find.replace", "Replace", "replace", "Home", "Find"), c("edit.fillseries", "Fill Series", "series", "Home", "Editing"),
    c("data.filter", "Filter", "filter", "Data", "Filter"), c("data.unfilter", "Show All", "filter_clear", "Data", "Filter"),
    c("data.validate", "Data Validation", "validate", "Data", "Tools"), c("data.invalid", "Find Invalid Data", "invalid", "Data", "Tools"), c("data.pivot", "Pivot Summary", "pivot", "Data", "Tools"),
    c("name.define", "Define Name", "name_def", "Data", "Names"), c("name.delete", "Delete Name", "name_del", "Data", "Names"), c("name.list", "List Names", "name_def", "Data", "Names"), c("name.goto", "Go To", "find", "Data", "Names"),
    c("view.freeze", "Freeze Panes", "freeze", "View", "Freeze"), c("view.freezerow", "Freeze Top Row", "freeze", "View", "Freeze"), c("view.freezecol", "Freeze First Column", "freeze", "View", "Freeze"),
    c("edit.autosum", "AutoSum", "sigma", "Home", "Editing"), c("edit.filldown", "Fill Down", "fill_down", "Home", "Editing"), c("edit.fillright", "Fill Right", "fill_right", "Home", "Editing"), c("edit.seriesright", "Series Right", "series_dir", "Home", "Editing"),
    c("chart.bar", "Column", "bar_chart", "Insert", "Charts"), c("chart.line", "Line", "line_chart", "Insert", "Charts"), c("chart.pie", "Pie", "pie_chart", "Insert", "Charts"), c("chart.delete", "Delete Chart", "delete", "Insert", "Charts"),
    c("cells.merge", "Merge Cells", "merge", "Home", "Cells"), c("cells.unmerge", "Unmerge", "unmerge", "Home", "Cells"), c("table.format", "Format as Table", "table_style", "Home", "Cells"), c("note.edit", "Note", "note", "Home", "Cells"), c("col.autofit", "Autofit Width", "autofit", "Home", "Cells"),
    c("row.insert", "Insert Row", "row_add", "Insert", "Cells"), c("row.delete", "Delete Row", "row_del", "Insert", "Cells"), c("col.insert", "Insert Column", "col_add", "Insert", "Cells"), c("col.delete", "Delete Column", "col_del", "Insert", "Cells"),
    c("sort.multi", "Sort...", "sort_multi", "Data", "Sort"), c("data.dedupe", "Remove Duplicates", "dedupe", "Data", "Tools"), c("data.text2col", "Text to Columns", "text2col", "Data", "Tools"), c("data.goalseek", "Goal Seek", "goal", "Data", "Tools"),
    c("sort.asc", "Sort A to Z", "sort_az", "Data", "Sort"), c("sort.desc", "Sort Z to A", "sort_za", "Data", "Sort"),
    c("view.grid", "Gridlines", "grid", "View", "Show"), c("view.ribbon", "Collapse Ribbon", "collapse", "View", "Show"),
];
struct Cel {
    last_autosave: std::time::Instant, chrome: Chrome,
    /// Active sheet; the same slot in `book` holds an empty placeholder while the sheet is being edited.
    sh: Sheet, book: Vec<(String, Sheet)>, cur: usize, path: Option<PathBuf>, sel: (u32, u32), anchor: Option<(u32, u32)>, edit: Option<String>, sc: (u32, u32), dirty: bool, toast: String, undo: Vec<Sheet>, redo: Vec<Sheet>, down: bool,
    hot: Vec<(Rect, String)>, hover: (f32, f32), size: (f32, f32), tab: &'static str, collapsed: bool, rscroll: f32, rwidth: f32, grid: bool, chart: Option<usize>, chart_drag: Option<(i64, i64)>, drag_pending: bool, zoom: f32, prompt: Option<(&'static str, String, String)>, last_copy: Option<(String, (u32, u32, u32, u32))>,
}
impl Cel {
    fn top(&self) -> f32 { 36. + ribbon::TAB_H + if self.collapsed { 0. } else { ribbon::BODY_H } + 30. + 24. }
    fn snap(&mut self) { self.undo.push(self.sh.clone()); if self.undo.len() > 100 { self.undo.remove(0); } self.redo.clear(); self.dirty = true; }
    /// The whole workbook with the active sheet put back in its slot.
    /// The current sheet as a landscape A4 PDF: grid, fills, bold, colours, columns that do not fit continue on further pages. Returns the bytes and the page count.
    fn render_pdf(&self) -> (Vec<u8>, usize) { sheet_pdf(&self.sh, self.book.get(self.cur).map_or("Sheet", |b| b.0.as_str())) }
    fn export_pdf(&mut self) {
        self.commit(); let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or("sheet".to_string(), |s| s.to_string_lossy().into_owned());
        let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{name}.pdf")).save_file() else { return };
        let (b, n) = self.render_pdf(); self.toast = match std::fs::write(&p, b) { Ok(()) => format!("Exported {n} pages to PDF"), Err(e) => format!("PDF export failed: {e}") };
    }
    /// Write an autosave copy every 30 s (see `tick`) while there are unsaved changes; recovered at the next start without a file argument.
    fn autosave(&mut self) { if self.dirty && self.last_autosave.elapsed() > std::time::Duration::from_secs(25) { let p = config::autosave_path("omnicel", "omc"); if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(p, self.workbook().to_omc()); self.last_autosave = std::time::Instant::now(); } }
    fn workbook(&self) -> Workbook { let mut b = Workbook { sheets: self.book.clone() }; if let Some(s) = b.sheets.get_mut(self.cur) { s.1 = self.sh.clone(); } b }
    fn switch(&mut self, i: usize) {
        if i >= self.book.len() || i == self.cur { return; } self.commit();
        self.book[self.cur].1 = std::mem::take(&mut self.sh); self.cur = i; self.sh = std::mem::take(&mut self.book[i].1);
        self.sel = (0, 0); self.anchor = None; self.sc = (0, 0); self.undo.clear(); self.redo.clear(); self.chart = None;
    }
    fn add_sheet(&mut self) { self.commit(); let n = (1..).map(|i| format!("Sheet{i}")).find(|n| !self.book.iter().any(|b| &b.0 == n)).unwrap_or_default(); self.book.push((n, Sheet::default())); self.dirty = true; let i = self.book.len() - 1; self.switch(i); }
    fn set_book(&mut self, b: Workbook) { let mut sheets = b.sheets; if sheets.is_empty() { sheets.push(("Sheet1".into(), Sheet::default())); } self.sh = std::mem::take(&mut sheets[0].1); self.book = sheets; self.cur = 0; }
    fn commit(&mut self) { if let Some(b) = self.edit.take() { match self.sh.check_input(self.sel.0, self.sel.1, &b) { Ok(()) => { self.snap(); self.sh.set(self.sel.0, self.sel.1, &b); } Err(m) => self.toast = format!("Not allowed: {m}") } } }
    /// Selected range as ((top, left), (bottom, right)).
    fn range(&self) -> ((u32, u32), (u32, u32)) { let a = self.anchor.unwrap_or(self.sel); ((a.0.min(self.sel.0), a.1.min(self.sel.1)), (a.0.max(self.sel.0), a.1.max(self.sel.1))) }
    /// Rows shown on screen, top to bottom: the frozen rows, then the scrolling rows from `sc` on; hidden (filtered) rows are skipped.
    /// Width of column `c` on screen (columns keep the widths of the file, e.g. from Excel).
    fn col_w(&self, c: u32) -> f32 { self.sh.col_width(c) * self.zoom }
    fn widths(&self, a: u32, b: u32) -> f32 { (a..b).map(|c| self.col_w(c)).sum() }
    /// Screen x of the left edge of column `c`; columns before the scroll position are left of the grid.
    fn col_x(&self, c: u32) -> f32 {
        let (fc, start) = (self.sh.freeze.1, self.sc.1.max(self.sh.freeze.1));
        HW + if c < fc { self.widths(0, c) } else if c >= start { self.widths(0, fc) + self.widths(start, c) } else { self.widths(0, fc) - self.widths(c, start) }
    }
    /// How many columns fit into `avail` pixels (counting from the left, frozen columns first).
    fn cols_fit(&self, avail: f32) -> u32 {
        let mut used = 0.; let mut n = 0; let (fc, start) = (self.sh.freeze.1, self.sc.1.max(self.sh.freeze.1));
        for c in (0..fc).chain(start..start + 1000) { if used >= avail { break; } used += self.col_w(c); n += 1; } n
    }
    fn rh(&self) -> f32 { RH * self.zoom }
    fn rows_list(&self, n: usize) -> Vec<u32> {
        let mut v: Vec<u32> = (0..self.sh.freeze.0).filter(|r| !self.sh.hidden.contains(r)).collect(); v.truncate(n);
        let mut r = self.sc.0.max(self.sh.freeze.0); while v.len() < n && r < 100_000 { if !self.sh.hidden.contains(&r) { v.push(r); } r += 1; } v
    }
    /// Columns shown on screen, left to right: the frozen columns, then the scrolling columns from `sc` on.
    fn cols_list(&self, n: usize) -> Vec<u32> { let fc = self.sh.freeze.1; let mut v: Vec<u32> = (0..fc).collect(); v.truncate(n); let mut c = self.sc.1.max(fc); while v.len() < n && c < 1000 { v.push(c); c += 1; } v }
    /// Screen row index of row `r` (may be negative or past the bottom when it is scrolled out).
    fn row_pos(&self, r: u32) -> f32 {
        let (fr, start) = (self.sh.freeze.0, self.sc.0.max(self.sh.freeze.0)); let vis = |a: u32, b: u32| (a..b).filter(|x| !self.sh.hidden.contains(x)).count() as f32;
        if r < fr { vis(0, r) } else if r >= start { vis(0, fr) + vis(start, r) } else { vis(0, fr) - vis(r, start) }
    }
    fn goto(&mut self, r: i64, cc: i64) {
        self.commit(); self.sel = (r.clamp(0, 99_999) as u32, cc.clamp(0, 999) as u32);
        let (vr, vc) = (((self.size.1 - self.top() - 48.) / self.rh()) as u32, self.cols_fit(self.size.0 - HW).saturating_sub(1));
        let (fr, fc) = self.sh.freeze; let (vr, vc) = (vr.saturating_sub(fr).max(1), vc.saturating_sub(fc).max(1));
        if self.sel.0 >= fr { if self.sel.0 < self.sc.0 { self.sc.0 = self.sel.0 } else if self.sel.0 >= self.sc.0.max(fr) + vr { self.sc.0 = self.sel.0 + 1 - vr } }
        if self.sel.1 >= fc { if self.sel.1 < self.sc.1 { self.sc.1 = self.sel.1 } else if self.sel.1 >= self.sc.1.max(fc) + vc { self.sc.1 = self.sel.1 + 1 - vc } }
    }
    fn step(&mut self, r: i64, cc: i64, extend: bool) { let a = self.anchor.or(Some(self.sel)); let dir = (r - self.sel.0 as i64).signum(); let mut r = r; while dir != 0 && r >= 0 && self.sh.hidden.contains(&(r as u32)) { r += dir; } self.goto(r.max(0), cc); self.anchor = if extend { a } else { None }; }
    fn load(&mut self, p: PathBuf) {
        let d = std::fs::read(&p).unwrap_or_default();
        let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        match omnicel_core::open::load(&ext, &d) {
            Ok(b) => { self.set_book(b); config::recent_add("omnicel", &p.to_string_lossy()); self.path = Some(p); self.dirty = false; self.sel = (0, 0); self.anchor = None; self.sc = (0, 0); self.undo.clear(); self.redo.clear(); self.chart = None; self.toast = "Opened".into() } Err(e) => self.toast = e }
    }
    fn save(&mut self, as_new: bool) {
        self.commit();
        if self.path.is_none() || as_new { self.path = file_dialog(true).set_file_name("sheet.omc").save_file().or(self.path.take()); }
        let Some(mut p) = self.path.clone() else { return };
        let ext_of = |p: &PathBuf| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        let mut ext = ext_of(&p); if ext.is_empty() { p.set_extension("omc"); ext = "omc".into(); } // the "Documents" filter does not add an extension
        let wb = self.workbook(); let mut prefix = String::new();
        let (bytes, notes) = match omnicel_core::open::save(&ext, &wb) { Ok(x) => x, Err(e) => { // formats that can only be read (e.g. WPS .et): write .xlsx instead
            p.set_extension("xlsx"); ext = "xlsx".into(); prefix = format!("{e}. "); match omnicel_core::open::save(&ext, &wb) { Ok(x) => x, Err(e) => { self.toast = e; return; } } } };
        self.path = Some(p.clone());
        config::recent_add("omnicel", &p.to_string_lossy());
        match std::fs::write(&p, bytes) { Ok(()) => { self.dirty = false; let _ = std::fs::remove_file(config::autosave_path("omnicel", "omc")); self.toast = format!("{prefix}Saved{}", if notes.is_empty() { String::new() } else { format!(" ({})", notes.join("; ")) }); let mut r = config::recent_load("omnicel"); config::recent_push(&mut r, &p.to_string_lossy(), 8); config::recent_save("omnicel", &r); } Err(e) => self.toast = e.to_string() }
    }
    /// Applies the text typed in the prompt; true keeps the prompt open (repeated find).
    fn apply_prompt(&mut self, kind: &str, t: &str) -> bool {
        match kind {
            "filter" => { self.snap(); let col = self.sel.1;
                match self.sh.set_filter_criterion(col, t) { Ok(()) => { let (shown, all) = self.sh.filtered_row_count().unwrap_or((0, 0)); self.toast = format!("{shown} of {all} rows shown (Data > Show All removes the filter)"); while self.sh.hidden.contains(&self.sel.0) { self.sel.0 += 1; } self.anchor = None; }
                    Err(e) => { self.undo.pop(); self.toast = e; } } }
            "validate" => { let mut w = t.split_whitespace(); let (kind, rest): (Option<VKind>, Vec<&str>) = match w.next().map(|x| x.to_lowercase()).as_deref() { Some("list") => (Some(VKind::List), vec![]), Some("whole") => (Some(VKind::Whole), w.collect()), Some("decimal") => (Some(VKind::Decimal), w.collect()), Some("length") => (Some(VKind::TextLen), w.collect()), Some("none") | None => (None, vec![]), _ => { self.toast = "Use: list a,b,c | whole 1 100 | decimal 0 1 | length 1 20 | none".into(); return false; } };
                let (r1, c1, r2, c2) = { let (a, b) = self.range(); (a.0, a.1, b.0, b.1) }; self.snap();
                match kind { None => { self.sh.clear_validation((r1, c1, r2, c2)); self.toast = "Validation removed".into(); }
                    Some(VKind::List) => { let items = t.trim_start()[4..].trim().to_string(); if items.is_empty() { self.undo.pop(); self.toast = "Type the allowed values: list a,b,c".into(); } else { self.sh.add_validation((r1, c1, r2, c2), VKind::List, &items, ""); self.toast = format!("Only {items} allowed"); } }
                    Some(k) => { let (lo, hi) = (rest.first().copied().unwrap_or(""), rest.get(1).copied().unwrap_or("")); let bad = |x: &str| !x.is_empty() && x != "-" && x.parse::<f64>().is_err(); if bad(lo) || bad(hi) { self.undo.pop(); self.toast = "Bounds must be numbers (use - for no bound)".into(); } else { let f = |x: &str| if x == "-" { String::new() } else { x.to_string() }; self.sh.add_validation((r1, c1, r2, c2), k, &f(lo), &f(hi)); self.toast = "Validation set".into(); } } } }
            "name" => { let (a, b) = self.range(); match self.sh.define_name(t.trim(), (a.0, a.1, b.0, b.1)) { Ok(()) => { self.snap(); self.toast = format!("{} = {}", t.trim().to_uppercase(), Sheet::range_text((a.0, a.1, b.0, b.1))); } Err(e) => self.toast = e } }
            "goto" => { let t = t.trim(); let rng = self.sh.name_range(t).or_else(|| { let (a, b) = t.split_once(':').unwrap_or((t, t)); let (p, q) = (omnicel_core::parse_ref(a)?, omnicel_core::parse_ref(b)?); Some((p.0.min(q.0), p.1.min(q.1), p.0.max(q.0), p.1.max(q.1))) });
                match rng { Some((r1, c1, r2, c2)) => { self.goto(r1 as i64, c1 as i64); self.anchor = if (r1, c1) != (r2, c2) { Some((r2, c2)) } else { None }; self.toast = format!("{}", Sheet::range_text((r1, c1, r2, c2))); } None => self.toast = format!("\"{t}\" is neither a name nor a cell reference") } }
            "delname" => { self.snap(); if !self.sh.delete_name(t.trim()) { self.undo.pop(); self.toast = format!("No name {}", t.trim()); } else { self.toast = "Name deleted".into(); } }
            "pivot" => { let p: Vec<&str> = t.split(',').map(str::trim).collect(); let agg = match p.get(2).map(|x| x.to_lowercase()).as_deref() { Some("sum") | None => Some(Agg::Sum), Some("count") => Some(Agg::Count), Some("average") | Some("avg") => Some(Agg::Average), _ => None };
                match (p.first().and_then(|x| col_index(x)), p.get(1).and_then(|x| col_index(x)), agg, p.get(3).map(|x| col_index(x))) { (Some(g), Some(v), Some(agg), cross) if cross != Some(None) => { let (r1, c1, r2, c2) = self.sel_area(); self.snap();
                        match self.sh.pivot((r1, c1, r2, c2), g, cross.flatten(), v, agg, (r1, c2 + 2)) { Ok((rows, cols)) => { self.sel = (r1, c2 + 2); self.anchor = Some((r1 + rows - 1, c2 + 1 + cols)); self.toast = format!("Pivot summary written at {}{} (live formulas)", col_name(c2 + 2), r1 + 1); } Err(e) => { self.undo.pop(); self.toast = e; } } }
                    _ => self.toast = "Type: group column, value column, sum|count|average [, cross column] - e.g. A, C, sum, B".into() } }
            "cond" => match parse_cond(t) { Some((op, value)) => { self.snap(); let (a, b) = self.range(); self.sh.cond.push(CondRule { range: (a.0, a.1, b.0, b.1), op, value, fill: 0xFFEB9C }); }
                None => self.toast = "Use >100, <5, =text or ~part of text".into() },
            "replace" => match t.split_once("=>") { Some((f, w)) => { self.snap(); let n = self.sh.find_replace(f.trim(), w.trim(), false); self.toast = format!("Replaced in {n} cells"); } None => self.toast = "Type: find => replacement".into() },
            "note" => { self.snap(); self.sh.set_note(self.sel.0, self.sel.1, t); self.toast = if t.is_empty() { "Note deleted".into() } else { "Note saved (shown as a red corner mark)".into() }; }
            "sort" => { let keys: Vec<(u32, bool)> = t.split(',').filter_map(|p| { let mut w = p.split_whitespace(); let c = col_index(w.next()?)?; Some((c, !matches!(w.next().map(|x| x.to_lowercase()).as_deref(), Some("desc") | Some("descending") | Some("z") | Some("za")))) }).collect();
                let area = self.sel_area(); if keys.is_empty() { self.toast = "Type column letters like B desc, A asc".into(); } else if self.sh.has_merge_in(area.0, area.1, area.2, area.3) { self.toast = "Sorting does not work on ranges with merged cells".into(); } else { self.snap(); let explicit = self.anchor.is_some(); let (r1, c1, r2, c2) = self.sel_area(); self.sh.sort_multi(if explicit { r1 } else { r1 + 1 }, c1, r2, c2, &keys); self.toast = "Sorted".into(); } }
            "dedupe" => { let cols: Vec<u32> = t.split(',').filter_map(|p| col_index(p.trim())).collect(); let (r1, c1, r2, c2) = self.sel_area(); if self.sh.has_merge_in(r1, c1, r2, c2) { self.toast = "Remove Duplicates does not work on ranges with merged cells".into(); return false; } self.snap();
                let header = r2 > r1 && (c1..=c2).all(|c| matches!(self.sh.eval(r1, c), Value::Text(_))) && (c1..=c2).any(|c| matches!(self.sh.eval(r1 + 1, c), Value::Num(_)));
                let n = self.sh.remove_duplicates(r1, c1, r2, c2, &cols, header); self.toast = format!("{n} duplicate rows removed{}", if header { " (first row kept as header)" } else { "" }); }
            "text2col" => { let (d, merge) = match t.to_lowercase().as_str() { "comma" | "," => (",".to_string(), false), "semicolon" | ";" => (";".into(), false), "tab" => ("\t".into(), false), "space" | "" => (" ".into(), true), _ => (t.chars().take(8).collect::<String>(), false) };
                let (a, b) = self.range(); let (r1, r2) = if self.anchor.is_some() { (a.0, b.0) } else { (0, self.sh.dims().0.saturating_sub(1)) }; self.snap(); let n = self.sh.text_to_columns(r1, self.sel.1.min(a.1), r2, &d, merge); self.toast = format!("{n} cells split"); }
            "goal" => { let p: Vec<&str> = t.split(',').map(|x| x.trim()).collect();
                let cell = |x: &str| { let l = x.chars().take_while(|c| c.is_ascii_alphabetic()).count(); Some((x[l..].parse::<u32>().ok()?.checked_sub(1)?, col_index(&x[..l])?)) };
                match (p.first().and_then(|x| cell(x)), p.get(1).and_then(|x| x.parse::<f64>().ok()), p.get(2).and_then(|x| cell(x))) { (Some(tg), Some(v), Some(ch)) => { self.snap(); match self.sh.goal_seek(tg, v, ch) { Ok(x) => self.toast = format!("Goal Seek: {}{} = {}", col_name(ch.1), ch.0 + 1, x), Err(e) => { self.undo.pop(); self.toast = e; } } } _ => self.toast = "Type: target cell, value, changing cell (for example B5, 100, B1)".into() } }
            "find" => { self.find_next(t); return true; }
            _ => {}
        }
        false
    }
    /// Select the next cell (after the current one, wrapping around) whose contents or shown value contain `t`.
    fn find_next(&mut self, t: &str) {
        let q = t.to_lowercase(); if q.is_empty() { return; } let cur = self.sel;
        let mut hits: Vec<(u32, u32)> = self.sh.cells_iter().filter(|(k, raw)| raw.to_lowercase().contains(&q) || self.sh.display(k.0, k.1).to_lowercase().contains(&q)).map(|(k, _)| *k).collect(); hits.sort();
        match hits.iter().find(|k| **k > cur).or(hits.first()).copied() { Some(k) => { self.goto(k.0 as i64, k.1 as i64); self.anchor = None; } None => self.toast = "Not found".into() }
    }
    /// The selected range, or the whole used area when only one cell is selected.
    fn sel_area(&self) -> (u32, u32, u32, u32) { let (a, b) = self.range(); if self.anchor.is_some() && a != b { (a.0, a.1, b.0, b.1) } else { let (rows, cols) = self.sh.dims(); (0, 0, rows.saturating_sub(1), cols.saturating_sub(1)) } }
    fn enabled(&self, id: &str) -> bool { match id { "edit.undo" => !self.undo.is_empty(), "edit.redo" => !self.redo.is_empty(), "chart.delete" => self.chart.is_some(), _ => true } }
    fn run(&mut self, id: &str) {
        if let Some(t) = id.strip_prefix("tab:") { if let Some(t) = TABS.iter().find(|x| **x == t) { self.tab = t; } return; }
        if let Some(i) = id.strip_prefix("sheet:").and_then(|n| n.parse::<usize>().ok()) { self.switch(i); return; }
        self.commit(); let (a, b) = self.range();
        match id {
            "sheet.add" => self.add_sheet(),
            "file.new" => { self.set_book(Workbook::default()); self.path = None; self.dirty = false; self.sel = (0, 0); self.anchor = None; self.sc = (0, 0); self.undo.clear(); self.redo.clear(); self.chart = None; self.edit = None; }
            "palette.open" => self.chrome.open_palette(),
            "cells.merge" => { self.snap(); if self.sh.merge(a.0, a.1, b.0, b.1) { self.sel = a; self.anchor = None; } else { self.toast = "Select two or more cells to merge".into(); } }
            "cells.unmerge" => { self.snap(); if !self.sh.unmerge(a.0, a.1) { self.toast = "The selected cell is not merged".into(); } }
            "table.format" => { self.snap(); let (r1, c1, r2, c2) = self.sel_area(); self.sh.format_as_table(r1, c1, r2, c2); }
            "note.edit" => self.prompt = Some(("note", format!("Note for {}{} (empty = delete):", col_name(self.sel.1), self.sel.0 + 1), self.sh.note(self.sel.0, self.sel.1).unwrap_or("").to_string())),
            "col.autofit" => { self.snap(); for c in a.1..=b.1 { self.sh.autofit_col(c, &|t, bold| measure(t, 13., bold)); } }
            "row.insert" => { self.snap(); self.sh.insert_rows(a.0, b.0 - a.0 + 1); }
            "row.delete" => { self.snap(); self.sh.delete_rows(a.0, b.0 - a.0 + 1); self.sel = (a.0, a.1); self.anchor = None; }
            "col.insert" => { self.snap(); self.sh.insert_cols(a.1, b.1 - a.1 + 1); }
            "col.delete" => { self.snap(); self.sh.delete_cols(a.1, b.1 - a.1 + 1); self.sel = (a.0, a.1); self.anchor = None; }
            "sort.multi" => self.prompt = Some(("sort", "Sort by columns, e.g. B desc, A asc (the first row is kept as a header when nothing is selected):".into(), String::new())),
            "data.dedupe" => self.prompt = Some(("dedupe", "Columns that must differ, e.g. A,C (empty = all columns of the selection):".into(), String::new())),
            "data.text2col" => self.prompt = Some(("text2col", "Split at: comma, semicolon, tab, space, or any text:".into(), "comma".into())),
            "data.goalseek" => self.prompt = Some(("goal", "Set cell, to value, by changing cell - e.g. B5, 100, B1:".into(), String::new())),
            "zoom.in" => self.zoom = (self.zoom + 0.1).min(2.0), "zoom.out" => self.zoom = (self.zoom - 0.1).max(0.5),
            "edit.fillseries" => { self.snap(); self.sh.fill_series(a.0, a.1, b.0.max(a.0 + 1), b.1); }
            "edit.pastevalues" | "edit.pastetranspose" => if let Ok(t) = arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) {
                // text copied inside OmniCel is replaced by the evaluated values of the copied range
                let t = match &self.last_copy { Some((s, r)) if *s == t => self.sh.values_tsv(r.0, r.1, r.2, r.3), _ => t };
                let t = if id == "edit.pastetranspose" { transpose_tsv(&t) } else { t };
                self.snap(); let (rows, cols) = self.sh.paste_tsv(a.0, a.1, &t); self.sel = a; self.anchor = Some((a.0 + rows.saturating_sub(1), a.1 + cols.saturating_sub(1))); },
            "find.open" => self.prompt = Some(("find", "Find (Enter = next match, Esc = close)".into(), String::new())),
            "find.replace" => self.prompt = Some(("replace", "Replace in all cells: find => replacement".into(), String::new())),
            "data.filter" => { if self.sh.filter.is_none() { let area = self.sel_area(); if let Err(e) = self.sh.set_filter(area) { self.toast = e; return; } }
                let vals = self.sh.filter_values(self.sel.1); let sample: Vec<String> = vals.iter().take(8).cloned().collect();
                let cur = self.sh.filter.as_ref().and_then(|f| f.crit.get(&self.sel.1).cloned()).unwrap_or_default();
                self.prompt = Some(("filter", format!("Filter column {}: text, >5, <=10, <>x (empty = remove). Values: {}{}", col_name(self.sel.1), sample.join(", "), if vals.len() > 8 { ", ..." } else { "" }), cur)); }
            "data.validate" => self.prompt = Some(("validate", "Validation for the selection: list a,b,c | whole 1 100 | decimal 0 1 | length 1 20 | none".into(), String::new())),
            "data.invalid" => { let bad = self.sh.invalid_cells(); match bad.first() { Some(&(r, c)) => { self.goto(r as i64, c as i64); self.anchor = None; self.toast = format!("{} cells break their validation rule (first one selected)", bad.len()); } None => self.toast = "All cells follow their validation rules".into() } }
            "data.pivot" => self.prompt = Some(("pivot", "Pivot summary of the selection: group column, value column, sum|count|average [, cross column] - e.g. A, C, sum, B".into(), String::new())),
            "name.define" => { let (a, b) = self.range(); self.prompt = Some(("name", format!("Name for {}:", Sheet::range_text((a.0, a.1, b.0, b.1))), String::new())); }
            "name.delete" => self.prompt = Some(("delname", "Name to delete:".into(), String::new())),
            "name.goto" => self.prompt = Some(("goto", "Go to a name or a cell/range (Qty, B7, C2:D9):".into(), String::new())),
            "name.list" => self.toast = if self.sh.names.is_empty() { "No names defined (Data > Define Name)".into() } else { self.sh.names.iter().map(|(n, r)| format!("{n} = {}", Sheet::range_text(*r))).collect::<Vec<_>>().join("   ") },
            "edit.seriesright" => { self.snap(); self.sh.fill_series_dir(a.0, a.1, b.0, b.1.max(a.1 + 1), false); }
            "file.pdf" => self.export_pdf(),
            "data.unfilter" => { self.snap(); self.sh.clear_filter(); self.sh.hidden.clear(); }
            "cond.add" => self.prompt = Some(("cond", "Highlight cells in the selection: >100   <5   =text   ~part of text".into(), String::new())),
            "cond.clear" => { self.snap(); self.sh.cond.clear(); }
            "view.freeze" => { self.snap(); self.sh.freeze = if self.sh.freeze == (0, 0) { (self.sel.0, self.sel.1) } else { (0, 0) }; }
            "view.freezerow" => { self.snap(); self.sh.freeze = if self.sh.freeze.0 == 1 { (0, self.sh.freeze.1) } else { (1, self.sh.freeze.1) }; }
            "view.freezecol" => { self.snap(); self.sh.freeze = if self.sh.freeze.1 == 1 { (self.sh.freeze.0, 0) } else { (self.sh.freeze.0, 1) }; }
            "file.open" => if let Some(p) = file_dialog(false).pick_file() { self.load(p); }, "file.save" => self.save(false), "file.saveas" => self.save(true),
            "edit.undo" => if let Some(s) = self.undo.pop() { self.redo.push(std::mem::replace(&mut self.sh, s)); self.dirty = true; },
            "edit.redo" => if let Some(s) = self.redo.pop() { self.undo.push(std::mem::replace(&mut self.sh, s)); self.dirty = true; },
            "edit.copy" | "edit.cut" => { let t = self.sh.range_tsv(a.0, a.1, b.0, b.1); self.last_copy = Some((t.clone(), (a.0, a.1, b.0, b.1))); if let Ok(mut cb) = arboard::Clipboard::new() { let _ = cb.set_text(t); } if id == "edit.cut" { self.snap(); self.sh.clear_range(a.0, a.1, b.0, b.1); } }
            "edit.paste" => if let Ok(t) = arboard::Clipboard::new().and_then(|mut cb| cb.get_text()) { self.snap(); let (rows, cols) = self.sh.paste_tsv(a.0, a.1, &t); self.sel = a; self.anchor = Some((a.0 + rows.saturating_sub(1), a.1 + cols.saturating_sub(1))); },
            "edit.selectall" => { let (r, cc) = self.sh.dims(); self.anchor = Some((0, 0)); self.sel = (r.saturating_sub(1), cc.saturating_sub(1)); }
            "edit.autosum" => { self.snap(); if !self.sh.autosum(self.sel.0, self.sel.1) { self.toast = "Select the empty cell below or to the right of the numbers".into(); } }
            "edit.filldown" => { self.snap(); self.sh.fill_down(a.0, a.1, b.0.max(a.0 + 1), b.1); } "edit.fillright" => { self.snap(); self.sh.fill_right(a.0, a.1, b.0, b.1.max(a.1 + 1)); }
            "fmt.bold" => { self.snap(); let on = !(a.0..=b.0).all(|r| (a.1..=b.1).all(|cc| self.sh.fmt(r, cc).bold)); self.sh.update_fmt(a.0, a.1, b.0, b.1, |f| f.bold = on); }
            "view.grid" => self.grid = !self.grid, "view.ribbon" => self.collapsed = !self.collapsed,
            "chart.delete" => if let Some(i) = self.chart.take() { if i < self.sh.charts.len() { self.snap(); self.sh.charts.remove(i); } },
            "sort.asc" | "sort.desc" => { self.snap();
                let ((mut r1, c1), (r2, c2)) = if self.anchor.is_some() { (a, b) } else { ((0, 0), { let d = self.sh.dims(); (d.0.saturating_sub(1), d.1.saturating_sub(1)) }) };
                let header = (c1..=c2).all(|cc| matches!(self.sh.eval(r1, cc), Value::Text(ref t) if !t.is_empty())) && r2 > r1 && (c1..=c2).any(|cc| matches!(self.sh.eval(r1 + 1, cc), Value::Num(_))); if header { r1 += 1; }
                self.sh.sort_rows(r1, c1, r2, c2, self.sel.1.clamp(c1, c2), id == "sort.asc"); }
            _ => { let (r, cc) = (self.sel.0, self.sel.1); let _ = (r, cc);
                if let Some(k) = id.strip_prefix("chart.").and_then(|k| ["bar", "line", "pie"].iter().position(|x| *x == k)) {
                    self.snap(); let kind = [ChartKind::Bar, ChartKind::Line, ChartKind::Pie][k]; let rg = if self.anchor.is_some() { (a.0, a.1, b.0, b.1) } else { let d = self.sh.dims(); (0, 0, d.0.saturating_sub(1), d.1.saturating_sub(1)) };
                    self.sh.charts.push(Chart { kind, range: rg, at: (rg.0, rg.3 + 2), title: self.path.as_ref().and_then(|p| p.file_stem()).and_then(|n| n.to_str()).unwrap_or("Chart").to_string() }); self.chart = Some(self.sh.charts.len() - 1);
                } else if let Some(n) = id.strip_prefix("num.") { let nf = match n { "fixed" => NumFmt::Fixed2, "percent" => NumFmt::Percent, "currency" => NumFmt::Currency, "thousands" => NumFmt::Thousands, "won" => NumFmt::Won, "date" => NumFmt::Date, _ => NumFmt::General }; self.snap(); self.sh.update_fmt(a.0, a.1, b.0, b.1, |f| f.num = nf); }
                else if let Some(n) = id.strip_prefix("fill.") { let v = match n { "yellow" => Some(0xFFF2CC), "green" => Some(0xD9EAD3), "blue" => Some(0xD0E2F3), "red" => Some(0xF4CCCC), _ => None }; self.snap(); self.sh.update_fmt(a.0, a.1, b.0, b.1, |f| f.fill = v); }
                else if let Some(n) = id.strip_prefix("color.") { let v = match n { "red" => Some(0xC00000), "blue" => Some(0x1F4E9E), _ => None }; self.snap(); self.sh.update_fmt(a.0, a.1, b.0, b.1, |f| f.color = v); }
                else if let Some(n) = id.strip_prefix("align.") { let v = match n { "left" => 1, "center" => 2, _ => 3 }; self.snap(); self.sh.update_fmt(a.0, a.1, b.0, b.1, |f| f.align = v); } }
        }
    }
    fn cell_at(&self, x: f32, y: f32) -> Option<(u32, u32)> { if x < HW || y < self.top() || y > self.size.1 - 48. { return None; } let i = ((y - self.top()) / self.rh()) as usize; let n = self.cols_fit(self.size.0 - HW) as usize + 1; let cols = self.cols_list(n); let c = *cols.iter().find(|c| x >= self.col_x(**c) && x < self.col_x(**c) + self.col_w(**c))?; let cell = (*self.rows_list(i + 1).get(i)?, c); Some(self.sh.merge_at(cell.0, cell.1).map_or(cell, |m| (m.0, m.1))) }
    fn chart_rect(&self, ch: &Chart) -> Rect { let x = self.col_x(ch.at.1); let y = self.top() + self.row_pos(ch.at.0) * self.rh(); Rect::new(x, y, x + 420., y + 260.) }
    fn is_on(&self, id: &str) -> bool {
        let (a, b) = self.range(); let all = |f: &dyn Fn(omnicel_core::CellFmt) -> bool| (a.0..=b.0).all(|r| (a.1..=b.1).all(|cc| f(self.sh.fmt(r, cc))));
        match id { "fmt.bold" => all(&|f| f.bold), "view.grid" => self.grid, "view.ribbon" => self.collapsed, "align.left" => all(&|f| f.align == 1), "align.center" => all(&|f| f.align == 2), "align.right" => all(&|f| f.align == 3),
            "num.fixed" => all(&|f| f.num == NumFmt::Fixed2), "num.percent" => all(&|f| f.num == NumFmt::Percent), "num.currency" => all(&|f| f.num == NumFmt::Currency), "num.thousands" => all(&|f| f.num == NumFmt::Thousands), "num.won" => all(&|f| f.num == NumFmt::Won), "num.date" => all(&|f| f.num == NumFmt::Date), _ => false }
    }
    fn draw_chart(&self, cv: &Canvas, ch: &Chart, r: Rect, selected: bool) {
        rrect(cv, r.with_outset((1., 1.)), 6., if selected { 0x2B7FFF } else { 0xC8CFCB }); rrect(cv, r, 5., 0xFFFFFF);
        text(cv, &ch.title, r.left + 12., r.top + 22., 14., true, 0x222222);
        let (labels, series) = self.sh.chart_data(ch); if series.is_empty() || labels.is_empty() { return; }
        let plot = Rect::new(r.left + 40., r.top + 40., r.right - 120., r.bottom - 34.);
        for (i, (name, _)) in series.iter().enumerate() { let y = r.top + 50. + i as f32 * 20.; fill(cv, Rect::new(r.right - 108., y - 9., r.right - 98., y + 1.), PALETTE[i % 6]); text(cv, &name.chars().take(10).collect::<String>(), r.right - 92., y, 11., false, 0x333333); }
        if ch.kind == ChartKind::Pie {
            let vals = &series[0].1; let total: f64 = vals.iter().map(|v| v.max(0.)).sum(); if total <= 0. { return; }
            let d = plot.width().min(plot.height()); let oval = Rect::new(plot.left + 20., plot.top, plot.left + 20. + d, plot.top + d); let mut a = -90f32;
            for (i, v) in vals.iter().enumerate() { let sw = (v.max(0.) / total * 360.) as f32; arc(cv, oval, a, sw, PALETTE[i % 6]); a += sw; text(cv, &labels[i].chars().take(8).collect::<String>(), r.right - 108., r.top + 50. + (series.len() + i) as f32 * 18. + 8., 11., false, 0x333333); }
            return;
        }
        let max = series.iter().flat_map(|s| s.1.iter()).cloned().fold(0f64, f64::max).max(1e-9); let n = labels.len();
        line(cv, (plot.left, plot.bottom), (plot.right, plot.bottom), 0x888888, 1.); line(cv, (plot.left, plot.top), (plot.left, plot.bottom), 0x888888, 1.); text(cv, &Value::Num(max).show(), r.left + 6., plot.top + 4., 10., false, 0x666666);
        let slot = plot.width() / n as f32;
        for (li, l) in labels.iter().enumerate() { text(cv, &l.chars().take(7).collect::<String>(), plot.left + li as f32 * slot + 2., plot.bottom + 14., 10., false, 0x444444); }
        let ns = series.len() as f32;
        for (si, (_, vals)) in series.iter().enumerate() {
            let pts: Vec<(f32, f32)> = vals.iter().enumerate().map(|(i, v)| (plot.left + (i as f32 + 0.5) * slot, plot.bottom - (v.max(0.) / max) as f32 * plot.height())).collect();
            if ch.kind == ChartKind::Bar { for (i, p) in pts.iter().enumerate() { let bw = slot * 0.7 / ns; let x = plot.left + i as f32 * slot + slot * 0.15 + si as f32 * bw; fill(cv, Rect::new(x, p.1, x + bw - 1., plot.bottom), PALETTE[si % 6]); } }
            else { for w in pts.windows(2) { line(cv, w[0], w[1], PALETTE[si % 6], 2.); } for p in &pts { oval(cv, Rect::new(p.0 - 3., p.1 - 3., p.0 + 3., p.1 + 3.), PALETTE[si % 6]); } }
        }
    }
}
impl App for Cel {
    fn tick(&mut self) -> bool { self.autosave(); false }
    fn title(&self) -> String { format!("{}{} - OmniCel {}", self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Untitled"), if self.dirty { " *" } else { "" }, omni_common::BUILD_ID) }
    fn draw(&mut self, cv: &Canvas, w: f32, h: f32) {
        self.size = (w, h); self.hot.clear(); fill(cv, Rect::new(0., 0., w, h), 0xFFFFFF);
        { let name = self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Untitled").to_string(); let mut hot = std::mem::take(&mut self.hot);
          let en = |id: &str| self.enabled(id); self.chrome.draw_title(cv, w, "OmniCel", &name, self.dirty, &items(), &en, self.hover, &|c, s, x, y, sz, b, col| text(c, s, x, y, sz, b, col), &mut hot); self.hot = hot; }
        let tabs: Vec<Tab> = TABS.iter().map(|t| { let mut groups: Vec<Group> = vec![]; for cm in CMDS.iter().filter(|c| c.tab == *t) {
            if groups.last().map_or(true, |g| g.name != cm.group) { groups.push(Group { name: cm.group, btns: vec![] }); }
            groups.last_mut().unwrap().btns.push(Btn { id: cm.id.into(), label: cm.label.into(), icon: cm.icon, on: self.is_on(cm.id), enabled: self.enabled(cm.id) }); }
            Tab { name: t, groups } }).collect();
        let col = Colors { accent: GREEN, bar: 0xF3F5F4, bar2: 0xFFFFFF, line: 0xDDE3DF, ink: 0x222222 };
        let (rb, rw) = ribbon::draw(cv, w, 36., &tabs, self.tab, self.collapsed, self.rscroll, self.hover, &col, &mut self.hot); self.rwidth = rw;
        let top = self.top();
        // formula bar
        fill(cv, Rect::new(0., rb, w, rb + 30.), 0xF3F5F4); text(cv, &format!("{}{}", col_name(self.sel.1), self.sel.0 + 1), 12., rb + 20., 13., true, GREEN); text(cv, "fx", 80., rb + 20., 13., false, 0x888888);
        text(cv, &self.edit.clone().unwrap_or_else(|| self.sh.raw(self.sel.0, self.sel.1).to_string()), 110., rb + 20., 13., false, 0x222222);
        let (vr, vc) = (((h - top - 24.) / self.rh()) as u32 + 1, self.cols_fit(w - HW) + 1);
        let (rows, cols) = (self.rows_list(vr as usize), self.cols_list(vc as usize));
        fill(cv, Rect::new(0., rb + 30., w, top), 0xE9EDEB); fill(cv, Rect::new(0., top, HW, h - 48.), 0xE9EDEB); let ((ra, ca), (rbm, cb)) = self.range();
        for &cc in cols.iter() { let (x, cwid) = (self.col_x(cc), self.col_w(cc)); if x > w { break; } if (ca..=cb).contains(&cc) { fill(cv, Rect::new(x, top - 24., x + cwid, top), 0xCFE5D8); } let nm = col_name(cc); text(cv, &nm, x + (cwid - measure(&nm, 12., true)) / 2., top - 8., 12., true, 0x333333); stroke(cv, Rect::new(x, top - 24., x + cwid, top), 0xC8CFCB, 1.); }
        for (i, &r) in rows.iter().enumerate() { let y = top + i as f32 * self.rh(); if y + self.rh() > h - 48. { break; }
            if (ra..=rbm).contains(&r) { fill(cv, Rect::new(0., y, HW, y + self.rh()), 0xCFE5D8); } text(cv, &(r + 1).to_string(), 8., y + self.rh() * 0.7, 12., true, 0x333333); stroke(cv, Rect::new(0., y, HW, y + self.rh()), 0xC8CFCB, 1.);
            for &cc in cols.iter() { let (x, mut cwid) = (self.col_x(cc), self.col_w(cc)); if x > w { break; }
                // merged cells: the top-left cell is drawn over the whole range, the covered cells are skipped
                let merge = self.sh.merge_at(r, cc); let mut ch = self.rh();
                if let Some(m) = merge { if (r, cc) != (m.0, m.1) { continue; } cwid = self.col_x(m.3) + self.col_w(m.3) - x; ch = (self.row_pos(m.2) - self.row_pos(m.0) + 1.) * self.rh(); }
                let rect = Rect::new(x, y, x + cwid, y + ch); let f = self.sh.fmt(r, cc);
                if let Some(fc) = self.sh.cond_fill(r, cc).or(f.fill) { fill(cv, rect, fc); } if self.grid { stroke(cv, rect, 0xE1E5E3, 1.); }
                if self.sh.note(r, cc).is_some() { let tri = [(rect.right - 8., rect.top), (rect.right, rect.top), (rect.right, rect.top + 8.)]; polygon(cv, &tri, 0xD32F2F); } // note marker
                let v = self.sh.eval(r, cc); if matches!(&v, Value::Text(t) if t.is_empty()) { continue; }
                let s = self.sh.display(r, cc); let fs = 13. * self.zoom; let tw = measure(&s, fs, f.bold);
                let right = match f.align { 1 => false, 2 => false, 3 => true, _ => matches!(v, Value::Num(_)) };
                let tx = if f.align == 2 { x + (cwid - tw) / 2. } else if right { x + cwid - 6. - tw } else { x + 6. };
                cv.save(); cv.clip_rect(rect.with_inset((2., 0.)), None, false); text(cv, &s, tx, y + (if merge.is_some() { ch / 2. + fs * 0.35 } else { self.rh() * 0.7 }), fs, f.bold, if matches!(v, Value::Err(_)) { 0xC0392B } else { f.color.unwrap_or(0x1A1A1A) }); cv.restore(); } }
        { let (fr, fc) = self.sh.freeze; // frozen panes: a green rule after the frozen rows / columns
          if fr > 0 { let y = top + self.row_pos(fr) * self.rh(); fill(cv, Rect::new(HW, y - 1., w, y + 1.), GREEN); } if fc > 0 { let x = HW + self.widths(0, fc); fill(cv, Rect::new(x - 1., top, x + 1., h - 48.), GREEN); } }
        if self.anchor.is_some() { let (x0, y0) = (self.col_x(ca), top + self.row_pos(ra) * self.rh()); let (x1, y1) = (self.col_x(cb) + self.col_w(cb), top + (self.row_pos(rbm) + 1.) * self.rh());
            cv.save(); cv.clip_rect(Rect::new(HW, top, w, h - 48.), None, false); tint(cv, Rect::new(x0, y0, x1, y1), GREEN, 40); stroke(cv, Rect::new(x0, y0, x1, y1), GREEN, 1.5); cv.restore(); }
        let sr = Rect::new(self.col_x(self.sel.1), top + self.row_pos(self.sel.0) * self.rh(), 0., 0.); let sr = match self.sh.merge_at(self.sel.0, self.sel.1) { Some(m) if (m.0, m.1) == self.sel => Rect::new(sr.left, sr.top, self.col_x(m.3) + self.col_w(m.3), top + (self.row_pos(m.2) + 1.) * self.rh()), _ => Rect::new(sr.left, sr.top, sr.left + self.col_w(self.sel.1), sr.top + self.rh()) };
        if let Some(b) = &self.edit { fill(cv, sr, 0xFFFFFF); text(cv, &format!("{b}|"), sr.left + 6., sr.top + self.rh() * 0.7, 13. * self.zoom, false, 0x000000); } stroke(cv, sr, GREEN, 2.);
        cv.save(); cv.clip_rect(Rect::new(HW, top, w, h - 48.), None, false);
        for (i, ch) in self.sh.charts.iter().enumerate() { self.draw_chart(cv, ch, self.chart_rect(ch), self.chart == Some(i)); } cv.restore();
        // sheet tabs (above the status bar)
        { let ty = h - 24. - 24.; fill(cv, Rect::new(0., ty, w, h - 24.), 0xE9EDEA); let mut x = 6.;
          for (i, (n, _)) in self.book.iter().enumerate() { let label = n.clone(); let bw = measure(&label, 12., false) + 24.; let r = Rect::new(x, ty + 2., x + bw, h - 24.);
            if i == self.cur { fill(cv, r, 0xFFFFFF); stroke(cv, Rect::new(r.left, r.top, r.right, r.bottom + 1.), GREEN, 1.); } text(cv, &label, x + 12., ty + 17., 12., i == self.cur, if i == self.cur { GREEN } else { 0x333333 }); self.hot.push((r, format!("sheet:{i}"))); x += bw + 2.; }
          let r = Rect::new(x + 4., ty + 2., x + 28., h - 24.); text(cv, "+", x + 11., ty + 18., 16., true, GREEN); self.hot.push((r, "sheet.add".into())); }
        // status bar: selection statistics (like Excel's status bar)
        fill(cv, Rect::new(0., h - 24., w, h), 0xF3F5F4);
        let nums: Vec<f64> = (ra..=rbm).flat_map(|r| (ca..=cb).map(move |c| (r, c))).filter_map(|(r, c)| if let Value::Num(n) = self.sh.eval(r, c) { Some(n) } else { None }).collect();
        let stat = if nums.len() > 1 { format!("Average: {}    Count: {}    Sum: {}", Value::Num(nums.iter().sum::<f64>() / nums.len() as f64).show(), nums.len(), Value::Num(nums.iter().sum()).show()) } else { format!("{}", self.sh.display(self.sel.0, self.sel.1)) };
        text(cv, &format!("{}    {}", stat, self.toast), 10., h - 8., 12., false, 0x333333);
        if let Some((_, title, txt)) = &self.prompt { let (bw, bx) = (620., (w - 620.) / 2.); rrect(cv, Rect::new(bx - 1., 119., bx + bw + 1., 201.), 9., 0xD0D3D9); rrect(cv, Rect::new(bx, 120., bx + bw, 200.), 8., 0xFFFFFF);
            text(cv, title, bx + 16., 146., 12.5, true, 0x222222); rrect(cv, Rect::new(bx + 14., 156., bx + bw - 14., 184.), 5., 0xF1F3F5); text(cv, &format!("{txt}|"), bx + 22., 176., 14., false, 0x222222); }
        if self.prompt.is_none() { if let Some(cell) = self.cell_at(self.hover.0, self.hover.1) { if let Some(n) = self.sh.note(cell.0, cell.1) { // note tooltip
            let lines: Vec<&str> = n.lines().take(12).collect(); let tw = lines.iter().map(|l| measure(l, 12., false)).fold(80f32, f32::max) + 20.; let (bx, by) = ((self.hover.0 + 14.).min(w - tw - 6.), (self.hover.1 + 18.).min(h - 40. - lines.len() as f32 * 18.));
            rrect(cv, Rect::new(bx - 1., by - 1., bx + tw + 1., by + lines.len() as f32 * 18. + 13.), 5., 0xC8B96A); rrect(cv, Rect::new(bx, by, bx + tw, by + lines.len() as f32 * 18. + 12.), 4., 0xFFF8C6); for (i, l) in lines.iter().enumerate() { text(cv, l, bx + 10., by + 18. + i as f32 * 18., 12., false, 0x333333); } } } }
        { let mut hot = std::mem::take(&mut self.hot); chrome::zoom_bar(cv, w, h, self.zoom, (0.5, 2.0), GREEN, 0x333333, &|c, s, x, y, sz, b, col| text(c, s, x, y, sz, b, col), &mut hot); self.hot = hot; }
        self.chrome.draw_popups(cv, w, h, &items(), self.collapsed, self.hover, &|c, s, x, y, sz, b, col| text(c, s, x, y, sz, b, col), &mut self.hot);
    }
    fn key(&mut self, e: &KeyEvent, m: ModifiersState) {
        match self.chrome.key(e, m, &items()) { Out::Run(id) => { self.run(&id); return; } Out::Done => return, Out::Pass => {} }
        if let Some((kind, _, text)) = self.prompt.as_mut() {
            match &e.logical_key {
                Key::Named(NamedKey::Escape) => self.prompt = None, Key::Named(NamedKey::Backspace) => { text.pop(); }
                Key::Named(NamedKey::Enter) => { let (kind, t) = (*kind, text.trim().to_string()); if !self.apply_prompt(kind, &t) { self.prompt = None; } }
                _ => if !m.control_key() && !m.alt_key() { if let Some(t) = &e.text { text.push_str(t); } },
            }
            return;
        }
        let (r, cc) = (self.sel.0 as i64, self.sel.1 as i64); self.toast.clear();
        if m.control_key() || m.super_key() { if let Key::Character(k) = &e.logical_key { match k.to_lowercase().as_str() {
            "s" => self.run("file.save"), "o" => self.run("file.open"), "n" => self.run("file.new"), "z" => self.run("edit.undo"), "y" => self.run("edit.redo"), "c" => self.run("edit.copy"), "x" => self.run("edit.cut"), "v" => self.run("edit.paste"),
            "a" => self.run("edit.selectall"), "f" => self.run("find.open"), "h" => self.run("find.replace"), "b" => self.run("fmt.bold"), "d" => self.run("edit.filldown"), "r" => self.run("edit.fillright"), _ => {} } } else if matches!(e.logical_key, Key::Named(NamedKey::F1)) { self.run("view.ribbon"); } return; }
        if m.alt_key() { if let Key::Character(k) = &e.logical_key { if k.as_str() == "=" { self.run("edit.autosum"); } } return; }
        match &e.logical_key {
            Key::Named(NamedKey::ArrowUp) => self.step(r - 1, cc, m.shift_key()), Key::Named(NamedKey::ArrowDown) => self.step(r + 1, cc, m.shift_key()), Key::Named(NamedKey::ArrowLeft) => self.step(r, cc - 1, m.shift_key()), Key::Named(NamedKey::ArrowRight) => self.step(r, cc + 1, m.shift_key()),
            Key::Named(NamedKey::Enter) => self.step(r + 1, cc, false), Key::Named(NamedKey::Tab) => self.step(r, cc + 1, false),
            Key::Named(NamedKey::Escape) => { self.edit = None; self.chart = None; } Key::Named(NamedKey::F2) => self.edit = Some(self.sh.raw(self.sel.0, self.sel.1).to_string()),
            Key::Named(NamedKey::Delete) => { if self.chart.is_some() { self.run("chart.delete"); } else { self.snap(); let (a, b) = self.range(); self.sh.clear_range(a.0, a.1, b.0, b.1); } }
            Key::Named(NamedKey::Backspace) => { if let Some(b) = self.edit.as_mut() { b.pop(); } else { self.edit = Some(String::new()); } }
            _ => if let Some(t) = &e.text { if !t.chars().any(char::is_control) { self.edit.get_or_insert_with(String::new).push_str(t); } },
        }
    }
    fn text(&mut self, s: &str) { if let Some((q, _)) = self.chrome.palette.as_mut() { q.push_str(s); } else if let Some((_, _, t)) = self.prompt.as_mut() { t.push_str(s); } else { self.edit.get_or_insert_with(String::new).push_str(s); } }
    fn moved(&mut self, x: f32, y: f32) {
        self.hover = (x, y);
        if let (Some(i), Some((dr, dc))) = (self.chart, self.chart_drag) { if self.drag_pending { self.snap(); self.drag_pending = false; } if let Some(rc) = self.cell_at(x, y) { if let Some(ch) = self.sh.charts.get_mut(i) { ch.at = ((rc.0 as i64 - dr).max(0) as u32, (rc.1 as i64 - dc).max(0) as u32); self.dirty = true; } } }
        else if self.down { if let Some(rc) = self.cell_at(x, y) { self.sel = rc; } }
    }
    fn mouse_up(&mut self) { self.down = false; self.chart_drag = None; self.drag_pending = false; }
    fn wheel(&mut self, dy: f32) {
        if self.hover.1 > 36. && self.hover.1 < 36. + ribbon::TAB_H + ribbon::BODY_H && !self.collapsed { let max = (self.rwidth - self.size.0 + 20.).max(0.); self.rscroll = (self.rscroll - dy * 30.).clamp(0., max); }
        else { self.sc.0 = (self.sc.0 as i64 - dy as i64).max(0) as u32; }
    }
    fn mouse(&mut self, x: f32, y: f32, right: bool) {
        let hit = self.hot.iter().rev().find(|(r, _)| inside(r, (x, y))).map(|h| h.1.clone());
        let in_ribbon = y > chrome::TITLE_H && y < chrome::TITLE_H + ribbon::TAB_H + if self.collapsed { 0. } else { ribbon::BODY_H };
        match self.chrome.mouse(hit.as_deref(), x, y, right, in_ribbon, &|h| cmd(h).is_some()) { Out::Run(id) => { self.run(&id); return; } Out::Done => return, Out::Pass => if right { return; } }
        if self.prompt.take().is_some() { return; }
        if hit.as_deref() == Some("zoom.track") { if let Some(z) = chrome::zoom_at(&self.hot, x, (0.5, 2.0)) { self.zoom = z; } return; }
        if let Some(id) = self.hot.iter().rev().find(|(r, _)| inside(r, (x, y))).map(|h| h.1.clone()) { self.run(&id); return; }
        if let Some(i) = (0..self.sh.charts.len()).rev().find(|&i| inside(&self.chart_rect(&self.sh.charts[i]), (x, y))) {
            self.chart = Some(i); if let Some(rc) = self.cell_at(x, y) { let at = self.sh.charts[i].at; self.chart_drag = Some((rc.0 as i64 - at.0 as i64, rc.1 as i64 - at.1 as i64)); self.drag_pending = true; } return;
        }
        self.chart = None;
        if let Some((r, cc)) = self.cell_at(x, y) { self.goto(r as i64, cc as i64); self.anchor = Some((r, cc)); self.down = true; }
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let chrome = Chrome::new(GREEN, config::config_dir().join("omnicel-qat.txt"), &["file.save", "edit.undo", "edit.redo"], &QAT_OPTIONS, "view.ribbon", &|l| cmd(l).is_some());
    let mut a = Cel { chrome, sh: Sheet::default(), book: vec![("Sheet1".into(), Sheet::default())], cur: 0, path: None, sel: (0, 0), anchor: None, edit: None, sc: (0, 0), dirty: false, toast: String::new(), undo: vec![], redo: vec![], down: false, hot: vec![], hover: (0., 0.), size: (1180., 760.),
        tab: "Home", collapsed: false, rscroll: 0., rwidth: 0., grid: true, chart: None, chart_drag: None, drag_pending: false, zoom: 1.0, prompt: None, last_copy: None, last_autosave: std::time::Instant::now() };
    if let Some(p) = std::env::args().nth(1) { a.load(PathBuf::from(p)); }
    else if let Ok(b) = std::fs::read(config::autosave_path("omnicel", "omc")) { if let Ok(w) = omnicel_core::open::load("omc", &b) { a.set_book(w); a.dirty = true; a.toast = "Recovered unsaved work (autosave)".into(); } }
    run(a, "OmniCel")
}
fn sheet_pdf(sh: &Sheet, name: &str) -> (Vec<u8>, usize) {
    let (pw, ph, m, k, rh) = (842f32, 595f32, 36f32, 0.75f32, 18f32); let (rows, cols) = sh.dims(); let (rows, cols) = (rows.max(1), cols.max(1));
    let cw: Vec<f32> = (0..cols).map(|c| sh.col_width(c) * k).collect(); let vis: Vec<u32> = (0..rows).filter(|r| !sh.hidden.contains(r)).collect();
    let mut chunks: Vec<Vec<u32>> = vec![vec![]]; let mut w = 0.; for c in 0..cols { if w + cw[c as usize] > pw - 2. * m && !chunks.last().unwrap().is_empty() { chunks.push(vec![]); w = 0.; } chunks.last_mut().unwrap().push(c); w += cw[c as usize]; }
    let per = (((ph - 2. * m - 14.) / rh).floor() as usize).max(1); let mut buf: Vec<u8> = vec![]; let mut pages = 0usize;
    { let mut doc = skia_safe::pdf::new_document(&mut buf, None);
      for rs in vis.chunks(per) { for cc in &chunks {
        let mut page = doc.begin_page((pw, ph), None); pages += 1;
        { let cv = page.canvas(); let mut y = m;
          for &r in rs { let mut x = m; for &c in cc { let f = sh.fmt(r, c); let rect = Rect::new(x, y, x + cw[c as usize], y + rh);
              if let Some(fc) = f.fill { fill(cv, rect, fc); } stroke(cv, rect, 0xBFC5CE, 0.5);
              let s = sh.display(r, c); if !s.is_empty() { cv.save(); cv.clip_rect(rect, None, true); let tw = measure(&s, 10., f.bold); let right = f.align == 3 || (f.align == 0 && matches!(sh.eval(r, c), Value::Num(_)));
                  let tx = if f.align == 2 { x + (rect.width() - tw) / 2. } else if right { x + rect.width() - tw - 3. } else { x + 3. }; text(cv, &s, tx, y + 13., 10., f.bold, f.color.unwrap_or(0x222222)); cv.restore(); }
              x += cw[c as usize]; } y += rh; }
          text(cv, &format!("{name}   page {pages}"), m, ph - m + 14., 8., false, 0x888888); }
        doc = page.end_page(); } }
      doc.close(); }
    (buf, pages)
}

#[cfg(test)]
mod tests { use super::*;
    #[test] fn sheet_pdf_paginates_and_keeps_text() {
        let mut sh = Sheet::default(); for r in 0..80 { sh.set(r, 0, &format!("row {r} 한글")); sh.set(r, 1, &r.to_string()); } for c in 0..12 { sh.set(0, c + 2, &format!("col{c}")); } sh.hidden.insert(5);
        let (b, n) = sheet_pdf(&sh, "Data"); assert!(n >= 4, "{n} pages (rows and columns continue on more pages)"); assert_eq!(&b[..5], b"%PDF-");
        if let Ok(f) = std::env::var("OMNI_PDF_OUT") { std::fs::write(f, &b).unwrap(); } }
    #[test] fn transpose() { assert_eq!(transpose_tsv("a\tb\tc\nd\te\n"), "a\td\nb\te\nc\t"); }
    #[test] fn command_icons_exist() { for c in CMDS { assert!(has_icon(c.icon), "{} -> {}", c.id, c.icon); } for t in TABS { assert!(CMDS.iter().any(|c| c.tab == t), "{t}"); } }
}
