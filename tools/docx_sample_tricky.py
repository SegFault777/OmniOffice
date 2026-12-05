from docx import Document
from docx.oxml import parse_xml
from docx.oxml.ns import nsdecls
d = Document()
W = nsdecls("w")
def para(inner): d.element.body.insert(len(d.element.body) - 1, parse_xml(f'<w:p {W}>{inner}</w:p>'))
para('<w:r><w:t>Before </w:t></w:r><w:ins w:id="1" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:t>inserted</w:t></w:r></w:ins><w:del w:id="2" w:author="a" w:date="2026-01-01T00:00:00Z"><w:r><w:delText> deleted</w:delText></w:r></w:del><w:r><w:t xml:space="preserve"> after</w:t></w:r>')
para('<w:sdt><w:sdtPr><w:alias w:val="c"/></w:sdtPr><w:sdtContent><w:r><w:t>Content control text</w:t></w:r></w:sdtContent></w:sdt>')
para('<w:r><w:t>Line one</w:t></w:r><w:r><w:br/></w:r><w:r><w:t>Line two</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>tabbed</w:t></w:r><w:r><w:noBreakHyphen/></w:r><w:r><w:t>x</w:t></w:r>')
para('<w:bookmarkStart w:id="3" w:name="bm"/><w:r><w:t>Bookmarked</w:t></w:r><w:bookmarkEnd w:id="3"/><w:fldSimple w:instr=" PAGE "><w:r><w:t>7</w:t></w:r></w:fldSimple>')
para('<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> HYPERLINK "https://example.org" </w:instrText></w:r><w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>field link text</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>')
para('<w:hyperlink w:anchor="bm"><w:r><w:t>internal link</w:t></w:r></w:hyperlink>')
para('<w:r><w:pict><v:shape xmlns:v="urn:schemas-microsoft-com:vml"><v:textbox><w:txbxContent><w:p><w:r><w:t>Text box text</w:t></w:r></w:p></w:txbxContent></v:textbox></v:shape></w:pict></w:r>')
t = d.add_table(rows=2, cols=2)
t.cell(0, 0).text = "A1"; t.cell(0, 1).text = "B1"; t.cell(1, 0).text = "A2"; t.cell(1, 1).text = "B2"
t.cell(0, 0).merge(t.cell(1, 0))
inner = t.cell(0, 1).add_table(rows=1, cols=2); inner.cell(0, 0).text = "n1"; inner.cell(0, 1).text = "n2"
para('<w:r><w:t>Last paragraph</w:t></w:r>')
d.save("/tmp/tricky.docx")
