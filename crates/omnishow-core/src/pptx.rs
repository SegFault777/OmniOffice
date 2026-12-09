// SPDX-License-Identifier: GPL-3.0-only
//! PPTX (Office Open XML presentation) reader and writer. The writer emits a 16:9 deck with a blank layout, text boxes, preset
//! shapes, pictures, transitions (fade/push/wipe), slide numbers and speaker notes. The reader also understands files made by
//! PowerPoint and other tools (title/body placeholders, text boxes, preset shapes, pictures, lines, notes, transitions).
//! Not supported: animations, groups, tables, charts, SmartArt and master-inherited geometry.
use crate::*;
use omni_common::xml::{self, attr, esc, Ev};
use std::collections::HashMap;
use std::sync::Arc;

const W: f64 = 12_192_000.; const H: f64 = 6_858_000.; const PX: f64 = 12_700.; // 960x540 "points" canvas
fn hex(c: u32) -> String { format!("{c:06X}") }
fn prst(k: ShapeKind) -> &'static str { match k { ShapeKind::Rect | ShapeKind::TextBox | ShapeKind::Image => "rect", ShapeKind::Ellipse => "ellipse", ShapeKind::RoundRect => "roundRect", ShapeKind::Triangle => "triangle", ShapeKind::Arrow => "rightArrow", ShapeKind::Star => "star5", ShapeKind::Line => "line" } }
/// Slide size in EMU and the width of the point canvas (the height is always 540).
struct Dim { w: f64, h: f64, cw: f64 }
fn xfrm(x: f64, y: f64, w: f64, h: f64) -> String { format!("<a:xfrm><a:off x=\"{}\" y=\"{}\"/><a:ext cx=\"{}\" cy=\"{}\"/></a:xfrm>", x as i64, y as i64, w as i64, h as i64) }
fn para(text: &str, size: u32, color: u32, algn: &str, bullet: bool) -> String {
    format!("<a:p><a:pPr algn=\"{algn}\"{}>{}</a:pPr><a:r><a:rPr lang=\"en-US\" sz=\"{}\" dirty=\"0\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:latin typeface=\"Calibri\"/><a:ea typeface=\"Malgun Gothic\"/></a:rPr><a:t>{}</a:t></a:r></a:p>",
        if bullet { " marL=\"342900\" indent=\"-342900\"" } else { "" }, if bullet { "<a:buFont typeface=\"Arial\"/><a:buChar char=\"&#8226;\"/>" } else { "<a:buNone/>" }, size * 100, hex(color), esc(text))
}
fn textbox(id: usize, name: &str, (x, y, w, h): (f64, f64, f64, f64), paras: &str, anchor: &str) -> String {
    format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\" rtlCol=\"0\" anchor=\"{anchor}\"><a:noAutofit/></a:bodyPr><a:lstStyle/>{paras}</p:txBody></p:sp>", xfrm(x * PX, y * PX, w * PX, h * PX))
}
const NS: &str = "xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" xmlns:r=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships\" xmlns:p=\"http://schemas.openxmlformats.org/presentationml/2006/main\"";
const GRP: &str = "<p:nvGrpSpPr><p:cNvPr id=\"1\" name=\"\"/><p:cNvGrpSpPr/><p:nvPr/></p:nvGrpSpPr><p:grpSpPr><a:xfrm><a:off x=\"0\" y=\"0\"/><a:ext cx=\"0\" cy=\"0\"/><a:chOff x=\"0\" y=\"0\"/><a:chExt cx=\"0\" cy=\"0\"/></a:xfrm></p:grpSpPr>";
const XML: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>";
fn rels(items: &[(&str, &str, &str)]) -> String { format!("{XML}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\">{}</Relationships>", items.iter().map(|(id, t, tg)| format!("<Relationship Id=\"{id}\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/{t}\" Target=\"{tg}\"/>")).collect::<String>()) }
fn theme() -> String {
    let fills = "<a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill>".repeat(3); let ln = |w: u32| format!("<a:ln w=\"{w}\"><a:solidFill><a:schemeClr val=\"phClr\"/></a:solidFill></a:ln>");
    format!("{XML}<a:theme xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" name=\"OmniShow\"><a:themeElements><a:clrScheme name=\"Office\"><a:dk1><a:sysClr val=\"windowText\" lastClr=\"000000\"/></a:dk1><a:lt1><a:sysClr val=\"window\" lastClr=\"FFFFFF\"/></a:lt1><a:dk2><a:srgbClr val=\"44546A\"/></a:dk2><a:lt2><a:srgbClr val=\"E7E6E6\"/></a:lt2><a:accent1><a:srgbClr val=\"4472C4\"/></a:accent1><a:accent2><a:srgbClr val=\"ED7D31\"/></a:accent2><a:accent3><a:srgbClr val=\"A5A5A5\"/></a:accent3><a:accent4><a:srgbClr val=\"FFC000\"/></a:accent4><a:accent5><a:srgbClr val=\"5B9BD5\"/></a:accent5><a:accent6><a:srgbClr val=\"70AD47\"/></a:accent6><a:hlink><a:srgbClr val=\"0563C1\"/></a:hlink><a:folHlink><a:srgbClr val=\"954F72\"/></a:folHlink></a:clrScheme><a:fontScheme name=\"Office\"><a:majorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:majorFont><a:minorFont><a:latin typeface=\"Calibri\"/><a:ea typeface=\"\"/><a:cs typeface=\"\"/></a:minorFont></a:fontScheme><a:fmtScheme name=\"Office\"><a:fillStyleLst>{fills}</a:fillStyleLst><a:lnStyleLst>{}{}{}</a:lnStyleLst><a:effectStyleLst>{}</a:effectStyleLst><a:bgFillStyleLst>{fills}</a:bgFillStyleLst></a:fmtScheme></a:themeElements></a:theme>", ln(6350), ln(12700), ln(19050), "<a:effectStyle><a:effectLst/></a:effectStyle>".repeat(3))
}
pub fn write(deck: &Deck) -> Vec<u8> {
    let dm = if deck.four_three { Dim { w: 9_144_000., h: H, cw: 720. } } else { Dim { w: W, h: H, cw: 960. } };
    let tc = deck.theme.colors(); let n = deck.slides.len(); let mut z = zipio::Writer::new();
    let mut ct = format!("{XML}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Default Extension=\"png\" ContentType=\"image/png\"/><Default Extension=\"jpeg\" ContentType=\"image/jpeg\"/><Default Extension=\"gif\" ContentType=\"image/gif\"/>");
    for (p, t) in [("/ppt/presentation.xml", "presentation.main"), ("/ppt/slideMasters/slideMaster1.xml", "slideMaster"), ("/ppt/slideLayouts/slideLayout1.xml", "slideLayout"), ("/ppt/notesMasters/notesMaster1.xml", "notesMaster")] { ct.push_str(&format!("<Override PartName=\"{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.{t}+xml\"/>")); }
    for p in ["/ppt/theme/theme1.xml", "/ppt/theme/theme2.xml"] { ct.push_str(&format!("<Override PartName=\"{p}\" ContentType=\"application/vnd.openxmlformats-officedocument.theme+xml\"/>")); }
    for i in 1..=n { ct.push_str(&format!("<Override PartName=\"/ppt/slides/slide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.slide+xml\"/><Override PartName=\"/ppt/notesSlides/notesSlide{i}.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.presentationml.notesSlide+xml\"/>")); }
    ct.push_str("</Types>"); z.add("[Content_Types].xml", ct.as_bytes());
    z.add("_rels/.rels", rels(&[("rId1", "officeDocument", "ppt/presentation.xml")]).as_bytes());
    let mut prels = vec![("rId1".to_string(), "slideMaster", "slideMasters/slideMaster1.xml".to_string()), ("rId2".into(), "notesMaster", "notesMasters/notesMaster1.xml".into()), ("rId3".into(), "theme", "theme/theme1.xml".into())];
    for i in 1..=n { prels.push((format!("rId{}", 3 + i), "slide", format!("slides/slide{i}.xml"))); }
    z.add("ppt/_rels/presentation.xml.rels", rels(&prels.iter().map(|(a, b, c)| (a.as_str(), *b, c.as_str())).collect::<Vec<_>>()).as_bytes());
    z.add("ppt/presentation.xml", format!("{XML}<p:presentation {NS}><p:sldMasterIdLst><p:sldMasterId id=\"2147483648\" r:id=\"rId1\"/></p:sldMasterIdLst><p:notesMasterIdLst><p:notesMasterId r:id=\"rId2\"/></p:notesMasterIdLst><p:sldIdLst>{}</p:sldIdLst><p:sldSz cx=\"{}\" cy=\"{}\"/><p:notesSz cx=\"6858000\" cy=\"9144000\"/></p:presentation>", (1..=n).map(|i| format!("<p:sldId id=\"{}\" r:id=\"rId{}\"/>", 255 + i, 3 + i)).collect::<String>(), dm.w as i64, dm.h as i64).as_bytes());
    let clr = "<p:clrMap bg1=\"lt1\" tx1=\"dk1\" bg2=\"lt2\" tx2=\"dk2\" accent1=\"accent1\" accent2=\"accent2\" accent3=\"accent3\" accent4=\"accent4\" accent5=\"accent5\" accent6=\"accent6\" hlink=\"hlink\" folHlink=\"folHlink\"/>";
    z.add("ppt/slideMasters/slideMaster1.xml", format!("{XML}<p:sldMaster {NS}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{GRP}</p:spTree></p:cSld>{clr}<p:sldLayoutIdLst><p:sldLayoutId id=\"2147483649\" r:id=\"rId1\"/></p:sldLayoutIdLst></p:sldMaster>").as_bytes());
    z.add("ppt/slideMasters/_rels/slideMaster1.xml.rels", rels(&[("rId1", "slideLayout", "../slideLayouts/slideLayout1.xml"), ("rId2", "theme", "../theme/theme1.xml")]).as_bytes());
    z.add("ppt/slideLayouts/slideLayout1.xml", format!("{XML}<p:sldLayout {NS} type=\"blank\" preserve=\"1\"><p:cSld name=\"Blank\"><p:spTree>{GRP}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:sldLayout>").as_bytes());
    z.add("ppt/slideLayouts/_rels/slideLayout1.xml.rels", rels(&[("rId1", "slideMaster", "../slideMasters/slideMaster1.xml")]).as_bytes());
    z.add("ppt/notesMasters/notesMaster1.xml", format!("{XML}<p:notesMaster {NS}><p:cSld><p:bg><p:bgRef idx=\"1001\"><a:schemeClr val=\"bg1\"/></p:bgRef></p:bg><p:spTree>{GRP}</p:spTree></p:cSld>{clr}</p:notesMaster>").as_bytes());
    z.add("ppt/notesMasters/_rels/notesMaster1.xml.rels", rels(&[("rId1", "theme", "../theme/theme2.xml")]).as_bytes());
    z.add("ppt/theme/theme1.xml", theme().as_bytes()); z.add("ppt/theme/theme2.xml", theme().as_bytes());
    let mut media_n = 0;
    for (i, s) in deck.slides.iter().enumerate() {
        let i = i + 1; let mut srels: Vec<(String, &str, String)> = vec![("rId1".into(), "slideLayout", "../slideLayouts/slideLayout1.xml".into()), ("rId2".into(), "notesSlide", format!("../notesSlides/notesSlide{i}.xml"))];
        let mut sp = String::new(); let mut id = 2;
        let bg = if s.layout == Layout::Section { tc.accent } else { tc.bg };
        let title_col = if s.layout == Layout::Section { 0xFFFFFF } else { tc.title }; let text_col = if s.layout == Layout::Section { 0xFFFFFF } else { tc.text };
        match s.layout {
            Layout::Content => {
                sp.push_str(&format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Accent\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr></p:sp>", xfrm(0., 0., 14. * PX, dm.h), hex(tc.accent))); id += 1;
                sp.push_str(&textbox(id, "Title", (60., 50., 840., 90.), &para(&s.title, 44, title_col, "l", false), "ctr")); id += 1;
                if !s.bullets.is_empty() { sp.push_str(&textbox(id, "Bullets", (70., 165., 830., 330.), &s.bullets.iter().map(|b| para(b, 30, text_col, "l", true)).collect::<String>(), "t")); id += 1; }
            }
            Layout::Title => {
                sp.push_str(&textbox(id, "Title", (60., 170., 840., 110.), &para(&s.title, 56, title_col, "ctr", false), "ctr")); id += 1;
                if !s.bullets.is_empty() { sp.push_str(&textbox(id, "Bullets", (120., 300., 720., 180.), &s.bullets.iter().map(|b| para(b, 28, text_col, "ctr", false)).collect::<String>(), "t")); id += 1; }
            }
            Layout::Section => {
                sp.push_str(&textbox(id, "Title", (70., 270., 820., 100.), &para(&s.title, 60, title_col, "l", false), "ctr")); id += 1;
                if !s.bullets.is_empty() { sp.push_str(&textbox(id, "Bullets", (74., 380., 800., 120.), &s.bullets.iter().map(|b| para(b, 26, text_col, "l", false)).collect::<String>(), "t")); id += 1; }
            }
            Layout::Blank => {}
        }
        for (k, sh) in s.shapes.iter().enumerate() {
            let (x, y, w, h) = (sh.x as f64 * dm.w, sh.y as f64 * dm.h, sh.w as f64 * dm.w, sh.h as f64 * dm.h); let fill = sh.color.unwrap_or(tc.accent); let on_fill = if sh.color.is_none() && deck.theme == Theme::Mono { 0x1E1F22 } else { 0xFFFFFF };
            let name = format!("Shape {}", k + 1);
            match (sh.kind, &sh.image) {
                (ShapeKind::Image, Some(d)) => { media_n += 1; let ext = omni_common::image::ext(d).unwrap_or("png"); z.add(&format!("ppt/media/img{media_n}.{ext}"), d); let rid = format!("rIdImg{media_n}"); srels.push((rid.clone(), "image", format!("../media/img{media_n}.{ext}")));
                    sp.push_str(&format!("<p:pic><p:nvPicPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvPicPr><a:picLocks noChangeAspect=\"1\"/></p:cNvPicPr><p:nvPr/></p:nvPicPr><p:blipFill><a:blip r:embed=\"{rid}\"/><a:stretch><a:fillRect/></a:stretch></p:blipFill><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom></p:spPr></p:pic>", xfrm(x, y, w, h))); }
                (ShapeKind::Image, None) => continue,
                (ShapeKind::Line, _) => sp.push_str(&format!("<p:cxnSp><p:nvCxnSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvCxnSpPr/><p:nvPr/></p:nvCxnSpPr><p:spPr>{}<a:prstGeom prst=\"line\"><a:avLst/></a:prstGeom><a:ln w=\"38100\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:ln></p:spPr></p:cxnSp>", xfrm(x, y, w, h), hex(fill))),
                (ShapeKind::TextBox, _) => sp.push_str(&textbox(id, &name, (x / PX, y / PX, w / PX, h / PX), &para(&sh.text, 28, sh.color.unwrap_or(tc.text), "l", false), "t")),
                (k2, _) => sp.push_str(&format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"{}\"><a:avLst/></a:prstGeom><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:ln><a:noFill/></a:ln></p:spPr><p:txBody><a:bodyPr wrap=\"square\" rtlCol=\"0\" anchor=\"ctr\"><a:noAutofit/></a:bodyPr><a:lstStyle/>{}</p:txBody></p:sp>", xfrm(x, y, w, h), prst(k2), hex(fill), para(&sh.text, 24, on_fill, "ctr", false))),
            }
            id += 1;
        }
        if deck.numbers { sp.push_str(&format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"Slide Number\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\" rtlCol=\"0\" anchor=\"b\"/><a:lstStyle/><a:p><a:pPr algn=\"r\"/><a:fld id=\"{{B6F15528-21DE-4FAA-801E-634DDDAF4B2B}}\" type=\"slidenum\"><a:rPr lang=\"en-US\" sz=\"2000\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:rPr><a:t>{i}</a:t></a:fld></a:p></p:txBody></p:sp>", xfrm((dm.cw - 160.) * PX, 480. * PX, 120. * PX, 40. * PX), hex(text_col))); }
        let tbox = |id: usize, name: &str, x: f64, w: f64, algn: &str, txt: &str| format!("<p:sp><p:nvSpPr><p:cNvPr id=\"{id}\" name=\"{name}\"/><p:cNvSpPr txBox=\"1\"/><p:nvPr/></p:nvSpPr><p:spPr>{}<a:prstGeom prst=\"rect\"><a:avLst/></a:prstGeom><a:noFill/></p:spPr><p:txBody><a:bodyPr wrap=\"square\" rtlCol=\"0\" anchor=\"b\"/><a:lstStyle/><a:p><a:pPr algn=\"{algn}\"/><a:r><a:rPr lang=\"en-US\" sz=\"1600\"><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill></a:rPr><a:t>{}</a:t></a:r></a:p></p:txBody></p:sp>", xfrm(x * PX, 480. * PX, w * PX, 40. * PX), hex(text_col), esc(txt));
        if !deck.footer.is_empty() { sp.push_str(&tbox(id + 1, "Footer", (dm.cw - 360.) / 2., 360., "ctr", &deck.footer)); }
        if deck.date { let n = omni_common::clock::now(); sp.push_str(&tbox(id + 2, "Date", 40., 240., "l", &omni_common::clock::format("iso", n))); }
        let adv = s.advance.map(|a| format!(" advClick=\"1\" advTm=\"{}\"", a as u64 * 1000)).unwrap_or_default();
        let tr = match s.transition { Transition::None => if adv.is_empty() { String::new() } else { format!("<p:transition{adv}/>") }, Transition::Fade => format!("<p:transition spd=\"med\"{adv}><p:fade/></p:transition>"), Transition::Push => format!("<p:transition spd=\"med\"{adv}><p:push dir=\"l\"/></p:transition>"), Transition::Wipe => format!("<p:transition spd=\"med\"{adv}><p:wipe dir=\"r\"/></p:transition>") };
        z.add(&format!("ppt/slides/slide{i}.xml"), format!("{XML}<p:sld {NS}{}><p:cSld name=\"layout:{}\"><p:bg><p:bgPr><a:solidFill><a:srgbClr val=\"{}\"/></a:solidFill><a:effectLst/></p:bgPr></p:bg><p:spTree>{GRP}{sp}</p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr>{tr}</p:sld>", if s.hidden { " show=\"0\"" } else { "" }, s.layout.name(), hex(bg)).as_bytes());
        z.add(&format!("ppt/slides/_rels/slide{i}.xml.rels"), rels(&srels.iter().map(|(a, b, c)| (a.as_str(), *b, c.as_str())).collect::<Vec<_>>()).as_bytes());
        let notes: String = if s.notes.is_empty() { "<a:p><a:endParaRPr lang=\"en-US\"/></a:p>".into() } else { s.notes.lines().map(|l| format!("<a:p><a:r><a:rPr lang=\"en-US\"/><a:t>{}</a:t></a:r></a:p>", esc(l))).collect() };
        z.add(&format!("ppt/notesSlides/notesSlide{i}.xml"), format!("{XML}<p:notes {NS}><p:cSld><p:spTree>{GRP}<p:sp><p:nvSpPr><p:cNvPr id=\"2\" name=\"Notes Placeholder 1\"/><p:cNvSpPr><a:spLocks noGrp=\"1\"/></p:cNvSpPr><p:nvPr><p:ph type=\"body\" idx=\"1\"/></p:nvPr></p:nvSpPr><p:spPr/><p:txBody><a:bodyPr/><a:lstStyle/>{notes}</p:txBody></p:sp></p:spTree></p:cSld><p:clrMapOvr><a:masterClrMapping/></p:clrMapOvr></p:notes>").as_bytes());
        z.add(&format!("ppt/notesSlides/_rels/notesSlide{i}.xml.rels"), rels(&[("rId1", "notesMaster", "../notesMasters/notesMaster1.xml"), ("rId2", "slide", &format!("../slides/slide{i}.xml"))]).as_bytes());
    }
    z.finish()
}

