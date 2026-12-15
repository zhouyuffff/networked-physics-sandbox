from pathlib import Path
import re
import sys

from docx import Document
from docx.enum.style import WD_STYLE_TYPE
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement, parse_xml
from docx.oxml.ns import nsdecls, qn
from docx.shared import Cm, Mm, Pt, RGBColor

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "deliverables" / "联网物理沙盒_英文答辩讲稿.docx"
NAVY, ORANGE, MUTED, LIGHT = "15304F", "B84A2F", "5B6B7C", "F3F1EA"


def style_run(run, size=11, bold=False, color=None, mono=False):
    run.font.name = "Consolas" if mono else "Times New Roman"
    run.font.size = Pt(size)
    run.bold = bold
    if color:
        run.font.color.rgb = RGBColor.from_string(color)
    run._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "SimSun")


def inline(paragraph, text, size=11):
    cursor = 0
    for match in re.finditer(r"(\*\*[^*]+\*\*|`[^`]+`)", text):
        if match.start() > cursor:
            style_run(paragraph.add_run(text[cursor:match.start()]), size)
        token = match.group(0)
        if token.startswith("**"):
            style_run(paragraph.add_run(token[2:-2]), size, bold=True)
        else:
            style_run(paragraph.add_run(token[1:-1]), size, color=ORANGE, mono=True)
        cursor = match.end()
    if cursor < len(text):
        style_run(paragraph.add_run(text[cursor:]), size)
    if not paragraph.runs:
        style_run(paragraph.add_run(""), size)


def page_number(paragraph):
    paragraph.alignment = WD_ALIGN_PARAGRAPH.CENTER
    run = paragraph.add_run()
    style_run(run, 9, color=MUTED)
    begin = OxmlElement("w:fldChar"); begin.set(qn("w:fldCharType"), "begin")
    instr = OxmlElement("w:instrText"); instr.set(qn("xml:space"), "preserve"); instr.text = " PAGE "
    separate = OxmlElement("w:fldChar"); separate.set(qn("w:fldCharType"), "separate")
    text = OxmlElement("w:t"); text.text = "1"
    end = OxmlElement("w:fldChar"); end.set(qn("w:fldCharType"), "end")
    run._r.extend([begin, instr, separate, text, end])


def add_toc(doc):
    entries = [
        ("一、上台前检查", 3), ("二、时间分配", 3), ("三、逐页英文讲稿", 3),
        ("四、常见提问与英文回答", 6), ("五、现场故障处理", 7), ("六、表达要求", 8),
    ]
    cached = "".join(
        f'<w:p><w:pPr><w:pStyle w:val="TOC1"/><w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9000"/></w:tabs></w:pPr><w:r><w:t>{title}</w:t></w:r><w:r><w:tab/></w:r><w:r><w:t>{page}</w:t></w:r></w:p>'
        for title, page in entries
    )
    xml = (
        f'<w:sdt {nsdecls("w")}><w:sdtPr><w:alias w:val="Contents"/></w:sdtPr><w:sdtContent>'
        '<w:p><w:r><w:fldChar w:fldCharType="begin" w:dirty="true"/><w:instrText xml:space="preserve"> TOC \\o &quot;1-2&quot; \\h \\z \\u </w:instrText><w:fldChar w:fldCharType="separate"/></w:r></w:p>'
        + cached + '<w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:sdtContent></w:sdt>'
    )
    doc._body._body.sectPr.addprevious(parse_xml(xml))


def add_table(doc, rows):
    table = doc.add_table(rows=len(rows), cols=len(rows[0]))
    table.style = "Table Grid"
    table.autofit = False
    widths = [Cm(5.0), Cm(3.0), Cm(7.0)] if len(rows[0]) == 3 else [Cm(15 / len(rows[0]))] * len(rows[0])
    for r, values in enumerate(rows):
        for c, value in enumerate(values):
            cell = table.cell(r, c)
            cell.width = widths[c]
            p = cell.paragraphs[0]
            inline(p, value, 9.5)
            if r == 0:
                for run in p.runs:
                    run.bold = True
                shd = OxmlElement("w:shd"); shd.set(qn("w:val"), "clear"); shd.set(qn("w:fill"), LIGHT)
                cell._tc.get_or_add_tcPr().append(shd)
    doc.add_paragraph().paragraph_format.space_after = Pt(0)


doc = Document()
section = doc.sections[0]
section.page_width, section.page_height = Mm(210), Mm(297)
section.top_margin = section.bottom_margin = Mm(21)
section.left_margin = section.right_margin = Mm(23)
section.different_first_page_header_footer = True
normal = doc.styles["Normal"]
normal.font.name = "Times New Roman"
normal.font.size = Pt(11)
normal._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "SimSun")
normal.paragraph_format.line_spacing = 1.25
normal.paragraph_format.space_after = Pt(6)
for level, size in ((1, 17), (2, 13)):
    style = doc.styles[f"Heading {level}"]
    style.font.name = "Times New Roman"
    style.font.size = Pt(size)
    style.font.bold = True
    style.font.color.rgb = RGBColor.from_string(NAVY)
    style._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "Microsoft YaHei")
    style.paragraph_format.space_before = Pt(14)
    style.paragraph_format.space_after = Pt(7)
    style.paragraph_format.keep_with_next = True
