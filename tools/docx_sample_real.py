from docx import Document
from docx.shared import Pt, RGBColor, Mm
from docx.enum.section import WD_ORIENT
from docx.oxml.ns import qn
from docx.oxml import OxmlElement
d = Document()
d.add_heading("Annual Report", 0); d.add_heading("1. Overview", 1)
p = d.add_paragraph("Plain text with "); r = p.add_run("bold"); r.bold = True; p.add_run(", "); r = p.add_run("italic"); r.italic = True; p.add_run(" and "); r = p.add_run("red 14pt"); r.font.size = Pt(14); r.font.color.rgb = RGBColor(0xC0, 0, 0)
d.add_paragraph("First bullet", style="List Bullet"); d.add_paragraph("Second bullet", style="List Bullet"); d.add_paragraph("Numbered one", style="List Number")
t = d.add_table(rows=2, cols=3); t.style = "Table Grid"
for i, v in enumerate(["Name", "Qty", "Price"]): t.cell(0, i).text = v
for i, v in enumerate(["Pen", "2", "1.50"]): t.cell(1, i).text = v
d.add_paragraph("한글 문단과 English mixed 텍스트.")
# hyperlink
p = d.add_paragraph("Visit "); part = d.part; rid = part.relate_to("https://example.org/page", "http://schemas.openxmlformats.org/officeDocument/2006/relationships/hyperlink", is_external=True)
h = OxmlElement("w:hyperlink"); h.set(qn("r:id"), rid); rr = OxmlElement("w:r"); tt = OxmlElement("w:t"); tt.text = "the site"; rr.append(tt); h.append(rr); p._p.append(h)
s = d.sections[0]; s.orientation = WD_ORIENT.LANDSCAPE; s.page_width, s.page_height = Mm(297), Mm(210); s.left_margin = Mm(20)
s.header.paragraphs[0].text = "Company Confidential"; s.footer.paragraphs[0].text = "Footer line"
d.save("/tmp/real.docx")
