<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# OmniOffice 202647b (0.6.0): what is new

Status: implemented and covered by automated tests unless marked "not yet".

## All apps
- The same title bar everywhere: app name, quick access toolbar (Save, Undo, Redo by default; the arrow next to it customises it), file name with Saved/Unsaved, and command search on the right (Ctrl+Shift+P).
- Right-click the ribbon: "Add to Quick Access Toolbar" and "Collapse the Ribbon".
- OmniCel gained New (Ctrl+N) and a command palette.
- The same zoom control (minus, slider, plus, percentage) at the bottom right of all three apps; OmniCel now zooms its grid (50% to 200%). Undo/Redo are greyed out in OmniDoc's ribbon when there is nothing to undo or redo.

## OmniCel
- Opens and saves `.xlsx` (formulas, formats, widths, freeze panes) next to `.omc` and `.csv`.
- Column widths from the file (xlsx, omc) are shown in the grid.
- Several sheets with a sheet tab bar and "+" to add a sheet.
- View > Freeze Panes / Freeze Top Row / Freeze First Column (kept in .omc and .xlsx).
- Data > Filter: type a value to show only the rows whose cell in the selected column equals it (the header row stays); Data > Show All undoes it.
- Home > Highlight Rule: `>100`, `<5`, `=text` or `~part` colours matching cells in the selection; Clear Rules removes them.
- Find (Ctrl+F, Enter = next match) and Replace (Ctrl+H, `find => replacement`).
- Fill Series continues numbers or text with a trailing number down the selection.
- Paste Values (formulas of cells copied in OmniCel become their results) and Transpose (rows become columns).

## OmniShow
- Opens and saves `.pptx` (text, bullets, speaker notes, shapes).
- New shapes: rounded rectangle, triangle, arrow, star.
- Slideshow tools: P pen (R / G / B / Y change the colour), L laser pointer, D eraser, E erase all ink on the slide, A or Esc back to the arrow (Esc again leaves the show). With the arrow, left click = next slide, right click = previous. Ink is kept only while the show runs.

## OmniDoc
- Insert tab: Link (Ctrl+K; Ctrl+click opens a link), Remove Link, Table of Contents, Sum Row for tables.
- Home tab: Paste Unformatted (Ctrl+Shift+V), Clear Formatting, character spacing (+/-), line spacing 1.0 / 1.5 / 2.0.
- New Layout tab: paper size (A4, A5, B5, Letter, Legal), portrait/landscape, margins, header and footer text (`{page}` = page number).
- View: Manuscript Paper shows the text on 20 x 10 manuscript paper (read only; Esc leaves it). Statistics also report the Korean byte count and manuscript pages.
- DOCX and OMD keep links, spacing, headers/footers and page setup.
- The header and footer appear once on the page sheet; they are not repeated per page in the window.
- Insert > Symbols opens the special characters panel (Common, CJK punctuation, Arrows, Math, Currency, Greek, Shapes, Numbers). Click a symbol to insert it, Esc or a click outside closes the panel. Symbols the current font cannot draw are hidden.

## Known limits
- XLSX/PPTX/DOCX output has been checked with openpyxl, python-pptx and our own reader, not with Microsoft Office or LibreOffice.
- XLSX does not keep charts, merged cells or conditional formats.