if "TOC 1" not in [style.name for style in doc.styles]:
    toc_style = doc.styles.add_style("TOC 1", WD_STYLE_TYPE.PARAGRAPH)
    toc_style.font.name = "Times New Roman"
    toc_style.font.size = Pt(11)
    toc_style._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "SimSun")

header = section.header.paragraphs[0]
header.alignment = WD_ALIGN_PARAGRAPH.RIGHT
style_run(header.add_run("NETWORKED PHYSICS SANDBOX · DEFENSE SCRIPT"), 9, color=MUTED)
page_number(section.footer.paragraphs[0])

p = doc.add_paragraph(); p.paragraph_format.space_before = Pt(120)
style_run(p.add_run("35-380 · PROJECT 14"), 12, bold=True, color=ORANGE)
p = doc.add_paragraph(); p.paragraph_format.space_after = Pt(8)
style_run(p.add_run("Networked Physics Sandbox"), 29, bold=True, color=NAVY)
p = doc.add_paragraph(); p.paragraph_format.space_after = Pt(28)
style_run(p.add_run("English Defense Script\n& Demo Runbook"), 21, bold=True, color=NAVY)
for text in ("逐页英文讲稿 · 时间控制 · 联机演示 · 问答预案 · 故障恢复", "Group 14 · 2026-12-15", "7–8 minutes · 11 slides · 24 passing tests"):
    p = doc.add_paragraph(); style_run(p.add_run(text), 11, color=MUTED)
doc.add_page_break()
p = doc.add_paragraph(style="Heading 1"); style_run(p.add_run("Contents · 使用导航"), 17, bold=True, color=NAVY)
p = doc.add_paragraph(); style_run(p.add_run("页码可在 Word/WPS 中通过“更新域”刷新。"), 9.5, color=MUTED)
add_toc(doc)
doc.add_page_break()

lines = (ROOT / "docs" / "DEFENSE_SCRIPT.md").read_text(encoding="utf-8").splitlines()
started = False
i = 0
while i < len(lines):
    line = lines[i].strip()
    if line.startswith("## 一、"):
        started = True
    if not started:
        i += 1
        continue
    if not line:
        i += 1
        continue
    if line.startswith("## "):
        p = doc.add_paragraph(style="Heading 1"); inline(p, line[3:], 17)
        i += 1
        continue
    if line.startswith("### "):
        p = doc.add_paragraph(style="Heading 2"); inline(p, line[4:], 13)
        i += 1
        continue
    if line.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|$", lines[i + 1].strip()):
        parse = lambda value: [cell.strip() for cell in value.strip()[1:-1].split("|")]
        rows = [parse(line)]
        i += 2
        while i < len(lines) and lines[i].strip().startswith("|"):
            rows.append(parse(lines[i])); i += 1
        add_table(doc, rows)
        continue
    if re.match(r"^\d+\.\s", line):
        p = doc.add_paragraph(); p.paragraph_format.left_indent = Cm(0.35); inline(p, line)
        i += 1
        continue
    if line.startswith("- "):
        p = doc.add_paragraph(style="List Bullet"); inline(p, line[2:])
        i += 1
        continue
    if line.startswith(">"):
        text = line.lstrip("> ")
        p = doc.add_paragraph()
        p.paragraph_format.left_indent = Cm(0.65)
        p.paragraph_format.right_indent = Cm(0.35)
        p.paragraph_format.space_before = Pt(4)
        p.paragraph_format.space_after = Pt(10)
        p.paragraph_format.line_spacing = 1.25
        ppr = p._p.get_or_add_pPr()
        shd = OxmlElement("w:shd"); shd.set(qn("w:val"), "clear"); shd.set(qn("w:fill"), LIGHT); ppr.append(shd)
        pbdr = OxmlElement("w:pBdr"); left = OxmlElement("w:left")
        left.set(qn("w:val"), "single"); left.set(qn("w:sz"), "16"); left.set(qn("w:color"), ORANGE)
        pbdr.append(left); ppr.append(pbdr)
        inline(p, text, 11.5)
        i += 1
        continue
    p = doc.add_paragraph(); inline(p, line)
    i += 1

settings = doc.settings._element
update = OxmlElement("w:updateFields"); update.set(qn("w:val"), "true"); settings.append(update)
doc.core_properties.title = "Networked Physics Sandbox — English Defense Script"
doc.core_properties.author = "Group 14"
OUTPUT.parent.mkdir(parents=True, exist_ok=True)
doc.save(OUTPUT)
print(OUTPUT)
