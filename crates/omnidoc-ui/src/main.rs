// SPDX-License-Identifier: GPL-3.0-only
//! OmniDoc desktop UI. OS-native window (winit) + native dialogs/clipboard/IME, drawn with Skia.
//! Layout = Word 365 (title-bar search, tabbed ribbon, style gallery) + LibreOffice/Word Navigation pane
//! + WPS-style familiarity + Google Docs/VS Code (command palette, find bar) + Word "Focus" mode.
use omnidoc_core::{cmd, edit::Editor, formats, model::*, spell::Dict};
use skia_safe::{surfaces, textlayout::*, Color, Data, Font, FontMgr, FontStyle, Image as SkImage, Paint, PaintStyle, Path, Rect};
use omni_common::config;
use omni_shell::chrome::{self, Chrome, Item, Out};
use omni_shell::{icon, inside as hit_in};
use std::{cell::RefCell, collections::HashMap, num::NonZeroU32, path::PathBuf, sync::Arc, time::{Duration, Instant}};
use winit::{
    dpi::{LogicalPosition, LogicalSize}, event::*, event_loop::{ControlFlow, EventLoop}, keyboard::{Key, ModifiersState, NamedKey}, window::Window,
};

struct Theme { bg: u32, paper: u32, ink: u32, bar: u32, bar2: u32, accent: u32, line: u32 }
const LIGHT: Theme = Theme { bg: 0xE6E8EC, paper: 0xFFFFFF, ink: 0x1F2328, bar: 0xF5F6F8, bar2: 0xFFFFFF, accent: 0x2B579A, line: 0xD0D3D9 };
const DARK: Theme = Theme { bg: 0x1B1C1F, paper: 0x2A2B2F, ink: 0xE8E9EB, bar: 0x2B2D31, bar2: 0x232428, accent: 0x6B9BF2, line: 0x3C3E44 };
const FAMS: &[&str] = &["Noto Sans CJK KR", "Noto Sans KR", "Malgun Gothic", "Apple SD Gothic Neo", "Segoe UI", "Helvetica Neue", "Arial", "Noto Sans", "sans-serif"];
const MONO: &[&str] = &["Consolas", "Menlo", "DejaVu Sans Mono", "Noto Sans Mono CJK KR", "monospace"];
fn col(c: u32) -> Color { Color::from_argb(255, (c >> 16) as u8, (c >> 8) as u8, c as u8) }
fn u16len(s: &str) -> usize { s.chars().map(char::len_utf16).sum() }
fn u16of(s: &str, chars: usize) -> usize { s.chars().take(chars).map(char::len_utf16).sum() }
fn charof(s: &str, u: usize) -> usize { let (mut n, mut k) = (0, 0); for c in s.chars() { if n >= u { break; } n += c.len_utf16(); k += 1; } k }
fn inside(r: &Rect, p: (f32, f32)) -> bool { p.0 >= r.left && p.0 <= r.right && p.1 >= r.top && p.1 <= r.bottom }

