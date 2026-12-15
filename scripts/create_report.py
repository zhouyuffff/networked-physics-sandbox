from pathlib import Path
import re
import subprocess
import sys

from docx import Document
from docx.enum.section import WD_SECTION
from docx.enum.style import WD_STYLE_TYPE
from docx.enum.text import WD_ALIGN_PARAGRAPH
from docx.oxml import OxmlElement, parse_xml
from docx.oxml.ns import nsdecls, qn
from docx.shared import Cm, Mm, Pt, RGBColor

ROOT = Path(__file__).resolve().parents[1]
OUTPUT = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "deliverables" / "联网物理沙盒_项目报告.docx"
NAVY = "15304F"
ORANGE = "DE5833"
MUTED = "5B6B7C"
LIGHT = "F3F5F8"
BORDER = "D8DEE6"


def set_run_font(run, size=11.5, bold=None, color=None, mono=False):
    name = "Consolas" if mono else "Times New Roman"
    east = "SimSun"
    run.font.name = name
    run.font.size = Pt(size)
    if bold is not None:
        run.bold = bold
    if color:
        run.font.color.rgb = RGBColor.from_string(color)
    run._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), east)


def add_inline(paragraph, text, size=11.5):
    cursor = 0
    for match in re.finditer(r"(\*\*[^*]+\*\*|`[^`]+`)", text):
        if match.start() > cursor:
            set_run_font(paragraph.add_run(text[cursor:match.start()]), size)
        token = match.group(0)
        if token.startswith("**"):
            set_run_font(paragraph.add_run(token[2:-2]), size, bold=True)
        else:
            set_run_font(paragraph.add_run(token[1:-1]), size, color=ORANGE, mono=True)
        cursor = match.end()
    if cursor < len(text):
        set_run_font(paragraph.add_run(text[cursor:]), size)
    if not paragraph.runs:
        set_run_font(paragraph.add_run(""), size)


def shade_paragraph(paragraph, fill):
    ppr = paragraph._p.get_or_add_pPr()
    shd = OxmlElement("w:shd")
    shd.set(qn("w:val"), "clear")
    shd.set(qn("w:fill"), fill)
    ppr.append(shd)


def add_toc(document, entries):
    for level in (1, 2):
        name = f"TOC {level}"
        if name not in [style.name for style in document.styles]:
            style = document.styles.add_style(name, WD_STYLE_TYPE.PARAGRAPH)
            style.font.name = "Times New Roman"
            style.font.size = Pt(11)
            style._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "SimSun")
    cached = []
    for title, level, page in entries:
        indent = (level - 1) * 360
        cached.append(
            f'<w:p><w:pPr><w:pStyle w:val="TOC{level}"/>'
            f'<w:tabs><w:tab w:val="right" w:leader="dot" w:pos="9000"/></w:tabs>'
            f'<w:ind w:left="{indent}"/></w:pPr><w:r><w:t>{title}</w:t></w:r>'
            f'<w:r><w:tab/></w:r><w:r><w:t>{page}</w:t></w:r></w:p>'
        )
    xml = (
        f'<w:sdt {nsdecls("w")}><w:sdtPr><w:alias w:val="目录"/></w:sdtPr><w:sdtContent>'
        '<w:p><w:r><w:fldChar w:fldCharType="begin" w:dirty="true"/>'
        '<w:instrText xml:space="preserve"> TOC \\o &quot;1-3&quot; \\h \\z \\u </w:instrText>'
        '<w:fldChar w:fldCharType="separate"/></w:r></w:p>'
        + "".join(cached)
        + '<w:p><w:r><w:fldChar w:fldCharType="end"/></w:r></w:p></w:sdtContent></w:sdt>'
    )
    document._body._body.sectPr.addprevious(parse_xml(xml))


def add_page_number(paragraph):
    paragraph.alignment = WD_ALIGN_PARAGRAPH.CENTER
    run = paragraph.add_run()
    set_run_font(run, 9.5, color=MUTED)
    begin = OxmlElement("w:fldChar")
    begin.set(qn("w:fldCharType"), "begin")
    instr = OxmlElement("w:instrText")
    instr.set(qn("xml:space"), "preserve")
    instr.text = " PAGE "
    separate = OxmlElement("w:fldChar")
    separate.set(qn("w:fldCharType"), "separate")
    text = OxmlElement("w:t")
    text.text = "1"
    end = OxmlElement("w:fldChar")
    end.set(qn("w:fldCharType"), "end")
    run._r.extend([begin, instr, separate, text, end])


def add_picture(document, path, width_cm, caption):
    paragraph = document.add_paragraph()
    paragraph.alignment = WD_ALIGN_PARAGRAPH.CENTER
    paragraph.add_run().add_picture(str(path), width=Cm(width_cm))
    caption_p = document.add_paragraph()
    caption_p.alignment = WD_ALIGN_PARAGRAPH.CENTER
    caption_p.paragraph_format.space_after = Pt(10)
    set_run_font(caption_p.add_run(caption), 9.5, color=MUTED)


