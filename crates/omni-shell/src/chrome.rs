// SPDX-License-Identifier: GPL-3.0-only
//! Window chrome shared by OmniDoc, OmniCel and OmniShow so the three apps look and behave alike:
//! title bar (app name, quick access toolbar, file name + saved state, command search), the
//! "Customize Quick Access Toolbar" menu, the ribbon context menu and the command palette.
use crate::{fill, icon, inside, rrect, tint, Canvas, Rect};
use winit::{event::KeyEvent, keyboard::{Key, ModifiersState, NamedKey}};

/// A command the chrome may show: quick access toolbar buttons, palette entries.
#[derive(Clone, Copy)]
pub struct Item { pub id: &'static str, pub label: &'static str, pub icon: &'static str, pub tab: &'static str }
/// Text drawing function of the app: (canvas, text, x, baseline, size, bold, colour).
pub type Txt<'a> = &'a dyn Fn(&Canvas, &str, f32, f32, f32, bool, u32);
/// What the app should do after giving an event to the chrome.
#[derive(PartialEq, Debug)]
pub enum Out { /// not for the chrome
    Pass, /// handled, nothing to do
    Done, /// run this command
    Run(String) }
pub const TITLE_H: f32 = 36.;
pub struct Chrome { pub accent: u32, pub qat: Vec<String>, pub menu: Option<f32>, pub ctx: Option<(f32, f32, Option<String>)>, pub palette: Option<(String, usize)>, file: std::path::PathBuf, options: Vec<&'static str>, collapse_cmd: &'static str }
fn mix(c: u32, to: u32, t: f32) -> u32 { let ch = |s: u32| { let (a, b) = (((c >> s) & 255) as f32, ((to >> s) & 255) as f32); ((a + (b - a) * t).round() as u32) << s }; ch(16) | ch(8) | ch(0) }
impl Chrome {
    /// `file`: where the toolbar layout is stored; `defaults`/`options`: command ids; `valid` filters stale ids from the file.
    pub fn new(accent: u32, file: std::path::PathBuf, defaults: &[&str], options: &[&'static str], collapse_cmd: &'static str, valid: &dyn Fn(&str) -> bool) -> Chrome {
        let mut qat: Vec<String> = std::fs::read_to_string(&file).map(|s| s.lines().filter(|l| valid(l)).map(String::from).collect()).unwrap_or_default();
        if qat.is_empty() { qat = defaults.iter().map(|s| s.to_string()).collect(); }
        Chrome { accent, qat, menu: None, ctx: None, palette: None, file, options: options.to_vec(), collapse_cmd }
    }
    pub fn set_qat(&mut self, id: &str, on: bool) {
        self.qat.retain(|x| x != id); if on { self.qat.push(id.to_string()); }
        if let Some(d) = self.file.parent() { let _ = std::fs::create_dir_all(d); } let _ = std::fs::write(&self.file, self.qat.join("\n"));
    }
    pub fn close_popups(&mut self) { self.menu = None; self.ctx = None; self.palette = None; }
    pub fn open_palette(&mut self) { self.palette = Some((String::new(), 0)); }
    /// Title bar: app name, quick access toolbar, "<file> • Saved/Unsaved", command search box on the right.
    pub fn draw_title(&self, c: &Canvas, w: f32, app: &str, name: &str, dirty: bool, items: &[Item], enabled: &dyn Fn(&str) -> bool, hover: (f32, f32), txt: Txt, hot: &mut Vec<(Rect, String)>) {
        fill(c, Rect::new(0., 0., w, TITLE_H), self.accent); crate::logo::draw(c, crate::logo::Logo::for_app(app), Rect::new(8., 7., 30., 29.)); txt(c, app, 36., 23., 13., true, 0xFFFFFF);
        let (hov, dim) = (mix(self.accent, 0x000000, 0.18), mix(self.accent, 0xFFFFFF, 0.55)); let mut x = 126.;
        for id in &self.qat { let Some(it) = items.iter().find(|i| i.id == id) else { continue }; let r = Rect::new(x, 5., x + 28., 31.); let en = enabled(id);
            if en && inside(&r, hover) { rrect(c, r, 6., hov); } icon(c, it.icon, x + 3., 7., 22., if en { 0xFFFFFF } else { dim }); if en { hot.push((r, id.clone())); } x += 30.; }
        let dd = Rect::new(x, 5., x + 22., 31.); icon(c, "dropdown", x, 8., 22., 0xFFFFFF); hot.push((dd, "qat.menu".into())); x += 34.;
        txt(c, &format!("{}  \u{2022}  {}", name, if dirty { "Unsaved" } else { "Saved" }), x, 23., 12., false, 0xFFFFFF);
        let sb = Rect::new(w - 360., 6., w - 16., 30.); rrect(c, sb, 12., 0xFFFFFF); icon(c, "search", sb.left + 10., 9., 18., 0x666666); txt(c, "Search commands  (Ctrl+Shift+P)", sb.left + 36., 23., 12.5, false, 0x666666); hot.push((sb, "palette.open".into()));
    }
    fn matches<'a>(items: &'a [Item], q: &str) -> Vec<&'a Item> { let q = q.to_lowercase(); items.iter().filter(|c| c.label.to_lowercase().contains(&q)).collect() }
    /// QAT customize menu, ribbon context menu and command palette; call last so they cover the app.
    pub fn draw_popups(&self, c: &Canvas, w: f32, h: f32, items: &[Item], collapsed: bool, hover: (f32, f32), txt: Txt, hot: &mut Vec<(Rect, String)>) {
        let label = |id: &str| items.iter().find(|i| i.id == id).map_or("", |i| i.label);
        if let Some(px) = self.menu {
            let px = px.min(w - 270.); let hh = 40. + self.options.len() as f32 * 26.; rrect(c, Rect::new(px - 1., 35., px + 261., 36. + hh), 8., 0xD0D3D9); rrect(c, Rect::new(px, 36., px + 260., 36. + hh - 1.), 7., 0xFFFFFF);
            txt(c, "Customize Quick Access Toolbar", px + 12., 58., 12.5, true, 0x222222);
            for (i, id) in self.options.iter().enumerate() { let y = 68. + i as f32 * 26.; let r = Rect::new(px + 4., y, px + 256., y + 26.); if inside(&r, hover) { rrect(c, r, 5., 0xEEF0F3); }
                if self.qat.iter().any(|q| q == id) { icon(c, "check", px + 10., y + 4., 18., 0x2E8B57); } txt(c, label(id), px + 38., y + 18., 12.5, false, 0x222222); hot.push((r, format!("qat:{id}"))); }
        }
        if let Some((mx, my, id)) = self.ctx.clone() {
            let mut rows: Vec<(String, String)> = vec![]; if let Some(id) = id.filter(|i| !self.qat.contains(i)) { rows.push((format!("ctx:qat:{id}"), "Add to Quick Access Toolbar".into())); }
            rows.push(("ctx:collapse".into(), if collapsed { "Expand the Ribbon" } else { "Collapse the Ribbon" }.into()));
            let (px, py) = (mx.min(w - 250.), my.min(h - 100.)); let hh = rows.len() as f32 * 28. + 8.; rrect(c, Rect::new(px - 1., py - 1., px + 231., py + hh + 1.), 8., 0xD0D3D9); rrect(c, Rect::new(px, py, px + 230., py + hh), 7., 0xFFFFFF);
            for (i, (id, lab)) in rows.into_iter().enumerate() { let y = py + 4. + i as f32 * 28.; let r = Rect::new(px + 4., y, px + 226., y + 28.); if inside(&r, hover) { rrect(c, r, 5., 0xEEF0F3); } txt(c, &lab, px + 14., y + 19., 12.5, false, 0x222222); hot.push((r, id)); }
        }
        if let Some((q, sel)) = &self.palette {
            let res: Vec<&Item> = Self::matches(items, q).into_iter().take(8).collect(); let px = (w - 460.) / 2.;
            tint(c, Rect::new(0., 0., w, h), 0x000000, 90); rrect(c, Rect::new(px, 60., px + 460., 112. + res.len() as f32 * 30.), 10., 0xFFFFFF); txt(c, &format!("> {q}"), px + 16., 92., 14., true, 0x222222);
            for (i, cm) in res.iter().enumerate() { let y = 106. + i as f32 * 30.; let hi = i == (*sel).min(res.len().saturating_sub(1)); if hi { rrect(c, Rect::new(px + 6., y, px + 454., y + 28.), 6., self.accent); }
                icon(c, cm.icon, px + 14., y + 4., 20., if hi { 0xFFFFFF } else { 0x333333 }); txt(c, cm.label, px + 44., y + 19., 13., false, if hi { 0xFFFFFF } else { 0x222222 }); txt(c, cm.tab, px + 360., y + 19., 12., false, if hi { 0xFFFFFF } else { 0x999999 }); }
        }
    }
    /// Left or right click. `hit` is the hotspot under the pointer, `in_ribbon` whether a right click landed on the ribbon.
    pub fn mouse(&mut self, hit: Option<&str>, x: f32, y: f32, right: bool, in_ribbon: bool, is_cmd: &dyn Fn(&str) -> bool) -> Out {
        if self.palette.is_some() { self.palette = None; return Out::Done; }
        if self.menu.take().is_some() { if let Some(id) = hit.and_then(|h| h.strip_prefix("qat:")) { let on = !self.qat.iter().any(|q| q == id); self.set_qat(id, on); self.menu = Some(x.max(100.)); } return Out::Done; }
        if self.ctx.take().is_some() {
            return match hit { Some(h) if h.starts_with("ctx:qat:") => { self.set_qat(&h["ctx:qat:".len()..], true); Out::Done } Some("ctx:collapse") => Out::Run(self.collapse_cmd.into()), _ => Out::Done };
        }
        if right { if in_ribbon { self.ctx = Some((x, y, hit.filter(|h| is_cmd(h)).map(String::from))); return Out::Done; } return Out::Pass; }
        match hit { Some("qat.menu") => { self.menu = Some(x); Out::Done } Some("palette.open") => { self.open_palette(); Out::Done } _ => Out::Pass }
    }
    /// Keyboard: Esc closes popups; while the palette is open it takes all keys.
    pub fn key(&mut self, e: &KeyEvent, m: ModifiersState, items: &[Item]) -> Out {
        if matches!(e.logical_key, Key::Named(NamedKey::Escape)) { let was = self.palette.is_some() || self.menu.is_some() || self.ctx.is_some(); self.close_popups(); return if was { Out::Done } else { Out::Pass }; }
        if let Some((q, sel)) = self.palette.as_mut() {
            match &e.logical_key { Key::Named(NamedKey::ArrowDown) => *sel += 1, Key::Named(NamedKey::ArrowUp) => *sel = sel.saturating_sub(1), Key::Named(NamedKey::Backspace) => { q.pop(); *sel = 0; }
                Key::Named(NamedKey::Enter) => { let id = Self::matches(items, q).get(*sel).map(|c| c.id); self.palette = None; return id.map_or(Out::Done, |i| Out::Run(i.into())); }
                _ => if let Some(t) = &e.text { if !m.control_key() { q.push_str(t); *sel = 0; } } }
            return Out::Done;
        }
        if (m.control_key() || m.super_key()) && m.shift_key() { if let Key::Character(k) = &e.logical_key { if k.eq_ignore_ascii_case("p") { self.open_palette(); return Out::Done; } } }
        Out::Pass
    }
}
/// Zoom control of the status bar, right aligned: [-] slider [+] 100%. Adds the hotspots "zoom.out", "zoom.track" and "zoom.in".
pub fn zoom_bar(c: &Canvas, w: f32, h: f32, zoom: f32, (min, max): (f32, f32), accent: u32, ink: u32, txt: Txt, hot: &mut Vec<(Rect, String)>) {
    let x = w - 214.; icon(c, "zoom_out", x, h - 21., 18., ink); hot.push((Rect::new(x, h - 23., x + 20., h - 1.), "zoom.out".into()));
    let track = Rect::new(x + 26., h - 14., x + 146., h - 10.); fill(c, track, 0xB5BAC2); let kx = track.left + ((zoom - min) / (max - min)).clamp(0., 1.) * track.width(); rrect(c, Rect::new(kx - 4., h - 20., kx + 4., h - 4.), 3., accent);
    hot.push((Rect::new(track.left - 4., h - 22., track.right + 4., h - 2.), "zoom.track".into()));
    icon(c, "zoom_in", x + 152., h - 21., 18., ink); hot.push((Rect::new(x + 152., h - 23., x + 172., h - 1.), "zoom.in".into())); txt(c, &format!("{}%", (zoom * 100.).round() as i32), x + 176., h - 8., 12., false, ink);
}
/// Zoom value for a click at `x` on the "zoom.track" hotspot drawn by `zoom_bar`.
pub fn zoom_at(hot: &[(Rect, String)], x: f32, (min, max): (f32, f32)) -> Option<f32> { let r = hot.iter().find(|(_, i)| i == "zoom.track")?.0; Some((min + (x - r.left - 4.) / (r.width() - 8.) * (max - min)).clamp(min, max)) }
#[cfg(test)]
mod tests { use super::*;
    #[test] fn zoom_track_maps_clicks() {
        let hot = vec![(Rect::new(100., 0., 232., 10.), "zoom.track".to_string())]; // 4 px margin on both sides of the 120 px track
        assert_eq!(zoom_at(&hot, 104., (0.5, 2.5)), Some(0.5)); assert_eq!(zoom_at(&hot, 228., (0.5, 2.5)), Some(2.5)); assert_eq!(zoom_at(&hot, 5000., (0.5, 2.5)), Some(2.5)); assert_eq!(zoom_at(&[], 1., (0., 1.)), None);
        assert!((zoom_at(&hot, 166., (0.5, 2.5)).unwrap() - 1.5).abs() < 1e-5);
    }
    #[test] fn qat_roundtrip_and_menu_flow() {
        let f = std::env::temp_dir().join(format!("omni-qat-test-{}.txt", std::process::id())); let _ = std::fs::remove_file(&f);
        let valid = |s: &str| s != "gone"; let mut c = Chrome::new(0xD35400, f.clone(), &["file.save", "edit.undo"], &["file.save", "edit.undo", "file.open"], "view.ribbon", &valid);
        assert_eq!(c.qat, ["file.save", "edit.undo"]);
        assert_eq!(c.mouse(Some("qat.menu"), 120., 10., false, false, &|_| true), Out::Done); assert_eq!(c.menu, Some(120.));
        assert_eq!(c.mouse(Some("qat:file.open"), 130., 80., false, false, &|_| true), Out::Done); assert!(c.qat.contains(&"file.open".to_string()) && c.menu.is_some(), "menu stays open after toggling");
        c.mouse(Some("qat:file.save"), 130., 70., false, false, &|_| true); assert_eq!(c.qat, ["edit.undo", "file.open"]);
        assert_eq!(c.mouse(None, 5., 5., false, false, &|_| true), Out::Done); assert!(c.menu.is_none());
        std::fs::write(&f, "gone\nfile.open\n").unwrap(); let c2 = Chrome::new(0, f.clone(), &["x"], &[], "v", &valid); assert_eq!(c2.qat, ["file.open"], "stale ids are dropped");
        // ribbon context menu
        let mut c = Chrome::new(0, f.clone(), &["file.save"], &[], "view.ribbon", &valid);
        assert_eq!(c.mouse(Some("edit.redo"), 50., 60., true, true, &|_| true), Out::Done); assert_eq!(c.ctx.as_ref().unwrap().2.as_deref(), Some("edit.redo"));
        assert_eq!(c.mouse(Some("ctx:collapse"), 0., 0., false, false, &|_| true), Out::Run("view.ribbon".into())); assert_eq!(c.mouse(None, 1., 1., true, false, &|_| true), Out::Pass);
        let _ = std::fs::remove_file(&f);
    }
    #[test] fn colour_mix() { assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080); assert_eq!(mix(0xFF0000, 0x000000, 0.0), 0xFF0000); }
}
