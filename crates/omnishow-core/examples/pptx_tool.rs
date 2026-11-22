// SPDX-License-Identifier: GPL-3.0-only
//! Interop helper used by tools/interop_test.py: `pptx_tool demo OUT.pptx` / `pptx_tool dump IN.pptx`.
use omnishow_core::{pptx, Deck, Layout, Shape, ShapeKind, Slide, Transition};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    match a.get(1).map(|s| s.as_str()) {
        Some("demo") => { let d = Deck { numbers: true, slides: vec![
            Slide { title: "Quarterly Review 분기 보고".into(), bullets: vec!["Strategy".into(), "전략".into()], notes: "Welcome everyone".into(), layout: Layout::Title, transition: Transition::Fade, shapes: vec![] },
            Slide { title: "Highlights".into(), bullets: vec!["Revenue up".into(), "Costs down".into()], shapes: vec![Shape { text: "+12%".into(), color: Some(0x1F6FB2), x: 0.55, y: 0.45, w: 0.3, h: 0.25, ..Shape::new(ShapeKind::Ellipse) }], ..Default::default() }], ..Deck::default() };
            std::fs::write(&a[2], pptx::write(&d)).unwrap(); }
        Some("dump") => { let d = pptx::read(&std::fs::read(&a[2]).unwrap()).unwrap(); println!("theme={:?} numbers={} slides={}", d.theme, d.numbers, d.slides.len());
            for (i, s) in d.slides.iter().enumerate() { println!("#{} layout={:?} title={:?} bullets={:?} notes={:?} shapes={:?}", i + 1, s.layout, s.title, s.bullets, s.notes, s.shapes.iter().map(|x| (x.kind, x.text.clone(), x.image.is_some())).collect::<Vec<_>>()); } }
        _ => eprintln!("usage: pptx_tool demo|dump FILE"),
    }
}
