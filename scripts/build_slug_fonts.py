#!/usr/bin/env python3
"""
VectorUX Lengyel/Slug Analytical Quadratic Bezier Font Bank Compiler.

Compiles 100% open-source SIL OFL / Bitstream Vera TrueType outlines into a compact
gzip-compressed binary font bank (`docs/portal/vux/vux-slug-fonts.vuxf`) containing
exact analytical quadratic Bezier control points (P0, P1, P2), glyph bounding boxes,
and advance widths for GPU Lengyel/Slug banded ray-winding evaluation (ADR-06, DIR-01).

Zero raster bitmaps, zero OS font dependencies at runtime.
"""

from __future__ import annotations

import argparse
import gzip
import html
import json
import math
import struct
import sys
from pathlib import Path
from typing import Any

from fontTools.pens.cu2quPen import Cu2QuPen
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.ttLib import TTFont

ROOT = Path(__file__).resolve().parents[1]

# Open-source (SIL OFL 1.1 / Bitstream Vera) font sources on workstation
INTER_DIR = Path(r"C:\Users\onimu\AppData\Local\Programs\Opera GX\141.0.6089.56\resources\fonts")
JB_DIR = Path(r"C:\Users\onimu\AppData\Local\Programs\IntelliJ IDEA Community Edition\jbr\lib\fonts")
MPL_DIR = Path(r"C:\SyndicateZ\hunyuan3d_venv\Lib\site-packages\matplotlib\mpl-data\fonts\ttf")

FONT_RECIPES = [
    {
        "id": 0,
        "name": "sans",
        "primary": INTER_DIR / "Inter-Regular.ttf",
        "fallbacks": [MPL_DIR / "DejaVuSans.ttf", MPL_DIR / "STIXGeneral.ttf"],
    },
    {
        "id": 1,
        "name": "sans-bold",
        "primary": INTER_DIR / "Inter-SemiBold.ttf",
        "fallbacks": [MPL_DIR / "DejaVuSans-Bold.ttf", MPL_DIR / "STIXGeneralBol.ttf", MPL_DIR / "DejaVuSans.ttf"],
    },
    {
        "id": 2,
        "name": "sans-italic",
        "primary": INTER_DIR / "Inter-Italic.ttf",
        "fallbacks": [MPL_DIR / "DejaVuSans-Oblique.ttf", MPL_DIR / "STIXGeneralItalic.ttf", MPL_DIR / "DejaVuSans.ttf"],
    },
    {
        "id": 3,
        "name": "mono",
        "primary": JB_DIR / "FiraCode-Regular.ttf",
        "fallbacks": [MPL_DIR / "DejaVuSansMono.ttf", MPL_DIR / "DejaVuSans.ttf", MPL_DIR / "STIXGeneral.ttf"],
    },
    {
        "id": 4,
        "name": "mono-bold",
        "primary": JB_DIR / "FiraCode-Bold.ttf",
        "fallbacks": [MPL_DIR / "DejaVuSansMono-Bold.ttf", MPL_DIR / "DejaVuSans-Bold.ttf", MPL_DIR / "STIXGeneralBol.ttf"],
    },
    {
        "id": 5,
        "name": "math",
        "primary": MPL_DIR / "STIXGeneralItalic.ttf",
        "fallbacks": [MPL_DIR / "STIXGeneral.ttf", MPL_DIR / "DejaVuSans.ttf"],
    },
    {
        "id": 6,
        "name": "sans-display",
        "primary": INTER_DIR / "Inter-ExtraBold.ttf",
        "fallbacks": [MPL_DIR / "DejaVuSans-Bold.ttf", MPL_DIR / "STIXGeneralBol.ttf", MPL_DIR / "DejaVuSans.ttf"],
    },
]