thread_local! { static IMGS: RefCell<HashMap<usize, Option<SkImage>>> = RefCell::new(HashMap::new()); }
/// Draw an embedded picture, decoding it once (cached by the address of its shared bytes).
const QAT_OPTIONS: [&str; 5] = ["file.new", "file.open", "file.save", "edit.undo", "edit.redo"];
/// Commands as the shared chrome sees them (quick access toolbar buttons, command palette).
fn items() -> Vec<Item> { cmd::COMMANDS.iter().map(|c| Item { id: c.id, label: c.title, icon: cmd::icon(c.id), tab: c.tab }).collect() }
/// Opens http(s)/mailto addresses with the system browser; any other scheme is ignored.
fn open_url(u: &str) {
    if !(u.starts_with("http://") || u.starts_with("https://") || u.starts_with("mailto:")) { return; }
    #[cfg(target_os = "windows")] { let _ = std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", u]).spawn(); }
    #[cfg(target_os = "macos")] { let _ = std::process::Command::new("open").arg(u).spawn(); }
    #[cfg(all(unix, not(target_os = "macos")))] { let _ = std::process::Command::new("xdg-open").arg(u).spawn(); }
}
/// File dialog whose type list starts with "Documents" (every supported extension) followed by one entry per format.
fn file_dialog(save: bool) -> rfd::FileDialog {
    let ok = |f: &(&str, &str, bool, bool)| if save { f.3 } else { f.2 }; let all: Vec<&str> = formats::FORMATS.iter().filter(|f| ok(f)).map(|f| f.0).collect();
    let mut d = rfd::FileDialog::new().add_filter("Documents", &all); for f in formats::FORMATS.iter().filter(|f| ok(f)) { d = d.add_filter(f.1, &[f.0]); } d
}
fn draw_img(c: &skia_safe::Canvas, img: &Image, r: Rect) {
    IMGS.with(|m| { let mut m = m.borrow_mut(); let e = m.entry(Arc::as_ptr(&img.data) as usize).or_insert_with(|| SkImage::from_encoded(Data::new_copy(&img.data)));
        if let Some(i) = e { c.draw_image_rect(&*i, None, r, &Paint::default()); } });
}
/// Red wavy underline for a misspelled word.
fn squiggle(c: &skia_safe::Canvas, r: Rect) {
    let mut p = Paint::default(); p.set_anti_alias(true); p.set_style(PaintStyle::Stroke); p.set_stroke_width(1.2); p.set_color(Color::from_rgb(0xD0, 0x30, 0x30));
    let (mut path, y, mut x, mut up) = (Path::new(), r.bottom - 1., r.left, true); path.move_to((x, y));
    while x < r.right { x = (x + 3.).min(r.right); path.line_to((x, if up { y - 2. } else { y })); up = !up; }
    c.draw_path(&path, &p);
}
struct App {
    ed: Editor, path: Option<PathBuf>, dark: bool, tab: &'static str, ribbon: bool, nav: bool, focus: bool, zoom: f32, scroll: f32, follow: bool,
    chrome: Chrome, symbols: Option<usize>, manuscript: bool, prompt: Option<(&'static str, String, String)>, find: Option<(String, String, bool, bool)>, preedit: String, mods: ModifiersState, mouse: (f32, f32), drag: bool,
    toast: String, fc: FontCollection, hot: Vec<(Rect, String)>, lay: Vec<(Paragraph, f32)>, page_x: f32, view_h: f32, win_w: f32, win_h: f32, sf: f32, ime_pos: (f32, f32),
    recent: Vec<String>, ctx: Option<(f32, f32)>, marks: bool, stats: bool, ribbon_scroll: f32, ribbon_w: f32, last_click: (Instant, (f32, f32), u8), last_autosave: Instant,
    spell: Option<Dict>, spell_on: bool, ctx_extra: Vec<String>,
}
impl App {
    fn new() -> Self {
        let mut fc = FontCollection::new(); fc.set_default_font_manager(FontMgr::default(), None);
        App { ed: Editor::new(Doc::default()), path: None, dark: false, tab: "Home", ribbon: true, nav: true, focus: false, zoom: 1.0, scroll: 0.0, follow: false,
            chrome: Chrome::new(0x2B579A, config::config_dir().join("omnidoc-qat.txt"), &["file.save", "edit.undo", "edit.redo"], &QAT_OPTIONS, "view.ribbon", &|l| cmd::COMMANDS.iter().any(|c| c.id == l)), symbols: None, manuscript: false, prompt: None, find: None, preedit: String::new(), mods: ModifiersState::empty(), mouse: (0., 0.), drag: false, toast: String::new(), fc, hot: vec![], lay: vec![],
            page_x: 0., view_h: 0., win_w: 1280., win_h: 820., sf: 1.0, ime_pos: (0., 0.),
            recent: config::recent_load("omnidoc"), ctx: None, marks: false, stats: false, ribbon_scroll: 0., ribbon_w: 0., last_click: (Instant::now(), (0., 0.), 0), last_autosave: Instant::now(),
            spell: Dict::load_default(&[config::config_dir().join("dictionary.txt"), config::config_dir().join("omnidoc-user-dict.txt")]), spell_on: true, ctx_extra: vec![] }
    }
    fn th(&self) -> &'static Theme { if self.dark { &DARK } else { &LIGHT } }
    fn ui_font(&self, size: f32, bold: bool) -> Font {
        let m = FontMgr::default(); let st = if bold { FontStyle::bold() } else { FontStyle::normal() };
        let tf = FAMS.iter().find_map(|f| m.match_family_style(f, st)).or_else(|| m.legacy_make_typeface(None, st)).expect("no system fonts");
        Font::new(tf, size)
    }
    /// Build the Skia paragraph for one document paragraph. Table cells are separated by placeholders sized so that
    /// cells line up in `ncols` equal columns; an image paragraph is a single placeholder of the picture's size.
    fn build(&self, p: &Para, w: f32, pre: Option<usize>, ncols: usize) -> Paragraph {
        let (size, bold) = match p.style { Style::Title => (30., true), Style::H1 => (24., true), Style::H2 => (19., true), Style::H3 => (16., true), Style::Code => (13., false), _ => (14.5, false) };
        let mut ps = ParagraphStyle::new();
        ps.set_text_align(match p.align { Align::Left => TextAlign::Left, Align::Center => TextAlign::Center, Align::Right => TextAlign::Right, Align::Justify => TextAlign::Justify });
        let mut b = ParagraphBuilder::new(&ps, &self.fc);
        let ink = self.th().ink; let colw = w / ncols.max(1) as f32; let mut cell_w = 0f32;
        let mut put = |b: &mut ParagraphBuilder, r: &Run, ul: bool| {
            let px0 = r.size.map_or(size, |s| s as f32) * self.zoom * 1.333; let px = if r.script != 0 { px0 * 0.65 } else { px0 }; let fcolor = r.color.unwrap_or(if r.link.is_some() { 0x0563C1 } else { ink });
            let mut t = TextStyle::new(); t.set_font_size(px); t.set_color(col(fcolor));
            match r.font.as_deref().filter(|n| !n.is_empty()) {
                Some(n) if p.style != Style::Code => { let mut fam: Vec<&str> = vec![n]; fam.extend_from_slice(FAMS); t.set_font_families(&fam); }
                _ => { t.set_font_families(if p.style == Style::Code { MONO } else { FAMS }); }
            }
            // superscript raises the smaller text, subscript lowers it (Skia: positive shift = down)
            match r.script { 1 => { t.set_baseline_shift(-px0 * 0.38); } 2 => { t.set_baseline_shift(px0 * 0.12); } _ => {} }
            if let Some(hc) = r.highlight { let mut bp = Paint::default(); bp.set_color(col(hc)); t.set_background_paint(&bp); }
            t.set_font_style(match (bold || r.bold, r.italic) { (true, true) => FontStyle::bold_italic(), (true, false) => FontStyle::bold(), (false, true) => FontStyle::italic(), _ => FontStyle::normal() });
            let mut deco = TextDecoration::NO_DECORATION; if r.underline || ul || r.link.is_some() { deco |= TextDecoration::UNDERLINE; } if r.strike { deco |= TextDecoration::LINE_THROUGH; }
            if deco != TextDecoration::NO_DECORATION { t.set_decoration_type(deco); t.set_decoration_color(col(fcolor)); }
            if let Some(sp) = p.spacing { t.set_height(sp as f32 / 100. * 1.2); t.set_height_override(true); }
            if let Some(ls) = r.spacing { t.set_letter_spacing(ls as f32 * 0.5 * 1.333 * self.zoom); }
            b.push_style(&t);
            if p.table && r.text.contains('\t') {
                for (i, part) in r.text.split('\t').enumerate() {
                    if i > 0 { b.add_placeholder(&PlaceholderStyle::new((colw - cell_w).max(14.), px * 0.95, PlaceholderAlignment::Baseline, TextBaseline::Alphabetic, 0.)); cell_w = 0.; }
                    b.add_text(part); cell_w += omni_shell::measure(part, px, bold || r.bold);
                }
            } else { b.add_text(&r.text); if p.table { cell_w += omni_shell::measure(&r.text, px, bold || r.bold); } }
            b.pop();
        };
        if let Some(img) = &p.image {
            let dw = (img.w.max(1) as f32 * self.zoom).min(w); let dh = img.h as f32 * dw / img.w.max(1) as f32;
            b.add_placeholder(&PlaceholderStyle::new(dw, dh.max(8.), PlaceholderAlignment::Baseline, TextBaseline::Alphabetic, 0.));
        } else {
            let (a, rest) = match pre { Some(o) if !self.preedit.is_empty() => { let (a, r) = p.split(o); (a, Some(r)) } _ => (p.runs.clone(), None) };
            for r in &a { put(&mut b, r, false); }
            if let Some(rest) = rest { put(&mut b, &Run { text: self.preedit.clone(), ..self.ed.fmt_at(self.ed.cur) }, true); for r in &rest { put(&mut b, r, false); } }
            if p.is_empty() && self.preedit.is_empty() { put(&mut b, &Run::plain(" "), false); }
        }
        let mut para = b.build(); para.layout(w); para
    }
    fn ncols(&self, i: usize) -> usize { self.ed.table_block(i).map_or(1, |(s, e)| (s..=e).map(|k| self.ed.doc.paras[k].cells().len()).max().unwrap_or(1)) }
    /// Left margin of paragraph `i` in pixels at the current zoom.
    fn lx(&self, i: usize) -> f32 { self.ed.doc.paras.get(i).map_or(0., |p| p.left as f32 * 1.333 * self.zoom) }
    fn locate(&self, pos: (usize, usize)) -> (f32, f32, f32) {
        let (para, top) = &self.lay[pos.0]; let t = self.ed.doc.paras[pos.0].text();
        let mut u = u16of(&t, pos.1); if pos.0 == self.ed.cur.0 { u += u16len(&self.preedit); }
        if t.is_empty() && self.preedit.is_empty() { return (self.lx(pos.0), *top, para.height()); }
        let r = if u == 0 { para.get_rects_for_range(0..1, RectHeightStyle::Max, RectWidthStyle::Tight).first().map(|b| (b.rect.left, b.rect)) }
                else { para.get_rects_for_range(u - 1..u, RectHeightStyle::Max, RectWidthStyle::Tight).first().map(|b| (b.rect.right, b.rect)) };
        r.map_or((self.lx(pos.0), *top, para.height()), |(x, r)| (x + self.lx(pos.0), top + r.top, r.height()))
    }
    fn hit(&self, x: f32, y: f32) -> (usize, usize) {
        for (i, (p, top)) in self.lay.iter().enumerate() {
            if y < top + p.height() || i + 1 == self.lay.len() {
                let t = self.ed.doc.paras[i].text(); let u = p.get_glyph_position_at_coordinate((x - self.lx(i), y - top)).position.max(0) as usize;
                return (i, charof(&t, u).min(t.chars().count()));
            }
        }
        (0, 0)
    }
    fn open(&mut self) {
        if let Some(p) = file_dialog(false).pick_file() { self.open_path(p); }
    }
    fn open_path(&mut self, p: PathBuf) {
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| formats::load(&ext, &d)) {
            Ok(d) => { self.ed = Editor::new(d); self.add_recent(&p); self.path = Some(p); self.scroll = 0.; self.toast = "Opened".into(); }
            Err(e) => self.toast = e,
        }
    }
    fn add_recent(&mut self, p: &std::path::Path) { config::recent_push(&mut self.recent, &p.to_string_lossy(), 8); config::recent_save("omnidoc", &self.recent); }
    /// Write an autosave copy every 30 s while there are unsaved changes.
    fn autosave(&mut self) {
        if self.ed.dirty && self.last_autosave.elapsed() > Duration::from_secs(30) {
            let p = config::autosave_path("omnidoc", "omd"); if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
            if let Ok(b) = formats::save("omd", &self.ed.doc) { let _ = std::fs::write(p, b); }
            self.last_autosave = Instant::now();
        }
    }
    fn save(&mut self, as_new: bool) {
        if self.path.is_none() || as_new {
            match file_dialog(true).set_file_name("document.omd").save_file() { Some(p) => self.path = Some(p), None => return }
        }
        let mut p = self.path.clone().unwrap(); if p.extension().is_none() { p.set_extension("omd"); self.path = Some(p.clone()); } // the "Documents" filter does not add an extension
        let ext = p.extension().and_then(|e| e.to_str()).unwrap_or("omd").to_lowercase();
        match formats::save(&ext, &self.ed.doc).and_then(|d| std::fs::write(&p, d).map_err(|e| e.to_string())) {
            Ok(()) => { self.ed.dirty = false; self.add_recent(&p); let _ = std::fs::remove_file(config::autosave_path("omnidoc", "omd")); let w = formats::save_warnings(&ext, &self.ed.doc); self.toast = if w.is_empty() { "Saved".into() } else { format!("Saved ({})", w.join("; ")) } } Err(e) => self.toast = e,
        }
    }
    fn run(&mut self, id: &str) {
        if let Some(ch) = id.strip_prefix("sym:") { self.ed.insert(ch); return; }
        if let Some(i) = id.strip_prefix("sym.tab:").and_then(|n| n.parse::<usize>().ok()) { self.symbols = Some(i); return; }
        if let Some(t) = id.strip_prefix("tab:") { self.tab = ["File", "Home", "Insert", "Layout", "Review", "View"].into_iter().find(|x| *x == t).unwrap_or("Home"); return; }
        if let Some(w) = id.strip_prefix("spell:fix:") { self.ed.select_word(); self.ed.insert(w); self.follow = true; return; }
        if let Some(w) = id.strip_prefix("spell:add:") { if let Some(d) = self.spell.as_mut() { d.add(w); } let f = config::config_dir().join("omnidoc-user-dict.txt"); let _ = std::fs::create_dir_all(config::config_dir()); let old = std::fs::read_to_string(&f).unwrap_or_default(); let _ = std::fs::write(f, format!("{old}{w}\n")); self.toast = format!("Added \"{w}\" to the dictionary"); return; }
        if let Some(i) = id.strip_prefix("recent:").and_then(|x| x.parse::<usize>().ok()) { if let Some(p) = self.recent.get(i).cloned() { self.open_path(PathBuf::from(p)); } return; }
        match id {
            "insert.symbol" => self.symbols = if self.symbols.is_some() { None } else { Some(0) },
            "edit.pasteplain" => if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) { self.ed.insert_plain(&t); },
            "link.set" => { let cur = self.ed.link_at(self.ed.cur).unwrap_or_else(|| "https://".into()); self.prompt = Some(("link", "Link address (empty = cancel)".into(), cur)); }
            "file.pdf" => self.export_pdf(),
            "header.edit" => self.prompt = Some(("header", "Header text ({page} = page number, {pages} = number of pages)".into(), self.ed.doc.header.clone())),
            "font.name" => { let cur = self.ed.font_at_cursor().unwrap_or_default(); self.prompt = Some(("font", "Font family (empty = default)".into(), cur)); }
            "para.before" => { let v = self.ed.doc.paras.get(self.ed.cur.0).and_then(|p| p.before).unwrap_or(0); self.prompt = Some(("before", "Space before paragraph in points (0 = none)".into(), v.to_string())); }
            "para.after" => { let v = self.ed.doc.paras.get(self.ed.cur.0).and_then(|p| p.after).unwrap_or(0); self.prompt = Some(("after", "Space after paragraph in points (0 = none)".into(), v.to_string())); }
            "doc.props" => { let d = &self.ed.doc.props; self.prompt = Some(("props", "Title | Author | Subject | Keywords".into(), format!("{} | {} | {} | {}", d.title, d.author, d.subject, d.keywords))); }
            "view.fitwidth" | "view.fitpage" => { let (pw, ph, _) = self.page_px(); let (w, h) = (self.win_w, self.win_h); let nav = if self.nav && !self.focus { 230. } else { 0. };
                let zw = (w - nav - 48.) / pw.max(1.); let zh = (h - self.body_top() - 24. - 60.) / ph.max(1.);
                self.zoom = (if id == "view.fitwidth" { zw } else { zw.min(zh) }).clamp(0.5, 3.); self.scroll = 0.; }
            "footer.edit" => self.prompt = Some(("footer", "Footer text ({page} = page number, {pages} = number of pages)".into(), self.ed.doc.footer.clone())),
            "view.manuscript" => { self.manuscript = !self.manuscript; self.toast = if self.manuscript { "Manuscript paper view (read only, Esc to leave)".into() } else { String::new() }; }
            "file.new" => { self.ed = Editor::new(Doc::default()); self.path = None; self.manuscript = false; }
            "file.open" => self.open(), "file.save" => self.save(false), "file.saveas" => self.save(true),
            "view.outline" => self.nav = !self.nav, "view.focus" => self.focus = !self.focus, "view.dark" => self.dark = !self.dark,
            "view.ribbon" => self.ribbon = !self.ribbon, "view.zoomin" | "zoom.in" => self.zoom = (self.zoom + 0.1).min(3.), "view.zoomout" | "zoom.out" => self.zoom = (self.zoom - 0.1).max(0.5),
            "find.open" => self.find = Some((self.ed.selected_text(), String::new(), false, false)),
            "find.regex" => match self.find.as_mut() { Some(f) => f.3 = !f.3, None => self.find = Some((String::new(), String::new(), false, true)) },
            "view.marks" => self.marks = !self.marks, "image.insert" => self.insert_image(), "spell.toggle" => self.toggle_spell(), "tools.stats" => self.stats = !self.stats, "palette.open" => self.chrome.open_palette(),
            "edit.copy" | "edit.cut" => { let t = self.ed.selected_text(); if !t.is_empty() { if let Ok(mut c) = arboard::Clipboard::new() { let _ = c.set_text(t); } if id == "edit.cut" { self.ed.delete_selection(); } } }
            "edit.paste" => if let Ok(t) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) { self.ed.insert(&t); },
            _ => { cmd::exec(&mut self.ed, id); if !self.ed.msg.is_empty() { self.toast = std::mem::take(&mut self.ed.msg); } }
        }
        self.follow = true;
    }
    fn apply_prompt(&mut self, kind: &str, t: &str) {
        match kind {
            "link" => if !t.is_empty() { let u = if t.contains(':') { t.to_string() } else { format!("https://{t}") }; self.ed.set_link(Some(u)); },
            "header" => self.ed.set_header(t), "footer" => self.ed.set_footer(t),
            "font" => self.ed.set_font(Some(t.to_string())),
            "before" => if let Ok(v) = t.parse::<u16>() { self.ed.set_space_before(v); },
            "after" => if let Ok(v) = t.parse::<u16>() { self.ed.set_space_after(v); },
            "props" => { let mut it = t.split('|').map(|x| x.trim().to_string()); self.ed.set_props(omnidoc_core::model::Props { title: it.next().unwrap_or_default(), author: it.next().unwrap_or_default(), subject: it.next().unwrap_or_default(), keywords: it.next().unwrap_or_default() }); }
            _ => {}
        }
    }
    fn key(&mut self, e: &KeyEvent) {
        if e.state != ElementState::Pressed { return; }
        let shift = self.mods.shift_key();
        if self.stats && matches!(e.logical_key, Key::Named(NamedKey::Escape)) { self.stats = false; return; }
        match self.chrome.key(e, self.mods, &items()) { Out::Run(id) => { self.run(&id); return; } Out::Done => return, Out::Pass => {} }
        if self.symbols.is_some() && matches!(e.logical_key, Key::Named(NamedKey::Escape)) { self.symbols = None; return; }
        if let Some((kind, _, text)) = self.prompt.as_mut() {
            match &e.logical_key {
                Key::Named(NamedKey::Escape) => self.prompt = None,
                Key::Named(NamedKey::Backspace) => { text.pop(); }
                Key::Named(NamedKey::Enter) => { let (kind, t) = (*kind, text.trim().to_string()); self.prompt = None; self.apply_prompt(kind, &t); }
                _ => if !self.mods.control_key() && !self.mods.alt_key() { if let Some(t) = &e.text { text.push_str(t); } },
            }
            return;
        }
        if self.manuscript && !(self.mods.control_key() || self.mods.super_key()) {
            match &e.logical_key { Key::Named(NamedKey::Escape) => self.manuscript = false, Key::Named(NamedKey::PageDown) => self.scroll += self.view_h * 0.9, Key::Named(NamedKey::PageUp) => self.scroll = (self.scroll - self.view_h * 0.9).max(0.), _ => {} }
            return;
        }
        if let Some((q, r, f2, rx)) = self.find.as_mut() {
            let field = |q: &mut String, r: &mut String, f2: bool| if f2 { r as *mut String } else { q as *mut String };
            let rx = *rx;
            match &e.logical_key {
                Key::Named(NamedKey::Escape) => { self.find = None; return }
                Key::Named(NamedKey::Tab) => { *f2 = !*f2; return }
                Key::Named(NamedKey::Enter) => { let (qq, rr) = (q.clone(), r.clone());
                    if self.mods.control_key() { match if rx { self.ed.replace_all_regex(&qq, &rr, false) } else { Ok(self.ed.replace_all(&qq, &rr, false)) } { Ok(n) => self.toast = format!("Replaced {n}"), Err(e) => self.toast = e } }
                    else { if self.mods.shift_key() && self.ed.range().is_some() { self.ed.insert(&rr); } match if rx { self.ed.find_next_regex(&qq, false) } else { Ok(self.ed.find_next(&qq, false)) } { Ok(true) => {} Ok(false) => self.toast = "Not found".into(), Err(e) => self.toast = e } }
                    self.follow = true; return }
                Key::Named(NamedKey::Backspace) => { unsafe { (*field(q, r, *f2)).pop(); } return }
                _ => if !self.mods.control_key() && !self.mods.alt_key() { if let Some(t) = &e.text { unsafe { (*field(q, r, *f2)).push_str(t); } return } },
            }
        }
        let name = match &e.logical_key { Key::Character(c) => c.to_uppercase(), Key::Named(NamedKey::F1) => "F1".into(), Key::Named(NamedKey::F9) => "F9".into(), Key::Named(NamedKey::F11) => "F11".into(), _ => String::new() };
        if !name.is_empty() {
            let mut s = String::new(); if self.mods.control_key() || self.mods.super_key() { s += "Ctrl+" } if self.mods.alt_key() { s += "Alt+" } if shift { s += "Shift+" } s += &name;
            if let Some(c) = cmd::COMMANDS.iter().find(|c| c.keys == s) { let id = c.id; self.run(id); return; }
            if self.mods.control_key() || self.mods.super_key() { return; }
        }
        let ed = &mut self.ed; self.follow = true;
        match &e.logical_key {
            Key::Named(NamedKey::Enter) => { if !ed.accept_completion() { ed.autocorrect(); ed.insert("\n"); } } Key::Named(NamedKey::Backspace) => ed.backspace(), Key::Named(NamedKey::Delete) => ed.delete(),
            Key::Named(NamedKey::Tab) => { if !ed.table_tab(shift) { if shift { ed.indent(-1) } else { ed.insert("    ") } } }
            Key::Named(NamedKey::ArrowLeft) => { let p = ed.left(); ed.mv(p, shift) } Key::Named(NamedKey::ArrowRight) => { let p = ed.right(); ed.mv(p, shift) }
            Key::Named(NamedKey::ArrowUp) | Key::Named(NamedKey::ArrowDown) if !self.lay.is_empty() => {
                let up = matches!(e.logical_key, Key::Named(NamedKey::ArrowUp)); let (x, y, h) = self.locate(self.ed.cur);
                let p = self.hit(x, if up { y - h * 0.5 } else { y + h * 1.5 }); self.ed.mv(p, shift);
            }
            Key::Named(NamedKey::Home) => { let c = ed.cur; ed.mv((c.0, 0), shift) } Key::Named(NamedKey::End) => { let c = ed.cur; let l = ed.doc.paras[c.0].len(); ed.mv((c.0, l), shift) }
            Key::Named(NamedKey::PageDown) => self.scroll += self.view_h * 0.9, Key::Named(NamedKey::PageUp) => self.scroll = (self.scroll - self.view_h * 0.9).max(0.),
            _ => if let Some(t) = &e.text { if !t.chars().any(char::is_control) && !self.mods.alt_key() { if t.as_str() == " " { ed.autocorrect(); } ed.insert(t); } },
        }
    }
    fn click(&mut self) {
        let m = self.mouse;
        if self.stats { self.stats = false; return; }
        { let hit = self.hot.iter().rev().find(|(r, _)| hit_in(r, m)).map(|x| x.1.clone());
          match self.chrome.mouse(hit.as_deref(), m.0, m.1, false, false, &|_| false) { Out::Run(id) => { self.run(&id); return; } Out::Done => return, Out::Pass => {} } }
        if self.ctx.take().is_some() {
            if let Some(id) = self.hot.iter().rev().find(|(r, _)| inside(r, m)).and_then(|x| x.1.strip_prefix("ctx:").map(String::from)) { self.run(&id); }
            return;
        }
        if let Some(id) = self.hot.iter().rev().find(|(r, _)| inside(r, m)).map(|x| x.1.clone()) {
            if id == "zoom.track" { if let Some(z) = chrome::zoom_at(&self.hot, m.0, (0.5, 3.0)) { self.zoom = z; } return; }
            if let Some(i) = id.strip_prefix("nav:").and_then(|x| x.parse().ok()) { self.ed.mv((i, 0), false); self.follow = true; } else { self.run(&id); }
            return;
        }
        if self.symbols.is_some() { let hit = self.hot.iter().rev().find(|(r, _)| hit_in(r, m)).map(|x| x.1.clone()); match hit { Some(h) if h.starts_with("sym") => self.run(&h), _ => self.symbols = None } return; }
        if self.prompt.take().is_some() { return; }
        if self.manuscript { return; }
        if (self.mods.control_key() || self.mods.super_key()) && !self.lay.is_empty() && m.0 >= self.page_x { if let Some(u) = self.ed.link_at(self.page_hit()) { open_url(&u); return; } }
        if !self.lay.is_empty() && m.0 >= self.page_x { let p = self.page_hit(); self.ed.mv(p, false); self.ed.anchor = Some(p);
            let n = if self.last_click.0.elapsed() < Duration::from_millis(400) && (self.last_click.1 .0 - m.0).abs() < 5. && (self.last_click.1 .1 - m.1).abs() < 5. { self.last_click.2 % 3 + 1 } else { 1 };
            self.last_click = (Instant::now(), m, n);
            match n { 2 => self.ed.select_word(), 3 => self.ed.select_para(), _ => self.drag = true }
        }
    }
    fn insert_image(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Pictures", &["png", "jpg", "jpeg", "gif"]).pick_file() else { return };
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| self.ed.insert_image(d, p.file_stem().and_then(|n| n.to_str()).unwrap_or("picture"))) { Ok(()) => self.follow = true, Err(e) => self.toast = e }
    }
    fn toggle_spell(&mut self) {
        if self.spell.is_none() { self.toast = format!("No word list found. Put one word per line in {}", config::config_dir().join("dictionary.txt").display()); } else { self.spell_on = !self.spell_on; self.toast = format!("Spell check {}", if self.spell_on { "on" } else { "off" }); }
    }
    fn ctx_items(&self) -> Vec<String> { let mut v = self.ctx_extra.clone(); v.extend(cmd::context_menu(self.ed.range().is_some()).into_iter().map(String::from)); v }
    fn right_click(&mut self) {
        let m = self.mouse; let in_ribbon = !self.focus && m.1 > chrome::TITLE_H && m.1 < 36. + 28. + if self.ribbon { 84. } else { 0. };
        if in_ribbon { let hit = self.hot.iter().rev().find(|(r, _)| hit_in(r, m)).map(|x| x.1.clone());
            if let Out::Done = self.chrome.mouse(hit.as_deref(), m.0, m.1, true, true, &|h| cmd::COMMANDS.iter().any(|c| c.id == h)) { return; } }
        if !self.lay.is_empty() && self.mouse.0 >= self.page_x && self.mouse.1 > self.body_top() && self.ed.range().is_none() { let p = self.page_hit(); self.ed.mv(p, false); }
        self.ctx_extra.clear();
        if let (true, Some(d)) = (self.spell_on, self.spell.as_ref()) {
            let (a, b) = self.ed.word_bounds(self.ed.cur);
            if b.1 > a.1 { let t: String = self.ed.doc.paras[a.0].text().chars().skip(a.1).take(b.1 - a.1).collect();
                if !d.check(&t) { for sg in d.suggest(&t, 4) { self.ctx_extra.push(format!("spell:fix:{sg}")); } self.ctx_extra.push(format!("spell:add:{t}")); self.ctx_extra.push("-".into()); } }
        }
        self.ctx = Some(self.mouse);
    }
    /// Page width, height and margin in CSS pixels (96 dpi) for the document's paper.
    /// Pagination: page k occupies layout y in [k*stride, k*stride + pch]; a paragraph that would cross the bottom margin
    /// moves to the next page (unless it is taller than a page), and a page-break paragraph starts a new page.
    /// Fills `self.lay`; returns (page content height, page stride, page count) in pixels at the current zoom.
    fn paginate(&mut self, inner: f32, pre: usize) -> (f32, f32, i32) {
        let (_, ph_px, mg) = self.page_px(); let pch = (ph_px - 2. * mg) * self.zoom; let stride = ph_px * self.zoom;
        self.lay.clear(); let mut y = 0.;
        for i in 0..self.ed.doc.paras.len() {
            let p = self.ed.doc.paras[i].clone();
            let pa = self.build(&p, (inner - p.left as f32 * 1.333 * self.zoom).max(40.), (i == pre).then_some(self.ed.cur.1), self.ncols(i));
            let next_page = |y: f32| ((y / stride).floor() + 1.) * stride;
            if y % stride > pch { y = next_page(y); }
            if p.page_break && i > 0 && y % stride > 1. { y = next_page(y); }
            let mut bef = p.before.map_or(0., |v| v as f32 * 1.333 * self.zoom);
            if pa.height() <= pch && y % stride > 1. && y % stride + bef + pa.height() > pch { y = next_page(y); bef = 0.; }
            y += bef;
            let hh = pa.height() + if p.table { 2. } else { 8. } * self.zoom + p.after.map_or(0., |v| v as f32 * 1.333 * self.zoom);
            self.lay.push((pa, y)); y += hh;
        }
        (pch, stride, (((y - 1.).max(0.) / stride).floor() as i32 + 1).max(1))
    }
    /// Export the document as a vector PDF (A4 or the page setup size; text stays text). Laid out at 100 % in light colours.
    fn export_pdf(&mut self) {
        let name = self.path.as_ref().and_then(|p| p.file_stem()).map_or("document".to_string(), |s| s.to_string_lossy().into_owned());
        let Some(path) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{name}.pdf")).save_file() else { return };
        let (buf, pages) = self.render_pdf();
        self.toast = match std::fs::write(&path, &buf) { Ok(()) => format!("Exported {pages} pages to PDF"), Err(e) => format!("PDF export failed: {e}") };
    }
    /// The PDF bytes and the page count.
    fn render_pdf(&mut self) -> (Vec<u8>, i32) {
        let (zoom0, dark0) = (self.zoom, self.dark); self.zoom = 1.; self.dark = false;
        let (pw, ph, mg) = self.page_px(); let inner = pw - 2. * mg; let (_, stride, pages) = self.paginate(inner, usize::MAX);
        let mut buf: Vec<u8> = vec![]; let hf = self.ui_font(11., false);
        { let mut doc = skia_safe::pdf::new_document(&mut buf, None);
          for k in 0..pages {
            let mut page = doc.begin_page((pw * 0.75, ph * 0.75), None);
            { let c = page.canvas(); c.scale((0.75, 0.75));
              for (txt, yy) in [(&self.ed.doc.header, mg * 0.42), (&self.ed.doc.footer, ph - mg * 0.62)] { if txt.is_empty() { continue; }
                  let s = txt.replace("{pages}", &pages.to_string()).replace("{page}", &(k + 1).to_string()); let tw = hf.measure_str(&s, None).0; text(c, &hf, &s, (pw - tw) / 2., yy, 0x8A9099); }
              for (i, (pa, ty)) in self.lay.iter().enumerate() {
                  if *ty < k as f32 * stride - 1. || *ty >= (k + 1) as f32 * stride - 1. { continue; }
                  let (ox, oy) = (mg, mg + ty - k as f32 * stride); let para = &self.ed.doc.paras[i]; pa.paint(c, (ox + self.lx(i), oy));
                  if para.table { let n = self.ncols(i); let colw = inner / n as f32; let mut lp = Paint::default(); lp.set_style(PaintStyle::Stroke); lp.set_stroke_width(1.); lp.set_color(col(0x9AA0A9));
                      c.draw_rect(Rect::new(ox - 6., oy, ox + inner, oy + pa.height()), &lp); for j in 1..n { let vx = ox + j as f32 * colw - 7.; c.draw_line((vx, oy), (vx, oy + pa.height()), &lp); } }
                  if let Some(img) = &para.image { if let Some(r) = pa.get_rects_for_range(0..1, RectHeightStyle::Max, RectWidthStyle::Tight).first() { draw_img(c, img, r.rect.with_offset((ox + self.lx(i), oy))); } }
              } }
            doc = page.end_page();
          }
          doc.close(); }
        self.zoom = zoom0; self.dark = dark0; (buf, pages)
    }
    fn page_px(&self) -> (f32, f32, f32) { let p = self.ed.doc.page; let k = 96. / 25.4; (p.w_mm as f32 * k, p.h_mm as f32 * k, p.margin_mm as f32 * k) }
    /// Read-only view of the document on 20 x 10 manuscript paper (see `omnidoc_core::manuscript`).
    fn draw_manuscript(&mut self, c: &skia_safe::Canvas, w: f32, h: f32, top: f32, nav_w: f32, status_h: f32) -> usize {
        let t = self.th(); let rows = omnidoc_core::manuscript::layout(&self.ed.doc, omnidoc_core::manuscript::COLS); let (nc, nr) = (omnidoc_core::manuscript::COLS, omnidoc_core::manuscript::ROWS);
        let cell = 30. * self.zoom; let (gw, gh, gap) = (nc as f32 * cell, nr as f32 * cell, 44.); let pages = omnidoc_core::manuscript::page_count(rows.len());
        let total = pages as f32 * (gh + gap) + 40.; self.view_h = h - top - status_h; self.scroll = self.scroll.clamp(0., (total - self.view_h).max(0.));
        self.page_x = nav_w + ((w - nav_w - gw) / 2.).max(0.);
        c.save(); c.clip_rect(Rect::new(nav_w, top, w, h - status_h), None, false);
        let mut lp = Paint::default(); lp.set_style(PaintStyle::Stroke); lp.set_stroke_width(1.); lp.set_color(col(0x6FAF8E));
        for pg in 0..pages {
            let y0 = top + 16. - self.scroll + pg as f32 * (gh + gap); if y0 > h || y0 + gh < top { continue; }
            rrect(c, Rect::new(self.page_x - 10., y0 - 10., self.page_x + gw + 10., y0 + gh + 10.), 3., t.paper);
            for k in 0..=nc { let x = self.page_x + k as f32 * cell; c.draw_line((x, y0), (x, y0 + gh), &lp); } for k in 0..=nr { let y = y0 + k as f32 * cell; c.draw_line((self.page_x, y), (self.page_x + gw, y), &lp); }
            let pf = self.ui_font(11., false); text(c, &pf, &format!("{} / {}", pg + 1, pages), self.page_x + gw - 40., y0 + gh + 30., 0x8A9099);
            for r in 0..nr { let Some(row) = rows.get(pg * nr + r) else { break }; for (ci, s) in row.iter().enumerate() { if s.is_empty() { continue; }
                let n = s.chars().count(); let px = if n > 1 { cell * 0.46 } else { cell * 0.66 }; let f = self.ui_font(px, false); let tw = f.measure_str(s, None).0;
                text(c, &f, s, self.page_x + ci as f32 * cell + (cell - tw) / 2., y0 + r as f32 * cell + cell * 0.5 + px * 0.33, t.ink); } }
        }
        c.restore();
        pages
    }
    /// Distance from the top of the body area to the first content line: sheet offset (16) + the top margin.
    fn pad(&self) -> f32 { 16. + self.page_px().2 * self.zoom }
    fn page_hit(&self) -> (usize, usize) { self.hit(self.mouse.0 - self.page_x - self.page_px().2 * self.zoom, self.mouse.1 + self.scroll - self.body_top() - self.pad()) }
    fn body_top(&self) -> f32 { if self.focus { 0. } else { 36. + 28. + if self.ribbon { 84. } else { 0. } + if self.find.is_some() { 34. } else { 0. } } }
}

