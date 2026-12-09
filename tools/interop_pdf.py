#!/usr/bin/env python3
"""PDF text interop (build 202648a): real PDFs made by reportlab and fpdf2 are read by OmniDoc's PDF reader.
Needs: pip install reportlab fpdf2. Not checked against PDFs from Word, LaTeX, browsers or scanners."""
import os, subprocess, sys, tempfile
T = tempfile.mkdtemp()
def text(path):
    r = subprocess.run(["cargo", "run", "-q", "-p", "omnidoc-core", "--example", "doc_tool", "--", "text", path], capture_output=True, text=True)
    return r.returncode, r.stdout if r.returncode == 0 else r.stdout + r.stderr
def check(name, ok, extra=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else "\n" + extra))
    if not ok: sys.exit(1)

from reportlab.pdfgen import canvas
p = os.path.join(T, "rl.pdf"); c = canvas.Canvas(p)
c.setFont("Helvetica", 12); c.drawString(72, 750, "Quarterly report: results (2026)"); c.drawString(72, 730, "Revenue grew by 12% – “record” quarter, café & naïve")
c.showPage(); c.setFont("Times-Roman", 12); c.drawString(72, 750, "Second page text"); c.save()
code, out = text(p); check("reportlab: two pages, punctuation, accents", code == 0 and "Quarterly report: results (2026)" in out and "Revenue grew by 12% – “record” quarter, café & naïve" in out and "Second page text" in out and out.index("Quarterly") < out.index("Second page"), out)

from reportlab.pdfbase import pdfmetrics
from reportlab.pdfbase.ttfonts import TTFont
pdfmetrics.registerFont(TTFont("DejaVu", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"))
p = os.path.join(T, "rl_ttf.pdf"); c = canvas.Canvas(p); c.setFont("DejaVu", 14); c.drawString(72, 750, "Привет мир — Ελληνικά — ąęł"); c.drawString(72, 700, "Mixed line 123"); c.save()
code, out = text(p); check("reportlab TrueType subset (ToUnicode): Cyrillic, Greek, Polish", code == 0 and "Привет мир — Ελληνικά — ąęł" in out and "Mixed line 123" in out, out)

from fpdf import FPDF
f = FPDF(); f.add_page(); f.add_font("DejaVu", "", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"); f.set_font("DejaVu", size=12)
f.multi_cell(0, 8, "This paragraph is long enough that fpdf2 wraps it onto several lines, and the extractor should join the wrapped lines back into one paragraph of text.")
f.ln(4); f.cell(0, 8, "Short second paragraph.", new_x="LMARGIN", new_y="NEXT"); f.cell(0, 8, "Ünïcödé ✓ → ≤", new_x="LMARGIN", new_y="NEXT")
p = os.path.join(T, "fpdf.pdf"); f.output(p)
code, out = text(p); check("fpdf2: wrapped paragraph joined, symbols", code == 0 and "wraps it onto several lines, and the extractor should join the wrapped lines back into one paragraph of text." in out.replace("\n", " ") and "Short second paragraph." in out and "Ünïcödé ✓ → ≤" in out, out)
check("fpdf2: wrapped lines become fewer paragraphs than lines", len([l for l in out.splitlines() if l.strip()]) <= 3, out)
print("PDF interop OK")
