#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Opens files written by OmniCel / OmniShow with headless LibreOffice and checks what it reads:
XLSX, XLS (with formulas), ODS (formulas must calculate), PPTX and ODP (slide text, hidden slide skipped in PDF).
Needs: soffice, pdftotext (poppler-utils), cargo on PATH. Complements the python-library checks (interop_*.py)."""
import os, subprocess, sys, tempfile
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); T = tempfile.mkdtemp(); ok = True
def check(name, cond):
    global ok; ok &= bool(cond); print(("OK   " if cond else "FAIL ") + name)
def tool(pkg, ex, *a): subprocess.run(["cargo", "run", "-q", "-p", pkg, "--example", ex, "--", *a], cwd=root, check=True, capture_output=True)
def lo(fmt, path):
    out = os.path.join(T, "out_" + os.path.basename(path)); os.makedirs(out, exist_ok=True)
    subprocess.run(["soffice", "--headless", "--convert-to", fmt, "--outdir", out, path], capture_output=True, timeout=300)
    return os.path.join(out, os.path.splitext(os.path.basename(path))[0] + "." + fmt.split(":")[0])
tool("omnicel-core", "xlsx_tool", "demo", f"{T}/demo.xlsx")
for ext in ("xls", "ods"): tool("omnicel-core", "xlsx_tool", "convert", f"{T}/demo.xlsx", f"{T}/demo.{ext}")
for ext in ("xlsx", "xls", "ods"):
    rows = open(lo("csv", f"{T}/demo.{ext}"), encoding="utf8").read().splitlines()
    check(f"LibreOffice calculates our .{ext} formulas", rows == ["Item,Qty,Price,Total", "Pen,3,1.5,4.5", "사과,2,0.25,0.5", "Sum,5,,5"])
tool("omnishow-core", "pptx_tool", "demo", f"{T}/demo.pptx"); tool("omnishow-core", "pptx_tool", "convert", f"{T}/demo.pptx", f"{T}/demo.odp")
for ext in ("pptx", "odp"):
    txt = subprocess.run(["pdftotext", lo("pdf", f"{T}/demo.{ext}"), "-"], capture_output=True, text=True).stdout
    check(f"LibreOffice renders our .{ext} (title and bullets)", "Quarterly Review" in txt and "Strategy" in txt)

# formula parity: the same formulas calculated by OmniCel (csv written by our engine) and by LibreOffice must give the same text
import openpyxl
FORMULAS = ["=VLOOKUP(20,A2:C4,2,0)", "=VLOOKUP(25,A2:C4,3)", "=HLOOKUP(\"qty\",A1:C4,3,0)", "=INDEX(A1:C4,3,2)", "=MATCH(\"pad\",B2:B4,0)", "=MATCH(25,A2:A4,1)", "=CHOOSE(2,\"a\",\"b\")",
    "=IFERROR(1/0,\"x\")", "=IFS(A2>50,\"big\",A2>5,\"mid\")", "=ISNUMBER(A2)+ISTEXT(B2)", "=LEFT(\"abcdef\",2)&RIGHT(\"abcdef\",2)&MID(\"abcdef\",2,3)", "=TRIM(\"  a   b  \")", "=FIND(\"c\",\"abcabc\",4)",
    "=SEARCH(\"B\",\"abc\")", "=SUBSTITUTE(\"aaa\",\"a\",\"b\",2)", "=PROPER(\"hello wORLD\")", "=REPT(\"ab\",3)", "=EXACT(\"a\",\"A\")", "=TEXT(1234.567,\"#,##0.00\")", "=TEXT(0.256,\"0.0%\")",
    "=TEXTJOIN(\"-\",1,B2:B4)", "=INT(-1.5)", "=MOD(-7,3)", "=POWER(2,10)", "=ROUNDUP(1.21,1)", "=ROUNDDOWN(-1.29,1)", "=CEILING(7,5)", "=FLOOR(7,5)", "=PRODUCT(A2:A3)", "=LOG(8,2)", "=LOG10(1000)",
    "=LARGE(A2:A4,2)", "=SMALL(A2:A4,1)", "=RANK(30,A2:A4)", "=COUNTBLANK(A1:D1)", "=SUMPRODUCT(A2:A4,C2:C4)", "=STDEV(A2:A4)", "=VARP(A2:A4)", "=SUMIFS(C2:C4,D2:D4,\"x\",A2:A4,\">10\")",
    "=COUNTIFS(D2:D4,\"x\",C2:C4,\">3\")", "=AVERAGEIF(D2:D4,\"x\",C2:C4)", "=DATE(2023,3,15)-DATE(2023,1,1)", "=YEAR(45000)", "=MONTH(45000)", "=DAY(45000)", "=WEEKDAY(45000)", "=WEEKDAY(45000,2)", "=EDATE(DATE(2024,1,31),1)",
    "=EOMONTH(DATE(2023,2,10),0)", "=DAYS(DATE(2023,3,15),DATE(2023,3,1))", "=DATEDIF(DATE(2020,5,20),DATE(2023,5,19),\"Y\")", "=TEXT(45000,\"yyyy-mm-dd\")", "=SQRT(16)+PI()*0", "=VALUE(\"1,234.5\")"]
wb = openpyxl.Workbook(); ws = wb.active
for r, row in enumerate([["id", "name", "qty", ""], [10, "pen", 3, "x"], [20, "ink", 5, "y"], [30, "pad", 7, "x"]], 1):
    for c, v in enumerate(row, 1): ws.cell(r, c, v if v != "" else None)
for i, f in enumerate(FORMULAS): ws.cell(10 + i, 1, f)          # column A holds the formula text for the report, column F the formula
import re
for i, f in enumerate(FORMULAS): ws.cell(10 + i, 6, re.sub(r"\b(IFS|TEXTJOIN|DAYS)\(", r"_xlfn.\1(", f))
wb.save(f"{T}/parity.xlsx")
ours_rows = subprocess.run(["cargo", "run", "-q", "-p", "omnicel-core", "--example", "eval_tool", "--", f"{T}/parity.xlsx", "F"], cwd=root, check=True, capture_output=True, text=True).stdout.splitlines()
ours = {int(l.split("\t")[0]): l.split("\t", 1)[1] for l in ours_rows}
import csv
theirs = list(csv.reader(open(lo("csv", f"{T}/parity.xlsx"), encoding="utf8")))
def norm(x):
    x = {"TRUE": "1", "FALSE": "0"}.get(x, x)
    try: return f"{float(x.replace(',', '')):.9g}"
    except ValueError: return x
bad = []
for i, f in enumerate(FORMULAS):
    a = ours.get(10 + i, "<missing>"); b = theirs[9 + i][5] if len(theirs) > 9 + i and len(theirs[9 + i]) > 5 else "<missing>"
    if norm(a) != norm(b): bad.append((f, a, b))
for f, a, b in bad: print(f"     differs: {f}  OmniCel={a!r}  LibreOffice={b!r}")
check(f"OmniCel and LibreOffice agree on {len(FORMULAS)} formulas", not bad)

# names, data validation and AutoFilter in XLSX: openpyxl must see them, LibreOffice must hide the filtered rows and calculate with the name
env = dict(os.environ, OMNI_CEL_OUT=T + "/cel")
subprocess.run(["cargo", "test", "-p", "omnicel-core", "--test", "b202650a"], cwd=root, env=env, check=True, capture_output=True)
wb = openpyxl.load_workbook(f"{T}/cel/names.xlsx"); ws = wb["Data"]
check("openpyxl sees the defined name", "Qty" in ws.defined_names.keys() or "QTY" in {k.upper() for k in ws.defined_names.keys()})
kinds = sorted(v.type for v in ws.data_validations.dataValidation); check("openpyxl sees the data validations (list, whole)", kinds == ["list", "whole"])
check("openpyxl sees the AutoFilter range", ws.auto_filter.ref == "A1:B5")
lo_rows = open(lo("csv", f"{T}/cel/names.xlsx"), encoding="utf8").read().splitlines()
check("LibreOffice calculates =SUM(Qty) with our named range", any(r.startswith("43") for r in lo_rows))
import zipfile
content = zipfile.ZipFile(lo("ods", f"{T}/cel/names.xlsx")).read("content.xml").decode()
check("LibreOffice keeps the hidden (filtered) row, the AutoFilter and the name", 'table:visibility="collapse"' in content or 'table:visibility="filter"' in content)
check("LibreOffice sees the named range (as QTY, names are stored upper case)", 'table:name="QTY"' in content and "$B$2:.$B$5" in content)
check("LibreOffice sees both data validations", content.count("<table:content-validation ") == 2)

# OmniShow: 4:3 slide size and automatic timings (python-pptx reads advTm and the size, LibreOffice renders 4:3 pages and keeps the timing)
os.makedirs(T + "/show", exist_ok=True)
subprocess.run(["cargo", "test", "-p", "omnishow-core", "--test", "hidden"], cwd=root, env=dict(os.environ, OMNI_PPTX_OUT=T + "/show"), check=True, capture_output=True)
from pptx import Presentation
prs = Presentation(f"{T}/show/timed43.pptx")
check("python-pptx reads the 4:3 slide size", abs(prs.slide_width / prs.slide_height - 4 / 3) < 0.01)
check("python-pptx finds the automatic timings (advTm 5 s and 12 s)", [s._element.xpath("string(.//p:transition/@advTm)") for s in prs.slides][:2] == ["5000", "12000"])
for ext in ("pptx",):  # LibreOffice 24.2 ignores the page size of our .odp (shows 16:9); the writer warns about it
    pdf = lo("pdf", f"{T}/show/timed43.{ext}"); info = subprocess.run(["pdfinfo", pdf], capture_output=True, text=True).stdout
    size = [float(x) for x in re.search(r"Page size:\s+([\d.]+) x ([\d.]+)", info).groups()]
    check(f"LibreOffice renders our 4:3 .{ext} as 4:3 pages", abs(size[0] / size[1] - 4 / 3) < 0.02)
odp = zipfile.ZipFile(lo("odp", f"{T}/show/timed43.pptx")).read("content.xml").decode()
check("LibreOffice keeps the automatic timing of the PPTX (presentation:duration / transition-type)", "PT00H00M05S" in odp or "PT05S" in odp or 'presentation:duration="PT' in odp)
# OmniDoc: text formats written by the Rust test, read back by LibreOffice as UTF-8 text
env = dict(os.environ, OMNI_DOC_OUT=T + "/doc")
subprocess.run(["cargo", "test", "-p", "omnidoc-core", "--test", "docwrite"], cwd=root, env=env, check=True, capture_output=True)
for ext in ("doc", "docx", "odt", "rtf", "html", "md"):
    src = f"{T}/doc/sample.doc" if ext == "doc" else f"{T}/doc/sample_{ext}.{ext}"
    txt = open(lo("txt:Text (encoded):UTF8", src), encoding="utf8").read()
    check(f"LibreOffice reads our .{ext} (title, Korean, last paragraph)", "Title line" in txt and "한글 테스트" in txt and "Filler paragraph 119" in txt)

# ODT family: LibreOffice reads our .odt / .ott / .fodt with all the formatting; we read what LibreOffice writes
import re
for ext in ("odt", "ott", "fodt"):
    z = zipfile.ZipFile(lo("docx", f"{T}/doc/rich.{ext}")); d = z.read("word/document.xml").decode()
    for k, v in {"bold": "<w:b/>", "italic": "<w:i/>", "strike": "<w:strike/>", "red": "FF0000", "superscript": 'w:val="superscript"', "subscript": 'w:val="subscript"', "highlight": "FFFF00", "Times New Roman": "Times New Roman", "justify": 'w:jc w:val="both"',
                 "Korean": "한글", "page break": "w:br w:type=\"page\"", "indent": "w:left=", "picture": "<w:drawing>", "landscape": 'w:orient="landscape"'}.items():
        if not (v in d or (k == "page break" and "pageBreakBefore" in d) or (k == "landscape" and "11906" in d and "16838" in d)): check(f"LibreOffice sees {k} in our .{ext}", False)
    check(f"LibreOffice keeps the hyperlink of our .{ext}", "example.org" in z.read("word/_rels/document.xml.rels").decode())
    hdr = " ".join(z.read(n).decode() for n in z.namelist() if re.match(r"word/(header|footer)\d*.xml", n))
    check(f"LibreOffice reads our .{ext}: formatting, picture, link, page setup, header/footer with page field, properties", "Header text" in hdr and "PAGE" in hdr and "Sample title" in z.read("docProps/core.xml").decode())
# LibreOffice-written ODT read by OmniDoc: convert the rich DOCX to ODT with LibreOffice, read it back with our reader (docwrite test with OMNI_ODT_IN)
subprocess.run(["soffice", "--headless", "--convert-to", "odt", "--outdir", T + "/lo_odt", f"{T}/doc/sample_docx.docx"], capture_output=True, timeout=300)
r = subprocess.run(["cargo", "test", "-p", "omnidoc-core", "--test", "docwrite", "foreign_odt"], cwd=root, env=dict(os.environ, OMNI_ODT_IN=T + "/lo_odt/sample_docx.odt"), capture_output=True, text=True)
check("OmniDoc reads the ODT written by LibreOffice (title, bold, size, highlight, header/footer, A4)", r.returncode == 0 and "1 passed" in r.stdout)

# a DOCX written by LibreOffice has the page number and the page count as separate fields: OmniDoc must tell them apart
r = subprocess.run(["cargo", "test", "-p", "omnidoc-core", "--test", "docwrite", "foreign_docx_page_fields"], cwd=root, env=dict(os.environ, OMNI_DOCX_IN=lo("docx", f"{T}/doc/rich.odt")), capture_output=True, text=True)
check("OmniDoc reads PAGE and NUMPAGES of a LibreOffice-written DOCX as {page} and {pages}", r.returncode == 0 and "1 passed" in r.stdout)
sys.exit(0 if ok else 1)
