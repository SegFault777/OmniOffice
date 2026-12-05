// SPDX-License-Identifier: GPL-3.0-only
//! The OmniOffice logos (CC BY-SA 4.0, see assets/logo/README.md), embedded as small PNG files: window icons, title bar and launcher.
use skia_safe::{AlphaType, Canvas, ColorType, Data, FilterMode, Image, ImageInfo, MipmapMode, Paint, Rect, SamplingOptions};
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Logo { Doc, Cel, Show, Office, /** wordmark, black lettering (light backgrounds) */ Word, /** wordmark, white lettering (dark backgrounds) */ WordW }

impl Logo {
    fn bytes(self) -> &'static [u8] {
        match self {
            Logo::Doc => include_bytes!("../../../assets/logo/small/OmniDoc.png"), Logo::Cel => include_bytes!("../../../assets/logo/small/OmniCel.png"),
            Logo::Show => include_bytes!("../../../assets/logo/small/OmniShow.png"), Logo::Office => include_bytes!("../../../assets/logo/small/OmniOffice.png"),
            Logo::Word => include_bytes!("../../../assets/logo/small/OmniOfficeWord.png"), Logo::WordW => include_bytes!("../../../assets/logo/small/OmniOfficeWordW.png"),
        }
    }
    /// Icon of an application by its window title or name ("OmniCel", "OmniShow 202649a", ...); anything else gets the suite icon.
    pub fn for_app(name: &str) -> Logo {
        if name.starts_with("OmniDoc") { Logo::Doc } else if name.starts_with("OmniCel") { Logo::Cel } else if name.starts_with("OmniShow") { Logo::Show } else { Logo::Office }
    }
}
thread_local! { static CACHE: RefCell<HashMap<Logo, Option<Image>>> = RefCell::new(HashMap::new()); }
fn image(l: Logo) -> Option<Image> { CACHE.with(|c| c.borrow_mut().entry(l).or_insert_with(|| Image::from_encoded(Data::new_copy(l.bytes()))).clone()) }

/// Draws the logo scaled into `r` (aspect ratio of the destination is the caller's business: icons are square, wordmarks 2:1).
pub fn draw(c: &Canvas, l: Logo, r: Rect) {
    if let Some(i) = image(l) { let mut p = Paint::default(); p.set_anti_alias(true); c.draw_image_rect_with_sampling_options(&i, None, r, SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear), &p); }
}
/// Window / task bar icon (64x64 RGBA).
pub fn window_icon(l: Logo) -> Option<winit::window::Icon> {
    let src = image(l)?; let mut s = skia_safe::surfaces::raster_n32_premul((64, 64))?;
    draw_into(s.canvas(), &src, Rect::new(0., 0., 64., 64.));
    let info = ImageInfo::new((64, 64), ColorType::RGBA8888, AlphaType::Unpremul, None); let mut buf = vec![0u8; 64 * 64 * 4];
    if !s.image_snapshot().read_pixels(&info, &mut buf, 64 * 4, (0, 0), skia_safe::image::CachingHint::Allow) { return None; }
    winit::window::Icon::from_rgba(buf, 64, 64).ok()
}
fn draw_into(c: &Canvas, i: &Image, r: Rect) { let mut p = Paint::default(); p.set_anti_alias(true); c.draw_image_rect_with_sampling_options(i, None, r, SamplingOptions::new(FilterMode::Linear, MipmapMode::Linear), &p); }