# Required symbols + math + UI + arrows + Greek + Latin-1 used across all VectorUX portal pages
CORE_EXTRA_CHARS = (
    "¢£¤¥§«¬°±²³µ·¹»¼½¾×÷"
    "ÀÁÂÃÄÅÆÇÈÉÊËÌÍÎÏÑÒÓÔÕÖØÙÚÛÜÝß"
    "àáâãäåæçèéêëìíîïñòóôõöøùúûüýÿōūāēī"
    "ΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩ"
    "αβγδεζηθικλμνξοπρστυφχψωφϵ"
    "–—‖‘’“”•…‹›′″‾⁄"
    "⁰¹²³⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿ"
    "₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎"
    "€ℕℚℝℤℂ⊢⊤⊥∀∃∅∈∉⊂⊃∪∩"
    "٠١٢٣٤٥٦٧٨٩（）"
    "←↑→↓↔↕↖↗↘↙⇐⇑⇒⇓⇔↵"
    "∀∂∃∅∇∈∉∋∏∑−∓∗∘∙√∝∞∠∧∨∩∪∫∬∮∶∼≃≅≈≠≡≤≥≪≫⊂⊃⊆⊇⊕⊗⊥⋅⌈⌉⌊⌋⟨⟩"
    "⌘⚙⌕⚠ℹⓘ■□▪▫▲△▶▸►▼▽◀◂◄◆◇○●◎★☆✓✔✕✗✘☰"
    "─│┌┐└┘├┤┬┴┼═║╔╗╚╝"
    "⠀⠁⠂⠃⠄⠅⠆⠇⠈⠉⠊⠋⠌⠍⠎⠏⠐⠑⠒⠓⠔⠕⠖⠗⠘⠙⠚⠛⠜⠝⠞⠟"
    "⣿"
)


def extract_quad_curves(tt: TTFont, glyph_name: str, upem: float) -> tuple[list[tuple[float, float, float, float, float, float]], tuple[float, float, float, float]]:
    """Extracts exact analytical quadratic Bezier curves (p0x,p0y,p1x,p1y,p2x,p2y) in em units."""
    glyph_set = tt.getGlyphSet()
    if glyph_name not in glyph_set:
        return [], (0.0, 0.0, 0.0, 0.0)

    rec = DecomposingRecordingPen(glyph_set)
    # Convert any cubic splines cleanly to quadratic with <= 0.5 font-unit tolerance
    qpen = Cu2QuPen(rec, max_err=0.5, reverse_direction=False)
    glyph_set[glyph_name].draw(qpen)

    curves: list[tuple[float, float, float, float, float, float]] = []
    cur = (0.0, 0.0)
    start = (0.0, 0.0)
    has_start = False

    def push_line(a: tuple[float, float], b: tuple[float, float]) -> None:
        if abs(a[0] - b[0]) < 1e-6 and abs(a[1] - b[1]) < 1e-6:
            return
        mx = 0.5 * (a[0] + b[0])
        my = 0.5 * (a[1] + b[1])
        curves.append((a[0] / upem, a[1] / upem, mx / upem, my / upem, b[0] / upem, b[1] / upem))

    def push_quad(a: tuple[float, float], c: tuple[float, float], b: tuple[float, float]) -> None:
        if abs(a[0] - b[0]) < 1e-6 and abs(a[1] - b[1]) < 1e-6 and abs(a[0] - c[0]) < 1e-6 and abs(a[1] - c[1]) < 1e-6:
            return
        curves.append((a[0] / upem, a[1] / upem, c[0] / upem, c[1] / upem, b[0] / upem, b[1] / upem))

    for op, pts in rec.value:
        if op == "moveTo":
            cur = pts[0]
            start = cur
            has_start = True
        elif op == "lineTo":
            push_line(cur, pts[0])
            cur = pts[0]
        elif op == "qCurveTo":
            # TrueType qCurveTo can have multiple off-curve points with implied midpoints
            if not pts:
                continue
            if pts[-1] is None:
                # Closed all-off-curve contour
                n = len(pts) - 1
                if n < 2:
                    continue
                off = pts[:-1]
                first_mid = (0.5 * (off[-1][0] + off[0][0]), 0.5 * (off[-1][1] + off[0][1]))
                cur = first_mid
                start = first_mid
                has_start = True
                for i in range(n):
                    c = off[i]
                    nxt = off[(i + 1) % n]
                    end = (0.5 * (c[0] + nxt[0]), 0.5 * (c[1] + nxt[1]))
                    push_quad(cur, c, end)
                    cur = end
            else:
                on_end = pts[-1]
                offs = pts[:-1]
                if not offs:
                    push_line(cur, on_end)
                    cur = on_end
                else:
                    for i, c in enumerate(offs):
                        if i + 1 < len(offs):
                            nxt = offs[i + 1]
                            end = (0.5 * (c[0] + nxt[0]), 0.5 * (c[1] + nxt[1]))
                        else:
                            end = on_end
                        push_quad(cur, c, end)
                        cur = end
        elif op == "curveTo":
            # Should already be decomposed by Cu2QuPen, fallback to midpoint quad
            if len(pts) == 3:
                c = (0.5 * (pts[0][0] + pts[1][0]), 0.5 * (pts[0][1] + pts[1][1]))
                push_quad(cur, c, pts[2])
                cur = pts[2]
        elif op == "closePath":
            if has_start:
                push_line(cur, start)
                cur = start
            has_start = False

    if not curves:
        return [], (0.0, 0.0, 0.0, 0.0)

    min_x = min(min(c[0], c[2], c[4]) for c in curves)
    min_y = min(min(c[1], c[3], c[5]) for c in curves)
    max_x = max(max(c[0], c[2], c[4]) for c in curves)
    max_y = max(max(c[1], c[3], c[5]) for c in curves)
    return curves, (min_x, min_y, max_x, max_y)


