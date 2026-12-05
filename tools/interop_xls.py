#!/usr/bin/env python3
"""XLS interop (build 202648a): our writer is read by xlrd, files written by xlwt are read by our reader.
Needs: pip install xlrd xlwt. Not checked with Microsoft Excel or LibreOffice."""
import os, subprocess, sys, tempfile
import xlrd, xlwt
T = tempfile.mkdtemp()
def tool(*a):
    return subprocess.run(["cargo", "run", "-q", "-p", "omnicel-core", "--example", "xlsx_tool", "--", *a], capture_output=True, text=True, check=True).stdout
def check(name, ok, extra=""):
    print(("ok   " if ok else "FAIL ") + name + ("" if ok else "\n" + str(extra)))
    if not ok: sys.exit(1)

# ours -> xlrd
p = os.path.join(T, "ours.xls"); tool("demo-xls", p)
b = xlrd.open_workbook(p, formatting_info=True)
check("xlrd opens our xls with 2 sheets", b.nsheets == 2 and b.sheet_names() == ["Data", "Two"])
s = b.sheet_by_name("Data")
check("text and numbers", s.cell_value(0, 0) == "Item" and s.cell_value(2, 0) == "사과" and s.cell_value(1, 1) == 3 and s.cell_value(1, 2) == 1.5)
check("formula value kept", s.cell_value(3, 1) == 5)
check("freeze panes", s.panes_are_frozen and s.vert_split_pos == 1 or s.horz_split_pos == 1)
check("bold header", b.font_list[b.xf_list[s.cell_xf_index(0, 0)].font_index].bold == 1)
check("percent format", "0%" in b.format_map[b.xf_list[s.cell_xf_index(1, 2)].format_key].format_str)
check("column width", s.colinfo_map[0].width > 256 * 15)

# xlwt -> ours
w = xlwt.Workbook(); ws = w.add_sheet("Sheet A")
bold = xlwt.easyxf("font: bold on"); pct = xlwt.easyxf(num_format_str="0.00%"); date = xlwt.easyxf(num_format_str="YYYY-MM-DD")
ws.write(0, 0, "Name", bold); ws.write(0, 1, "한글 text"); ws.write(1, 0, 12.5); ws.write(1, 1, 0.256, pct); ws.write(2, 0, 45000, date); ws.write(2, 1, xlwt.Formula("A2*2")); ws.write(3, 0, True)
ws.write(4, 0, "x" * 20000); ws.col(0).width = 256 * 20; ws.set_panes_frozen(True); ws.horz_split_pos = 1; ws.vert_split_pos = 1
w.add_sheet("Second").write(0, 0, "two")
q = os.path.join(T, "theirs.xls"); w.save(q)
out = tool("dump-xls", q)
check("sheets and freeze", "[Sheet A] freeze=(1, 1)" in out and "[Second]" in out)
check("values", "A1\tName" in out and "B1\t한글 text" in out and "A2\t12.5" in out and "B2\t0.256" in out and "A3\t45000" in out)
check("xlwt formula is read back as a formula", "B3\t=A2*2" in out, out)
w2 = xlwt.Workbook(); w2s = w2.add_sheet("F"); w2s.write(0, 0, 5); w2s.write(0, 1, 7); w2s.write(1, 0, "txt")
forms = ["SUM(A1:B1)*2", "IF(A1>1,\"yes\",\"no\")", "A2&\"!\"", "ROUND(A1/3,2)", "AND(A1>1,B1<10)", "AVERAGE(A1,B1)", "-A1+B1^2", "(A1+B1)*3", "UPPER(A2)", "COUNTIF(A1:B1,\">5\")", "MAX(A1:B1)-MIN(A1:B1)", "SUM(A1:B1)/100"]
for i, f in enumerate(forms): w2s.write(2 + i, 0, xlwt.Formula(f))
f2 = os.path.join(T, "formulas.xls"); w2.save(f2); out2 = tool("dump-xls", f2)
for i, f in enumerate(forms):
    want = "=" + f
    check("formula " + f, "A%d\t%s" % (3 + i, want) in out2, out2)
check("boolean", "A4\tTRUE" in out)
check("long text", ("A5\t" + "x" * 20000) in out)
# our formula encoder must write the same bytes as xlwt does for the same formula
from xlwt import ExcelFormula
same = ["SUM(A1:B1)*2", "IF(A1>1,\"yes\",\"no\")", "A2&\"!\"", "ROUND(A1/3,2)", "AND(A1>1,B1<10)", "AVERAGE(A1,B1)", "-A1+B1^2", "(A1+B1)*3", "UPPER(A2)", "COUNTIF(A1:B1,\">5\")", "MAX(A1:B1)-MIN(A1:B1)", "SUM(A1:B1)/100", "A1", "$A$1+B$2", "SUM(A1)", "ABS(-3)", "50%", "TRUE", "COUNT(A1:A3)", "SUMIF(A1:A3,\">1\",B1:B3)", "CONCATENATE(A1,\"x\")", "MEDIAN(A1:A9)", "NOT(A1=2)", "LEN(A2)", "LOWER(A2)", "OR(A1,B1)", "COUNTA(A1:B2)", "A1<>B1", "2.5*3", "1+2*3-4/5"]
for f in same:
    ref = ExcelFormula.Formula(f).rpn().hex(); r = tool("enc", f).strip()
    check("encoder = xlwt: " + f, r == ref, "ours %s\n xlwt %s" % (r, ref))
# a workbook with formulas written by us: xlrd reads the cached results, we read the formulas back
src = os.path.join(T, "forms.xlsx"); import openpyxl
wb = openpyxl.Workbook(); w = wb.active; w.append([5, 7, "txt"]); w.append(["=SUM(A1:B1)*2", "=IF(A1>1,\"yes\",\"no\")", "=UPPER(C1)&\"!\""]); w.append(["=ROUND(A1/3,2)", "=1/0", "=A1*B1"]); wb.save(src)
dst = os.path.join(T, "forms.xls"); r = subprocess.run(["cargo", "run", "-q", "-p", "omnicel-core", "--example", "xlsx_tool", "--", "convert", src, dst], capture_output=True, text=True); check("convert xlsx -> xls with formulas", r.returncode == 0 and "current values" not in r.stderr, r.stderr)
x = xlrd.open_workbook(dst).sheet_by_index(0)
check("xlrd reads the cached formula results", x.cell_value(1, 0) == 24 and x.cell_value(1, 1) == "yes" and x.cell_value(1, 2) == "TXT!" and x.cell_value(2, 0) == 1.67 and x.cell_value(2, 2) == 35, [[x.cell_value(r, c) for c in range(3)] for r in range(3)])
check("xlrd sees the error value", x.cell_type(2, 1) == xlrd.XL_CELL_ERROR, x.cell_type(2, 1))
back = tool("dump-xls", dst)
check("we read the formulas back", "A2\t=SUM(A1:B1)*2" in back and 'B2\t=IF(A1>1,"yes","no")' in back and 'C2\t=UPPER(C1)&"!"' in back and "B3\t=1/0" in back, back)
print("XLS interop OK")
