<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# What is new in 202649a (0.8.0)

## OmniCel
- Insert/delete rows and columns (formulas, formats, notes, merged cells, charts and conditional formats move with them).
- Merge/unmerge cells, cell notes (red corner, tooltip), format as table, optimal column width.
- Data: sort by several keys, remove duplicates, text to columns, goal seek.
- Korean helpers: Won number format, date button, `NUMBERSTRING(n, 1|2|3)` (zero handling may differ from Excel).
- XLS: formulas are now saved (a subset: numbers, text, references, operators and the common functions); other formulas are saved as values and a warning is shown.
  Notes are kept in OMC and ODS only; XLSX and XLS drop them (warning).

## OmniDoc
- Save as DOC (Word 97-2003), see `supported-formats.md` for what is kept.
- Header and footer are drawn on every page (`{page}` = page number). Pages are laid out on real paper height: a paragraph that would cross the bottom margin moves to the next page.
- Superscript, subscript, highlight, font name, space before/after, page break before, document properties (title | author | subject | keywords), fit width, fit page.
- Korean date and time insert commands.

- PDF export (File > Export PDF): vector PDF in the page-setup size, text stays text, header/footer on every page, tables and pictures included. Checked by reading the PDF with poppler (text, page size, embedded fonts).

## OmniShow
- Hide slide (Home > Slides): hidden slides are skipped in the slide show, shown washed out with a red cross in the slide list, and saved in OMS and PPTX (`show="0"`). They are not saved in ODP (a warning is shown).
- Align shapes to the slide (left, centre, right, top, middle, bottom) and distribute shapes horizontally/vertically (needs three or more shapes; there is no multi-select yet, so distribution spreads all shapes of the slide).
- Footer text and date on every slide (Insert > Header & Footer): saved in OMS and PPTX (as text boxes named "Footer" and "Date"), not in ODP (warning). The date is today's date when drawn or saved.
- Export PDF (one page per visible slide, 960 x 540 pt, vector).

## Launcher
- Pinned and recent files: recent files of all three apps are listed, the pin icon keeps a file at the top. Click a file to open it in the matching app.

## Fixes
- ODS files written by OmniCel did not declare the `of` formula namespace, so LibreOffice showed Err:510 for every formula. Fixed (found by opening our files with LibreOffice 24.2).

## All apps
- New logos in the window icon, the title bar and the launcher (CC BY-SA 4.0, `assets/logo/`).

## Not done yet in this build
Autosave and recovery exist in OmniDoc only (not yet in OmniCel and OmniShow); the Windows executables do not carry the icon yet (the `.ico` files are in `assets/logo/`).
Compatibility statements: nothing was opened with Microsoft Office, Hancom or WPS. Files written by OmniDoc (DOC, DOCX, ODT, RTF, HTML, MD), OmniCel (XLSX, XLS, ODS) and OmniShow (PPTX, ODP)
were opened with LibreOffice 24.2 headless (`tools/interop_lo.py`), DOC additionally with antiword and catdoc.
