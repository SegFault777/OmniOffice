// SPDX-License-Identifier: GPL-3.0-only
//! Command registry shared by the ribbon, keyboard shortcuts and the command palette.
use crate::edit::{Case, Editor, Fmt};
use crate::model::{Align, Page, Style};
pub struct Command { pub id: &'static str, pub title: &'static str, pub tab: &'static str, pub group: &'static str, pub keys: &'static str }
const fn c(id: &'static str, title: &'static str, tab: &'static str, group: &'static str, keys: &'static str) -> Command { Command { id, title, tab, group, keys } }
pub const COMMANDS: &[Command] = &[
    c("file.new", "New", "File", "File", "Ctrl+N"), c("file.open", "Open", "File", "File", "Ctrl+O"),
    c("file.save", "Save", "File", "File", "Ctrl+S"), c("file.saveas", "Save As", "File", "File", "Ctrl+Shift+S"),
    c("edit.undo", "Undo", "Home", "Undo", "Ctrl+Z"), c("edit.redo", "Redo", "Home", "Undo", "Ctrl+Y"),
    c("edit.cut", "Cut", "Home", "Clipboard", "Ctrl+X"), c("edit.copy", "Copy", "Home", "Clipboard", "Ctrl+C"), c("edit.paste", "Paste", "Home", "Clipboard", "Ctrl+V"),
    c("fmt.painter", "Format Painter", "Home", "Clipboard", "Ctrl+Shift+C"),
    c("case.upper", "UPPERCASE", "Home", "Case", ""), c("case.lower", "lowercase", "Home", "Case", ""), c("case.title", "Title Case", "Home", "Case", ""), c("case.sentence", "Sentence case", "Home", "Case", ""),
    c("edit.sort", "Sort A-Z", "Home", "Paragraph", ""), c("edit.sortdesc", "Sort Z-A", "Home", "Paragraph", ""), c("view.marks", "Show Marks", "Home", "Paragraph", "Ctrl+Shift+*"),
    c("tools.stats", "Statistics", "Review", "Proofing", "Ctrl+Shift+G"), c("tools.autocorrect", "AutoCorrect", "Review", "Proofing", ""), c("tools.complete", "Word Completion", "Review", "Proofing", ""),
    c("find.regex", "Regex Find", "Review", "Find", "Alt+R"),
    c("font.bigger", "Grow Font", "Home", "Font", "Ctrl+Shift+."), c("font.smaller", "Shrink Font", "Home", "Font", "Ctrl+Shift+,"), c("fmt.strike", "Strikethrough", "Home", "Font", ""),
    c("color.red", "Red", "Home", "Color", ""), c("color.blue", "Blue", "Home", "Color", ""), c("color.green", "Green", "Home", "Color", ""), c("color.auto", "Automatic", "Home", "Color", ""),
    c("list.bullet", "Bullets", "Home", "Paragraph", "Ctrl+Shift+L"), c("list.number", "Numbering", "Home", "Paragraph", ""), c("indent.more", "Indent", "Home", "Paragraph", ""), c("indent.less", "Outdent", "Home", "Paragraph", ""),
    c("table.2x2", "Table 2x2", "Insert", "Tables", ""), c("table.3x3", "Table 3x3", "Insert", "Tables", ""), c("table.4x4", "Table 4x4", "Insert", "Tables", ""),
    c("table.addrow", "Add Row", "Insert", "Table Edit", ""), c("table.delrow", "Delete Row", "Insert", "Table Edit", ""), c("table.addcol", "Add Column", "Insert", "Table Edit", ""), c("table.delcol", "Delete Column", "Insert", "Table Edit", ""),
    c("image.insert", "Picture", "Insert", "Illustrations", ""), c("spell.toggle", "Spelling", "Review", "Proofing", "F7"),
    c("fmt.bold", "Bold", "Home", "Font", "Ctrl+B"), c("fmt.italic", "Italic", "Home", "Font", "Ctrl+I"),
    c("fmt.underline", "Underline", "Home", "Font", "Ctrl+U"),
    c("align.left", "Align Left", "Home", "Paragraph", "Ctrl+L"), c("align.center", "Center", "Home", "Paragraph", "Ctrl+E"),
    c("align.right", "Align Right", "Home", "Paragraph", "Ctrl+R"), c("align.justify", "Justify", "Home", "Paragraph", "Ctrl+J"),
    c("style.normal", "Normal", "Home", "Styles", "Ctrl+Alt+0"), c("style.title", "Title", "Home", "Styles", ""),
    c("style.h1", "Heading 1", "Home", "Styles", "Ctrl+Alt+1"), c("style.h2", "Heading 2", "Home", "Styles", "Ctrl+Alt+2"),
    c("style.h3", "Heading 3", "Home", "Styles", "Ctrl+Alt+3"), c("style.quote", "Quote", "Home", "Styles", ""), c("style.code", "Code", "Home", "Styles", ""),
    c("edit.selectall", "Select All", "Home", "Editing", "Ctrl+A"), c("find.open", "Find and Replace", "Home", "Editing", "Ctrl+F"),
    c("view.outline", "Navigation Pane", "View", "Show", "F9"), c("view.focus", "Focus Mode", "View", "Show", "F11"),
    c("view.dark", "Dark Mode", "View", "Show", "Ctrl+Shift+D"), c("view.zoomin", "Zoom In", "View", "Zoom", "Ctrl+="),
    c("view.zoomout", "Zoom Out", "View", "Zoom", "Ctrl+-"), c("view.ribbon", "Collapse Ribbon", "View", "Show", "Ctrl+F1"),
    c("palette.open", "Command Palette", "View", "Show", "Ctrl+Shift+P"),
    // build 202647b
    c("edit.pasteplain", "Paste Unformatted", "Home", "Clipboard", "Ctrl+Shift+V"), c("fmt.clear", "Clear Formatting", "Home", "Font", ""),
    c("chars.wider", "Spacing +", "Home", "Font", ""), c("chars.tighter", "Spacing -", "Home", "Font", ""),
    c("spacing.1", "Line 1.0", "Home", "Spacing", ""), c("spacing.15", "Line 1.5", "Home", "Spacing", ""), c("spacing.2", "Line 2.0", "Home", "Spacing", ""),
    c("insert.symbol", "Symbols", "Insert", "Symbols", ""),
    c("link.set", "Link", "Insert", "Links", "Ctrl+K"), c("link.remove", "Remove Link", "Insert", "Links", ""), c("toc.insert", "Table of Contents", "Insert", "Links", ""), c("table.sum", "Sum Row", "Insert", "Table Edit", ""),
    c("page.a4", "A4", "Layout", "Paper", ""), c("page.a5", "A5", "Layout", "Paper", ""), c("page.b5", "B5", "Layout", "Paper", ""), c("page.letter", "Letter", "Layout", "Paper", ""), c("page.legal", "Legal", "Layout", "Paper", ""),
    c("page.portrait", "Portrait", "Layout", "Orientation", ""), c("page.landscape", "Landscape", "Layout", "Orientation", ""),
    c("page.margin.15", "Narrow", "Layout", "Margins", ""), c("page.margin.25", "Normal", "Layout", "Margins", ""), c("page.margin.35", "Wide", "Layout", "Margins", ""),
    c("header.edit", "Edit Header", "Layout", "Header & Footer", ""), c("footer.edit", "Edit Footer", "Layout", "Header & Footer", ""),
    c("view.manuscript", "Manuscript Paper", "View", "Show", ""),
    // build 202649a
    c("script.super", "Superscript", "Home", "Font", "Ctrl+Shift+="), c("script.sub", "Subscript", "Home", "Font", "Ctrl+="), c("font.name", "Font", "Home", "Font", ""),
    c("highlight.yellow", "Yellow", "Home", "Highlight", ""), c("highlight.green", "Green", "Home", "Highlight", ""), c("highlight.cyan", "Cyan", "Home", "Highlight", ""), c("highlight.pink", "Pink", "Home", "Highlight", ""), c("highlight.none", "No Highlight", "Home", "Highlight", ""),
    c("para.before", "Space Above", "Home", "Spacing", ""), c("para.marginmore", "Margin +", "Home", "Paragraph", ""), c("para.marginless", "Margin -", "Home", "Paragraph", ""),
    c("text.cleanup", "Clean Up Text", "Home", "Editing", ""), c("para.sortasc", "Sort A-Z", "Home", "Paragraph", ""), c("para.sortdesc", "Sort Z-A", "Home", "Paragraph", ""), c("para.after", "Space Below", "Home", "Spacing", ""),
    c("page.break", "Page Break", "Layout", "Page", "Ctrl+Enter"), c("doc.props", "Properties", "Layout", "Page", ""),
    c("date.iso", "2026-11-25", "Insert", "Date & Time", ""), c("date.ko", "2026년 11월 25일", "Insert", "Date & Time", ""), c("date.kolong", "Date with weekday", "Insert", "Date & Time", ""), c("time.24", "Time 15:07", "Insert", "Date & Time", ""), c("time.ko", "Time 오후 3시", "Insert", "Date & Time", ""),
    c("view.fitwidth", "Fit Width", "View", "Zoom", ""), c("view.fitpage", "Fit Page", "View", "Zoom", ""), c("file.pdf", "Export PDF", "File", "Export", ""),
];
/// Fuzzy (subsequence) search over command titles, best match first.
pub fn search(q: &str) -> Vec<&'static Command> {
    let q: Vec<char> = q.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let mut v: Vec<(usize, &Command)> = COMMANDS.iter().filter_map(|cm| {
        let t: Vec<char> = cm.title.to_lowercase().chars().collect(); let (mut i, mut gap, mut last) = (0, 0, 0);
        for (k, ch) in t.iter().enumerate() { if i < q.len() && *ch == q[i] { if i > 0 { gap += k - last - 1; } last = k; i += 1; } }
        (i == q.len()).then_some((gap + t.len() / 4, cm))
    }).collect();
    v.sort_by_key(|x| x.0); v.into_iter().map(|x| x.1).collect()
}
/// Execute an editing command. Returns false for UI-level commands (file.*, view.*, find.*).
pub fn exec(e: &mut Editor, id: &str) -> bool {
    match id {
        "font.bigger" => e.change_size(1), "font.smaller" => e.change_size(-1), "fmt.strike" => e.toggle(Fmt::Strike),
        "color.red" => e.set_color(Some(0xC00000)), "color.blue" => e.set_color(Some(0x1F4E9E)), "color.green" => e.set_color(Some(0x2E7D32)), "color.auto" => e.set_color(None),
        "list.bullet" => e.toggle_list(true), "list.number" => e.toggle_list(false), "indent.more" => e.indent(1), "indent.less" => e.indent(-1),
        "table.2x2" => e.insert_table(2, 2), "table.3x3" => e.insert_table(3, 3), "table.4x4" => e.insert_table(4, 4),
        "table.addrow" => e.table_add_row(), "table.delrow" => e.table_del_row(), "table.addcol" => e.table_add_col(), "table.delcol" => e.table_del_col(),
        "fmt.painter" => match e.painter.take() { Some(p) => e.paint_format(&p), None => e.painter = Some(e.copy_format()) },
        "case.upper" => e.change_case(Case::Upper), "case.lower" => e.change_case(Case::Lower), "case.title" => e.change_case(Case::Title), "case.sentence" => e.change_case(Case::Sentence),
        "edit.sort" => e.sort_paras(false), "edit.sortdesc" => e.sort_paras(true),
        "tools.autocorrect" => e.autocorrect_on = !e.autocorrect_on, "tools.complete" => e.completion_on = !e.completion_on,
        "edit.undo" => e.undo(), "edit.redo" => e.redo(), "edit.selectall" => e.select_all(),
        "fmt.bold" => e.toggle(Fmt::Bold), "fmt.italic" => e.toggle(Fmt::Italic), "fmt.underline" => e.toggle(Fmt::Underline),
        "align.left" => e.set_align(Align::Left), "align.center" => e.set_align(Align::Center),
        "align.right" => e.set_align(Align::Right), "align.justify" => e.set_align(Align::Justify),
        "style.normal" => e.set_style(Style::Normal), "style.title" => e.set_style(Style::Title), "style.h1" => e.set_style(Style::H1),
        "style.h2" => e.set_style(Style::H2), "style.h3" => e.set_style(Style::H3), "style.quote" => e.set_style(Style::Quote), "style.code" => e.set_style(Style::Code),
        "para.marginmore" => e.change_left(24), "para.marginless" => e.change_left(-24),
        "text.cleanup" => { e.cleanup(); } "para.sortasc" => { e.sort_paragraphs(false); } "para.sortdesc" => { e.sort_paragraphs(true); }
        "script.super" => e.toggle_script(1), "script.sub" => e.toggle_script(2), "page.break" => e.toggle_page_break(),
        "highlight.yellow" => e.set_highlight(Some(0xFFFF00)), "highlight.green" => e.set_highlight(Some(0x92D050)), "highlight.cyan" => e.set_highlight(Some(0x00E5FF)), "highlight.pink" => e.set_highlight(Some(0xFF9BD2)), "highlight.none" => e.set_highlight(None),
        "date.iso" | "date.ko" | "date.kolong" | "time.24" | "time.ko" => { let kind = match id { "date.iso" => "iso", "date.ko" => "ko", "date.kolong" => "kolong", "time.24" => "time24", _ => "ktime" }; e.insert(&omni_common::clock::format(kind, omni_common::clock::now())); }
        "fmt.clear" => e.clear_formatting(), "chars.wider" => e.change_char_spacing(2), "chars.tighter" => e.change_char_spacing(-2),
        "spacing.1" => e.set_line_spacing(None), "spacing.15" => e.set_line_spacing(Some(150)), "spacing.2" => e.set_line_spacing(Some(200)),
        "link.remove" => e.set_link(None), "toc.insert" => { e.insert_toc(); } "table.sum" => { e.table_sum_row(); }
        "page.a4" => paper(e, Page::A4), "page.a5" => paper(e, Page::A5), "page.b5" => paper(e, Page::B5), "page.letter" => paper(e, Page::LETTER), "page.legal" => paper(e, Page::LEGAL),
        "page.portrait" => { let p = e.doc.page.portrait(); e.set_page(p) } "page.landscape" => { let p = e.doc.page.landscape(); e.set_page(p) }
        _ => if let Some(m) = id.strip_prefix("page.margin.").and_then(|m| m.parse::<u16>().ok()) { let p = Page { margin_mm: m, ..e.doc.page }; e.set_page(p) } else { return false },
    }
    true
}
/// Change the paper size but keep margins and orientation.
fn paper(e: &mut Editor, base: Page) { let cur = e.doc.page; let p = Page { margin_mm: cur.margin_mm, ..base }; e.set_page(if cur.is_landscape() { p.landscape() } else { p }); }

/// Right-click menu entries ("-" is a separator).
pub fn context_menu(has_selection: bool) -> Vec<&'static str> {
    if has_selection { vec!["edit.cut", "edit.copy", "edit.paste", "-", "fmt.bold", "fmt.italic", "fmt.underline", "-", "case.upper", "case.lower", "case.title", "-", "fmt.painter", "edit.selectall"] }
    else { vec!["edit.paste", "edit.selectall", "-", "style.h1", "style.h2", "style.normal", "-", "fmt.painter", "find.open"] }
}

