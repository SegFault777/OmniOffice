#!/usr/bin/env python3
"""OpenDocument interop (build 202648a): .ods / .odp written by odfpy are read by OmniCel / OmniShow, and the .ods / .odp
written by OmniCel / OmniShow are read back with odfpy and pandas. Needs: pip install odfpy pandas openpyxl python-pptx.
Not checked with LibreOffice, Excel or PowerPoint."""
import os, subprocess, sys, tempfile
T = tempfile.mkdtemp()
def run(pkg, tool, *a):
    r = subprocess.run(["cargo", "run", "-q", "-p", pkg, "--example", tool, "--", *a], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr
def check(name, ok, extra=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else "\n" + str(extra)))
    if not ok: sys.exit(1)

from odf.opendocument import OpenDocumentSpreadsheet, OpenDocumentPresentation, load
from odf.table import Table, TableRow, TableCell, TableColumn
from odf.text import P, List, ListItem
from odf.style import Style, TableColumnProperties, TextProperties, TableCellProperties
from odf.draw import Page, Frame, TextBox
from odf.presentation import Notes
from odf import teletype

# ---- odfpy .ods -> OmniCel -> xlsx -> openpyxl
d = OpenDocumentSpreadsheet()
bold = Style(name="bold", family="table-cell"); bold.addElement(TextProperties(fontweight="bold")); d.automaticstyles.addElement(bold)
wide = Style(name="wide", family="table-column"); wide.addElement(TableColumnProperties(columnwidth="5cm")); d.automaticstyles.addElement(wide)
t = Table(name="Data"); t.addElement(TableColumn(stylename="wide"))
def row(*cells):
    r = TableRow()
    for c in cells: r.addElement(c)
    t.addElement(r)
row(TableCell(valuetype="string", stylename="bold", attributes={}), TableCell(valuetype="string"), TableCell(valuetype="string"))
t.childNodes[-1].childNodes[0].addElement(P(text="Item")); t.childNodes[-1].childNodes[1].addElement(P(text="Qty")); t.childNodes[-1].childNodes[2].addElement(P(text="한글"))
r2 = [TableCell(valuetype="string"), TableCell(valuetype="float", value=3), TableCell(valuetype="percentage", value=0.25)]; r2[0].addElement(P(text="pen")); row(*r2)
r3 = [TableCell(valuetype="string"), TableCell(valuetype="float", value=4), TableCell(valuetype="float", value=7, formula="of:=SUM([.B2:.B3])")]; r3[0].addElement(P(text="ink")); row(*r3)
r4 = [TableCell(valuetype="date", datevalue="2023-03-15"), TableCell(valuetype="boolean", booleanvalue="true"), TableCell(valuetype="float", value=1, formula="of:=UNKNOWNFUNC([.A1])")]; row(*r4)
d.spreadsheet.addElement(t); src = os.path.join(T, "odfpy.ods"); d.save(src)
dst = os.path.join(T, "from_ods.xlsx"); code, out = run("omnicel-core", "xlsx_tool", "convert", src, dst); check("OmniCel reads odfpy .ods", code == 0, out)
import openpyxl
ws = openpyxl.load_workbook(dst)["Data"]
check("text, numbers, percent", ws["A1"].value == "Item" and ws["C1"].value == "한글" and ws["B2"].value == 3 and ws["C2"].value == 0.25 and "%" in ws["C2"].number_format, [(c.coordinate, c.value) for r in ws.iter_rows() for c in r])
check("formula converted from OpenFormula", ws["C3"].value == "=SUM(B2:B3)", ws["C3"].value)
check("unknown function keeps the saved result", ws["C4"].value == 1, ws["C4"].value)
check("date and boolean", ws["B4"].value in (True, "TRUE") and ws["A4"].number_format != "General", (ws["A4"].value, ws["A4"].number_format, ws["B4"].value))
check("bold style and column width", ws["A1"].font.bold and ws.column_dimensions["A"].width and ws.column_dimensions["A"].width > 20, (ws["A1"].font.bold, ws.column_dimensions["A"].width))

# ---- OmniCel .ods -> odfpy / pandas
src2 = os.path.join(T, "ours.xlsx"); wb = openpyxl.Workbook(); w = wb.active; w.title = "Sheet1"
w.append(["Name", "Qty", "Price"]); w.append(["Pen", 2, 1.5]); w.append(["사과", 3, "=B3*2"]); w.append(["Sum", "=SUM(B2:B3)", None]); w.freeze_panes = "A2"; wb.save(src2)
ods2 = os.path.join(T, "ours.ods"); code, out = run("omnicel-core", "xlsx_tool", "convert", src2, ods2); check("OmniCel writes .ods", code == 0, out)
doc = load(ods2); cells = [teletype.extractText(c) for c in doc.getElementsByType(TableCell)]
check("odfpy opens our .ods; cell text", "Pen" in cells and "사과" in cells and "Name" in cells, cells)
import pandas as pd
df = pd.read_excel(ods2, engine="odf")
check("pandas reads our .ods", list(df.columns) == ["Name", "Qty", "Price"] and df.iloc[0]["Name"] == "Pen" and float(df.iloc[1]["Price"]) == 6.0, df)

# ---- odfpy .odp -> OmniShow -> pptx -> python-pptx
p = OpenDocumentPresentation(); pg = Page(name="page1", masterpagename="Default")
def frame(cls, *paras, lst=False):
    f = Frame(width="20cm", height="3cm", x="1cm", y="1cm", attributes={}); f.setAttribute("presentationclass", cls) if False else None
    tb = TextBox(); f.addElement(tb)
    if lst:
        l = List()
        for x in paras: li = ListItem(); li.addElement(P(text=x)); l.addElement(li)
        tb.addElement(l)
    else:
        for x in paras: tb.addElement(P(text=x))
    return f
from odf.namespaces import PRESENTATIONNS
tf = frame("title", "Odp Title 한글"); tf.setAttrNS(PRESENTATIONNS, "class", "title"); pg.addElement(tf)
of = frame("outline", "first bullet", "second bullet", lst=True); of.setAttrNS(PRESENTATIONNS, "class", "outline"); pg.addElement(of)
nt = Notes(); nf = frame("notes", "speaker note one"); nf.setAttrNS(PRESENTATIONNS, "class", "notes"); nt.addElement(nf); pg.addElement(nt)
p.presentation.addElement(pg); osrc = os.path.join(T, "odfpy.odp"); p.save(osrc)
pptx = os.path.join(T, "from_odp.pptx"); code, out = run("omnishow-core", "pptx_tool", "convert", osrc, pptx); check("OmniShow reads odfpy .odp", code == 0, out)
from pptx import Presentation
pr = Presentation(pptx); texts = [sh.text_frame.text for sh in pr.slides[0].shapes if sh.has_text_frame]
check("title, bullets and notes", any("Odp Title 한글" in x for x in texts) and any("first bullet" in x and "second bullet" in x for x in texts) and "speaker note one" in pr.slides[0].notes_slide.notes_text_frame.text, texts)

# ---- OmniShow .odp -> odfpy
odp2 = os.path.join(T, "ours.odp"); code, out = run("omnishow-core", "pptx_tool", "convert", pptx, odp2); check("OmniShow writes .odp", code == 0, out)
doc = load(odp2); ps = [teletype.extractText(x) for x in doc.getElementsByType(P)]
check("odfpy opens our .odp; slide text", "Odp Title 한글" in ps and "first bullet" in ps and "speaker note one" in ps, ps)
print("ODF interop OK")
