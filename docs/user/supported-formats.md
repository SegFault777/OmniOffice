<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# Supported formats (202650a)

R = can be opened, W = can be saved. "Text" means only the text is read. Files are recognised by their content, so a workbook or
deck with a wrong extension (for example an .xlsx renamed to .cell) still opens. Save dialogs start with the entry "Documents"
(every extension); open the drop-down to pick one format.

## OmniDoc
| Format | R | W | Notes |
|---|---|---|---|
| OMD, Markdown, plain text, HTML, XML, LaTeX, RST, Org, Typst, MediaWiki, AsciiDoc, SGML, GML | yes | yes | source formats are edited as text |
| DOCX | yes | yes | styles, lists (also style-defined), tables, pictures, links, header/footer, page setup, tracked changes (insertions kept, deletions dropped), text boxes, content controls. Checked with python-docx files, not with Microsoft Word |
| ODT, RTF | yes | yes | run formatting, tables (ODT); no pictures in ODT |
| DOCM, SXW, HWPX, HML, ABW | yes | no | text and basic formatting |
| DOC (Word 97-2003) | yes | yes | read: text, tables (synthetic files only). Write (202649a): text, alignment, spacing, bold/italic/underline/strike, size, colour, super/subscript, highlight, font, header/footer with page number, page setup, document properties. Tables become tab separated lines, links become blue underlined text, pictures are dropped (a warning is shown). Opened and converted with LibreOffice 24.2 (headless), antiword and catdoc; not opened with Microsoft Word |
| HWP (Hancom 5.x) | yes | no | text, plain and compressed |
| PDF | yes | no | text only, in page order (Flate/ASCIIHex/ASCII85, object streams, ToUnicode maps). No layout; scanned PDFs have no text; encrypted PDFs are refused. Checked with reportlab and fpdf2 files |
| Apple Pages | yes | no | text of Pages '09 (XML) and 2013+ (IWA) packages; the IWA reader is checked with synthetic files only |
| Windows Write (.wri) | yes | no | text only |
| UOF | yes | no | UOF 1.0 text, UOF 2.0 through the OpenDocument reader; synthetic files only |
| WPS (.wps) | yes | no | only the Word-compatible kind; other .wps files are refused |
| WordPerfect (.wpd), Lotus Word Pro, ClarisWorks, JungUm (.gul/.jung) | no | no | proprietary, no usable specification |

## OmniCel
| Format | R | W | Notes |
|---|---|---|---|
| OMC | yes | yes | everything |
| XLSX / XLSM | yes | yes (xlsx) | values, formulas, formats, widths, freeze panes; no charts/merges/conditional formats in xlsx |
| XLS (Excel 97-2003) | yes | yes | values, text, booleans, errors, number formats, bold, alignment, widths, hidden rows, freeze panes. Formulas built from numbers, text, cell references, operators and the functions OmniCel knows (SUM, AVERAGE, MIN, MAX, COUNT, COUNTA, COUNTIF, SUMIF, IF, AND, OR, NOT, ABS, ROUND, MEDIAN, LEN, UPPER, LOWER, CONCAT) are read as formulas, any other formula as its saved result; formulas are written as values. Checked with xlrd and xlwt, not with Excel |
| ODS (OpenDocument) | yes | yes | formulas are converted between OpenFormula and OmniCel syntax; cross-sheet references keep the saved result. Checked with odfpy and pandas, not with LibreOffice |
| CSV | yes | yes | values and formulas of the first sheet |
| Hancom Cell (.cell) | yes | yes | Hancom Cell 2014 and newer store an ordinary OpenXML workbook (as documented by user communities); OmniCel reads that and writes the same structure (not tested in Hancom Cell). Cell 2010 and Nexcel (.nxl) are proprietary and refused |
| WPS Spreadsheets (.et) | content only | no | WPS documents state that .et is a private format. OmniCel opens an .et file only if it happens to contain an xlsx/xls/ods workbook; otherwise it says so and suggests Save As .xlsx in WPS. Saving to .et writes .xlsx instead |

## OmniShow
| Format | R | W | Notes |
|---|---|---|---|
| OMS, Markdown outline | yes | yes | everything / titles, bullets, notes |
| PPTX | yes | yes | text, bullets, notes, shapes, pictures; checked with python-pptx |
| PPT, PPS, POT (PowerPoint 97-2003) | yes | no | titles, body text, text boxes, notes; no pictures or formatting. Checked with synthetic files only. Saving writes .pptx instead |
| ODP (OpenDocument) | yes | yes | titles, bullets, text boxes, notes; pictures and shapes without text are not written. Checked with odfpy, not with LibreOffice or PowerPoint |
| Hancom Show (.show) | yes | yes | Hancom Show 2010 and newer store an ordinary OpenXML presentation (user-community documentation); same handling as .cell. Show 2007 and older (.hpt) are refused |
| WPS Presentation (.dps) | content only | no | same as .et: private format, opened only if it is a standard presentation container; saving writes .pptx instead |

The statements about Hancom and WPS file structures come from public community documentation and WPS's own pages, not from the
vendors' specifications, and could not be checked against real Hancom or WPS files here.

## Checked with LibreOffice (202649a)
`python3 tools/interop_lo.py` writes files with OmniDoc (DOC, DOCX, ODT, RTF, HTML, MD), OmniCel (XLSX, XLS, ODS: formulas are calculated by LibreOffice) and OmniShow (PPTX, ODP)
and lets LibreOffice 24.2 (headless) read them. This is a check against one other program, not a guarantee for Microsoft Office, Hancom Office or WPS Office.

## OpenDocument Text (202650a)
`.odt`, `.ott` (template) and `.fodt` (flat XML) are read and written with: bold, italic, underline, strike-through, size, colour, highlight, super/subscript, font family,
character spacing, hyperlinks, alignment, spacing before/after, line spacing, left and first-line indent, page break before, Title, Heading 1-3, Quotation, Preformatted,
lists (read as "1. " / bullet prefixes), tables (as tab separated rows), pictures, header and footer (page number and page count fields), page size and margins and the document
properties. Not kept: nested tables, footnotes, text frames, tracked changes, list styles (lists are saved as plain text). Checked in both directions with LibreOffice 24.2
(`tools/interop_lo.py`); not opened with Apache OpenOffice or other programs.

## Names, data validation and AutoFilter (202650a)
Kept in `.omc` and `.xlsx` (defined names, `dataValidations`, `autoFilter` with the criteria); read back by openpyxl and LibreOffice. `.xls`, `.ods` and `.csv` do not keep them (a warning is shown).
Newer functions are written with Excel's `_xlfn.` prefix (CONCAT, IFS, TEXTJOIN, DAYS, IFNA, SWITCH, MAXIFS, MINIFS, XLOOKUP) so that Excel does not show #NAME?; not tried in Excel.

## Slide size and timing (202650a)
4:3 and 16:9 slide sizes and automatic slide timing are kept in `.oms` and `.pptx` (`sldSz`, `advTm`; python-pptx and LibreOffice read them). `.odp` writes the 4:3 page size but
LibreOffice 24.2 shows our `.odp` files with 16:9 pages (cause not found), and timings are not saved in `.odp`: use `.pptx` for 4:3.
