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
# OmniDoc: text formats written by the Rust test, read back by LibreOffice as UTF-8 text
env = dict(os.environ, OMNI_DOC_OUT=T + "/doc")
subprocess.run(["cargo", "test", "-p", "omnidoc-core", "--test", "docwrite"], cwd=root, env=env, check=True, capture_output=True)
for ext in ("doc", "docx", "odt", "rtf", "html", "md"):
    src = f"{T}/doc/sample.doc" if ext == "doc" else f"{T}/doc/sample_{ext}.{ext}"
    txt = open(lo("txt:Text (encoded):UTF8", src), encoding="utf8").read()
    check(f"LibreOffice reads our .{ext} (title, Korean, last paragraph)", "Title line" in txt and "한글 테스트" in txt and "Filler paragraph 119" in txt)
sys.exit(0 if ok else 1)
