// SPDX-License-Identifier: GPL-3.0-only
//! OmniOffice launcher: pick OmniDoc, OmniCel or OmniShow (or pass a file to open it in the matching app).
use omni_shell::{*, logo::{self, Logo}};
use std::process::Command;

const APPS: [(&str, &str, &str, u32, &str); 3] = [
    ("OmniDoc", "omnidoc", "doc", 0x2B579A, "Word processor and markup editor  .omd .docx .odt .rtf .doc .md ..."),
    ("OmniCel", "omnicel", "sheet", 0x1D6F42, "Spreadsheet with formulas  .omc .csv"),
    ("OmniShow", "omnishow", "slides", 0xC55A11, "Presentations and slideshows  .oms .md"),
];
struct Launcher { mouse: (f32, f32), toast: String, cards: Vec<Rect>, quit: bool, pins: Vec<String>, recent: Vec<String>, rows: Vec<(Rect, Rect, String)> }
fn pins_path() -> std::path::PathBuf { omni_common::config::config_dir().join("launcher-pins.txt") }
fn load_pins() -> Vec<String> { std::fs::read_to_string(pins_path()).map(|t| t.lines().filter(|l| !l.is_empty()).map(String::from).collect()).unwrap_or_default() }
fn save_pins(p: &[String]) { let _ = std::fs::create_dir_all(omni_common::config::config_dir()); let _ = std::fs::write(pins_path(), p.join("\n")); }
/// Recent files of the three applications merged (newest app lists first), without duplicates and without files that are gone.
fn load_recent() -> Vec<String> {
    let mut all: Vec<String> = vec![]; for app in ["omnidoc", "omnicel", "omnishow"] { for p in omni_common::config::recent_load(app) { if !all.contains(&p) && std::path::Path::new(&p).exists() { all.push(p); } } }
    all.truncate(40); all
}
fn logo_of(path: &str) -> Logo { match app_for(path) { "omnicel" => Logo::Cel, "omnishow" => Logo::Show, _ => Logo::Doc } }
fn launch(bin: &str, arg: Option<&str>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(format!("{bin}{}", std::env::consts::EXE_SUFFIX));
    let mut c = Command::new(&exe); if let Some(a) = arg { c.arg(a); }
    c.spawn().map(|_| ()).map_err(|e| format!("Cannot start {}: {e}", exe.display()))
}
/// Which application handles a file extension.
fn app_for(path: &str) -> &'static str {
    match path.rsplit('.').next().unwrap_or("").to_lowercase().as_str() { "omc" | "csv" | "xlsx" | "xlsm" | "xls" | "ods" | "cell" | "et" => "omnicel", "oms" | "pptx" | "ppt" | "pps" | "pot" | "odp" | "show" | "dps" => "omnishow", _ => "omnidoc" }
}
impl App for Launcher {
    fn title(&self) -> String { format!("OmniOffice {}", omni_common_id()) }
    fn wants_quit(&self) -> bool { self.quit }
    fn draw(&mut self, c: &Canvas, w: f32, h: f32) {
        fill(c, Rect::new(0., 0., w, h), 0xF3F4F7); logo::draw(c, Logo::Word, Rect::new(40., 18., 168., 82.)); text(c, "Choose an application  (press 1, 2 or 3)", 50., 120., 14., false, 0x666666);
        self.cards.clear(); let cw = ((w - 100. - 40.) / 3.).min(300.);
        for (i, (name, _, letter, color, desc)) in APPS.iter().enumerate() {
            let r = Rect::new(50. + i as f32 * (cw + 20.), 160., 50. + i as f32 * (cw + 20.) + cw, 420.); let hov = inside(&r, self.mouse);
            rrect(c, r.with_outset((if hov { 3. } else { 0. }, if hov { 3. } else { 0. })), 14., if hov { *color } else { 0xDDE0E6 }); rrect(c, r, 12., 0xFFFFFF);
            let _ = letter; logo::draw(c, [Logo::Doc, Logo::Cel, Logo::Show][i], Rect::new(r.left + 20., r.top + 20., r.left + 108., r.top + 108.));
            text(c, name, r.left + 24., r.top + 150., 24., true, 0x222222); text(c, &format!("{}", i + 1), r.right - 34., r.top + 40., 18., true, 0x999999);
            let mut y = r.top + 182.; let mut line = String::new(); for word in desc.split(' ') { if measure(&format!("{line} {word}"), 13., false) > cw - 48. { text(c, &line, r.left + 24., y, 13., false, 0x555555); y += 20.; line.clear(); } if !line.is_empty() { line.push(' '); } line.push_str(word); } text(c, &line, r.left + 24., y, 13., false, 0x555555);
            self.cards.push(r);
        }
        // pinned and recent files
        self.rows.clear(); let (mut y, x0, rw) = (450., 50., (w - 100.).min(960.));
        let pinned: Vec<String> = self.pins.clone(); let recent: Vec<String> = self.recent.iter().filter(|p| !pinned.contains(p)).take(8).cloned().collect();
        for (title, list, pin) in [("Pinned", &pinned, true), ("Recent", &recent, false)] {
            if list.is_empty() || y > h - 60. { continue; }
            text(c, title, x0, y, 13., true, 0x666666); y += 10.;
            for p in list.iter().take(6) { if y + 30. > h - 30. { break; }
                let r = Rect::new(x0, y, x0 + rw, y + 30.); let pr = Rect::new(r.right - 34., y + 3., r.right - 6., y + 27.); let hov = inside(&r, self.mouse);
                if hov { rrect(c, r, 6., 0xE6E9EF); } logo::draw(c, logo_of(p), Rect::new(r.left + 6., y + 5., r.left + 26., y + 25.));
                let path = std::path::Path::new(p); let name = path.file_name().map_or(p.clone(), |n| n.to_string_lossy().into_owned()); let dir = path.parent().map_or(String::new(), |d| d.to_string_lossy().into_owned());
                let gone = !path.exists(); text(c, &name, r.left + 36., y + 20., 14., false, if gone { 0xAAAAAA } else { 0x222222 });
                let dx = r.left + 46. + measure(&name, 14., false); let room = (pr.left - dx - 10.).max(0.); let mut d = dir; while !d.is_empty() && measure(&d, 12., false) > room { d.remove(0); }
                if room > 30. { text(c, &d, dx, y + 20., 12., false, 0x999999); }
                if hov || pin { icon(c, if pin { "unpin" } else { "pin" }, pr.left + 2., pr.top, 24., if inside(&pr, self.mouse) { 0x222222 } else { 0x888888 }); }
                self.rows.push((r, pr, p.clone())); y += 32.; }
            y += 14.;
        }
        text(c, &self.toast, 50., h - 24., 13., false, 0xC0392B);
    }
    fn mouse(&mut self, x: f32, y: f32, _r: bool) {
        if let Some((_, pr, p)) = self.rows.iter().find(|(r, _, _)| inside(r, (x, y))).cloned() {
            if inside(&pr, (x, y)) { if let Some(i) = self.pins.iter().position(|q| *q == p) { self.pins.remove(i); } else { self.pins.insert(0, p); } save_pins(&self.pins); }
            else if let Err(e) = launch(app_for(&p), Some(&p)) { self.toast = e; }
            return; }
        if let Some(i) = self.cards.iter().position(|r| inside(r, (x, y))) { self.go(i); } }
    fn moved(&mut self, x: f32, y: f32) { self.mouse = (x, y); }
    fn key(&mut self, e: &KeyEvent, _m: ModifiersState) {
        match &e.logical_key { Key::Character(k) => if let Some(i) = k.chars().next().and_then(|c| c.to_digit(10)).filter(|d| (1..=3).contains(d)) { self.go(i as usize - 1); }, Key::Named(NamedKey::Escape) => self.quit = true, _ => {} }
    }
}
impl Launcher { fn go(&mut self, i: usize) { match launch(APPS[i].1, None) { Ok(()) => {} Err(e) => self.toast = e } } }
fn omni_common_id() -> &'static str { omni_common::BUILD_ID }
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if let Some(f) = std::env::args().nth(1) { return launch(app_for(&f), Some(&f)).map_err(Into::into); }
    run(Launcher { mouse: (0., 0.), toast: String::new(), cards: vec![], quit: false, pins: load_pins(), recent: load_recent(), rows: vec![] }, "OmniOffice")
}
#[cfg(test)]
mod tests { #[test] fn pins_round_trip_text() { let v = vec!["/a/b.docx".to_string(), "/c d/e.omc".to_string()]; assert_eq!(v.join("\n").lines().map(String::from).collect::<Vec<_>>(), v); } #[test] fn routing() { assert_eq!(super::app_for("a.OMC"), "omnicel"); assert_eq!(super::app_for("b.oms"), "omnishow"); assert_eq!(super::app_for("c.hwpx"), "omnidoc"); assert_eq!(super::app_for("d.XLSX"), "omnicel"); assert_eq!(super::app_for("e.pptx"), "omnishow"); assert_eq!(super::app_for("f.XLS"), "omnicel"); assert_eq!(super::app_for("g.ppt"), "omnishow"); for (e, a) in [("ods", "omnicel"), ("cell", "omnicel"), ("et", "omnicel"), ("odp", "omnishow"), ("show", "omnishow"), ("dps", "omnishow"), ("wri", "omnidoc"), ("pdf", "omnidoc")] { assert_eq!(super::app_for(&format!("x.{e}")), a, "{e}"); } } }
