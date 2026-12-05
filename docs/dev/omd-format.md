<p align="right"><img src="../../assets/logo/OmniOfficeWord.png" alt="OmniOffice" width="120"></p>

# Native formats

All three are ZIP containers with stored (uncompressed) entries: `mimetype`, `manifest.json`, one content file.

| Format | mimetype | content file |
|---|---|---|
| OMD v3 | `application/vnd.omnioffice.omd+zip` | `content.md`: Markdown-compatible, `{c}`/`{r}`/`{j}` alignment prefixes, `{s150}` line spacing in percent, `[text](url)` hyperlinks (`%`, space and `)` in the address are written as `%25`, `%20`, `%29`), `<span t=-3>` character spacing in half points, leading `<!-- page: 210x297 25 -->` (width x height mm, margin mm) and `<!-- header: ... -->` / `<!-- footer: ... -->` lines (`{page}` = page number), `%` title, `<u>` underline, `~~strike~~`, `<span s=14 c=C00000>` size/colour, pipe tables, `![alt](media/img1.png)` pictures stored as `media/*` entries |
| OMC v2 | `application/vnd.omnioffice.omc+zip` | `sheet.csv` (RFC 4180, `=` starts a formula), `formats.csv` (`row,col,bold,align,numfmt,fill,color`), `charts.csv` (`kind,r1,c1,r2,c2,atRow,atCol,title`) |
| OMS v3 | `application/vnd.omnioffice.oms+zip` | `deck.md`: slides separated by `---`; `# title`, `- bullet`, `> speaker note`; directives `<!-- theme: ocean -->`, `<!-- layout: title -->`, `<!-- transition: fade -->`, `<!-- shape: kind x y w h [#RRGGBB] text -->` (fractions of the slide; kind may be `image` with a `media/*` entry), `<!-- slide-numbers: on -->`. Older files load unchanged |

Readers ignore unknown entries.

## Additions in 202649a
Span attributes: `v=1` superscript, `v=2` subscript, `h=RRGGBB` highlight, `f=Font%20Name` font family. Paragraph prefixes: `{b12}` space before
(points), `{a6}` space after, `{pb}` page break before. Directives `<!-- title: ... -->`, `author`, `subject`, `keywords` store the document properties.
Readers of older builds ignore what they do not know.