def add_table(document, rows):
    table = document.add_table(rows=len(rows), cols=len(rows[0]))
    table.style = "Table Grid"
    table.autofit = False
    if len(rows[0]) == 4:
        widths = [Cm(3.0), Cm(2.4), Cm(4.8), Cm(4.8)]
    elif len(rows[0]) == 3:
        widths = [Cm(3.2), Cm(5.2), Cm(6.6)]
    elif len(rows[0]) == 2:
        widths = [Cm(3.0), Cm(12.0)]
    else:
        widths = [Cm(15.0 / len(rows[0]))] * len(rows[0])
    for r, values in enumerate(rows):
        for c, value in enumerate(values):
            cell = table.cell(r, c)
            cell.width = widths[c]
            p = cell.paragraphs[0]
            p.paragraph_format.space_after = Pt(2)
            add_inline(p, value, 9.5)
            if r == 0:
                for run in p.runs:
                    run.bold = True
                tcpr = cell._tc.get_or_add_tcPr()
                shd = OxmlElement("w:shd")
                shd.set(qn("w:val"), "clear")
                shd.set(qn("w:fill"), LIGHT)
                tcpr.append(shd)
    document.add_paragraph().paragraph_format.space_after = Pt(0)


doc = Document()
section = doc.sections[0]
section.page_width = Mm(210)
section.page_height = Mm(297)
section.top_margin = Mm(21)
section.bottom_margin = Mm(21)
section.left_margin = Mm(23)
section.right_margin = Mm(23)
section.different_first_page_header_footer = True

normal = doc.styles["Normal"]
normal.font.name = "Times New Roman"
normal.font.size = Pt(11.5)
normal._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "SimSun")
normal.paragraph_format.line_spacing = 1.35
normal.paragraph_format.space_after = Pt(7)
for level, size in ((1, 16), (2, 13)):
    style = doc.styles[f"Heading {level}"]
    style.font.name = "Times New Roman"
    style.font.size = Pt(size)
    style.font.bold = True
    style.font.color.rgb = RGBColor.from_string(NAVY)
    style._element.get_or_add_rPr().rFonts.set(qn("w:eastAsia"), "Microsoft YaHei")
    style.paragraph_format.space_before = Pt(16 if level == 1 else 12)
    style.paragraph_format.space_after = Pt(8)
    style.paragraph_format.keep_with_next = True

header = section.header.paragraphs[0]
header.alignment = WD_ALIGN_PARAGRAPH.RIGHT
set_run_font(header.add_run("NETWORKED PHYSICS SANDBOX · PROJECT 14"), 9, color=MUTED)
header.paragraph_format.space_after = Pt(3)
ppr = header._p.get_or_add_pPr()
pbdr = OxmlElement("w:pBdr")
bottom = OxmlElement("w:bottom")
bottom.set(qn("w:val"), "single")
bottom.set(qn("w:sz"), "4")
bottom.set(qn("w:color"), BORDER)
pbdr.append(bottom)
ppr.append(pbdr)
add_page_number(section.footer.paragraphs[0])

p = doc.add_paragraph()
p.paragraph_format.space_before = Pt(105)
p.paragraph_format.space_after = Pt(24)
set_run_font(p.add_run("35-380 · COURSE PROJECT"), 12, bold=True, color=ORANGE)
p = doc.add_paragraph()
p.paragraph_format.space_after = Pt(7)
set_run_font(p.add_run("Networked Physics Sandbox"), 30, bold=True, color=NAVY)
p = doc.add_paragraph()
p.paragraph_format.space_after = Pt(34)
set_run_font(p.add_run("联网物理沙盒 · 项目报告"), 20, bold=True, color=NAVY)
ppr = p._p.get_or_add_pPr()
pbdr = OxmlElement("w:pBdr")
bottom = OxmlElement("w:bottom")
bottom.set(qn("w:val"), "single")
bottom.set(qn("w:sz"), "18")
bottom.set(qn("w:color"), ORANGE)
pbdr.append(bottom)
ppr.append(pbdr)
for text in ("Project 14 · Physics Engine / Authoritative Server / Interactive GUI", "实现语言：Rust　　日期：2026-12-15"):
    p = doc.add_paragraph()
    set_run_font(p.add_run(text), 11.5, color=MUTED)
p = doc.add_paragraph()
p.paragraph_format.space_before = Pt(10)
set_run_font(p.add_run("Group 14 · Xie Zhikun · Xiao Kailin · Wang Haokun"), 10, color=MUTED)
p = doc.add_paragraph()
set_run_font(p.add_run("Zhou Yufan · Wang Zihang · Zhu Zhicheng"), 10, color=MUTED)

