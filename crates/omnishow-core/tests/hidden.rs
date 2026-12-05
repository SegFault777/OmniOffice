// SPDX-License-Identifier: GPL-3.0-only
//! Hidden slides survive OMS and PPTX round trips (PPTX: `show="0"` on `p:sld`).
use omnishow_core::*;
fn deck() -> Deck { Deck { slides: vec![Slide { title: "A".into(), ..Default::default() }, Slide { title: "B".into(), hidden: true, ..Default::default() }, Slide { title: "C".into(), ..Default::default() }], theme: Default::default(), numbers: false, footer: String::new(), date: false } }
#[test] fn oms_round_trip() { let b = Deck::from_oms(&deck().to_oms()).unwrap(); assert_eq!(b.slides.iter().map(|s| s.hidden).collect::<Vec<_>>(), vec![false, true, false]); }
#[test] fn pptx_round_trip() {
    let bytes = pptx::write(&deck()); let b = pptx::read(&bytes).unwrap(); assert_eq!(b.slides.iter().map(|s| s.hidden).collect::<Vec<_>>(), vec![false, true, false]);
    if let Ok(dir) = std::env::var("OMNI_PPTX_OUT") { std::fs::write(format!("{dir}/hidden.pptx"), bytes).unwrap(); }
}

#[test] fn distribute_and_align() {
    let mk = |x: f32, w: f32| Shape { x, w, ..Shape::new(ShapeKind::Rect) };
    let mut sl = Slide { shapes: vec![mk(0.7, 0.1), mk(0.1, 0.2), mk(0.3, 0.1)], ..Default::default() };
    assert!(sl.distribute(true));
    // by position: 0.1..0.3, then 0.3-wide gap... total width 0.4, span 0.7, gap 0.15
    let xs: Vec<f32> = sl.shapes.iter().map(|s| s.x).collect(); assert!((xs[1] - 0.1).abs() < 1e-5 && (xs[2] - 0.45).abs() < 1e-5 && (xs[0] - 0.7).abs() < 1e-5, "{xs:?}");
    assert!(!Slide { shapes: vec![mk(0., 0.1)], ..Default::default() }.distribute(false));
    sl.align(1, "center"); assert!((sl.shapes[1].x - 0.4).abs() < 1e-5); sl.align(1, "bottom"); assert!((sl.shapes[1].y + sl.shapes[1].h - 0.98).abs() < 1e-5);
}