def q12_i16(v: float) -> int:
    """Quantizes normalized em coordinate in [-8, +8) into signed 16-bit Q3.12 fixed point (scale=4096)."""
    iv = int(round(v * 4096.0))
    return max(-32767, min(32767, iv))


def collect_portal_codepoints() -> list[int]:
    cps: set[int] = set(range(0x20, 0x7F))
    for ch in CORE_EXTRA_CHARS:
        cps.add(ord(ch))
    # Scan repository portal docs & whitepaper so 100% of characters used in prose/math are covered
    scan_paths = [
        ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md",
        ROOT / "docs" / "portal" / "course" / "module1_body.html",
        ROOT / "docs" / "portal" / "course" / "course.js",
        ROOT / "docs" / "portal" / "splats" / "index.html",
        ROOT / "docs" / "portal" / "lumina" / "index.html",
        ROOT / "scripts" / "build_docs_site.py",
    ]
    for p in scan_paths:
        if p.is_file():
            txt = p.read_text(encoding="utf-8", errors="ignore")
            if p.suffix == ".html":
                txt = html.unescape(txt)
            for ch in txt:
                cp = ord(ch)
                if 0x20 <= cp <= 0x2BFF or (0xE000 <= cp <= 0xFFFF):
                    cps.add(cp)
    return sorted(cps)