/// Resolve a relationship target relative to the part that owns it ("../media/a.png" from "ppt/slides/slide1.xml").
fn resolve(base: &str, target: &str) -> String {
    if let Some(t) = target.strip_prefix('/') { return t.to_string(); }
    let mut parts: Vec<&str> = base.rsplit_once('/').map_or(vec![], |(d, _)| d.split('/').collect());
    for p in target.split('/') { match p { ".." => { parts.pop(); } "." | "" => {} x => parts.push(x) } } parts.join("/")
}
fn rel_map(d: &[u8], part: &str) -> HashMap<String, (String, String)> {
    let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
    zipio::read(d, &format!("{dir}/_rels/{file}.rels")).ok().flatten().map(|b| xml::parse(&String::from_utf8_lossy(&b)).into_iter().filter_map(|e| match e {
        Ev::Start(n, a) if n == "Relationship" => Some((attr(&a, "Id")?.to_string(), (attr(&a, "Type")?.rsplit('/').next().unwrap_or("").to_string(), resolve(part, attr(&a, "Target")?)))), _ => None }).collect()).unwrap_or_default()
}
fn notes_text(x: &str) -> String {
    let (mut out, mut para, mut in_t, mut in_sp, mut body, mut paras) = (Vec::<String>::new(), String::new(), false, false, false, 0);
    for ev in xml::parse(x) { match ev { Ev::Start(n, a) => match n.as_str() { "sp" => { in_sp = true; body = false; } "ph" if in_sp => body = attr(&a, "type") == Some("body"), "p" if in_sp && body => { para.clear(); paras += 1; } "t" if in_sp && body => in_t = true, _ => {} },
        Ev::End(n) => match n.as_str() { "t" => in_t = false, "p" if in_sp && body => out.push(std::mem::take(&mut para)), "sp" => in_sp = false, _ => {} }, Ev::Text(t) => if in_t { para.push_str(&t); } } }
    let _ = paras; while out.last().map_or(false, |l| l.is_empty()) { out.pop(); } out.join("\n")
}
pub fn read(d: &[u8]) -> Result<Deck, String> {
    let pres = String::from_utf8_lossy(&zipio::read(d, "ppt/presentation.xml")?.ok_or("PPTX: ppt/presentation.xml missing")?).into_owned();
    let prels = rel_map(d, "ppt/presentation.xml"); let (mut sw, mut sh_) = (W, H); let mut order: Vec<String> = vec![];
    for ev in xml::parse(&pres) { if let Ev::Start(n, a) = ev { match n.as_str() { "sldSz" => { sw = attr(&a, "cx").and_then(|v| v.parse().ok()).unwrap_or(W); sh_ = attr(&a, "cy").and_then(|v| v.parse().ok()).unwrap_or(H); } "sldId" => {} _ => {} } } }
    // relationship ids of the slides in presentation order ("r:id" has local name "id", same as the numeric id: use the rel attribute list)
    let mut rids = vec![]; { let mut rest = pres.as_str(); while let Some(p) = rest.find("<p:sldId ") { let tag = &rest[p..rest[p..].find('>').map_or(rest.len(), |e| p + e)]; if let Some(r) = tag.split("r:id=\"").nth(1).and_then(|s| s.split('"').next()) { rids.push(r.to_string()); } rest = &rest[p + 9..]; } }
    for r in &rids { if let Some((_, p)) = prels.get(r) { order.push(p.clone()); } }
    let (mut slides, mut numbers, mut bgs) = (vec![], false, vec![]); let (mut footer, mut date) = (String::new(), false);
    for path in order {
        let Some(x) = zipio::read(d, &path).ok().flatten().map(|b| String::from_utf8_lossy(&b).into_owned()) else { continue };
        let rels = rel_map(d, &path); let mut sl = Slide::default();
        #[derive(Default)] struct Sp { kind: &'static str, name: String, ph: String, txbox: bool, prst: String, off: (f64, f64), ext: (f64, f64), has_xfrm: bool, color: Option<u32>, paras: Vec<String>, embed: String }
        let (mut cur, mut in_sp, mut in_t, mut in_sppr, mut in_tx, mut para, mut first_bg) = (Sp::default(), false, false, false, false, String::new(), true);
        for ev in xml::parse(&x) { match ev {
            Ev::Start(n, a) => match n.as_str() {
                "cSld" => if let Some(l) = attr(&a, "name").and_then(|v| v.strip_prefix("layout:")).and_then(Layout::parse) { sl.layout = l; },
                "bgPr" => if first_bg { first_bg = false; } "srgbClr" if !in_sp && !first_bg && bgs.len() == slides.len() => { bgs.push((attr(&a, "val").and_then(|v| u32::from_str_radix(v, 16).ok()).unwrap_or(0xFFFFFF), sl.layout)); }
                "sp" | "pic" | "cxnSp" => { in_sp = true; cur = Sp { kind: match n.as_str() { "pic" => "pic", "cxnSp" => "line", _ => "sp" }, ..Default::default() }; in_sppr = false; in_tx = false; }
                "cNvPr" if in_sp => cur.name = attr(&a, "name").unwrap_or("").into(), "cNvSpPr" if in_sp => cur.txbox = attr(&a, "txBox") == Some("1"),
                "ph" if in_sp => cur.ph = attr(&a, "type").unwrap_or(if attr(&a, "idx").map_or(false, |i| i != "0") { "body" } else { "" }).to_string(),
                "spPr" if in_sp => in_sppr = true, "txBody" if in_sp => in_tx = true,
                "off" if in_sp && in_sppr && !cur.has_xfrm => cur.off = (attr(&a, "x").and_then(|v| v.parse().ok()).unwrap_or(0.), attr(&a, "y").and_then(|v| v.parse().ok()).unwrap_or(0.)),
                "ext" if in_sp && in_sppr && !cur.has_xfrm => { cur.ext = (attr(&a, "cx").and_then(|v| v.parse().ok()).unwrap_or(0.), attr(&a, "cy").and_then(|v| v.parse().ok()).unwrap_or(0.)); cur.has_xfrm = true; }
                "prstGeom" if in_sp => cur.prst = attr(&a, "prst").unwrap_or("rect").into(),
                "srgbClr" if in_sp && in_sppr && !in_tx && cur.color.is_none() => cur.color = attr(&a, "val").and_then(|v| u32::from_str_radix(v, 16).ok()),
                "blip" if in_sp => cur.embed = attr(&a, "embed").unwrap_or("").into(),
                "p" if in_sp && in_tx => para.clear(), "t" if in_sp && in_tx => in_t = true, "br" if in_sp && in_tx => para.push(' '),
                "sld" => sl.hidden = attr(&a, "show") == Some("0"),
                "transition" => sl.advance = attr(&a, "advTm").and_then(|v| v.parse::<u64>().ok()).map(|ms| (ms / 1000).clamp(1, 86400) as u32).filter(|_| attr(&a, "advTm").is_some()),
                "fade" => sl.transition = Transition::Fade, "push" => sl.transition = Transition::Push, "wipe" => sl.transition = Transition::Wipe,
                _ => {} },
            Ev::Text(t) => if in_t { para.push_str(&t); },
            Ev::End(n) => match n.as_str() {
                "t" => in_t = false, "spPr" => in_sppr = false, "txBody" => in_tx = false,
                "p" if in_sp && in_tx => cur.paras.push(std::mem::take(&mut para)),
                "sp" | "pic" | "cxnSp" if in_sp => { in_sp = false; let text: Vec<String> = cur.paras.iter().map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect();
                    let pos = |c: &Sp| (c.off.0 / sw, c.off.1 / sh_, c.ext.0 / sw, c.ext.1 / sh_);
                    match (cur.kind, cur.ph.as_str()) {
                        _ if cur.name == "Slide Number" || cur.ph == "sldNum" => numbers = true,
                        _ if cur.name == "Footer" || cur.ph == "ftr" => { if footer.is_empty() { footer = text.join(" "); } }
                        _ if cur.name == "Date" || cur.ph == "dt" => date = true,
                        _ if cur.name == "Accent" || matches!(cur.ph.as_str(), "ftr" | "dt") => {}
                        ("sp", "title") | ("sp", "ctrTitle") => { sl.title = text.join(" "); if cur.ph == "ctrTitle" { sl.layout = Layout::Title; } }
                        ("sp", _) if cur.name == "Title" && cur.ph.is_empty() => sl.title = text.join(" "),
                        ("sp", "subTitle") => { sl.bullets.extend(text); if sl.layout == Layout::Content { sl.layout = Layout::Title; } }
                        ("sp", "body") | ("sp", "obj") => sl.bullets.extend(text),
                        ("sp", _) if cur.name == "Bullets" && cur.ph.is_empty() => sl.bullets.extend(text),
                        ("pic", _) => if let Some((_, p)) = rels.get(&cur.embed) { if let Some(data) = zipio::read(d, p).ok().flatten() { let (x, y, w, h) = pos(&cur); if cur.has_xfrm { sl.shapes.push(Shape { kind: ShapeKind::Image, x: x as f32, y: y as f32, w: w as f32, h: h as f32, text: String::new(), color: None, image: Some(Arc::new(data)) }); } } },
                        ("line", _) => if cur.has_xfrm { let (x, y, w, h) = pos(&cur); sl.shapes.push(Shape { kind: ShapeKind::Line, x: x as f32, y: y as f32, w: w as f32, h: h as f32, text: String::new(), color: cur.color, image: None }); },
                        _ => { if !cur.has_xfrm && text.is_empty() { continue; } let (x, y, w, h) = if cur.has_xfrm { pos(&cur) } else { (0.3, 0.35, 0.4, 0.25) };
                            let kind = match cur.prst.as_str() { "ellipse" => ShapeKind::Ellipse, "roundRect" => ShapeKind::RoundRect, "triangle" => ShapeKind::Triangle, "rightArrow" => ShapeKind::Arrow, "star5" => ShapeKind::Star, _ => if cur.txbox { ShapeKind::TextBox } else { ShapeKind::Rect } };
                            sl.shapes.push(Shape { kind, x: x as f32, y: y as f32, w: w as f32, h: h as f32, text: text.join(" "), color: if kind == ShapeKind::TextBox { None } else { cur.color }, image: None }); }
                    } }
                _ => {} } } }
        if let Some((_, np)) = rels.values().find(|(t, _)| t == "notesSlide") { if let Some(nx) = zipio::read(d, np).ok().flatten() { sl.notes = notes_text(&String::from_utf8_lossy(&nx)); } }
        slides.push(sl);
    }
    if slides.is_empty() { return Err("PPTX: no slides found".into()); }
    let theme = bgs.iter().find(|(_, l)| *l != Layout::Section).and_then(|(c, _)| Theme::ALL.iter().copied().find(|t| t.colors().bg == *c)).unwrap_or(Theme::Office);
    // The writer fills shapes with the theme accent when no colour is set; map it back to "theme default".
    let accent = theme.colors().accent;
    for sl in &mut slides { for sh in &mut sl.shapes { if sh.color == Some(accent) { sh.color = None; } } }
    Ok(Deck { slides, theme, numbers, footer, date, four_three: sh_ > 0. && sw / sh_ < 1.5 })
}
#[cfg(test)]
mod tests { use super::*;
    fn png() -> Vec<u8> { let mut p = vec![0x89, b'P', b'N', b'G', 13, 10, 26, 10, 0, 0, 0, 13, b'I', b'H', b'D', b'R']; p.extend(200u32.to_be_bytes()); p.extend(100u32.to_be_bytes()); p.extend([8, 6, 0, 0, 0]); p }
    #[test] fn roundtrip() {
        let d = Deck { theme: Theme::Ocean, numbers: true, footer: "Footer 한글".into(), date: true, four_three: false, slides: vec![
            Slide { hidden: false, advance: None, title: "Hello 한글 & <you>".into(), bullets: vec!["one".into(), "둘".into()], notes: "say hi\nsecond line".into(), layout: Layout::Title, transition: Transition::Fade, shapes: vec![] },
            Slide { hidden: false, advance: None, title: "Shapes".into(), bullets: vec!["a".into()], layout: Layout::Content, transition: Transition::Push, notes: String::new(), shapes: vec![
                Shape { text: "box".into(), color: Some(0x2E7D32), x: 0.5, y: 0.5, w: 0.25, h: 0.25, ..Shape::new(ShapeKind::RoundRect) }, Shape { x: 0.0625, ..Shape::new(ShapeKind::Star) },
                Shape { text: "note".into(), ..Shape::new(ShapeKind::TextBox) }, Shape { h: 0.0, ..Shape::new(ShapeKind::Line) }, Shape::picture(png()).unwrap()] },
            Slide { title: "Part".into(), layout: Layout::Section, transition: Transition::Wipe, ..Default::default() }] };
        let back = read(&write(&d)).unwrap();
        assert_eq!(back.slides.len(), 3); assert_eq!((back.theme, back.numbers, back.footer.as_str(), back.date), (Theme::Ocean, true, "Footer 한글", true));
        for (a, b) in d.slides.iter().zip(&back.slides) { assert_eq!((&a.title, &a.bullets, &a.notes, a.layout, a.transition), (&b.title, &b.bullets, &b.notes, b.layout, b.transition)); assert_eq!(a.shapes.len(), b.shapes.len()); for (x, y) in a.shapes.iter().zip(&b.shapes) { assert_eq!((x.kind, &x.text, x.color, x.image.is_some()), (y.kind, &y.text, y.color, y.image.is_some())); assert!((x.x - y.x).abs() < 0.001 && (x.w - y.w).abs() < 0.001); } }
        assert!(read(b"junk").is_err());
    }
    #[test] fn resolves_paths() { assert_eq!(resolve("ppt/slides/slide1.xml", "../media/a.png"), "ppt/media/a.png"); assert_eq!(resolve("ppt/presentation.xml", "slides/s.xml"), "ppt/slides/s.xml"); assert_eq!(resolve("x/y.xml", "/ppt/z.xml"), "ppt/z.xml"); }
}