/// Material Symbols icon name for a command ("" = no icon, e.g. style gallery entries drawn as text previews).
pub fn icon(id: &str) -> &'static str {
    match id {
        "file.new" => "note_add", "file.open" => "folder_open", "file.save" => "save", "file.saveas" => "save_as",
        "edit.undo" => "undo", "edit.redo" => "redo", "edit.cut" => "content_cut", "edit.copy" => "content_copy", "edit.paste" => "content_paste",
        "fmt.painter" => "format_paint", "fmt.bold" => "format_bold", "fmt.italic" => "format_italic", "fmt.underline" => "format_underlined",
        "align.left" => "format_align_left", "align.center" => "format_align_center", "align.right" => "format_align_right", "align.justify" => "format_align_justify",
        "style.quote" => "format_quote", "style.code" => "code",
        "case.upper" => "uppercase", "case.lower" => "lowercase", "case.title" => "title_case", "case.sentence" => "sentence_case",
        "edit.sort" => "sort_az", "edit.sortdesc" => "sort_za", "view.marks" => "paragraph", "tools.stats" => "stats",
        "tools.autocorrect" => "autocorrect", "tools.complete" => "complete", "find.regex" => "regex", "find.open" => "find",
        "edit.selectall" => "select_all", "font.bigger" => "font_up", "font.smaller" => "font_down", "fmt.strike" => "strike", "color.red" | "color.blue" | "color.green" | "color.auto" => "text_color",
        "list.bullet" => "list_bullet", "list.number" => "list_num", "indent.more" => "indent_more", "indent.less" => "indent_less", "table.2x2" | "table.3x3" | "table.4x4" => "table",
        "table.addrow" => "row_add", "table.delrow" => "row_del", "table.addcol" => "col_add", "table.delcol" => "col_del", "image.insert" => "image", "spell.toggle" => "spell", "view.outline" => "nav_pane", "view.focus" => "focus", "view.dark" => "dark",
        "edit.pasteplain" => "paste_plain", "fmt.clear" => "clear_fmt", "chars.wider" | "chars.tighter" => "tracking", "spacing.1" | "spacing.15" | "spacing.2" => "line_spacing",
        "link.set" | "link.remove" => "link", "insert.symbol" => "symbols", "toc.insert" => "toc", "table.sum" => "sigma", "page.a4" | "page.a5" | "page.b5" | "page.letter" | "page.legal" => "paper", "page.portrait" | "page.landscape" => "rotate",
        "page.margin.15" | "page.margin.25" | "page.margin.35" => "margins", "header.edit" => "header", "footer.edit" => "footer", "view.manuscript" => "manuscript",
        "para.marginmore" => "indent_more", "para.marginless" => "indent_less", "text.cleanup" => "cleanup", "para.sortasc" | "para.sortdesc" => "sort_az",
        "script.super" => "superscript", "script.sub" => "subscript", "font.name" => "fontname", "highlight.yellow" | "highlight.green" | "highlight.cyan" | "highlight.pink" | "highlight.none" => "highlight", "para.before" | "para.after" => "line_spacing",
        "page.break" => "pagebreak", "doc.props" => "info", "date.iso" | "date.ko" | "date.kolong" => "date", "time.24" | "time.ko" => "time", "view.fitwidth" => "fit_width", "view.fitpage" => "fit_page", "file.pdf" => "pdf",
        "view.zoomin" => "zoom_in", "view.zoomout" => "zoom_out", "view.ribbon" => "collapse", "palette.open" => "search",
        _ => "",
    }
}