fn rrect(c: &skia_safe::Canvas, r: Rect, rad: f32, color: u32) { let mut p = Paint::default(); p.set_anti_alias(true); p.set_color(col(color)); c.draw_round_rect(r, rad, rad, &p); }
fn text(c: &skia_safe::Canvas, f: &Font, s: &str, x: f32, y: f32, color: u32) { let mut p = Paint::default(); p.set_anti_alias(true); p.set_color(col(color)); c.draw_str(s, (x, y), f, &p); }

impl App {
    fn draw(&mut self, c: &skia_safe::Canvas, w: f32, h: f32) {
        let t = self.th(); self.hot.clear(); self.win_w = w; self.win_h = h;
        c.clear(col(t.bg));
        let (f, fb) = (self.ui_font(12.5, false), self.ui_font(12.5, true));
        let top = self.body_top(); let nav_w = if self.nav && !self.focus { 230. } else { 0. }; let status_h = if self.focus { 0. } else { 24. };
        // ---- document ----
        let (pw_px, ph_px, mg) = self.page_px(); let page_w = (pw_px * self.zoom).min(w - nav_w - 24.).max(200.); self.page_x = nav_w + ((w - nav_w - page_w) / 2.).max(0.);
        let inner = page_w - 2. * mg * self.zoom;
        let pre = self.ed.cur.0;
        let (_pch, stride, pages) = self.paginate(inner, pre);
        let total = pages as f32 * stride - 60.; /* sheet height = total + 60 */ self.view_h = h - top - status_h;
        if self.follow { let (_, cy, ch) = self.locate(self.ed.cur); let cy = cy + self.pad(); if cy < self.scroll { self.scroll = cy - 20. } else if cy + ch > self.scroll + self.view_h { self.scroll = cy + ch - self.view_h + 40. } self.follow = false; }
        self.scroll = self.scroll.clamp(0., (total + 80. - self.view_h).max(0.));
        let mut st = (0f32, 1f32, 1i32); // (cursor y, page content height, page count) for the status bar
        if self.manuscript { st.2 = self.draw_manuscript(c, w, h, top, nav_w, status_h) as i32; } else {
        c.save(); c.clip_rect(Rect::new(nav_w, top, w, h - status_h), None, false);
        let page = Rect::new(self.page_x, top + 16. - self.scroll, self.page_x + page_w, top + 16. - self.scroll + total + 60.);
        rrect(c, page.with_outset((1., 1.)), 2., t.line); rrect(c, page, 2., t.paper);
        { // header and footer are repeated on every page ({page} = page number); guides mark the page boundaries
          let hf = self.ui_font(11. * self.zoom, false); let cx = self.page_x + page_w / 2.; let mz = mg * self.zoom;
          for k in 0..pages { let sheet_y = page.top + k as f32 * stride;
            if sheet_y > h || sheet_y + stride < top { continue; }
            for (txt, yy) in [(&self.ed.doc.header, sheet_y + mz * 0.42), (&self.ed.doc.footer, sheet_y + stride - mz * 0.62)] { if txt.is_empty() { continue; }
                let s = txt.replace("{pages}", &pages.to_string()).replace("{page}", &(k + 1).to_string()); let tw = hf.measure_str(&s, None).0; text(c, &hf, &s, cx - tw / 2., yy, 0x8A9099); }
            if k >= 1 && sheet_y > top && sheet_y < h {
                let mut p = Paint::default(); p.set_color(col(t.line)); c.draw_rect(Rect::new(self.page_x, sheet_y - 1., self.page_x + page_w, sheet_y + 1.), &p);
                text(c, &f, &format!("Page {}", k + 1), self.page_x + page_w - 70., sheet_y + 6., 0x8A9099); } } }
        let ph = stride;
        let (ox, oy) = (self.page_x + mg * self.zoom, top - self.scroll + self.pad());
        if let Some((a, b)) = self.ed.range() {
            for i in a.0..=b.0 {
                let tx = self.ed.doc.paras[i].text(); let (s, e) = (if i == a.0 { a.1 } else { 0 }, if i == b.0 { b.1 } else { tx.chars().count() });
                for bx in self.lay[i].0.get_rects_for_range(u16of(&tx, s)..u16of(&tx, e).max(u16of(&tx, s) + 1), RectHeightStyle::Max, RectWidthStyle::Tight) {
                    let r = bx.rect.with_offset((ox + self.lx(i), oy + self.lay[i].1)); let mut p = Paint::default(); p.set_color(Color::from_argb(90, (t.accent >> 16) as u8, (t.accent >> 8) as u8, t.accent as u8)); c.draw_rect(r, &p);
                }
            }
        }
        for (i, (p, ty)) in self.lay.iter().enumerate() { p.paint(c, (ox + self.lx(i), oy + ty)); }
        for (i, (pa, ty)) in self.lay.iter().enumerate() {
            let (top_y, para) = (oy + ty, &self.ed.doc.paras[i]); if top_y > h || top_y + pa.height() < top { continue; }
            if para.table { let n = self.ncols(i); let colw = inner / n as f32; let bx = Rect::new(ox - 6., top_y, ox + inner, top_y + pa.height());
                let mut lp = Paint::default(); lp.set_style(PaintStyle::Stroke); lp.set_stroke_width(1.); lp.set_color(col(0x9AA0A9)); c.draw_rect(bx, &lp);
                for k in 1..n { let vx = ox + k as f32 * colw - 7.; c.draw_line((vx, top_y), (vx, top_y + pa.height()), &lp); } }
            if let Some(img) = &para.image { if let Some(r) = pa.get_rects_for_range(0..1, RectHeightStyle::Max, RectWidthStyle::Tight).first() { draw_img(c, img, r.rect.with_offset((ox + self.lx(i), top_y))); } }
            if self.spell_on && para.image.is_none() && !para.table && i != self.ed.cur.0 { if let Some(d) = &self.spell { let tx = para.text();
                for (s0, e0) in d.misspelled(&tx) { for bx in pa.get_rects_for_range(u16of(&tx, s0)..u16of(&tx, e0), RectHeightStyle::Max, RectWidthStyle::Tight) { squiggle(c, bx.rect.with_offset((ox + self.lx(i), top_y))); } } } }
        }
        let (cx, cy, ch) = self.locate(self.ed.cur); let mut p = Paint::default(); p.set_color(col(t.ink)); c.draw_rect(Rect::new(ox + cx, oy + cy, ox + cx + 1.5, oy + cy + ch), &p);
        self.ime_pos = (ox + cx, oy + cy + ch); st = (cy, ph, pages);
        if self.marks { let mf = self.ui_font(12., false); for i in 0..self.lay.len() { let (x, y, h) = self.locate((i, self.ed.doc.paras[i].len())); text(c, &mf, "¶", ox + x + 4., oy + y + h * 0.75, 0x8A9099); } }
        if self.preedit.is_empty() { if let Some(g) = self.ed.completion() { let gf = self.ui_font(14.5 * 1.333 * self.zoom, false); text(c, &gf, &g, ox + cx + 1., oy + cy + ch * 0.78, 0x8A9099); } }
        c.restore(); }
        if self.focus { return; }
        // ---- navigation pane (headings) ----
        if nav_w > 0. {
            let r = Rect::new(0., top, nav_w, h - status_h); let mut p = Paint::default(); p.set_color(col(t.bar2)); c.draw_rect(r, &p);
            icon(c, "nav_pane", 10., top + 5., 20., t.ink); text(c, &fb, "Navigation  -  Headings", 36., top + 20., t.ink);
            for (k, (lvl, i, title)) in self.ed.outline().into_iter().enumerate().take(60) {
                let rr = Rect::new(4., top + 32. + k as f32 * 24., nav_w - 4., top + 54. + k as f32 * 24.);
                if inside(&rr, self.mouse) { rrect(c, rr, 4., t.bar); }
                let label: String = title.chars().take(26).collect(); text(c, &f, &label, 12. + lvl as f32 * 10., rr.bottom - 7., t.ink); self.hot.push((rr, format!("nav:{i}")));
            }
        }
        // ---- find bar ----
        if let Some((q, r, f2, rx)) = self.find.clone() {
            let by = 36. + 28. + if self.ribbon { 84. } else { 0. };
            let mut p = Paint::default(); p.set_color(col(t.bar)); c.draw_rect(Rect::new(0., by, w, by + 34.), &p);
            for (k, (lab, val)) in [("Find", q), ("Replace", r)].into_iter().enumerate() { let x = 12. + k as f32 * 280.; let rr = Rect::new(x + 58., by + 5., x + 270., by + 29.); text(c, &f, lab, x, by + 22., t.ink); rrect(c, rr, 4., if (k == 1) == f2 { t.accent } else { t.line }); rrect(c, rr.with_inset((1.5, 1.5)), 3., t.paper); text(c, &f, &val, rr.left + 6., by + 22., t.ink); }
            text(c, &f, &format!("[{}] Regex (Alt+R)   Enter: next   Shift+Enter: replace   Ctrl+Enter: replace all   Tab: switch   Esc: close", if rx { "x" } else { " " }), 580., by + 22., t.ink);
        }
        // ---- title bar, quick access toolbar, command search (shared with OmniCel and OmniShow) ----
        let name = self.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Untitled").to_string(); self.chrome.accent = t.accent;
        { let mut hot = std::mem::take(&mut self.hot); let en = |id: &str| match id { "edit.undo" => self.ed.can_undo(), "edit.redo" => self.ed.can_redo(), _ => true };
          self.chrome.draw_title(c, w, "OmniDoc", &name, self.ed.dirty, &items(), &en, self.mouse, &|c, s, x, y, sz, b, k| text(c, &self.ui_font(sz, b), s, x, y, k), &mut hot); self.hot = hot; }
        // ---- tabs ----
        let mut p = Paint::default(); p.set_color(col(t.bar)); c.draw_rect(Rect::new(0., 36., w, 36. + 28. + if self.ribbon { 84. } else { 0. }), &p);
        let mut x = 10.;
        for tb in ["File", "Home", "Insert", "Layout", "Review", "View"] {
            let tw = f.measure_str(tb, None).0 + 24.; let r = Rect::new(x, 38., x + tw, 64.);
            text(c, if tb == self.tab { &fb } else { &f }, tb, x + 12., 56., t.ink);
            if tb == self.tab { let mut p = Paint::default(); p.set_color(col(t.accent)); c.draw_rect(Rect::new(x + 8., 62., x + tw - 8., 64.), &p); }
            self.hot.push((r, format!("tab:{tb}"))); x += tw;
        }
        // ---- ribbon ----
        if self.ribbon {
            let (mut x, mut group, mut gstart) = (10. - self.ribbon_scroll, "", 10. - self.ribbon_scroll); let ry = 68.;
            let mut end_group = |c: &skia_safe::Canvas, g: &str, x0: f32, x1: f32| { if !g.is_empty() { let w = f.measure_str(g, None).0; text(c, &f, g, x0 + (x1 - x0 - w) / 2., ry + 76., 0x707680); let mut p = Paint::default(); p.set_color(col(t.line)); c.draw_rect(Rect::new(x1 + 4., ry + 6., x1 + 5., ry + 72.), &p); } };
            let (fa, fi, fu) = { let c = self.ed.pend.clone().unwrap_or_else(|| self.ed.fmt_at(self.ed.cur)); (c.bold, c.italic, c.underline) };
            const ORDER: &[&str] = &["File", "Undo", "Clipboard", "Font", "Color", "Paragraph", "Styles", "Editing", "Case", "Tables", "Table Edit", "Illustrations", "Proofing", "Find", "Show", "Zoom"];
            let mut cs: Vec<&cmd::Command> = cmd::COMMANDS.iter().filter(|c| c.tab == self.tab).collect();
            cs.sort_by_key(|c| ORDER.iter().position(|g| *g == c.group).unwrap_or(99));
            for cm in cs {
                if cm.group != group { end_group(c, group, gstart, x - 6.); group = cm.group; x += 10.; gstart = x; }
                let big = match cm.id { "style.h1" => 17., "style.h2" => 15., "style.title" => 18., _ => 12.5 };
                let bf = self.ui_font(big, matches!(cm.id, "fmt.bold" | "style.h1" | "style.h2" | "style.title"));
                let ic = cmd::icon(cm.id); let lf = self.ui_font(11.5, false);
                let bw = if ic.is_empty() { (bf.measure_str(cm.title, None).0 + 22.).max(46.) } else { (lf.measure_str(cm.title, None).0 + 16.).max(52.) }; let r = Rect::new(x, ry + 6., x + bw, ry + 62.);
                let on = (cm.id == "fmt.bold" && fa) || (cm.id == "fmt.italic" && fi) || (cm.id == "fmt.underline" && fu) || (cm.id == "view.dark" && self.dark) || (cm.id == "view.outline" && self.nav) || (cm.id == "fmt.painter" && self.ed.painter.is_some()) || (cm.id == "view.marks" && self.marks) || (cm.id == "tools.autocorrect" && self.ed.autocorrect_on) || (cm.id == "tools.complete" && self.ed.completion_on);
                let en = match cm.id { "edit.undo" => self.ed.can_undo(), "edit.redo" => self.ed.can_redo(), _ => true }; let ink = if en { t.ink } else if self.dark { 0x6B7078 } else { 0xA7ADB5 };
                if on || (en && inside(&r, self.mouse)) { rrect(c, r, 6., if on { t.line } else { t.bar2 }); }
                if ic.is_empty() {
                    text(c, &bf, cm.title, x + (bw - bf.measure_str(cm.title, None).0) / 2., ry + 30., t.ink);
                    if !cm.keys.is_empty() { let kf = self.ui_font(9.5, false); let kw = kf.measure_str(cm.keys, None).0; text(c, &kf, cm.keys, x + (bw - kw) / 2., ry + 52., 0x8A9099); }
                } else {
                    icon(c, ic, x + (bw - 26.) / 2., ry + 9., 26., if on { t.accent } else { ink });
                    text(c, &lf, cm.title, x + (bw - lf.measure_str(cm.title, None).0) / 2., ry + 52., ink);
                }
                if en { self.hot.push((r, cm.id.into())); } x += bw + 4.;
            }
            if self.tab == "File" {
                end_group(c, group, gstart, x - 6.); group = "Recent"; x += 10.; gstart = x;
                for (i, p) in self.recent.iter().take(6).enumerate() {
                    let nm = std::path::Path::new(p).file_name().and_then(|n| n.to_str()).unwrap_or(p); let nm: String = nm.chars().take(18).collect();
                    let bw = (f.measure_str(&nm, None).0 + 22.).max(46.); let r = Rect::new(x, ry + 6., x + bw, ry + 62.);
                    if inside(&r, self.mouse) { rrect(c, r, 6., t.bar2); } icon(c, "doc", x + (bw - 26.) / 2., ry + 9., 26., t.ink); text(c, &f, &nm, x + 11., ry + 52., t.ink); self.hot.push((r, format!("recent:{i}"))); x += bw + 4.;
                }
            }
            end_group(c, group, gstart, x); self.ribbon_w = x + self.ribbon_scroll;
        }
        // ---- status bar ----
        let mut p = Paint::default(); p.set_color(col(t.bar)); c.draw_rect(Rect::new(0., h - status_h, w, h), &p);
        let fmt = self.path.as_ref().and_then(|p| p.extension()).and_then(|e| e.to_str()).unwrap_or("omd").to_uppercase();
        text(c, &f, &format!("Page {} of {}    Words: {}    {}    {}", ((st.0 / st.1).floor() as i32 + 1).clamp(1, st.2), st.2, self.ed.doc.words(), fmt, self.toast), 10., h - 8., t.ink);
        { let mut hot = std::mem::take(&mut self.hot); chrome::zoom_bar(c, w, h, self.zoom, (0.5, 3.0), t.accent, t.ink, &|c, s, x, y, sz, b, col| text(c, &self.ui_font(sz, b), s, x, y, col), &mut hot); self.hot = hot; }
        // ---- context menu ----
        if let Some((mx, my)) = self.ctx {
            let items = self.ctx_items();
            let hgt: f32 = items.iter().map(|i| if i == "-" { 9. } else { 26. }).sum::<f32>() + 8.; let (px, py) = (mx.min(w - 260.), my.min(h - hgt - 4.));
            rrect(c, Rect::new(px - 1., py - 1., px + 251., py + hgt + 1.), 8., t.line); rrect(c, Rect::new(px, py, px + 250., py + hgt), 7., t.bar2);
            let mut y = py + 4.;
            for id in items {
                if id == "-" { let mut p = Paint::default(); p.set_color(col(t.line)); c.draw_rect(Rect::new(px + 8., y + 4., px + 242., y + 5.), &p); y += 9.; continue; }
                let rr = Rect::new(px + 4., y, px + 246., y + 26.); let hi = inside(&rr, self.mouse); if hi { rrect(c, rr, 5., t.accent); }
                let fg = if hi { 0xFFFFFF } else { t.ink };
                if let Some(sg) = id.strip_prefix("spell:fix:") { icon(c, "spell", px + 12., y + 4., 18., fg); text(c, &fb, sg, px + 38., y + 18., fg); }
                else if id.starts_with("spell:add:") { icon(c, "note_add", px + 12., y + 4., 18., fg); text(c, &f, "Add to Dictionary", px + 38., y + 18., fg); }
                else if let Some(cm) = cmd::COMMANDS.iter().find(|c| c.id == id) { icon(c, cmd::icon(&id), px + 12., y + 4., 18., fg); text(c, &f, cm.title, px + 38., y + 18., fg); text(c, &f, cm.keys, px + 150., y + 18., if hi { 0xFFFFFF } else { 0x8A9099 }); }
                self.hot.push((rr, format!("ctx:{id}"))); y += 26.;
            }
        }
        // ---- statistics dialog ----
        if self.stats {
            let s = self.ed.stats(); let (x0, y0) = ((w - 320.) / 2., 120.);
            rrect(c, Rect::new(x0, y0, x0 + 320., y0 + 214.), 10., t.bar2); text(c, &fb, "Document Statistics", x0 + 18., y0 + 30., t.ink);
            for (k, (l, v)) in [("Words", s.words), ("Characters", s.chars), ("Characters (no spaces)", s.chars_no_spaces), ("Sentences", s.sentences), ("Paragraphs", s.paras), ("Pages (estimate)", s.pages)].into_iter().enumerate() {
                text(c, &f, l, x0 + 18., y0 + 58. + k as f32 * 22., t.ink); text(c, &fb, &v.to_string(), x0 + 250., y0 + 58. + k as f32 * 22., t.ink);
            }
            text(c, &f, "Click or press Esc to close", x0 + 18., y0 + 200., 0x8A9099);
        }
        if let Some(ti) = self.symbols { let sets = omnidoc_core::symbols::SETS; let ti = ti.min(sets.len() - 1); let gf = self.ui_font(20., false); /* only symbols the font can draw (no empty boxes) */ let chars: Vec<char> = sets[ti].1.chars().filter(|ch| gf.unichar_to_glyph(*ch as i32) != 0).collect(); let (pw, ph) = (16. * 40. + 24., 76. + ((chars.len() + 15) / 16) as f32 * 40.); let px = ((w - pw) / 2.).max(8.); let py = 120.;
            rrect(c, Rect::new(px - 1., py - 1., px + pw + 1., py + ph + 1.), 9., 0xD0D3D9); rrect(c, Rect::new(px, py, px + pw, py + ph), 8., 0xFFFFFF);
            let tf = self.ui_font(12., true); let nf = self.ui_font(12., false); let mut x = px + 12.;
            for (i, (name, _)) in sets.iter().enumerate() { let tw = nf.measure_str(name, None).0 + 16.; let r = Rect::new(x, py + 10., x + tw, py + 34.); if i == ti { rrect(c, r, 6., t.accent); text(c, &tf, name, x + 8., py + 27., 0xFFFFFF); } else { text(c, &nf, name, x + 8., py + 27., 0x444444); } self.hot.push((r, format!("sym.tab:{i}"))); x += tw + 2.; }
            for (k, ch) in chars.iter().copied().enumerate() { let (cx, cy) = (px + 12. + (k % 16) as f32 * 40., py + 46. + (k / 16) as f32 * 40.); let r = Rect::new(cx, cy, cx + 38., cy + 38.); let s = ch.to_string();
                if hit_in(&r, self.mouse) { rrect(c, r, 5., 0xE8EEF9); } let tw = gf.measure_str(&s, None).0; text(c, &gf, &s, cx + (38. - tw) / 2., cy + 27., 0x222222); self.hot.push((r, format!("sym:{s}"))); } }
        if let Some((_, title, txt)) = &self.prompt { let (bw, bx) = (560., (w - 560.) / 2.); rrect(c, Rect::new(bx - 1., 119., bx + bw + 1., 201.), 9., 0xD0D3D9); rrect(c, Rect::new(bx, 120., bx + bw, 200.), 8., 0xFFFFFF);
            let (tf, bf) = (self.ui_font(12.5, true), self.ui_font(14., false)); text(c, &tf, title, bx + 16., 146., 0x222222); rrect(c, Rect::new(bx + 14., 156., bx + bw - 14., 184.), 5., 0xF1F3F5); text(c, &bf, &format!("{txt}|"), bx + 22., 176., 0x222222); }
        { let mut hot = std::mem::take(&mut self.hot); self.chrome.draw_popups(c, w, h, &items(), !self.ribbon, self.mouse, &|c, s, x, y, sz, b, k| text(c, &self.ui_font(sz, b), s, x, y, k), &mut hot); self.hot = hot; }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let el = EventLoop::new()?;
    #[allow(deprecated)]
    let window = Arc::new(el.create_window(Window::default_attributes().with_title("OmniDoc").with_window_icon(omni_shell::logo::window_icon(omni_shell::logo::Logo::Doc)).with_inner_size(LogicalSize::new(1280., 820.)))?);
    window.set_ime_allowed(true); // Korean/Japanese/Chinese input
    let ctx = softbuffer::Context::new(window.clone())?;
    let mut sb = softbuffer::Surface::new(&ctx, window.clone())?;
    let mut app = App::new();
    if let Some(p) = std::env::args().nth(1) {
        let ext = std::path::Path::new(&p).extension().and_then(|e| e.to_str()).unwrap_or("").to_string();
        match std::fs::read(&p).map_err(|e| e.to_string()).and_then(|d| formats::load(&ext, &d)) { Ok(d) => { app.ed = Editor::new(d); app.path = Some(PathBuf::from(p)); } Err(e) => app.toast = e }
    }
    if std::env::args().nth(1).is_none() {
        if let Ok(b) = std::fs::read(config::autosave_path("omnidoc", "omd")) { if let Ok(d) = formats::load("omd", &b) { app.ed = Editor::new(d); app.ed.dirty = true; app.toast = "Recovered unsaved work (autosave)".into(); } }
    }
    #[allow(deprecated)]
    el.run(move |event, elwt| {
        elwt.set_control_flow(ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(30)));
        app.autosave();
        let Event::WindowEvent { event, .. } = event else { return };
        match event {
            WindowEvent::CloseRequested => elwt.exit(),
            WindowEvent::ModifiersChanged(m) => app.mods = m.state(),
            WindowEvent::KeyboardInput { event, .. } => { app.key(&event); window.request_redraw() }
            WindowEvent::Ime(Ime::Commit(s)) => { app.preedit.clear(); if let Some((q, _)) = app.chrome.palette.as_mut() { q.push_str(&s); } else if let Some((_, _, t)) = app.prompt.as_mut() { t.push_str(&s); } else if !app.manuscript { app.ed.insert(&s); } app.follow = true; window.request_redraw() }
            WindowEvent::Ime(Ime::Preedit(s, _)) => { app.preedit = s; window.request_redraw() }
            WindowEvent::CursorMoved { position, .. } => {
                let sf = window.scale_factor(); app.mouse = ((position.x / sf) as f32, (position.y / sf) as f32);
                if app.drag && !app.lay.is_empty() { let p = app.page_hit(); app.ed.cur = p; }
                window.request_redraw()
            }
            WindowEvent::MouseInput { state, button: MouseButton::Left, .. } => { if state == ElementState::Pressed { app.click() } else { app.drag = false } window.request_redraw() }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Right, .. } => { app.right_click(); window.request_redraw() }
            WindowEvent::MouseWheel { delta, .. } if app.mouse.1 > 36. && app.mouse.1 < 36. + 28. + 84. && app.ribbon => {
                let dy = match delta { MouseScrollDelta::LineDelta(x, y) => (x + y) * 48., MouseScrollDelta::PixelDelta(p) => (p.x + p.y) as f32 };
                let max = (app.ribbon_w - window.inner_size().width as f32 / window.scale_factor() as f32 + 20.).max(0.); app.ribbon_scroll = (app.ribbon_scroll - dy).clamp(0., max); window.request_redraw()
            }
            WindowEvent::MouseWheel { delta, .. } => {
                app.scroll -= match delta { MouseScrollDelta::LineDelta(_, y) => y * 48., MouseScrollDelta::PixelDelta(p) => p.y as f32 / window.scale_factor() as f32 };
                window.request_redraw()
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => window.request_redraw(),
            WindowEvent::RedrawRequested => {
                let (sz, sf) = (window.inner_size(), window.scale_factor() as f32);
                let (Some(w), Some(h)) = (NonZeroU32::new(sz.width), NonZeroU32::new(sz.height)) else { return };
                let Some(mut surf) = surfaces::raster_n32_premul((w.get() as i32, h.get() as i32)) else { return };
                { let c = surf.canvas(); c.scale((sf, sf)); app.draw(c, sz.width as f32 / sf, sz.height as f32 / sf); }
                let info = surf.image_info(); let mut px = vec![0u8; (w.get() * h.get() * 4) as usize];
                if !surf.read_pixels(&info, &mut px, (w.get() * 4) as usize, (0, 0)) { return; }
                if sb.resize(w, h).is_err() { return; }
                if let Ok(mut buf) = sb.buffer_mut() { for (i, p) in px.chunks_exact(4).enumerate() { buf[i] = u32::from_le_bytes([p[0], p[1], p[2], p[3]]); } let _ = buf.present(); }
                window.set_ime_cursor_area(LogicalPosition::new(app.ime_pos.0, app.ime_pos.1), LogicalSize::new(8, 20));
                let name = app.path.as_ref().and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("Untitled");
                window.set_title(&format!("{}{} - OmniDoc {}", name, if app.ed.dirty { " *" } else { "" }, omnidoc_core::VERSION));
            }
            _ => {}
        }
    })?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn pdf_export_paginates_and_repeats_header() {
        let mut a = App::new(); a.ed.doc.paras.clear(); for i in 0..90 { a.ed.doc.paras.push(Para::plain(&format!("Line {i} 한글"))); } a.ed.doc.header = "HeadX".into(); a.ed.doc.footer = "Foot {page}".into();
        let (b, pages) = a.render_pdf(); assert!(pages >= 2); assert_eq!(&b[..5], b"%PDF-");
        if let Ok(f) = std::env::var("OMNI_PDF_OUT") { std::fs::write(f, &b).unwrap(); }
    }
    #[test] fn every_command_icon_exists() { for c in cmd::COMMANDS { let i = cmd::icon(c.id); assert!(i.is_empty() || omni_shell::has_icon(i), "{} -> {i}", c.id); } }
}
