<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# Versioning

Build ids are `<year><ISO week number><letter>`: year 2026, week 46, letters `a`, `b`, `c`... in order of
release within that week. If a build is finished in a later week, it takes that week (e.g. `202647a`).

| Build id | Cargo version | Notes |
|---|---|---|
| 202646a | 0.2.0 | Rust + Skia rewrite, OmniDoc only |
| 202646b | 0.3.0 (roadmap alpha-3) | OmniCel, OmniShow, launcher, 12 OmniDoc features, DOC import |
| 202646c | 0.3.1 | Google Material Symbols icons in all apps |
| 202646d | 0.3.2 | macOS CI fix: winit 0.30, rfd 0.15 (drops objc2 0.4.1), pinned CI toolchain |

The id is the constant `BUILD_ID` in `crates/omni-common/src/lib.rs`, shown in window titles and `.omd/.omc/.oms`
manifests. Cargo needs semver, so each build id also has a fixed crate version (table above); `Cargo.toml` and `BUILD_ID` must be bumped together.
| 202646e | 0.4.0 | PowerPoint-style OmniShow ribbon, DOCX/DOC compatibility, HWP import, OmniCel clipboard/undo, page guides |
| 202647a | 0.5.0 | OmniDoc tables/pictures/formatting/spell check, OmniShow pictures/presenter view/PNG export, OmniCel formats/charts/ribbon |
| 202647b | 0.6.0 | XLSX/PPTX open and save, OmniCel sheets, OmniShow AutoShapes, OmniDoc hyperlinks/TOC/spacing/header-footer/page setup/manuscript layout, one shared title bar, quick access toolbar and command palette in all three apps |
| 202648a | 0.7.0 | XLS and PPT (read), ODS/ODP, Hancom .cell/.show and WPS .et/.dps (by content), PDF/WRI/UOF/Pages/WPS text readers for OmniDoc, damaged-file hardening (fuzz tests), save dialogs start with "Documents" |
| 202649a | 0.8.0 | OmniCel row/column insert-delete, merge, notes, multi-key sort, remove duplicates, text to columns, goal seek, format as table, Won/Korean date formats, XLS formula saving; OmniDoc DOC (Word 97-2003) saving, header/footer on every page with real pagination, superscript/subscript, highlight, font name, paragraph spacing, page break, document properties, fit width/page, Korean date/time insert; PDF export (OmniDoc, OmniShow); OmniShow hide slide, align/distribute, footer/date; launcher pinned and recent files; OmniOffice logos; ODS formula namespace fix |
| 202650a | 0.9.0 | OmniCel: 54 new functions (lookup, logic, text, math, statistics, conditional aggregates, dates; checked against LibreOffice), data validation, named ranges, AutoFilter, pivot summary, fill series (months, weekdays, formulas), Go To, PDF export, autosave; `_xlfn.` prefix for new functions in XLSX; OmniDoc: ODT/OTT/FODT full formatting, left margin, clean up text, sort paragraphs, `{pages}` field; OmniShow: 4:3 / 16:9, automatic slide timing, align all shapes, autosave |

Note: 202649a was first labelled 202648b while it was in progress; it is finished in ISO week 49 (the crate version 0.8.0 is still to be confirmed).

Note: 0.5.0 was first labelled 202646f by mistake. It was finished on Monday 16 November 2026, which is ISO week 47, so its build id is **202647a** (the next build of week 47 is 202647b).
