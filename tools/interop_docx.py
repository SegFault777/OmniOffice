#!/usr/bin/env python3
"""DOCX interop (build 202648a): files written by python-docx are read by OmniDoc (styles, lists, tables, links,
header/footer, page setup, tracked changes), and OmniDoc's own DOCX output is opened with python-docx.
Needs: pip install python-docx. Not checked with Microsoft Word or LibreOffice."""
import os, subprocess, sys, tempfile
T = tempfile.mkdtemp()
def tool(*a):
    r = subprocess.run(["cargo", "run", "-q", "-p", "omnidoc-core", "--example", "doc_tool", "--", *a], capture_output=True, text=True)
    return r.returncode, r.stdout + r.stderr
def check(name, ok, extra=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else "\n" + extra))
    if not ok: sys.exit(1)
src = os.path.join(T, "real.docx"); HERE = os.path.dirname(os.path.abspath(__file__))
exec(open(os.path.join(HERE, "docx_sample_real.py")).read().replace("/tmp/real.docx", src))
code, out = tool("dump", src)
check("python-docx file: page, header, footer", "page=297x210mm" in out and "header=\"Company Confidential\"" in out and "footer=\"Footer line\"" in out, out)
check("headings and formatting", "Title table=false [|Annual Report]" in out and "H1 table=false [|1. Overview]" in out and "[b|bold]" in out and "[i|italic]" in out and "s14cC00000|red 14pt" in out, out)
check("style-defined lists get bullets and numbers", "[|• First bullet]" in out and "[|1. Numbered one]" in out, out)
check("table rows and hyperlink", "table=true [|Name\tQty\tPrice]" in out and "L=https://example.org/page|the site" in out, out)
# ours -> python-docx
dst = os.path.join(T, "ours.docx"); code, o = tool("convert", src, dst); check("convert docx -> docx", code == 0, o)
from docx import Document
d = Document(dst)
texts = [p.text for p in d.paragraphs]
check("python-docx opens our docx; paragraphs", "Annual Report" in texts and "1. Overview" in texts and any("bold" in t for t in texts), str(texts))
check("heading styles survive", any(p.style.name.lower().startswith("heading 1") and p.text == "1. Overview" for p in d.paragraphs), str([(p.style.name, p.text) for p in d.paragraphs]))
check("bold and colour runs", any(r.bold and r.text == "bold" for p in d.paragraphs for r in p.runs) and any(r.font.color and r.font.color.rgb is not None and str(r.font.color.rgb) == "C00000" for p in d.paragraphs for r in p.runs))
check("table", len(d.tables) == 1 and d.tables[0].cell(1, 0).text == "Pen" and d.tables[0].cell(0, 2).text == "Price")
s = d.sections[0]
check("page setup", round(s.page_width.mm) == 297 and round(s.page_height.mm) == 210 and s.orientation == 1)
check("header and footer", s.header.paragraphs[0].text == "Company Confidential" and "Footer line" in s.footer.paragraphs[0].text)
rels = [r.target_ref for r in d.part.rels.values() if r.is_external]
check("hyperlink relationship", "https://example.org/page" in rels, str(rels))
# tricky constructs
tricky = os.path.join(T, "tricky.docx"); exec(open(os.path.join(HERE, "docx_sample_tricky.py")).read().replace("/tmp/tricky.docx", tricky))
code, out = tool("text", tricky)
check("tracked changes: insertion kept, deletion dropped", "Before inserted after" in out and "deleted" not in out, out)
check("content control, text box and field result text", "Content control text" in out and "Text box text" in out and "field link text" in out, out)
print("DOCX interop OK")
