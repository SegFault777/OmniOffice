#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Download Google Material Symbols (Outlined, weight 400, 24px, Apache-2.0) and generate
crates/omni-shell/src/icons_data.rs (SVG path data, viewBox "0 -960 960 960").
Usage: python3 tools/gen_icons.py"""
import re, sys, urllib.request
BASE = "https://raw.githubusercontent.com/google/material-design-icons/master/symbols/web/%s/materialsymbolsoutlined/%s_24px.svg"
# our icon name -> candidate Material Symbols names (first that exists wins)
ICONS = {
 "note_add": ["note_add"], "folder_open": ["folder_open"], "save": ["save"], "save_as": ["save_as"], "history": ["history"],
 "undo": ["undo"], "redo": ["redo"], "content_cut": ["content_cut"], "content_copy": ["content_copy"], "content_paste": ["content_paste"],
 "format_paint": ["format_paint"], "format_bold": ["format_bold"], "format_italic": ["format_italic"], "format_underlined": ["format_underlined"],
 "format_align_left": ["format_align_left"], "format_align_center": ["format_align_center"], "format_align_right": ["format_align_right"],
 "format_align_justify": ["format_align_justify"], "format_quote": ["format_quote"], "code": ["code"],
 "uppercase": ["match_case", "text_fields"], "lowercase": ["text_fields"], "title_case": ["title"], "sentence_case": ["text_format"],
 "sort_az": ["sort_by_alpha"], "sort_za": ["sort"], "paragraph": ["format_paragraph", "subject"],
 "stats": ["query_stats", "analytics"], "autocorrect": ["auto_fix_high"], "complete": ["autocomplete", "keyboard_tab"], "regex": ["regular_expression", "code"],
 "find": ["find_replace", "search"], "select_all": ["select_all"], "nav_pane": ["left_panel_open", "list_alt"], "focus": ["center_focus_strong"],
 "dark": ["dark_mode"], "zoom_in": ["zoom_in"], "zoom_out": ["zoom_out"], "collapse": ["expand_less"], "search": ["search"],
 "doc": ["description"], "sheet": ["table_chart"], "slides": ["slideshow"], "add_slide": ["add_box"], "delete": ["delete"], "play": ["play_arrow"],
 "import": ["upload_file", "download"],
 "check": ["check"], "dashboard": ["dashboard"], "arrow_up": ["arrow_upward"], "arrow_down": ["arrow_downward"], "textbox": ["text_fields"],
 "rect": ["rectangle", "crop_square"], "ellipse": ["circle"], "line": ["horizontal_rule", "remove"], "palette": ["palette"],
 "anim": ["animation", "movie"], "fade": ["blur_on", "opacity"], "push": ["swap_horiz"], "wipe": ["view_carousel", "swipe"],
 "present_all": ["present_to_all", "slideshow"], "from_current": ["play_circle", "play_arrow"], "notes": ["speaker_notes"], "grid": ["grid_view"],
 "fit": ["fit_screen", "zoom_out_map"], "dropdown": ["arrow_drop_down", "expand_more"], "layout_title": ["title"], "layout_content": ["article"],
 "layout_section": ["horizontal_split"], "layout_blank": ["crop_square"], "copy_all": ["select_all"], "none": ["block"], "export": ["ios_share", "upload"],
 "table": ["table"], "page": ["description"], "spell": ["spellcheck"], "image": ["image"],
 "strike": ["format_strikethrough"], "font_up": ["text_increase", "add"], "font_down": ["text_decrease", "remove"], "text_color": ["format_color_text"],
 "list_bullet": ["format_list_bulleted"], "list_num": ["format_list_numbered"], "indent_more": ["format_indent_increase"], "indent_less": ["format_indent_decrease"],
 "row_add": ["add_row_below", "table_rows"], "row_del": ["delete"], "col_add": ["add_column_right", "view_column"], "col_del": ["delete"],
 "fill": ["format_color_fill"], "bold": ["format_bold"], "bar_chart": ["bar_chart"], "line_chart": ["show_chart"], "pie_chart": ["pie_chart"], "sigma": ["functions"],
 "percent": ["percent"], "currency": ["attach_money"], "decimal": ["pin", "123"], "fill_down": ["arrow_downward"], "fill_right": ["arrow_forward"],
 "presenter": ["co_present", "slideshow"], "front": ["flip_to_front"], "back": ["flip_to_back"], "slide_no": ["tag", "pin"], "export_png": ["image"],
 "align_l": ["align_horizontal_left"], "align_c": ["align_horizontal_center"], "align_r": ["align_horizontal_right"], "sort_data": ["sort"],
 "link": ["link"], "toc": ["toc"], "symbols": ["symbols", "emoji_symbols"], "clear_fmt": ["format_clear"], "paste_plain": ["content_paste_go", "content_paste"],
 "freeze": ["ac_unit"], "filter": ["filter_alt"], "cond": ["rule", "conditions"], "replace": ["find_replace"], "shape_round": ["rounded_corner", "rectangle"],
 "shape_tri": ["change_history", "arrow_drop_up"], "shape_arrow": ["arrow_right_alt", "arrow_forward"], "shape_star": ["star"], "line_spacing": ["format_line_spacing"],
 "header": ["vertical_align_top"], "footer": ["vertical_align_bottom"], "paper": ["crop_portrait", "description"], "rotate": ["screen_rotation"], "margins": ["border_outer", "crop_free"],
 "tracking": ["format_letter_spacing", "format_letter_spacing_standard", "text_fields"], "manuscript": ["grid_on", "apps"], "sheet_add": ["add"], "paste_special": ["content_paste_go", "content_paste"],
 "pen": ["edit", "draw"], "laser": ["highlight_alt", "ads_click", "adjust"], "eraser": ["ink_eraser", "backspace"], "series": ["format_list_numbered"], "transpose": ["flip", "swap_vert"],
 "doc_pptx": ["slideshow"], "sheet_tab": ["table_chart"],
    # --- build 202649a ---
    "merge": ["merge_type", "call_merge"], "unmerge": ["call_split", "splitscreen"], "note": ["sticky_note_2", "comment"], "note_del": ["comments_disabled", "speaker_notes_off"],
    "highlight": ["format_ink_highlighter", "ink_highlighter", "border_color"], "pdf": ["picture_as_pdf"], "date": ["event", "calendar_month", "today"], "time": ["schedule", "access_time"],
    "goal": ["track_changes", "my_location"], "dedupe": ["delete_sweep", "filter_list_off"], "text2col": ["splitscreen_vertical", "view_column"], "autofit": ["width", "fit_width", "expand"],
    "superscript": ["superscript"], "subscript": ["subscript"], "hide": ["visibility_off"], "unhide": ["visibility"],
    "al_left": ["align_horizontal_left"], "al_center": ["align_horizontal_center"], "al_right": ["align_horizontal_right"], "al_top": ["align_vertical_top"], "al_middle": ["align_vertical_center"], "al_bottom": ["align_vertical_bottom"],
    "dist_h": ["horizontal_distribute"], "dist_v": ["vertical_distribute"], "fontname": ["text_fields", "font_download"], "won": ["payments", "paid"], "pagebreak": ["insert_page_break", "page_break"],
    "fit_width": ["fit_width", "width_full", "zoom_out_map"], "fit_page": ["fit_page", "pageview", "fit_screen"], "pin": ["keep", "push_pin"], "unpin": ["keep_off"], "restore": ["restore", "history"], "info": ["info"], "sort_multi": ["sort"], "table_style": ["table_view", "table"],
    # --- build 202650a ---
    "validate": ["fact_check", "rule", "verified"], "name_def": ["label", "sell", "bookmark"], "name_del": ["label_off", "bookmark_remove", "delete"], "pivot": ["pivot_table_chart", "table_chart"],
    "invalid": ["error", "report"], "case_up": ["format_letter_case_upper", "text_fields"], "case_low": ["format_letter_case_lower", "text_fields"], "case_title": ["format_letter_case", "text_fields"],
    "indent_more": ["format_indent_increase"], "indent_less": ["format_indent_decrease"], "sort_az": ["sort_by_alpha"], "cleanup": ["cleaning_services"], "aspect": ["aspect_ratio"],
    "timer": ["timer", "schedule"], "multi": ["select_all", "checklist"], "filter_clear": ["filter_alt_off", "filter_list_off"], "series_dir": ["format_list_numbered_rtl", "format_list_numbered"],
}
out = ["// SPDX-License-Identifier: Apache-2.0", "// Generated by tools/gen_icons.py from Google Material Symbols (Outlined, 400, 24px). See THIRD_PARTY.md.",
       "pub const ICONS: &[(&str, &str)] = &["]
ONLY_NEW = "--add" in sys.argv  # fetch just the icons that icons_data.rs does not have yet and append them
have = set(re.findall(r'^    \("([a-z_0-9]+)", "', open("crates/omni-shell/src/icons_data.rs").read(), re.M)) if ONLY_NEW else set()
if ONLY_NEW:
    out = open("crates/omni-shell/src/icons_data.rs").read().rstrip().rstrip("];").rstrip().split("\n")
for ours, cands in ICONS.items():
    if ours in have: continue
    for n in cands:
        try:
            svg = urllib.request.urlopen(BASE % (n, n), timeout=30).read().decode()
        except Exception:
            continue
        d = " ".join(re.findall(r'<path d="([^"]+)"', svg))
        if d:
            out.append('    ("%s", "%s"),' % (ours, d)); print("ok  ", ours, "<-", n); break
    else:
        print("MISS", ours, cands, file=sys.stderr)
out.append("];")
open("crates/omni-shell/src/icons_data.rs", "w").write("\n".join(out) + "\n")
