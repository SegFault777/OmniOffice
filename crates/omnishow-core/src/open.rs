// SPDX-License-Identifier: GPL-3.0-only
//! Opening and saving presentations by file extension. Containers are recognised by their content, so a deck with a
//! "wrong" extension (a .pptx renamed to .show) still opens.
use crate::{odp, ppt, pptx, Deck};
use omni_common::{cfb::Cfb, zipio};

/// (extension, name, can be written)
pub const FORMATS: &[(&str, &str, bool)] = &[
    ("oms", "OmniShow", true), ("pptx", "PowerPoint", true), ("odp", "OpenDocument presentation", true), ("show", "Hancom Show", true), ("md", "Markdown outline", true),
    ("ppt", "PowerPoint 97-2003", false), ("pps", "PowerPoint show 97-2003", false), ("pot", "PowerPoint template 97-2003", false), ("dps", "WPS Presentation", false),
];
pub fn is_writable(ext: &str) -> bool { FORMATS.iter().any(|f| f.0 == ext && f.2) }
pub fn read_exts() -> Vec<&'static str> { FORMATS.iter().map(|f| f.0).collect() }
pub fn write_exts() -> Vec<&'static str> { FORMATS.iter().filter(|f| f.2).map(|f| f.0).collect() }
fn proprietary(ext: &str) -> String {
    match ext {
        "show" => "This .show file is not an OpenXML or OpenDocument presentation. Hancom Show 2007 and older (.hpt) use a proprietary format that cannot be read; in Hancom Show use Save As > PowerPoint (.pptx).".into(),
        "dps" => "WPS Presentation (.dps) uses a proprietary format without a public specification and cannot be read directly; in WPS use Save As > PowerPoint (.pptx / .ppt) or OpenDocument (.odp).".into(),
        _ => format!("Not a presentation file OmniShow can read (.{ext})"),
    }
}
pub fn load(ext: &str, d: &[u8]) -> Result<Deck, String> {
    match ext {
        "oms" => Deck::from_oms(d),
        "md" | "txt" => Ok(Deck::from_markdown(&String::from_utf8_lossy(d))),
        _ => {
            if d.starts_with(b"PK") {
                if zipio::read(d, "ppt/presentation.xml").ok().flatten().is_some() { return pptx::read(d); }
                if zipio::read(d, "content.xml").ok().flatten().is_some() { return odp::read(d); }
            } else if let Ok(c) = Cfb::open(d) { if c.stream("PowerPoint Document").is_some() { return ppt::read(d); } }
            Err(proprietary(ext))
        }
    }
}
pub fn save(ext: &str, deck: &Deck) -> Result<(Vec<u8>, Vec<String>), String> {
    match ext {
        "pptx" => Ok((pptx::write(deck), vec![])),
        "show" => Ok((pptx::write(deck), vec!["written with the OpenXML (.pptx) structure that Hancom Show 2010+ uses; not tested in Hancom Show".into()])),
        "odp" => odp::write(deck).map(|(b, mut w)| { if deck.footer.len() + deck.date as usize > 0 { w.push("footer and date are not saved in .odp".into()); } if deck.slides.iter().any(|s| s.hidden) { w.push("hidden slides are not saved in .odp".into()); } if deck.slides.iter().any(|s| s.advance.is_some()) { w.push("automatic slide timings are not saved in .odp".into()); } if deck.four_three { w.push("4:3 size: LibreOffice 24.2 shows our .odp with 16:9 pages, use .pptx for 4:3".into()); } (b, w) }), "oms" => Ok((deck.to_oms(), vec![])), "md" => Ok((deck.to_markdown().into_bytes(), vec!["Markdown keeps only titles, bullets and notes".into()])),
        "ppt" | "pps" | "pot" => Err("PowerPoint 97-2003 files can be opened but not written; save as .pptx instead".into()),
        "dps" => Err("WPS .dps cannot be written (proprietary format); save as .pptx instead".into()),
        _ => Err(format!("cannot save .{ext}")),
    }
}
#[cfg(test)]
mod tests { use super::*;
    #[test] fn extensions_do_not_decide() {
        let d = Deck::from_markdown("# T\n- one\n> note\n"); for ext in ["pptx", "odp", "show"] { let (b, _) = save(ext, &d).unwrap(); for open_as in ["pptx", "odp", "show", "dps", "ppt"] { assert_eq!(load(open_as, &b).unwrap().slides[0].title, "T", "{ext} as {open_as}"); } }
        assert!(load("show", b"nope").unwrap_err().contains("Hancom")); assert!(load("dps", &[0u8; 600]).unwrap_err().contains("WPS")); assert!(save("ppt", &d).is_err() && save("dps", &d).is_err() && is_writable("show") && !is_writable("dps"));
    }
}