def build_font_bank(out_path: Path) -> dict[str, Any]:
    codepoints = collect_portal_codepoints()
    loaded_fonts: dict[Path, tuple[TTFont, dict[int, str], float]] = {}

    def get_font(path: Path) -> tuple[TTFont, dict[int, str], float]:
        if path not in loaded_fonts:
            tt = TTFont(str(path))
            cmap = tt.getBestCmap() or {}
            upem = float(tt["head"].unitsPerEm)
            loaded_fonts[path] = (tt, cmap, upem)
        return loaded_fonts[path]

    # Binary container: VUXF v1
    # Header: magic "VUXF" (4B), version u16 (1), font_count u16, total_glyphs u32, total_curves u32
    # Followed by font table, glyph table, and quantized int16 Q3.12 curve table (6 * i16 = 12 B / curve).
    font_meta_records: list[dict[str, Any]] = []
    glyph_records: list[tuple[int, int, int, int, int, int, int, int]] = []
    # (cp, advance_q12, minx_q12, miny_q12, maxx_q12, maxy_q12, curve_start, curve_count)
    all_curves_i16: list[int] = []
    curve_dedup: dict[tuple[int, ...], int] = {}

    stats_per_font: list[dict[str, Any]] = []
    missing_cps: set[int] = set()

    for recipe in FONT_RECIPES:
        primary_path = recipe["primary"]
        if not primary_path.is_file():
            raise FileNotFoundError(f"Missing open-source font: {primary_path}")
        tt0, _, upem0 = get_font(primary_path)
        hhea = tt0["hhea"]
        asc = float(hhea.ascent) / upem0
        desc = float(hhea.descent) / upem0
        line_gap = float(hhea.lineGap) / upem0

        chain = [primary_path] + [p for p in recipe["fallbacks"] if p.is_file()]
        glyph_start = len(glyph_records)
        font_curves = 0

        for cp in codepoints:
            chosen = None
            for fpath in chain:
                tt, cmap, upem = get_font(fpath)
                gname = cmap.get(cp)
                if gname is not None:
                    chosen = (tt, gname, upem)
                    break
            if chosen is None:
                missing_cps.add(cp)
                continue

            tt, gname, upem = chosen
            hmtx = tt["hmtx"].metrics.get(gname, (int(upem * 0.5), 0))
            adv_em = float(hmtx[0]) / upem
            curves, bbox = extract_quad_curves(tt, gname, upem)

            q_flat: list[int] = []
            for c in curves:
                q_flat.extend([
                    q12_i16(c[0]), q12_i16(c[1]),
                    q12_i16(c[2]), q12_i16(c[3]),
                    q12_i16(c[4]), q12_i16(c[5]),
                ])
            key = tuple(q_flat)
            if key in curve_dedup:
                c_start = curve_dedup[key]
            else:
                c_start = len(all_curves_i16) // 6
                all_curves_i16.extend(q_flat)
                curve_dedup[key] = c_start
            font_curves += len(curves)

            glyph_records.append((
                cp,
                q12_i16(adv_em),
                q12_i16(bbox[0]),
                q12_i16(bbox[1]),
                q12_i16(bbox[2]),
                q12_i16(bbox[3]),
                c_start,
                len(curves),
            ))

        glyph_count = len(glyph_records) - glyph_start
        font_meta_records.append({
            "id": recipe["id"],
            "name": recipe["name"],
            "asc": asc,
            "desc": desc,
            "line_gap": line_gap,
            "glyph_start": glyph_start,
            "glyph_count": glyph_count,
        })
        stats_per_font.append({
            "name": recipe["name"],
            "primary": primary_path.name,
            "glyphs": glyph_count,
            "curves": font_curves,
        })

    # Serialize deterministic VUXF v1 little-endian binary payload
    buf = bytearray()
    total_glyphs = len(glyph_records)
    total_curves = len(all_curves_i16) // 6
    buf.extend(struct.pack("<4sHHII", b"VUXF", 1, len(font_meta_records), total_glyphs, total_curves))

    # Font table: 24 bytes per font (id u16, pad u16, asc f32, desc f32, line_gap f32, glyph_start u32, glyph_count u32)
    for fm in font_meta_records:
        buf.extend(struct.pack(
            "<HHfffII",
            fm["id"],
            0,
            fm["asc"],
            fm["desc"],
            fm["line_gap"],
            fm["glyph_start"],
            fm["glyph_count"],
        ))

    # Glyph table: 20 bytes per glyph (cp u32, adv i16, minx i16, miny i16, maxx i16, maxy i16, curve_start u32, curve_count u16)
    for gr in glyph_records:
        cp, adv, x0, y0, x1, y1, cs, cc = gr
        buf.extend(struct.pack("<IhhhhhIH", cp, adv, x0, y0, x1, y1, cs, min(65535, cc)))

    # Curve table: 12 bytes per curve (6 x i16 Q3.12)
    buf.extend(struct.pack(f"<{len(all_curves_i16)}h", *all_curves_i16))

    raw_bytes = bytes(buf)
    gz_bytes = gzip.compress(raw_bytes, compresslevel=9, mtime=0)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(gz_bytes)

    return {
        "out": str(out_path),
        "raw_bytes": len(raw_bytes),
        "gzip_bytes": len(gz_bytes),
        "codepoints_requested": len(codepoints),
        "missing_codepoints": len(missing_cps),
        "total_glyphs": total_glyphs,
        "total_curves": total_curves,
        "fonts": stats_per_font,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Build VectorUX Lengyel/Slug quadratic Bezier font bank.")
    ap.add_argument(
        "--out",
        type=Path,
        default=ROOT / "docs" / "portal" / "vux" / "vux-slug-fonts.vuxf",
        help="Output gzip-compressed VUXF binary path",
    )
    args = ap.parse_args()
    summary = build_font_bank(args.out.resolve())
    print(json.dumps(summary, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
