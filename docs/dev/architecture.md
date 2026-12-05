<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# Architecture (202646b)

Cores contain all logic and are unit-tested; UI crates only draw and forward input.

- `omni-common`: `zipio` (read stored/deflate, write stored), `xml` tokenizer, `cfb` (OLE2 reader), `config`.
- `omnidoc-core`: `model`, `edit` (Editor: selection, undo/redo, formatting, painter, case, sort, autocorrect,
  completion, regex find/replace, stats, outline), `cmd` (command registry + context menu), `formats`.
- `omnicel-core`: sparse sheet, recursive-descent formula evaluator with cycle detection, CSV, OMC.
- `omnishow-core`: deck/slide model, markdown (de)serialization, outline import, OMS.
- `omni-shell`: `App` trait + event loop (winit, softbuffer, CPU Skia surface) and text helpers with CJK font fallback.
- `omnidoc-ui` has its own event loop (IME pre-edit, autosave timer); the other three use `omni-shell`.

202646e: `omnidoc-core` gained `docx` (styles-aware reader/writer) and `legacy` (DOC via piece table, HWP 5 via record stream); `omni-common::cfb` is shared.
`omni-shell::ribbon` is a reusable ribbon widget (tabs, groups, icon buttons) used by OmniShow; `App` has `mouse_up` and `animating` hooks.
OmniShow keeps undo history as deck snapshots; slideshow transitions are drawn from the previous and current slide.

202647a: `Para` can be a table row (`table`, cells separated by tab characters) or a picture (`image`); `Run` has size/colour/strike. In the UI a table row is one Skia paragraph whose tabs are placeholders sized to equal columns, so text offsets stay identical to the model. `omnidoc_core::spell` is a pure word-list checker; `omnicel_core` owns formats/charts/fill/sort; `omni_common::image` sniffs PNG/JPEG/GIF sizes without decoding.

202647b: `Run` has `link` and `spacing`, `Para` has `spacing`, `Doc` has `header`, `footer` and `page` (`Page`). `omni-shell::chrome` is the one title bar / quick access toolbar / ribbon context menu / command palette used by all three apps; each app only supplies its command list and text drawing function. `omnidoc-core::manuscript` lays text out on 20x10 manuscript paper.

202648a: `omni_common::fuzz` derives damaged variants of a file and every reader has a robustness test (`OMNI_FUZZ=50000 cargo test --test robust` runs a long campaign). `omni_common::cfb::write` writes compound files (used by the XLS writer and the tests). `omnicel_core::open` / `omnishow_core::open` choose the reader by the *content* of a file (OpenXML zip, OpenDocument zip, BIFF/PowerPoint compound file), so a wrong extension does not matter; the UIs only call them. The file dialogs list "Documents" (all extensions) first, then one entry per format.

202649a: `omnidoc-core/src/docwrite.rs` writes Word 97-2003 files (FIB, one UTF-16 piece, CHPX/PAPX pages, Normal style, font table, section,
header/footer story with a PAGE field, summary information) through `omni_common::cfb::write`. `omni-shell/src/logo.rs` embeds the logos.
OmniDoc lays pages out on a real paper stride: a paragraph never crosses the bottom margin unless it is taller than a page.