doc.add_page_break()
p = doc.add_paragraph()
p.style = doc.styles["Heading 1"]
set_run_font(p.add_run("目录"), 18, bold=True, color=NAVY)
p = doc.add_paragraph()
set_run_font(p.add_run("打开文档后可右键目录并选择“更新域”，刷新实际页码。"), 9.5, color=MUTED)
entries = [
    ("摘要", 1, 3), ("1. 需求与调研", 1, 3), ("1.1 老师要求与项目证据对照", 2, 3), ("2. 系统架构", 1, 4),
    ("3. 物理模型与算法", 1, 5), ("3.1 物体模型", 2, 5), ("3.2 数值积分", 2, 5),
    ("3.3 碰撞检测", 2, 5), ("3.4 距离关节", 2, 6), ("3.5 世界边界", 2, 6),
    ("4. 网络协议", 1, 6), ("5. 客户端交互", 1, 7), ("6. 验证方法与数值实验", 1, 8),
    ("7. 项目管理", 1, 9), ("8. 主要困难与解决方案", 1, 10), ("9. 局限与后续工作", 1, 10),
    ("10. 运行与复现", 1, 10),
]
add_toc(doc, entries)
doc.add_page_break()

lines = (ROOT / "docs" / "REPORT.md").read_text(encoding="utf-8").splitlines()
started = False
code_mode = False
i = 0
while i < len(lines):
    line = lines[i].rstrip()
    if line.startswith("## 摘要"):
        started = True
    if not started:
        i += 1
        continue
    if line.startswith("```"):
        code_mode = not code_mode
        i += 1
        continue
    if code_mode:
        if line:
            p = doc.add_paragraph()
            p.paragraph_format.left_indent = Cm(0.4)
            p.paragraph_format.right_indent = Cm(0.4)
            p.paragraph_format.space_after = Pt(0)
            shade_paragraph(p, LIGHT)
            set_run_font(p.add_run(line), 9, mono=True)
        i += 1
        continue
    stripped = line.strip()
    if not stripped:
        i += 1
        continue
    if stripped.startswith("## "):
        title = stripped[3:]
        p = doc.add_paragraph(style="Heading 1")
        add_inline(p, title, 16)
        if title.startswith("2. "):
            add_picture(doc, ROOT / "artifacts" / "gui-demo.png", 15.5, "图 1　实际运行中的客户端：共享物体、距离关节、速度矢量和暂停状态")
        if title.startswith("6. "):
            add_picture(doc, ROOT / "artifacts" / "integrator_comparison.png", 16.0, "图 2　Euler 与 Verlet 的四秒自由落体实验；数据来自本项目 physics-analysis")
        if title.startswith("7. "):
            history = subprocess.check_output(
                ["git", "log", "--oneline", "--max-count=10"], cwd=ROOT, text=True, encoding="utf-8"
            ).splitlines()
            rows = [["提交", "主题"]]
            for entry in history:
                commit, subject = entry.split(" ", 1)
                rows.append([commit, subject])
            add_table(doc, rows)
        i += 1
        continue
    if stripped.startswith("### "):
        p = doc.add_paragraph(style="Heading 2")
        add_inline(p, stripped[4:], 13)
        i += 1
        continue
    if stripped.startswith("|") and i + 1 < len(lines) and re.match(r"^\|[\s:|-]+\|$", lines[i + 1].strip()):
        parse_row = lambda value: [cell.strip() for cell in value.strip()[1:-1].split("|")]
        rows = [parse_row(stripped)]
        i += 2
        while i < len(lines) and lines[i].strip().startswith("|"):
            rows.append(parse_row(lines[i]))
            i += 1
        add_table(doc, rows)
        continue
    if stripped.startswith("- "):
        p = doc.add_paragraph(style="List Bullet")
        add_inline(p, stripped[2:])
        p.paragraph_format.space_after = Pt(4)
        i += 1
        continue
    p = doc.add_paragraph()
    p.alignment = WD_ALIGN_PARAGRAPH.JUSTIFY
    if not re.match(r"^\d+\.\s", stripped):
        p.paragraph_format.first_line_indent = Cm(0.74)
    else:
        p.paragraph_format.left_indent = Cm(0.5)
    add_inline(p, stripped)
    i += 1

settings = doc.settings._element
update = OxmlElement("w:updateFields")
update.set(qn("w:val"), "true")
settings.append(update)
doc.core_properties.title = "Networked Physics Sandbox — 项目报告"
doc.core_properties.subject = "35-380 Project 14"
doc.core_properties.author = "Group 14"
OUTPUT.parent.mkdir(parents=True, exist_ok=True)
doc.save(OUTPUT)
print(OUTPUT)
