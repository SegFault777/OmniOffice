// SPDX-License-Identifier: GPL-3.0-only
//! Hidden slides survive OMS and PPTX round trips (PPTX: `show="0"` on `p:sld`).
use omnishow_core::*;
fn deck() -> Deck { Deck { slides: vec![Slide { title: "A".into(), ..Default::default() }, Slide { title: "B".into(), hidden: true, ..Default::default() }, Slide { title: "C".into(), ..Default::default() }], theme: Default::default(), numbers: false, footer: String::new(), date: false, four_three: false } }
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

#[test] fn align_all_and_timings_and_size() {
    let mk = |x: f32, y: f32, w: f32, h: f32| Shape { x, y, w, h, ..Shape::new(ShapeKind::Rect) };
    let mut sl = Slide { shapes: vec![mk(0.5, 0.1, 0.2, 0.1), mk(0.1, 0.6, 0.1, 0.2), mk(0.3, 0.3, 0.3, 0.3)], ..Default::default() };
    assert!(sl.align_all("left")); assert!(sl.shapes.iter().all(|s| (s.x - 0.1).abs() < 1e-5)); assert!(sl.align_all("bottom")); assert!(sl.shapes.iter().all(|s| (s.y + s.h - 0.8).abs() < 1e-5));
    assert!(sl.align_all("center")); let mid: Vec<f32> = sl.shapes.iter().map(|s| s.x + s.w / 2.).collect(); assert!(mid.iter().all(|m| (m - mid[0]).abs() < 1e-5)); assert!(!Slide { shapes: vec![mk(0., 0., 0.1, 0.1)], ..Default::default() }.align_all("left"));
}
fn timed() -> Deck { Deck { slides: vec![Slide { title: "A".into(), advance: Some(5), transition: Transition::Fade, ..Default::default() }, Slide { title: "B".into(), advance: Some(12), ..Default::default() }, Slide { title: "C".into(), ..Default::default() }],
    theme: Default::default(), numbers: false, footer: String::new(), date: false, four_three: true } }
#[test] fn oms_keeps_timings_and_size() { let b = Deck::from_oms(&timed().to_oms()).unwrap(); assert!(b.four_three); assert_eq!(b.slides.iter().map(|s| s.advance).collect::<Vec<_>>(), vec![Some(5), Some(12), None]); assert_eq!(b.slides[0].transition, Transition::Fade); }
#[test] fn pptx_keeps_timings_and_size() {
    let bytes = pptx::write(&timed()); let b = pptx::read(&bytes).unwrap(); assert!(b.four_three, "4:3 slide size"); assert_eq!(b.slides.iter().map(|s| s.advance).collect::<Vec<_>>(), vec![Some(5), Some(12), None]); assert_eq!(b.slides[0].transition, Transition::Fade);
    let wide = pptx::read(&pptx::write(&Deck { four_three: false, ..timed() })).unwrap(); assert!(!wide.four_three);
    if let Ok(dir) = std::env::var("OMNI_PPTX_OUT") { std::fs::write(format!("{dir}/timed43.pptx"), bytes).unwrap(); }
}
#[test] fn odp_keeps_size() { let (bytes, warn) = omnishow_core::open::save("odp", &timed()).unwrap(); assert!(warn.iter().any(|w| w.contains("timings")), "{warn:?}"); assert!(omnishow_core::open::load("odp", &bytes).unwrap().four_three);
    if let Ok(dir) = std::env::var("OMNI_PPTX_OUT") { std::fs::write(format!("{dir}/timed43.odp"), bytes).unwrap(); } }
