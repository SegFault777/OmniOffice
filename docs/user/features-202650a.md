<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# What is new in 202650a (0.9.0)

## OmniCel
- **Functions** (54 new, all calculated like LibreOffice does; `tools/interop_lo.py` compares them): VLOOKUP, HLOOKUP, INDEX, MATCH, CHOOSE, ROWS, COLUMNS, IFERROR, IFS, ISBLANK, ISNUMBER, ISTEXT, ISERROR,
  LEFT, RIGHT, MID, TRIM, FIND, SEARCH, SUBSTITUTE, REPT, EXACT, PROPER, VALUE, TEXT, TEXTJOIN, INT, MOD, POWER, SQRT, ROUNDUP, ROUNDDOWN, TRUNC, CEILING, FLOOR, PRODUCT, SIGN, PI, EXP, LN, LOG, LOG10,
  STDEV, STDEVP, VAR, VARP, LARGE, SMALL, RANK, COUNTBLANK, SUMPRODUCT, SUMIFS, COUNTIFS, AVERAGEIF, AVERAGEIFS, TODAY, NOW, DATE, YEAR, MONTH, DAY, WEEKDAY, EDATE, EOMONTH, DAYS, DATEDIF.
- **Data > Data Validation**: list, whole number, decimal or text length for the selection; a cell that breaks the rule is refused when you type (pasted values are not checked). **Find Invalid Data** selects the first cell that breaks a rule.
- **Data > Define Name / Delete Name / List Names / Go To**: named ranges work in formulas (`=SUM(Prices)*Tax`), move with inserted and deleted rows and columns, and are saved in `.omc` and `.xlsx`. Go To takes a name, a cell or a range.
- **Data > Filter** (AutoFilter): type a criterion for the current column (`text`, `>5`, `<>x`); rows that do not match are hidden, several columns combine with AND, **Show All** removes the filter. There are no drop-down arrows: the prompt lists the values of the column instead.
- **Data > Pivot Summary**: groups the selection by a column and writes sums, counts or averages (and a cross table with a second column) as live formulas next to the data.
- **Home > Series Right** and an improved Fill Series: numbers by the step of the first two cells, "Item1", months and weekdays (English and Korean), formulas.
- **File > Export PDF**: the current sheet as landscape A4 pages (columns that do not fit continue on further pages), fills, bold and colours; hidden rows are skipped.
- **Autosave**: every 30 s while there are unsaved changes; recovered at the next start without a file argument.
- XLSX files now carry the `_xlfn.` prefix for CONCAT, IFS, TEXTJOIN, DAYS and other newer functions (without it Excel shows #NAME?).

## OmniDoc
- **ODT, OTT and FODT**: full formatting in both directions (see `supported-formats.md`); new `.ott` templates and `.fodt` flat XML files.
- **Margin + / Margin -** (left margin of a paragraph in 24 pt steps; also saved in OMD, DOCX, DOC and ODT; the first-line indent is saved and loaded but not drawn).
- **Clean Up Text**: collapses repeated spaces, removes trailing spaces and merges runs of empty paragraphs (selection or whole document).
- **Sort A-Z / Z-A** for selected paragraphs (numbers inside the text sort as numbers).
- **`{pages}`** (number of pages) next to `{page}` in headers and footers: drawn, exported to PDF, saved as NUMPAGES (DOCX, DOC) and `text:page-count` (ODT). A real Word "Page X of Y" footer is now read correctly (it used to show the page number twice).

## OmniShow
- **Slide size** 16:9 or 4:3 (Design > Slide Size): the editor, thumbnails, slide show, PNG and PDF follow it; saved in OMS and PPTX.
- **Automatic slide timing** (Transitions > After (seconds), Timing To All): the slide show moves on by itself; saved in OMS and PPTX (`advTm`).
- **Align All** (Shape Format): aligns all shapes of the slide to each other (there is still no multi-select).
- **Autosave** like in OmniCel and OmniDoc.

## Known gaps
- Data validation has no drop-down list or input message; the AutoFilter has no drop-down arrows; the pivot summary is not refreshed by itself (it is made of formulas, so values follow the data, but new groups need a new summary).
- Names, validation and filters are lost in `.xls`, `.ods` and `.csv` (warning); the first-line indent is not drawn.
- `.odp` with 4:3 is shown with 16:9 pages by LibreOffice 24.2; timings are not saved in `.odp`.
- Nothing was opened with Microsoft Office, Hancom Office or WPS Office.
