#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Interoperability checks against independent libraries (pip install openpyxl python-pptx).
Run from the repository root after `cargo build`: python3 tools/interop_test.py"""
import os, subprocess, sys, tempfile, datetime
T = tempfile.mkdtemp()
def cargo(*a): return subprocess.run(["cargo", "run", "-q", "--example", *a[:1], "-p", a[1], "--", *a[2:]], capture_output=True, text=True, check=True).stdout
def check(name, cond):
    print(("ok   " if cond else "FAIL ") + name); 
    if not cond: sys.exit(1)

# ---- XLSX written by OmniCel, read by openpyxl ----
import openpyxl
p = os.path.join(T, "demo.xlsx"); cargo("xlsx_tool", "omnicel-core", "demo", p)
wb = openpyxl.load_workbook(p); ws = wb["Data"]
check("openpyxl opens OmniCel xlsx", ws["A1"].value == "Item" and ws["A3"].value == "사과")
check("formulas kept", ws["D2"].value == "=B2*C2" and ws["B4"].value == "=SUM(B2:B3)")
check("bold + fill", ws["A1"].font.b and ws["A1"].fill.fgColor.rgb.endswith("D9EAD3"))
check("currency number format", "$" in ws["C2"].number_format)
check("column width + freeze panes", abs(ws.column_dimensions["A"].width - 20.7) < 1 and ws.freeze_panes == "A2")
wbv = openpyxl.load_workbook(p, data_only=True); check("cached values", wbv["Data"]["D2"].value == 4.5 and wbv["Data"]["B4"].value == 5)

# ---- XLSX written by openpyxl, read by OmniCel ----
from openpyxl.styles import Font, PatternFill, Alignment
w = openpyxl.Workbook(); s = w.active; s.title = "Report"
s.append(["Name", "Amount", "Rate", "Date"]); s.append(["Kim 김", 1234.5, 0.255, datetime.date(2024, 3, 15)]); s.append(["Lee", 99, 0.5, datetime.date(2024, 12, 31)])
s["A1"].font = Font(bold=True, color="FF0000"); s["A1"].fill = PatternFill("solid", fgColor="FFFF00"); s["B2"].number_format = '#,##0.00'; s["C2"].number_format = "0.0%"; s["D2"].number_format = "yyyy-mm-dd"; s["B2"].alignment = Alignment(horizontal="center")
s["B4"] = "=SUM(B2:B3)"; s["C4"] = '=IF(B4>1000,"big","small")'; s.freeze_panes = "B2"; s.column_dimensions["A"].width = 25; s.row_dimensions[3].hidden = True
w.create_sheet("Second")["A1"] = "hello"; q = os.path.join(T, "py.xlsx"); w.save(q)
out = cargo("xlsx_tool", "omnicel-core", "dump", q)
check("sheets and freeze", "[Report] freeze=(1, 1)" in out and "[Second]" in out)
check("cells", "A2\tKim 김" in out and "B4\t=SUM(B2:B3)" in out and "A1\tName" in out)
check("number formats", "B2\t1234.5\t1,234.50" in out and "D2\t45366\t2024-03-15" in out and "D3\t45657\t2024-12-31" in out)
check("styles", "bold: true" in out and "fill: Some(16776960)" in out and "color: Some(16711680)" in out and "align: 2" in out)
print("XLSX interop OK")

# ---- PPTX written by OmniShow, read by python-pptx ----
# Note: validated with python-pptx only, not with Microsoft PowerPoint or LibreOffice.
from pptx import Presentation
from pptx.util import Inches
p = os.path.join(T, "demo.pptx"); cargo("pptx_tool", "omnishow-core", "demo", p)
pr = Presentation(p)
check("python-pptx opens OmniShow pptx (2 slides)", len(pr.slides) == 2)
texts0 = [sh.text_frame.text for sh in pr.slides[0].shapes if sh.has_text_frame]
check("slide 1 title + bullets", any("Quarterly Review 분기 보고" in t for t in texts0) and any("Strategy" in t and "전략" in t for t in texts0))
check("speaker notes", pr.slides[0].has_notes_slide and "Welcome everyone" in pr.slides[0].notes_slide.notes_text_frame.text)
texts1 = [sh.text_frame.text for sh in pr.slides[1].shapes if sh.has_text_frame]
check("slide 2 shape text", "+12%" in texts1 and any("Revenue up" in t for t in texts1))

# ---- PPTX written by python-pptx, read by OmniShow ----
pr = Presentation(); lay = pr.slide_layouts[1]
s = pr.slides.add_slide(lay); s.shapes.title.text = "Made by python 파이썬"; s.placeholders[1].text = "first point\nsecond point"
s.notes_slide.notes_text_frame.text = "py notes"
pr.slides.add_slide(pr.slide_layouts[5]).shapes.title.text = "Second slide"
q = os.path.join(T, "py.pptx"); pr.save(q)
out = cargo("pptx_tool", "omnishow-core", "dump", q)
check("slide count", "slides=2" in out)
check("title + bullets read", "Made by python 파이썬" in out and "first point" in out and "second point" in out)
check("notes read", "py notes" in out and "Second slide" in out)
print("PPTX interop OK")
