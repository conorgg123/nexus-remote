"""Generate incident report PDF from markdown using fpdf2."""
from __future__ import annotations

import re
from pathlib import Path

from fpdf import FPDF

DOCS = Path(__file__).parent
MD_PATH = DOCS / "INCIDENT-VIDEO-CHANNEL-2026-05-28.md"
PDF_PATH = DOCS / "INCIDENT-VIDEO-CHANNEL-2026-05-28.pdf"


class ReportPDF(FPDF):
    def header(self) -> None:
        self.set_font("Helvetica", "I", 8)
        self.set_text_color(100, 100, 100)
        self.cell(0, 8, "Nexus Remote - Incident Report INC-VIDEO-2026-05-28", align="R")
        self.ln(4)

    def footer(self) -> None:
        self.set_y(-12)
        self.set_font("Helvetica", "I", 8)
        self.set_text_color(100, 100, 100)
        self.cell(0, 8, f"Page {self.page_no()}", align="C")


def sanitize(text: str) -> str:
    """Replace common Unicode chars unsupported by core Helvetica."""
    replacements = {
        "\u2014": "-",
        "\u2013": "-",
        "\u2192": "->",
        "\u2190": "<-",
        "\u2026": "...",
        "\u2713": "[x]",
        "\u2717": "[ ]",
        "\u2022": "-",
        "\u201c": '"',
        "\u201d": '"',
        "\u2018": "'",
        "\u2019": "'",
        "\u2194": "<->",
        "\u2500": "-",
        "\u2502": "|",
        "\u251c": "|",
        "\u2514": "`",
        "\u252c": "+",
        "\u2534": "+",
        "\u2550": "=",
        "\u25ba": ">",
        "\u25c4": "<",
        "\u00d7": "x",
    }
    for src, dst in replacements.items():
        text = text.replace(src, dst)
    return text.encode("latin-1", errors="replace").decode("latin-1")


def write_wrapped(pdf: ReportPDF, text: str, size: int = 10, style: str = "") -> None:
    pdf.set_x(pdf.l_margin)
    pdf.set_font("Helvetica", style, size)
    pdf.set_text_color(20, 20, 20)
    safe = sanitize(text)
    import textwrap

    for chunk in textwrap.wrap(safe, width=95) or [""]:
        pdf.set_x(pdf.l_margin)
        pdf.multi_cell(0, 5.5, chunk)


def render_markdown(pdf: ReportPDF, lines: list[str]) -> None:
    in_code = False
    code_buf: list[str] = []
    i = 0
    while i < len(lines):
        line = lines[i].rstrip("\n")
        i += 1

        if line.strip().startswith("```"):
            if not in_code:
                in_code = True
                code_buf = []
            else:
                in_code = False
                pdf.set_fill_color(245, 245, 245)
                pdf.set_font("Courier", "", 7)
                pdf.set_text_color(30, 30, 30)
                import textwrap

                block = sanitize("\n".join(code_buf))
                for code_line in block.split("\n"):
                    for chunk in textwrap.wrap(code_line, width=100) or [""]:
                        pdf.set_x(pdf.l_margin)
                        pdf.multi_cell(0, 3.8, chunk, fill=True)
                pdf.ln(2)
            continue

        if in_code:
            code_buf.append(line)
            continue

        if not line.strip():
            pdf.ln(2)
            continue

        if line.startswith("# "):
            pdf.ln(4)
            pdf.set_font("Helvetica", "B", 18)
            pdf.set_text_color(30, 30, 120)
            pdf.multi_cell(0, 8, sanitize(line[2:].strip()))
            pdf.ln(2)
            continue

        if line.startswith("## "):
            pdf.ln(3)
            pdf.set_font("Helvetica", "B", 14)
            pdf.set_text_color(40, 40, 40)
            pdf.multi_cell(0, 7, sanitize(line[3:].strip()))
            pdf.ln(1)
            continue

        if line.startswith("### "):
            pdf.ln(2)
            pdf.set_font("Helvetica", "B", 11)
            pdf.set_text_color(50, 50, 50)
            pdf.multi_cell(0, 6, sanitize(line[4:].strip()))
            pdf.ln(1)
            continue

        if line.startswith("|") and "|" in line[1:]:
            cells = [c.strip() for c in line.strip("|").split("|")]
            if all(set(c) <= {"-", ":", " "} for c in cells):
                continue
            row = " | ".join(cells)
            write_wrapped(pdf, row, size=9)
            continue

        if line.startswith("- [ ]"):
            write_wrapped(pdf, "  [ ] " + line[5:].strip(), size=10)
            continue

        if line.startswith("- [x]") or line.startswith("- [X]"):
            write_wrapped(pdf, "  [x] " + line[5:].strip(), size=10)
            continue

        if line.startswith("- ") or line.startswith("* "):
            write_wrapped(pdf, "  - " + line[2:].strip(), size=10)
            continue

        m = re.match(r"^(\d+)\.\s+(.*)$", line)
        if m:
            write_wrapped(pdf, f"  {m.group(1)}. {m.group(2)}", size=10)
            continue

        if line.strip() in ("---", "***", "___"):
            pdf.ln(2)
            continue

        if line.startswith("**") and line.endswith("**"):
            write_wrapped(pdf, line.strip("*"), size=10, style="B")
            continue

        write_wrapped(pdf, line, size=10)


def main() -> None:
    text = MD_PATH.read_text(encoding="utf-8")
    lines = text.splitlines()

    pdf = ReportPDF()
    pdf.set_auto_page_break(auto=True, margin=15)
    pdf.set_margins(18, 15, 18)
    pdf.add_page()
    render_markdown(pdf, lines)
    pdf.output(str(PDF_PATH))
    print(f"Wrote {PDF_PATH} ({PDF_PATH.stat().st_size} bytes)")


if __name__ == "__main__":
    main()
