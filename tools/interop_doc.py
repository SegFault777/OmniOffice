#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""DOC writer check: writes sample.doc with the Rust test, converts it with headless LibreOffice to DOCX and compares text, formatting,
header/footer, page setup and properties; antiword/catdoc must read the text. Needs: soffice, antiword, catdoc, cargo on PATH."""
import os, re, shutil, subprocess, sys, tempfile, zipfile
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__))); out = tempfile.mkdtemp()
env = dict(os.environ, OMNI_DOC_OUT=out)
subprocess.run(["cargo", "test", "-p", "omnidoc-core", "--test", "docwrite"], cwd=root, env=env, check=True, capture_output=True)
ok = True
def check(name, cond):
    global ok; ok &= bool(cond); print(("OK   " if cond else "FAIL ") + name)
for f in ("sample", "noheader", "empty"):
    p = f"{out}/{f}.doc"
    for tool in ("antiword", "catdoc"):
        r = subprocess.run([tool, p], capture_output=True); check(f"{tool} reads {f}.doc", r.returncode == 0)
subprocess.run(["soffice", "--headless", "--convert-to", "docx", "--outdir", out + "/lo", out + "/sample.doc"], capture_output=True, timeout=300)
z = zipfile.ZipFile(out + "/lo/sample.docx"); d = z.read("word/document.xml").decode()
for k, v in {"bold": "<w:b/>", "italic": "<w:i/>", "underline": "w:u w:val", "strike": "<w:strike/>", "red": "FF0000", "superscript": 'w:val="superscript"',
             "subscript": 'w:val="subscript"', "highlight": "w:highlight", "font": "Times New Roman", "justify": 'w:jc w:val="both"', "korean": "한글", "A4 width": 'w:w="11906"'}.items():
    check("LibreOffice sees " + k, v in d)
check("header text", any("Header text" in z.read(n).decode() for n in z.namelist() if n.startswith("word/header")))
check("footer page and page count fields", any("PAGE" in z.read(n).decode() and "NUMPAGES" in z.read(n).decode() for n in z.namelist() if n.startswith("word/footer")))
check("title property", "Sample title" in z.read("docProps/core.xml").decode())
shutil.rmtree(out); sys.exit(0 if ok else 1)
