#!/usr/bin/env python3
"""
VectorUXFramework v0.1.0 — Deterministic GitHub Pages Documentation Portal Builder.

Pure Python 3.12 stdlib (zero external pip dependencies).
Builds `_site/` containing:
  - /               : 5-World Three.js 3D + Custom GLSL Shaders + Ease-In-Out Portal
  - /guide/         : Progressive Anywhere-Runtime Guide (All Audiences -> Embedded/Bare-Metal)
  - /examples/      : Live WASM32 Playgrounds + 16 Verified Multi-Runtime Hardware Captures
  - /architecture/  : 5 Validated Repo-Backed Archify Showcase Blueprints
  - /reference/     : Auto-Extracted Javadoc-Style 10-Crate, CLI, DSL & WASM32 ABI Reference
  - /api/           : Full cargo rustdoc HTML documentation for all 8 workspace crates
  - /whitepaper/    : Full Scientific Whitepaper (KaTeX Math + SVG Figures + IEEEtran PDF + Lean 4 + Sealed Ledger)
  - /studio/        : Untouched DIR-05 Zero-HTML/CSS WebGL2 Pure-Vector Studio
  - /ide/           : Untouched DIR-05 Pure-Vector Live VUX-DSL IDE
  - /diagrams/      : Finalized standalone Archify interactive blueprints
  - /proofs/        : Cryptographic proof ledger & ADR receipts
"""

from __future__ import annotations

import argparse
import html
import json
import re
import shutil
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
PORTAL_DIR = ROOT / "docs" / "portal"
VERSION = "0.1.0"
REPO_URL = "https://github.com/Shadow-Software-Platform/vectorux-framework"
PAGES_URL = "https://shadow-software-platform.github.io/vectorux-framework/"

CRATE_SPECS = [
    ("vux-math", "vux_math", "Tier-0 Kernel", "no_std · 0 unsafe", "Q16.16/Q2.30 fixed-point, pure-Rust det_f64, SDFs, RK4, kinematics, OKLCH, SHA-256"),
    ("vux-font", "vux_font", "Tier-0 Kernel", "no_std · 0 unsafe", "486-glyph Dual-Mode analytical vector font (6,088 B Mode 1 ROM + Mode 2 Beziers, BiDi)"),
    ("vux-bsp", "vux_bsp", "Tier-0 Kernel", "no_std · 0 unsafe", "Two-Tier N-D VUXB BFOS rate-distortion codec, Stiefel Pade(13) projector, 0 B Render BSP"),
    ("vux-html", "vux_html", "Tier-0 Kernel", "no_std · 0 unsafe", "Complete 199-spec zero-raster WHATWG HTML + SVG 2.0 + MathML Core compiler & 87 HCI patterns"),
    ("vux-render", "vux_render", "Tier-0 Kernel", "no_std · 0 unsafe", "7 Zero-Z backends (WebGL2 SDF, RGB, 1-Bit Mono, Braille TTY, SVG, HPGL-2, Canvas2D), Screen SoR"),
    ("vux-dsl", "vux_dsl", "Tier-0 Kernel", "no_std · 0 unsafe", "Zero-unsafe VUX-DSL lexer, parser, compiler, bounded bytecode VM, NavFSM, IntelliSense & IDE"),
    ("vux-cli", "vux", "Host Binary", "std · 0 unsafe", "Unified vux CLI with 12 subcommands, LSP 3.17 server, ELF32 auditor & cryptographic whitepaper verifier"),
    ("vux-desktop", "vux_desktop", "Host Runtime", "std · 0 unsafe", "Native desktop & Linux /dev/fb0 pure-vector OS compositor with 8 built-in apps"),
    ("vux-wasm-shim", None, "Cross-ISA Shim", "wasm32 · 0 imports", "Zero-import wasm32-unknown-unknown runtime backing Pure-Vector Studio & Live DSL IDE"),
    ("vux-thumb-harness", None, "Cross-ISA Shim", "thumbv6m · 25.8 KB", "Bare-metal ARM Cortex-M0+ Class 1A verification harness (0 __aeabi_d*, 1,040 B SRAM)"),
]

ARCHIFY_DIAGRAMS = [
    ("arch", "01 · System Architecture", "diagrams/anywhere-runtime-architecture.html", "All 10 crates & 4 Anywhere Runtime execution classes with repo-pinned source citations and zero-unsafe boundaries.", "crates/vux-math/src/lib.rs · crates/vux-render/src/backend.rs · crates/vux-wasm-shim/src/lib.rs"),
    ("dataflow", "02 · Render Dataflow", "diagrams/render-pipeline-dataflow.html", "End-to-end pure-vector dataflow from HTML 199 & VUX-DSL through SceneIR, vux-font, Exact N-D BSP, VUXB codec, and Dual Arithmetic into 6 backends.", "crates/vux-html/src/scene_ir.rs · crates/vux-bsp/src/render_bsp.rs · crates/vux-render/src/webgl2_sdf.rs"),
    ("workflow", "03 · VUX-DSL Workflow", "diagrams/vux-dsl-compile-workflow.html", "Deterministic lexing, static scope resolution, fuel-bounded bytecode VM execution, cross-ISA SHA-256 parity, and live IDE/LSP diagnostics.", "crates/vux-dsl/src/compiler.rs · crates/vux-dsl/src/vm.rs · crates/vux-cli/src/dsl_lsp.rs"),
    ("sequence", "04 · Frame Sequence", "diagrams/runtime-frame-sequence.html", "Complete DIR-05 120 FPS pure-vector frame call chain across single <canvas>, 0-import WASM32 shim, DSL runtime, Render-BSP, and WebGL2 SDF.", "studio/index.html · crates/vux-wasm-shim/src/lib.rs · crates/vux-render/src/webgl2_sdf.rs"),
    ("lifecycle", "05 · Verification Lifecycle", "diagrams/document-release-lifecycle.html", "Cryptographic verification and release pipeline from BMAD Specs & Lean 4 through Rust CI, Cross-ISA Parity, Sealed SHA-256 Ledger, and Release v0.1.0.", "formal/lean/SVGUIFormal/Geometry.lean · proofs/ledger_manifest.json · .github/workflows/release.yml"),
]

# Source screenshots staged into _site/assets/screenshots/
SCREENSHOT_MANIFEST = [
    ("atari_splash_solid.png", "docs/portal/assets/screenshots/atari_splash_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — ROBCO UOS Splash (Solid Vector)", "Live Hatari 2.6.1 capture on 8 MHz Motorola 68000 (512 KiB ST-RAM). 0 bitmap fonts, 100% runtime vux-font synthesis."),
    ("atari_splash_wire.png", "docs/portal/assets/screenshots/atari_splash_wire.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Global F6 Vector Wireframe", "Live global F6 Wireframe mode exposing exact stroke geometry on 1985 16-bit hardware with zero FPU."),
    ("atari_uos_cli_solid.png", "docs/portal/assets/screenshots/atari_uos_cli_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Pure-Vector ROBCO UOS Shell", "Interactive terminal shell running in 138,632 B KERNEL.SYS with 182,604 B free TPA."),
    ("atari_bsp3d_solid.png", "docs/portal/assets/screenshots/atari_bsp3d_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — F7 3D BSP Projection (Solid)", "0-byte Z-buffer exact painter's-order 3D geometry running live on an 8 MHz 68000."),
    ("atari_bsp3d_wire.png", "docs/portal/assets/screenshots/atari_bsp3d_wire.png", "atari", "Class 1A · MC68000", "Atari 520STfm — F7 3D BSP Wireframe Mode", "Pure-integer Q16.16/Q2.30 3D wireframe edges projected into 32 KB Atari ST VRAM."),
    ("atari_sm124_mono.png", "docs/portal/assets/screenshots/atari_sm124_mono.png", "atari", "Class 1A · 1-Bit Mono", "Atari SM124 Monochrome (640x400 1-Bit)", "Automatic 1-bit monochrome vector fallback on Atari SM124 high-res CRT."),
    ("ue5_05_sim_flipper_zero.png", "proofs/ue_editor/live_captures/ue5_05_sim_flipper_zero.png", "embedded", "Class 1A · ARMv6-M", "Flipper Zero 128x64 1-Bit LCD Hardware Sim", "Bare-metal ARM Cortex-M0+ profile: 25,891 B Flash, 1,040 B SRAM, 0 soft-float symbols."),
    ("eink_slate_sim.png", "proofs/ue_editor/hardware_matrix/eink-slate/sim_frame.png", "embedded", "Class 1A · E-Ink", "Bistable E-Ink Slate (0 Hz Hold)", "Deterministic 4x4 Bayer dithered pure-vector rendering for zero-power bistable e-paper."),
    ("braille_tty_sim.png", "proofs/ue_editor/hardware_matrix/braille-tty/sim_frame.png", "embedded", "Class 0 · Braille TTY", "Unicode Braille Terminal (U+2800..U+28FF)", "Class 0 VT100/Kitty terminal renderer fitting inside <= 8,192 B UTF-8 frames."),
    ("hpgl_plotter_sim.png", "proofs/ue_editor/hardware_matrix/hpgl-plotter/sim_frame.png", "embedded", "Class 2 · HP-GL/2", "HP-GL/2 Vector Pen Plotter (1016 DPI)", "Front-to-back hidden-line clipped continuous stroke output for physical pen plotters."),
    ("studio_01_solid.png", "proofs/renders/studio_01_solid.png", "web", "Class 3 · WASM32 WebGL2", "Pure-Vector 3D Studio — Solid Analytical SDF", "Zero HTML/CSS DOM UI, 0 WASM host imports, 0-bit WebGL2 depth buffer (DIR-05)."),
    ("studio_02_occluded_wire.png", "proofs/renders/studio_02_occluded_wire.png", "web", "Class 3 · WASM32 WebGL2", "Pure-Vector 3D Studio — Occluded BSP Wireframe", "Exact Render-BSP hidden-line occlusion wireframe with 0 depth fighting."),
    ("studio_05_stiefel16d_solid.png", "proofs/renders/studio_05_stiefel16d_solid.png", "web", "Class 3 · N-D Stiefel", "16-D Stiefel Manifold Live Geodesic Projection", "Higham Pade(13) geodesic rotation slicing 16-dimensional VUXB data into 3D."),
    ("ide_01_mission_dashboard.png", "proofs/dsl/ide_01_mission_dashboard.png", "web", "VUX-DSL · Live IDE", "Pure-Vector VUX-DSL Live IDE (/ide/)", "Zero-DOM WebGL2 code editor, syntax diagnostics, and live preview."),
    ("ide_02_autocomplete_and_docs.png", "proofs/dsl/ide_02_autocomplete_and_docs.png", "web", "VUX-DSL · IntelliSense", "VUX-DSL IDE — Autocomplete & Hover Docs", "Real-time symbol completion and signature help powered by crates/vux-dsl."),
    ("vbox_v2_multitask.png", "proofs/distro/vbox_v2_multitask.png", "linux", "Class 1B · Linux /dev/fb0", "VectorUX OS 2.1 — Bare-Metal Linux Desktop", "0 Xorg, 0 Wayland, 0 GTK/Qt, 0 FreeType: 8 pure-vector desktop apps at 13.5 MB RSS."),
    ("vbox_v2_wireframe.png", "proofs/distro/vbox_v2_wireframe.png", "linux", "Class 1B · Linux /dev/fb0", "VectorUX OS 2.1 — Global F2 Desktop X-Ray", "Every OS window, glyph, and scroll surface exposed as analytical curves in /dev/fb0."),
    ("ue5_02_3d_spatial_artcraft.png", "proofs/ue_editor/live_captures/ue5_02_3d_spatial_artcraft.png", "ue5", "Class 3 · Unreal 5.8", "Unreal Engine 5.8 — 3D Spatial Canvas", "Precision Drafting Atelier uniting VectorUX pure-vector panels with UE 5.8 3D worlds."),
    ("ue5_03_curved_xr_hologram.png", "proofs/ue_editor/live_captures/ue5_03_curved_xr_hologram.png", "ue5", "Class 3 · Spatial XR", "Unreal Engine 5.8 — Curved XR Hologram", "Curved cylindrical XR surface evaluated analytically with zero raster texture blurring."),
    ("ue5_04_wireframe_xray.png", "proofs/ue_editor/live_captures/ue5_04_wireframe_xray.png", "ue5", "Class 3 · Unreal 5.8", "Unreal Engine 5.8 — Spatial Wireframe X-Ray", "Deterministic BSP wireframe X-Ray inside Unreal Engine 5.8."),
]

CLI_COMMANDS = [
    ("compile-html", "vux compile-html <input.html> [--out scene.vuxb]", "Compile any WHATWG HTML + SVG + MathML document into canonical pure-vector SceneIR / VUXB."),
    ("render", "vux render showcase --backend <all|rgb|mono|braille|svg|hpgl|webgl2>", "Render deterministic scenes across all 7 zero-Z display backends with SHA-256 receipts."),
    ("bsp", "vux bsp <build|query|compress> <dataset.csv>", "Build Tier-1 N-D VUXB BFOS rate-distortion trees, project via Stiefel Pade(13), and run compressed O(h) queries."),
    ("audit-elf", "vux audit-elf <target.elf>", "Audit bare-metal ARMv6-M ELF32 binaries for Flash/SRAM ceilings, 0 __aeabi_d* soft-float, and 0 heap symbols."),
    ("verify-adrs", "vux verify-adrs", "Run all 12 Architectural Decision Record empirical proofs (proofs/adr/adr01..adr12.json)."),
    ("verify-all", "vux verify-all", "Execute complete ADR + backend + cross-ISA verification matrix."),
    ("whitepaper", "vux whitepaper <sync|verify>", "Seal or cryptographically verify the 51-file proof ledger and IEEEtran whitepaper SHA-256 root."),
    ("screen", "vux screen <inspect|diff> <capture>", "Inspect Screen System-of-Record (SoR) frame telemetry and verify geometric invariants."),
    ("dsl", "vux dsl <check|run|test|lsp|ide>", "Compile, execute, test in headless VM, or launch JSON-RPC LSP 3.17 server for .vux programs."),
    ("library", "vux library <list|inspect>", "Enumerate built-in 64 atomic primitives, 48 artifacts, 24 layout templates, and 18 OKLCH themes."),
    ("sim", "vux sim --hardware <flipper-zero|eink-slate|braille-tty|...>", "Simulate any of the 13 hardware profiles with exact display axioms and quantization."),
    ("serve", "vux serve [--port 8080]", "Launch local development server for Pure-Vector Studio (/studio/) and Live VUX-DSL IDE (/ide/)."),
]


def esc(text: str) -> str:
    return html.escape(str(text), quote=True)


def write_utf8(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def slugify(text: str) -> str:
    s = re.sub(r"[^a-zA-Z0-9\s-]", "", text).strip().lower()
    s = re.sub(r"[\s_-]+", "-", s)
    return s or "section"


# ---------------------------------------------------------------------------
# Rust Public API Extractor (Javadoc-style metadata directly from crates/*)
# ---------------------------------------------------------------------------
PUB_MOD_RX = re.compile(r"^\s*pub\s+mod\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*;")
PUB_ITEM_RX = re.compile(
    r"^\s*pub(?:\(crate\))?\s+(?:const\s+)?(?:unsafe\s+)?(?:extern\s+\"C\"\s+)?(struct|enum|trait|fn|type|const)\s+([a-zA-Z_][a-zA-Z0-9_]*)"
)
WASM_EXPORT_RX = re.compile(r"^\s*pub\s+(?:unsafe\s+)?extern\s+\"C\"\s+fn\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(([^)]*)\)(?:\s*->\s*([^{]+))?")


def extract_crate_api(crate_name: str, doc_crate: str | None) -> dict[str, Any]:
    src_dir = ROOT / "crates" / crate_name / "src"
    modules: list[dict[str, Any]] = []
    wasm_exports: list[dict[str, str]] = []
    counts = {"struct": 0, "enum": 0, "trait": 0, "fn": 0, "type": 0, "const": 0}
    total_lines = 0

    for rs in sorted(src_dir.glob("*.rs")):
        lines = rs.read_text(encoding="utf-8", errors="replace").splitlines()
        total_lines += len(lines)
        mod_name = rs.stem
        mod_doc = ""
        for ln in lines[:25]:
            s = ln.strip()
            if s.startswith("//!"):
                cand = s[3:].strip()
                if cand and not cand.startswith("#"):
                    mod_doc = cand
                    break

        items: list[dict[str, Any]] = []
        pending_doc = ""
        for lineno, ln in enumerate(lines, 1):
            stripped = ln.strip()
            if stripped.startswith("///"):
                d = stripped[3:].strip()
                if not pending_doc and d and not d.startswith("#"):
                    pending_doc = d
                continue
            if stripped.startswith("#[") or not stripped:
                continue

            wm = WASM_EXPORT_RX.match(ln)
            if wm and crate_name == "vux-wasm-shim":
                wasm_exports.append({
                    "name": wm.group(1),
                    "params": wm.group(2).strip(),
                    "ret": (wm.group(3) or "()").strip(),
                    "doc": pending_doc,
                    "line": str(lineno),
                })

            if ln.lstrip().startswith("pub ") and not ln.lstrip().startswith("pub(crate)"):
                m = PUB_ITEM_RX.match(ln)
                if m:
                    kind, name = m.group(1), m.group(2)
                    counts[kind] = counts.get(kind, 0) + 1
                    items.append({
                        "kind": kind,
                        "name": name,
                        "doc": pending_doc[:140],
                        "file": f"crates/{crate_name}/src/{rs.name}",
                        "line": lineno,
                    })
            pending_doc = ""

        modules.append({
            "name": mod_name,
            "file": f"crates/{crate_name}/src/{rs.name}",
            "lines": len(lines),
            "doc": mod_doc[:160],
            "items": items,
        })

    return {
        "crate": crate_name,
        "doc_crate": doc_crate,
        "total_lines": total_lines,
        "counts": counts,
        "modules": modules,
        "wasm_exports": wasm_exports,
    }


# ---------------------------------------------------------------------------
# Lean 4 Formal Proof Corpus Extractor
# ---------------------------------------------------------------------------
def extract_lean_corpus() -> list[dict[str, Any]]:
    lean_dir = ROOT / "formal" / "lean" / "SVGUIFormal"
    out = []
    for lf in sorted(lean_dir.glob("*.lean")):
        txt = lf.read_text(encoding="utf-8", errors="replace")
        theorems = re.findall(r"^\s*(?:theorem|lemma)\s+([a-zA-Z0-9_']+)", txt, re.M)
        defs = re.findall(r"^\s*(?:def|structure|abbrev)\s+([a-zA-Z0-9_']+)", txt, re.M)
        sorry_cnt = len(re.findall(r"\bsorry\b", re.sub(r"--.*", "", txt)))
        out.append({
            "name": lf.name,
            "rel": f"formal/lean/SVGUIFormal/{lf.name}",
            "lines": len(txt.splitlines()),
            "theorems": theorems,
            "defs": defs,
            "sorry": sorry_cnt,
            "source": txt,
        })
    return out


# ---------------------------------------------------------------------------
# Math-Safe Markdown to HTML Converter (for VECTORUX_WHITEPAPER.md)
# ---------------------------------------------------------------------------
def convert_inline_md(text: str) -> str:
    # 1. Protect inline code `...` and inline math $...$ before HTML escaping / formatting
    placeholders: list[str] = []

    def stash(html_frag: str) -> str:
        idx = len(placeholders)
        placeholders.append(html_frag)
        return f"\x00PH{idx}\x00"

    # Protect inline code first
    def repl_code(m: re.Match[str]) -> str:
        return stash(f"<code>{esc(m.group(1))}</code>")

    text = re.sub(r"`([^`]+)`", repl_code, text)

    # Protect inline math $...$ (single dollar, non-greedy, not starting/ending with space if multi)
    def repl_math(m: re.Match[str]) -> str:
        return stash(f"\\({esc(m.group(1))}\\)")

    text = re.sub(r"(?<!\\)\$([^\$\n]+?)(?<!\\)\$", repl_math, text)

    # Escape remaining HTML
    text = esc(text)

    # Markdown links [label](url)
    def repl_link(m: re.Match[str]) -> str:
        label, url = m.group(1), m.group(2)
        if url.startswith("http://") or url.startswith("https://"):
            return f'<a href="{url}" target="_blank" rel="noopener">{label}</a>'
        return f'<a href="{url}">{label}</a>'

    text = re.sub(r"\[([^\]]+)\]\(([^)]+)\)", repl_link, text)

    # Bold & Italic
    text = re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", text)
    text = re.sub(r"\*([^*\n]+)\*", r"<em>\1</em>", text)

    # Restore placeholders
    for idx, frag in enumerate(placeholders):
        text = text.replace(f"\x00PH{idx}\x00", frag)
    return text


def render_whitepaper_markdown(md_text: str) -> tuple[str, list[tuple[int, str, str]]]:
    lines = md_text.splitlines()
    out: list[str] = []
    toc: list[tuple[int, str, str]] = []
    seen_ids: dict[str, int] = {}

    i = 0
    n = len(lines)
    in_ul = False
    in_ol = False

    def close_lists() -> None:
        nonlocal in_ul, in_ol
        if in_ul:
            out.append("</ul>")
            in_ul = False
        if in_ol:
            out.append("</ol>")
            in_ol = False

    while i < n:
        ln = lines[i]
        s = ln.strip()

        # Fenced code block
        if s.startswith("```"):
            close_lists()
            lang = s[3:].strip()
            buf = []
            i += 1
            while i < n and not lines[i].strip().startswith("```"):
                buf.append(lines[i])
                i += 1
            i += 1
            out.append(f'<pre><code class="lang-{esc(lang)}">{esc(chr(10).join(buf))}</code></pre>')
            continue

        # Display math block $$ ... $$ (single-line or multi-line)
        if s.startswith("$$"):
            close_lists()
            if s.endswith("$$") and len(s) > 4:
                math_body = s[2:-2].strip()
                out.append(f'<div class="math-block">\\[{esc(math_body)}\\]</div>')
                i += 1
                continue
            buf = [s[2:]]
            i += 1
            while i < n:
                if lines[i].strip().endswith("$$"):
                    buf.append(lines[i].strip()[:-2])
                    i += 1
                    break
                buf.append(lines[i])
                i += 1
            out.append(f'<div class="math-block">\\[{esc(chr(10).join(buf).strip())}\\]</div>')
            continue

        # Blank line
        if not s:
            close_lists()
            i += 1
            continue

        # Horizontal rule
        if re.match(r"^-{3,}$", s):
            close_lists()
            out.append("<hr/>")
            i += 1
            continue

        # Headings
        hm = re.match(r"^(#{1,4})\s+(.*)$", s)
        if hm:
            close_lists()
            lvl = len(hm.group(1))
            raw_title = hm.group(2).strip()
            clean_title = raw_title
            clean_title = clean_title.replace(r"\to", "→").replace(r"\rightarrow", "→")
            clean_title = re.sub(r"\\(?:mathcal|mathbf|mathrm|text|operatorname)\{([^}]*)\}", r"\1", clean_title)
            clean_title = re.sub(r"[`*$\\{}]", "", clean_title)
            base_id = slugify(clean_title)[:56]
            cnt = seen_ids.get(base_id, 0)
            seen_ids[base_id] = cnt + 1
            hid = base_id if cnt == 0 else f"{base_id}-{cnt}"
            if lvl in (2, 3):
                toc.append((lvl, hid, clean_title))
            if lvl == 1:
                out.append(f'<h1 id="{hid}">{convert_inline_md(raw_title)}</h1>')
            else:
                out.append(f'<h{lvl} id="{hid}">{convert_inline_md(raw_title)}</h{lvl}>')
            i += 1
            continue

        # Standalone image ![alt](src)
        im = re.match(r"^!\[([^\]]*)\]\(([^)]+)\)$", s)
        if im:
            close_lists()
            alt, src = im.group(1), im.group(2)
            # Rewrite pdf figure reference to SVG for web display
            src = re.sub(r"\.pdf$", ".svg", src)
            out.append(
                f'<figure class="wp-figure"><img src="{esc(src)}" alt="{esc(alt)}" loading="lazy" />'
                f'<figcaption>{esc(alt)}</figcaption></figure>'
            )
            i += 1
            continue

        # Markdown Table
        if "|" in s and i + 1 < n and re.match(r"^\|?[\s:-]+\|[\s|:-]+$", lines[i + 1].strip()):
            close_lists()
            headers = [c.strip() for c in s.strip("|").split("|")]
            i += 2
            rows = []
            while i < n and "|" in lines[i] and lines[i].strip():
                rows.append([c.strip() for c in lines[i].strip().strip("|").split("|")])
                i += 1
            th_html = "".join(f"<th>{convert_inline_md(h)}</th>" for h in headers)
            tr_html = "".join(
                "<tr>" + "".join(f"<td>{convert_inline_md(c)}</td>" for c in r) + "</tr>"
                for r in rows
            )
            out.append(f'<div class="table-wrap"><table><thead><tr>{th_html}</tr></thead><tbody>{tr_html}</tbody></table></div>')
            continue

        # Blockquote
        if s.startswith(">"):
            close_lists()
            bq = []
            while i < n and lines[i].strip().startswith(">"):
                bq.append(lines[i].strip()[1:].strip())
                i += 1
            out.append(f'<blockquote>{convert_inline_md(" ".join(bq))}</blockquote>')
            continue

        # Unordered list
        ul_m = re.match(r"^[-*]\s+(.*)$", s)
        if ul_m:
            if in_ol:
                out.append("</ol>")
                in_ol = False
            if not in_ul:
                out.append("<ul>")
                in_ul = True
            item_lines = [ul_m.group(1)]
            i += 1
            while i < n and lines[i].startswith("  ") and lines[i].strip() and not re.match(r"^\s*([-*]|\d+\.)\s+", lines[i]):
                sub = lines[i].strip()
                if sub.startswith("$$") and sub.endswith("$$") and len(sub) > 4:
                    item_lines.append(f'<div class="math-block">\\[{esc(sub[2:-2].strip())}\\]</div>')
                else:
                    item_lines.append(convert_inline_md(sub))
                i += 1
            first = convert_inline_md(item_lines[0])
            rest = "".join(f"<br/>{x}" if not x.startswith("<div") else x for x in item_lines[1:])
            out.append(f"<li>{first}{rest}</li>")
            continue

        # Ordered list
        ol_m = re.match(r"^\d+\.\s+(.*)$", s)
        if ol_m:
            if in_ul:
                out.append("</ul>")
                in_ul = False
            if not in_ol:
                out.append("<ol>")
                in_ol = True
            item_lines = [ol_m.group(1)]
            i += 1
            while i < n and lines[i].startswith("  ") and lines[i].strip() and not re.match(r"^\s*([-*]|\d+\.)\s+", lines[i]):
                sub = lines[i].strip()
                if sub.startswith("$$") and sub.endswith("$$") and len(sub) > 4:
                    item_lines.append(f'<div class="math-block">\\[{esc(sub[2:-2].strip())}\\]</div>')
                else:
                    item_lines.append(convert_inline_md(sub))
                i += 1
            first = convert_inline_md(item_lines[0])
            rest = "".join(f"<br/>{x}" if not x.startswith("<div") else x for x in item_lines[1:])
            out.append(f"<li>{first}{rest}</li>")
            continue

        # Paragraph
        close_lists()
        p_lines = [s]
        i += 1
        while (
            i < n
            and lines[i].strip()
            and not lines[i].strip().startswith(("#", "```", "$$", ">", "- ", "* ", "|", "!["))
            and not re.match(r"^\d+\.\s+", lines[i].strip())
            and not re.match(r"^-{3,}$", lines[i].strip())
        ):
            p_lines.append(lines[i].strip())
            i += 1
        out.append(f'<p>{convert_inline_md(" ".join(p_lines))}</p>')

    close_lists()
    return "\n".join(out), toc


# ---------------------------------------------------------------------------
# Shared Shell Chrome (Topbar, Search Overlay, Footer)
# ---------------------------------------------------------------------------
def render_topbar(root_prefix: str, active: str, is_home: bool = False) -> str:
    nav = [
        ("home", "Overview", f"{root_prefix}"),
        ("guide", "Guide", f"{root_prefix}guide/"),
        ("examples", "Examples", f"{root_prefix}examples/"),
        ("architecture", "Architecture", f"{root_prefix}architecture/"),
        ("reference", "Reference", f"{root_prefix}reference/"),
        ("api", "API (rustdoc)", f"{root_prefix}api/"),
        ("whitepaper", "Whitepaper", f"{root_prefix}whitepaper/"),
        ("studio", "Studio", f"{root_prefix}studio/"),
        ("ide", "IDE", f"{root_prefix}ide/"),
    ]
    nav_html = "".join(
        f'<a href="{href}" class="{"active" if key == active else ""}">{label}</a>'
        for key, label, href in nav
    )
    home_controls = (
        '<button class="hud-btn hud-hide-sm" id="shaderBtn" type="button">Shader: Fresnel SDF</button>'
        '<button class="hud-btn hud-hide-sm" id="wireBtn" type="button">DIR-05 Wire: OFF</button>'
        if is_home
        else ""
    )
    return f"""  <header class="topbar">
    <a class="brand" href="{root_prefix}">
      <span>VectorUX</span>
      <span class="ver">v{VERSION}</span>
    </a>
    <nav class="nav-rail" aria-label="Primary documentation navigation">
      {nav_html}
    </nav>
    <div class="hud-actions">
      {home_controls}
      <button class="hud-btn" id="searchBtn" type="button">[Ctrl+K]</button>
      <button class="hud-btn" id="themeBtn" type="button">Porcelain</button>
    </div>
  </header>"""


def render_search_overlay() -> str:
    return f"""  <div class="search-overlay" id="searchOverlay" role="dialog" aria-modal="true" aria-label="Search documentation">
    <div class="search-panel">
      <div style="display:flex;justify-content:space-between;align-items:center;">
        <span class="mono c-cyan" style="font-size:11px;letter-spacing:0.14em;">SEARCH VECTORUX v{VERSION} // ANYWHERE RUNTIME</span>
        <button class="hud-btn" id="closeSearchBtn" type="button">ESC</button>
      </div>
      <input id="searchInput" type="text" placeholder="Search crates, Rust APIs, Archify blueprints, CLI, HTML tags, Atari 520STfm, whitepaper..." />
      <div class="search-list" id="searchList"></div>
    </div>
  </div>"""


def render_footer(root_prefix: str, ledger_sha: str) -> str:
    return f"""  <footer class="site-footer">
    <div>VectorUXFramework v{VERSION} &mdash; Vectorized Framework for Anywhere Runtime &middot; Rust 2024 &middot; 0 External Deps &middot; 0 Unsafe</div>
    <div>
      Sealed Ledger Root: <span class="c-cyan">{esc(ledger_sha[:16])}...{esc(ledger_sha[-8:])}</span> &middot;
      <a href="{root_prefix}proofs/ledger_manifest.json">ledger_manifest.json</a> &middot;
      <a href="{REPO_URL}" target="_blank" rel="noopener">GitHub</a> &middot;
      <a href="{REPO_URL}/releases/tag/v{VERSION}" target="_blank" rel="noopener">Release v{VERSION}</a>
    </div>
  </footer>"""


def wrap_inner_page(
    *,
    title: str,
    description: str,
    root_prefix: str,
    active: str,
    body_html: str,
    ledger_sha: str,
    extra_head: str = "",
    extra_scripts: str = "",
) -> str:
    return f"""<!DOCTYPE html>
<html lang="en" data-theme="dark" data-root-prefix="{root_prefix}">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>{esc(title)} — VectorUX Framework v{VERSION}</title>
  <meta name="description" content="{esc(description)}" />
  <link rel="stylesheet" href="{root_prefix}styles.css" />
  {extra_head}
</head>
<body>
  <canvas id="vux-ambient-stage" aria-hidden="true"></canvas>
{render_topbar(root_prefix, active, is_home=False)}
{body_html}
{render_footer(root_prefix, ledger_sha)}
{render_search_overlay()}
  <script src="{root_prefix}search.js"></script>
  <script type="module" src="{root_prefix}ambient-shader.js"></script>
  {extra_scripts}
</body>
</html>
"""


# ---------------------------------------------------------------------------
# Page 1: Flagship 5-World 3D Spatial Portal (/)
# ---------------------------------------------------------------------------
def build_home_page(ledger: dict[str, Any], crate_apis: list[dict[str, Any]]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    tel = ledger["audit_telemetry"]
    total_files = len(ledger.get("files", []))

    crate_rows = []
    for (cname, dname, tier, guar, desc), api in zip(CRATE_SPECS, crate_apis):
        mod_cnt = len(api["modules"])
        sym_cnt = sum(api["counts"].values())
        href = f"api/{dname}/index.html" if dname else f"reference/#crate-{cname}"
        link_lbl = "rustdoc ->" if dname else "ABI ref ->"
        crate_rows.append(
            f'<tr data-crate="{esc(cname)}">'
            f'<td class="mono c-cyan"><strong>{esc(cname)}</strong></td>'
            f'<td class="mono">{mod_cnt} mods / {sym_cnt} pub</td>'
            f'<td>{esc(desc)}</td>'
            f'<td class="mono"><a href="{href}">{link_lbl}</a></td>'
            f"</tr>"
        )

    arch_btns = "".join(
        f'<button class="tab-btn {"active" if idx == 0 else ""}" data-diag="{key}" type="button">{esc(lbl)}</button>'
        for idx, (key, lbl, _, _, _) in enumerate(ARCHIFY_DIAGRAMS)
    )
    first_arch = ARCHIFY_DIAGRAMS[0]

    return f"""<!DOCTYPE html>
<html lang="en" data-theme="dark" data-root-prefix="./">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0" />
  <title>VectorUX Framework v{VERSION} — Vectorized UI &amp; Data Runtime for Anywhere</title>
  <meta name="description" content="One pure-vector mathematical equation graph running identically on 8 MHz Atari 520STfm, ARMv6-M Flipper Zero, zero-import WASM32 WebGL2, bare-metal Linux, and Unreal Engine 5.8." />
  <link rel="stylesheet" href="styles.css" />
</head>
<body>
  <canvas id="vux-3d-stage" aria-label="Interactive Three.js 3D shader stage for VectorUX Framework"></canvas>

{render_topbar("./", "home", is_home=True)}

  <aside class="depth-rail" aria-label="3D spatial chapters">
    <a class="depth-item active" href="#world-01" data-world="0" data-jump="0">01 &middot; Equation</a>
    <a class="depth-item" href="#world-02" data-world="1" data-jump="1">02 &middot; Anywhere</a>
    <a class="depth-item" href="#world-03" data-world="2" data-jump="2">03 &middot; 10 Crates</a>
    <a class="depth-item" href="#world-04" data-world="3" data-jump="3">04 &middot; Archify</a>
    <a class="depth-item" href="#world-05" data-world="4" data-jump="4">05 &middot; Whitepaper</a>
  </aside>

  <div class="coord-readout" id="coordReadout">WORLD 01 // SHADER: FRESNEL SDF // SOLID VUX // Z-BUF 0 B</div>

  <main class="scroll-worlds">
    <!-- WORLD 01: PREMISE & EQUATION FIELD -->
    <section class="world-section in-view" id="world-01">
      <div class="editorial-block reveal">
        <div class="eyebrow">THE VECTOR LAW // <span>ANYWHERE RUNTIME v{VERSION}</span></div>
        <h1>One Mathematical Graph.<br/><span class="accent-grad">Every Display on Earth.</span></h1>
        <p class="prose">
          <strong>For everyone:</strong> normal apps freeze text and buttons into flat pixel grids that blur when zoomed and break across devices.
          <strong>VectorUX</strong> keeps every glyph, layout, and 3D surface as live math — running the same zero-dependency core from a
          <strong>1985 8&nbsp;MHz Atari&nbsp;520STfm</strong> and a pocket <strong>Flipper&nbsp;Zero</strong> to <strong>WebGL2</strong>, bare-metal <strong>Linux</strong>, and <strong>Unreal Engine&nbsp;5.8</strong>.
        </p>
        <div class="action-strip">
          <a class="link-action" href="guide/">Start Progressive Guide &rarr;</a>
          <a class="link-action secondary" href="studio/">Launch Live 3D Studio</a>
          <a class="link-action secondary" href="ide/">Launch VUX-DSL IDE</a>
          <a class="link-action secondary" href="whitepaper/">Read Whitepaper</a>
        </div>
      </div>

      <div class="reveal" style="display:flex;flex-direction:column;gap:14px;">
        <div class="control-bar">
          <span class="c-cyan">ANALYTICAL ZOOM: <strong id="zoomLbl">1&times;</strong></span>
          <input id="zoomSlider" type="range" min="1" max="100" value="1" aria-label="Analytical zoom multiplier" />
          <span>VectorUX RAM: <strong class="c-em">23,600 B (0 B &Delta;)</strong></span>
          <span>Raster Mesh Error: <strong class="c-amb" id="rasErr">0.5 px</strong></span>
          <span class="muted">Keys: [S] shader &middot; [W] wireframe &middot; drag canvas</span>
        </div>
        <div class="metric-line">
          <div><div class="metric-val">0 <em>deps</em> / 0 <em>unsafe</em></div><div class="metric-lbl">Pure Rust 2024 Core</div></div>
          <div><div class="metric-val">0 <em>Bytes</em></div><div class="metric-lbl">Z-Buffer Across 7 Backends</div></div>
          <div><div class="metric-val">25,891 <em>B</em></div><div class="metric-lbl">ARMv6-M Flash (0 FPU)</div></div>
          <div><div class="metric-val">199 <em>Specs</em></div><div class="metric-lbl">Zero-Raster HTML/SVG/MathML</div></div>
        </div>
      </div>
    </section>

    <!-- WORLD 02: 3D HARDWARE MONOLITH RING -->
    <section class="world-section" id="world-02">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 02 // <span>HOLOGRAPHIC 3D DISPLAY RING</span></div>
        <h2>Verified Live Across 7 Runtime Targets</h2>
        <p class="prose">
          Click any floating 3D hardware display — or step around the carousel — to inspect real verified captures with eased quartic rotation and CRT/hologram shader focus.
        </p>
        <div class="action-strip">
          <button class="link-action" id="prevHwBtn" type="button">&larr; Prev Target</button>
          <button class="link-action" id="nextHwBtn" type="button">Next Target &rarr;</button>
          <a class="link-action secondary" id="hwLink" href="examples/">Inspect All 20 Captures &rarr;</a>
        </div>
      </div>

      <div class="editorial-wide reveal swap-fade" id="hwTelemetry">
        <div style="display:flex;justify-content:space-between;align-items:baseline;flex-wrap:wrap;gap:12px;">
          <div>
            <div class="eyebrow" id="hwClass" style="margin-bottom:4px;">CLASS 1A // BARE-METAL MC68000</div>
            <h2 id="hwTitle" style="font-size:22px;margin:0 0 6px;">Atari 520STfm (8 MHz Motorola 68000, 512 KiB ST-RAM)</h2>
          </div>
          <span class="mono c-cyan" id="hwIndex" style="font-size:12px;">TARGET 01 / 07</span>
        </div>
        <p class="prose" id="hwDesc" style="margin:0 0 12px;"></p>
        <div class="metric-line" style="max-width:none;background:none;backdrop-filter:none;">
          <div><div class="metric-val" id="hwArith" style="font-size:15px;">Q16.16 / Q2.30</div><div class="metric-lbl">Arithmetic Kernel</div></div>
          <div><div class="metric-val" id="hwZbuf" style="font-size:15px;">0 Bytes</div><div class="metric-lbl">Z-Buffer Memory</div></div>
          <div><div class="metric-val" id="hwFoot" style="font-size:15px;">138,632 B</div><div class="metric-lbl">Verified Footprint</div></div>
          <div><div class="metric-val c-em" id="hwProof" style="font-size:15px;">Hatari 2.6.1</div><div class="metric-lbl">Empirical Receipt</div></div>
        </div>
      </div>
    </section>

    <!-- WORLD 03: 3D 10-CRATE CONSTELLATION & JAVADOC RUSTDOC INDEX -->
    <section class="world-section" id="world-03">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 03 // <span>JAVADOC-STYLE API &amp; 3D CONSTELLATION</span></div>
        <h2>10 Zero-Unsafe Rust Crates in 3D Space</h2>
        <p class="prose">
          Click any polyhedron in the 3D orbital constellation or any row in the live ledger below to illuminate dependency paths and jump straight into full generated <code>rustdoc</code> HTML documentation.
        </p>
        <div class="action-strip">
          <button class="link-action" id="explodeBtn" type="button">Explode Strata: OFF</button>
          <a class="link-action secondary" id="pickedCrateApiLink" href="api/vux_math/index.html">Open vux-math rustdoc &rarr;</a>
          <a class="link-action secondary" href="reference/">Full Javadoc Symbol Index</a>
        </div>
        <div class="mono c-em" id="pickedCrateHud" style="font-size:12px;margin-top:12px;">ACTIVE NODE: vux-math</div>
      </div>

      <div class="editorial-wide reveal">
        <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;margin-bottom:10px;">
          <span class="mono c-cyan" style="font-size:11px;letter-spacing:0.12em;">AUTO-EXTRACTED CRATE LEDGER &rarr; FULL RUSTDOC AT /api/</span>
          <input class="inline-input" id="crateSearch" type="text" placeholder="Filter 10 crates (math, font, bsp, dsl, wasm)..." />
        </div>
        <div class="table-wrap" style="margin:0;">
          <table class="ledger-table" id="crateTable">
            <thead>
              <tr><th>Crate</th><th>Surface</th><th>Responsibility</th><th>Reference</th></tr>
            </thead>
            <tbody>
              {"".join(crate_rows)}
            </tbody>
          </table>
        </div>
      </div>
    </section>

    <!-- WORLD 04: LIVE ARCHIFY 5-MODE INTERACTIVE BLUEPRINTS + QUICKSTART -->
    <section class="world-section" id="world-04">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 04 // <span>ARCHIFY 5-MODE VERIFIED BLUEPRINTS</span></div>
        <h2>Interactive Repo-Grounded Architecture</h2>
        <p class="prose">
          All five Archify showcase blueprints below are compiled, validated, and browser-checked directly against commit <code>1c501b9</code> with clickable GitHub source line anchors.
        </p>
        <div class="action-strip">
          <a class="link-action" id="archOpenFull" href="{first_arch[2]}" target="_blank" rel="noopener">Open Fullscreen Blueprint &rarr;</a>
          <a class="link-action secondary" href="architecture/">Dedicated Archify Explorer</a>
        </div>
      </div>

      <div class="editorial-wide reveal">
        <div class="tab-rail" id="archTabs">{arch_btns}</div>
        <div id="archSwap" class="swap-fade" style="margin-bottom:12px;">
          <div style="display:flex;justify-content:space-between;flex-wrap:wrap;gap:10px;">
            <span class="mono c-em" id="diagRoute" style="font-size:12px;">{first_arch[2]}</span>
            <span class="mono muted" id="diagSources" style="font-size:11px;">{esc(first_arch[4])}</span>
          </div>
          <p class="prose" id="diagSummary" style="margin:6px 0 0;font-size:14px;">{esc(first_arch[3])}</p>
        </div>
        <iframe id="archLiveFrame" class="stage-frame compact" src="{first_arch[2]}" title="Interactive Archify Blueprint" loading="lazy"></iframe>

        <div style="margin-top:20px;padding-top:16px;border-top:1px solid var(--hairline);">
          <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;">
            <div class="tab-rail" id="codeTabs" style="margin-bottom:0;border-bottom:none;">
              <button class="tab-btn active" data-code="cli" type="button">vux CLI &amp; rustdoc</button>
              <button class="tab-btn" data-code="dsl" type="button">VUX-DSL Program</button>
              <button class="tab-btn" data-code="mcu" type="button">ARMv6-M Bare-Metal</button>
              <button class="tab-btn" data-code="wasm" type="button">Zero-Import WASM32</button>
            </div>
            <button class="hud-btn" id="copyCodeBtn" type="button">Copy Snippet</button>
          </div>
          <pre class="code-strip swap-fade" id="codeBlock" style="margin-top:10px;"># Zero-dependency workspace verification &amp; rustdoc build
cargo test --workspace --release
cargo run --release -p vux-cli -- render showcase --backend all
cargo run --release -p vux-cli -- whitepaper verify
cargo doc --workspace --no-deps --open</pre>
        </div>
      </div>
    </section>

    <!-- WORLD 05: SCIENTIFIC WHITEPAPER & EXACT BSP SHADER -->
    <section class="world-section" id="world-05">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 05 // <span>SCIENTIFIC WHITEPAPER &amp; SEALED PROOF LEDGER</span></div>
        <h2>Two-Tier <em>N</em>-D &rarr; 3D BSP &amp; Formal Verification</h2>
        <p class="prose">
          The animated GLSL hyperplanes illustrate VectorUX's decoupled <strong>Data-BSP (VUXB BFOS)</strong>, <strong>Stiefel Pad&eacute;(13) projector</strong>, and <strong>0-byte Z-buffer Render-BSP</strong> — backed by <strong>{total_files}</strong> cryptographically sealed proof artifacts and <strong>8 Lean 4</strong> formal modules.
        </p>
        <div class="action-strip">
          <a class="link-action" href="whitepaper/">Open Full KaTeX Whitepaper &rarr;</a>
          <a class="link-action secondary" href="whitepaper/vectorux_whitepaper.pdf">Download IEEEtran PDF</a>
          <a class="link-action secondary" href="proofs/ledger_manifest.json">Inspect SHA-256 Ledger</a>
        </div>
      </div>

      <div class="editorial-wide reveal">
        <div class="split-2">
          <div>
            <div class="mono c-em" style="font-size:11px;letter-spacing:0.12em;margin-bottom:8px;">EMPIRICAL VERIFICATION RECEIPT</div>
            <p class="prose" style="font-size:14px;margin-bottom:10px;">
              Every claim in the publication whitepaper is hashed and checked by <code>vux whitepaper verify</code> in CI and Release pipelines.
            </p>
            <div class="mono" style="font-size:12px;color:var(--ink-muted);line-height:1.85;">
              &bull; ADR Checks: <strong class="c-em">{tel["adr_only_checks_passed"]}/{tel["adr_only_checks_total"]} PASS</strong> &middot; Cross-ISA: <strong class="c-em">{tel["cross_isa_checks_passed"]}/{tel["cross_isa_checks_total"]} PASS</strong><br/>
              &bull; Studio E2E: <strong class="c-em">{tel["studio_e2e_checks_passed"]}/{tel["studio_e2e_checks_total"]} PASS</strong> &middot; Backends: <strong class="c-em">{tel["showcase_backend_checks_passed"]}/7 PASS</strong><br/>
              &bull; Sealed Files: <strong>{total_files}</strong> &middot; Root SHA-256: <strong class="c-cyan">{esc(root_sha[:16])}...{esc(root_sha[-8:])}</strong>
            </div>
          </div>

          <div class="split-divider">
            <div class="mono c-amb" style="font-size:11px;letter-spacing:0.12em;margin-bottom:8px;">DIR-04 // HONEST EMPIRICAL CEILINGS</div>
            <table class="ledger-table" style="font-size:12.5px;">
              <tbody>
                <tr><td class="mono c-cyan">ADR-04</td><td>Oblique BSP wins <strong>+16.38%</strong> on Hadamard A2, <strong>+1.50%</strong> on coherent A1 (|r|=0.9971)</td></tr>
                <tr><td class="mono c-cyan">ADR-07</td><td>VUXB lossless beats JSON 3.4&ndash;6.1&times;; i.i.d. noise (B1/B2) hits Shannon floor</td></tr>
                <tr><td class="mono c-cyan">ADR-08</td><td>0.0 px roughness @ 100&times; zoom; natural high-freq photo ceiling 18.15 dB PSNR</td></tr>
                <tr><td class="mono c-cyan">ADR-12</td><td>8 Lean 4 modules / 0 sorry; build gated advisory where lean toolchain absent</td></tr>
              </tbody>
            </table>
          </div>
        </div>
      </div>
    </section>
  </main>

{render_footer("./", root_sha)}
{render_search_overlay()}
  <script src="search.js"></script>
  <script type="module" src="home-3d.js"></script>
</body>
</html>
"""


# ---------------------------------------------------------------------------
# Page 2: Progressive Guide (/guide/) — All Audiences -> Embedded/Bare-Metal
# ---------------------------------------------------------------------------
def build_guide_page(ledger: dict[str, Any], whatwg: dict[str, Any]) -> str:
    elements = whatwg.get("elements", [])
    input_types = whatwg.get("input_types", [])
    root_sha = ledger["deterministic_ledger_root_sha256"]

    elem_rows = "".join(
        f'<tr><td class="mono c-cyan">&lt;{esc(e["tag"])}&gt;</td>'
        f'<td>{esc(e.get("description", ""))}</td>'
        f'<td class="mono" style="font-size:11.5px;">{esc(e.get("categories", ""))}</td>'
        f'<td class="mono muted" style="font-size:11.5px;">{esc(e.get("interface", ""))}</td></tr>'
        for e in elements
    )
    input_list = ", ".join(
        f'<code>{esc(it["type"] if isinstance(it, dict) else str(it))}</code>'
        for it in input_types
    )

    body = f"""  <div class="page-shell">
    <aside class="toc-rail" aria-label="Guide outline">
      <div class="toc-title">Progressive Guide</div>
      <ul class="toc-list">
        <li><a href="#everyone">1. For Everyone (Plain English)</a></li>
        <li><a href="#vector-law" class="sub">The Vector Law Axiom</a></li>
        <li><a href="#designers">2. For Designers &amp; UX</a></li>
        <li><a href="#display-classes" class="sub">5 Display Classes</a></li>
        <li><a href="#typography-color" class="sub">vux-font &amp; OKLCH Color</a></li>
        <li><a href="#developers">3. For Application Developers</a></li>
        <li><a href="#quickstart" class="sub">Quick Start &amp; CLI</a></li>
        <li><a href="#vux-dsl" class="sub">VUX-DSL Reactive Language</a></li>
        <li><a href="#html199" class="sub">199-Spec HTML/SVG/MathML</a></li>
        <li><a href="#embedded">4. For Embedded &amp; Bare-Metal</a></li>
        <li><a href="#dual-arith" class="sub">Q16.16 vs det_f64</a></li>
        <li><a href="#atari-case" class="sub">Atari 520STfm Case Study</a></li>
      </ul>
    </aside>

    <article class="doc-article">
      <section class="doc-section" id="everyone">
        <div class="eyebrow">PROGRESSIVE DOCUMENTATION // <span>START HERE FOR ALL AUDIENCES</span></div>
        <h1>VectorUX: A Vectorized Framework for <span class="accent-grad">Anywhere Runtime</span></h1>
        <p>
          Most user interfaces are drawn like photographs: text is stamped into small image tiles, icons are fixed pixel grids, and 3D views require a heavy gaming GPU and megabytes of depth-buffer memory. When you zoom in, move to an e-ink reader, boot a minimalist Linux console, or target a 1980s or pocket microcontroller, those pixel stacks collapse.
        </p>
        <p>
          <strong>VectorUX takes the opposite approach.</strong> Every letter, button, scrollbar, chart, and 3D surface stays as pure mathematical equations (curves, planes, and Signed Distance Fields) all the way to the physical display. Because the scene is compact mathematics rather than pre-baked pixels, one single UI definition renders crisply from <strong>1&times; to 1000&times; zoom with 0 bytes of extra RAM</strong> — on a 1985 8&nbsp;MHz Atari 520STfm, a Flipper Zero pocket device, a browser WebGL2 canvas, a bare-metal Linux framebuffer, or Unreal Engine 5.8.
        </p>
        <blockquote id="vector-law">
          <strong>The Vector Law:</strong> "If a device has a display satisfying minimal separability, contrast, temporal realizability, and deterministic addressability axioms, it can render any finite VectorUX Equation Graph with deterministically bounded geometric error and zero raster assets."
        </blockquote>
        <div class="action-strip">
          <a class="link-action" href="../studio/">Try Live WebGL2 Studio &rarr;</a>
          <a class="link-action secondary" href="../ide/">Try Live VUX-DSL IDE</a>
          <a class="link-action secondary" href="../examples/">Inspect 20 Hardware Captures</a>
        </div>
      </section>

      <section class="doc-section" id="designers">
        <div class="eyebrow">TIER 2 // <span>FOR DESIGNERS &amp; UX ARCHITECTS</span></div>
        <h2>One Design Language Across Five Hardware Classes</h2>
        <p>
          Instead of redrawing separate mockups for mobile, web, terminal, e-ink, and XR, VectorUX maps your design tokens, OKLCH palette, and 87 built-in HCI patterns deterministically onto five formal display classes:
        </p>
        <div class="table-wrap" id="display-classes">
          <table>
            <thead>
              <tr><th>Class</th><th>Backend Crate Module</th><th>Target Displays</th><th>Arithmetic</th><th>Z-Buffer</th></tr>
            </thead>
            <tbody>
              <tr><td class="mono c-cyan">Class 0</td><td class="mono">braille_tty</td><td>VT100/Kitty TTY, Unicode Braille U+2800..U+28FF, tactile displays</td><td>Q16.16 Integer</td><td class="c-em">0 Bytes</td></tr>
              <tr><td class="mono c-cyan">Class 1A</td><td class="mono">mono_1bit</td><td>ARM Cortex-M0+ Flipper Zero, Atari SM124, SSD1306 OLED, E-Ink</td><td>100% Integer Q16.16</td><td class="c-em">0 Bytes</td></tr>
              <tr><td class="mono c-cyan">Class 1B</td><td class="mono">rgb_raster</td><td>VectorUX Linux OS /dev/fb0, Atari STfm RGB, headless CI golden oracle</td><td>det_f64 / Q16</td><td class="c-em">0 Bytes</td></tr>
              <tr><td class="mono c-cyan">Class 2</td><td class="mono">svg_path, plotter_hpgl, canvas2d_js</td><td>SVG 2.0 documents, 1016 DPI HP-GL/2 pen plotters, XY vector CRTs</td><td>det_f64</td><td class="c-em">0 Bytes</td></tr>
              <tr><td class="mono c-cyan">Class 3</td><td class="mono">webgl2_sdf</td><td>Browser WebGL2 (GLSL 300 es), Unreal Engine 5.8, spatial XR HMDs</td><td>det_f64 rebase &rarr; GPU f32</td><td class="c-em">0 Bytes</td></tr>
            </tbody>
          </table>
        </div>

        <h3 id="typography-color">Dual-Mode Analytical Typography &amp; Perceptual OKLCH</h3>
        <ul>
          <li><strong>Zero Font Atlases (<code>vux-font</code>):</strong> 486 unique Tier-1 glyphs (ASCII, Latin-1, Greek/Math, UI/Box, Hebrew, Arabic contextual RTL, Hiragana, Katakana, Kanji/Ruby). Mode 1 single-stroke ROM fits in <code>6,088 B</code> core (<code>20,254 B</code> full); Mode 2 quadratic B&eacute;zier outlines evaluate directly on WebGL2 via public-domain Lengyel/Slug banded winding with <code>0.006132 px</code> max Hausdorff error across 0&deg;&ndash;75&deg; tilt.</li>
          <li><strong>Zero Kerning Collisions:</strong> Bandwise analytical optical kerning verified across all <code>486&sup2; = 236,196</code> bold pairs with <code>0</code> collisions in both <code>f64</code> and <code>Q16</code>.</li>
          <li><strong>Perceptual OKLCH Operators:</strong> Operator A maps unbounded data fields into a cusp-free sRGB interior cylinder (<code>C0 = 0.08</code>); Operator B provides full-gamut UI color with exact clamped WCAG 2.1 contrast ratio verification (1:1 to 21:1).</li>
        </ul>
      </section>

      <section class="doc-section" id="developers">
        <div class="eyebrow">TIER 3 // <span>FOR APPLICATION &amp; WEB DEVELOPERS</span></div>
        <h2>Zero-Dependency Rust Workspace &amp; Live Tooling</h2>
        <p>
          Every core crate enforces <code>#![forbid(unsafe_code)]</code> and has <strong>zero third-party crates in <code>Cargo.lock</code></strong>. You only need a standard Rust 2024 toolchain.
        </p>

        <h3 id="quickstart">Quick Start</h3>
        <pre><code># Clone and verify the entire 8-crate workspace + proof ledger
git clone {REPO_URL}.git
cd vectorux-framework
cargo test --workspace --release
cargo run --release -p vux-cli -- whitepaper verify

# Render all 7 zero-Z display backends
cargo run --release -p vux-cli -- render showcase --backend all

# Launch local Pure-Vector Studio &amp; Live VUX-DSL IDE
cargo run --release -p vux-cli -- serve --port 8080</code></pre>

        <h3 id="vux-dsl">VUX-DSL Reactive Architecture</h3>
        <p>
          <code>vux-dsl</code> provides a declarative UI language compiled into a deterministic, fuel-bounded register bytecode VM with built-in Global Navigation FSM, correlation-ID EventBus, scoped context menus, and a headless equation testing VM:
        </p>
        <pre><code>tokens atelier {{
  bg: oklch(0.14, 0.02, 255, 1.0)
  accent: oklch(0.72, 0.16, 220, 1.0)
}}

screen telemetry_panel {{
  panel width: 640 height: 360 depth: 12.0 {{
    heading "ANYWHERE RUNTIME TELEMETRY"
    metric label: "Z-Buffer" value: "0 B"
    button "Inspect 3D Wireframe" on_click: emit("toggle_wire")
  }}
}}

navigation root initial: telemetry {{
  viewport telemetry route: "/telemetry" screen: telemetry_panel {{
    on "open_detail" -&gt; detail
  }}
}}</code></pre>

        <h3 id="html199">Complete 199-Specification Zero-Raster HTML + SVG + MathML Catalog</h3>
        <p>
          <code>vux-html</code> compiles <strong>{len(elements)} WHATWG HTML elements</strong> + <strong>{len(input_types)} <code>&lt;input&gt;</code> states</strong> + 7 modern interactive APIs (<code>popover</code>, <code>commandfor</code>, <code>switch</code>, <code>contenteditable</code>, <code>draggable</code>, <code>is=""</code>, <code>HTMLMediaElement</code>) + 26 SVG 2.0 Core + 28 MathML Core elements directly into pure-vector SceneIR with zero OS widgets.
        </p>
        <p class="mono" style="font-size:12px;">Supported &lt;input&gt; states ({len(input_types)}): {input_list}</p>
        <div style="margin:12px 0;">
          <input class="inline-input" id="htmlTagFilter" type="text" placeholder="Filter {len(elements)} WHATWG HTML elements (e.g. canvas, dialog, table, input, math)..." />
        </div>
        <div class="table-wrap" style="max-height:420px;overflow-y:auto;">
          <table class="ledger-table" id="htmlTagTable">
            <thead><tr><th>Tag</th><th>Specification Description</th><th>Categories</th><th>DOM Interface</th></tr></thead>
            <tbody>{elem_rows}</tbody>
          </table>
        </div>
      </section>

      <section class="doc-section" id="embedded">
        <div class="eyebrow">TIER 4 // <span>FOR EMBEDDED, BARE-METAL &amp; RETRO SYSTEMS ENGINEERS</span></div>
        <h2>Deterministic Dual-Arithmetic &amp; Bare-Metal Execution</h2>

        <h3 id="dual-arith">Q16.16 / Q2.30 Integer vs. Pure-Rust <code>det_f64</code></h3>
        <div class="split-2">
          <div>
            <h4>Class 0 / Class 1A — Pure Integer (<code>--no-default-features</code>)</h4>
            <ul>
              <li>Local domain <code>[-128, +128]</code> in <code>i32</code> Q16.16 with unsigned-magnitude RNE rounding.</li>
              <li><code>i64</code> Q32.32 dot products &amp; 30-step restoring <code>u64</code> division (zero <code>u128</code>, zero soft-float).</li>
              <li><code>i32</code> Q2.30 rotation matrices &amp; Q46 Render-BSP plane tests (<code>0 / 50,000</code> sign flips).</li>
              <li>Verified ARM Cortex-M0+ ELF32: <strong>25,891 B Flash</strong>, <strong>1,040 B SRAM</strong>, <strong>0 <code>__aeabi_d*</code></strong>.</li>
            </ul>
          </div>
          <div class="split-divider">
            <h4>Class 1B / 2 / 3 — Deterministic <code>det_f64</code></h4>
            <ul>
              <li>Zero OS <code>libm</code> calls and zero hardware FMA contraction (<code>mul_add</code> banned).</li>
              <li>54-bit integer-rounded <code>sqrt_f64</code> (&le; 0.5 ULP) and 1280-bit Payne-Hanek trig (&le; 1.0 ULP).</li>
              <li>Veltkamp-Dekker double-double <code>ln_f64_dd</code>/<code>exp_f64_dd</code> (&le; 2.0 ULP).</li>
              <li><strong>100.0% SHA-256 bit-parity</strong> across <code>x86_64 -O0/-O3</code> and 0-import <code>wasm32</code>.</li>
            </ul>
          </div>
        </div>

        <h3 id="atari-case">Flagship Retro Verification: Atari 520STfm (8 MHz MC68000, 512 KiB ST-RAM)</h3>
        <p>
          To prove VectorUX's Anywhere Runtime premise beyond modern hardware, the entire <code>ROBCO UOS v2.4.0</code> operating environment on a 1985 Atari 520STfm was ported to pure VectorUX Q16.16 math and <code>vux-font</code> runtime stroke synthesis: <code>138,632 B</code> <code>KERNEL.SYS</code>, <code>182,604 B</code> free TPA, zero bitmap fonts, zero raster logos, global <code>F6</code> wireframe inspection, interactive <code>F7</code> 3D BSP 0-byte Z-buffer projection, and automatic SM124 1-bit monochrome fallback — verified live across 12 VRAM captures in Hatari 2.6.1.
        </p>
        <div class="action-strip">
          <a class="link-action" href="../examples/#atari">View Live Atari 520STfm Captures &rarr;</a>
          <a class="link-action secondary" href="../architecture/">Inspect Archify Blueprints</a>
          <a class="link-action secondary" href="../whitepaper/">Read Mathematical Proofs</a>
        </div>
      </section>
    </article>
  </div>"""

    extra_js = """  <script>
    const hf = document.getElementById('htmlTagFilter');
    if (hf) {
      hf.addEventListener('input', () => {
        const q = hf.value.trim().toLowerCase();
        document.querySelectorAll('#htmlTagTable tbody tr').forEach((tr) => {
          tr.style.display = tr.textContent.toLowerCase().includes(q) ? '' : 'none';
        });
      });
    }
  </script>"""

    return wrap_inner_page(
        title="Progressive Guide",
        description="Progressive VectorUX documentation from plain English for all audiences through designers, developers, and bare-metal embedded engineers.",
        root_prefix="../",
        active="guide",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts=extra_js,
    )


# ---------------------------------------------------------------------------
# Page 3: Interactive Examples & Verified Multi-Runtime Gallery (/examples/)
# ---------------------------------------------------------------------------
def build_examples_page(ledger: dict[str, Any]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]

    shots_json = json.dumps(
        [
            {
                "file": f"../assets/screenshots/{fname}",
                "group": grp,
                "badge": badge,
                "title": title,
                "desc": desc,
            }
            for fname, _, grp, badge, title, desc in SCREENSHOT_MANIFEST
        ],
        ensure_ascii=False,
    )

    first = SCREENSHOT_MANIFEST[0]
    body = f"""  <div class="page-shell full-width">
    <article class="doc-article">
      <section class="doc-section">
        <div class="eyebrow">INTERACTIVE SANDBOXES // <span>LIVE ZERO-IMPORT WASM32 + WEBGL2</span></div>
        <h1>Interactive Examples &amp; <span class="accent-grad">Multi-Runtime Captures</span></h1>
        <p>
          Run the real compiled <strong>0-import WebAssembly</strong> Pure-Vector 3D Studio and VUX-DSL Live IDE directly in your browser below (strictly <code>DIR-05</code>: zero HTML/CSS buttons, zero Canvas2D text, 100% analytical WebGL2 curves), or explore all <strong>{len(SCREENSHOT_MANIFEST)} verified hardware captures</strong> across five display classes.
        </p>

        <div class="tab-rail" id="sandboxTabs">
          <button class="tab-btn active" data-sandbox="../studio/" type="button">01 &middot; Pure-Vector 3D Studio (/studio/)</button>
          <button class="tab-btn" data-sandbox="../ide/" type="button">02 &middot; Live VUX-DSL IDE (/ide/)</button>
        </div>
        <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;margin-bottom:10px;">
          <span class="mono c-em" id="sandboxStatus" style="font-size:12px;">READY // Click Activate or Open Fullscreen to run live 0-import WASM32 WebGL2</span>
          <div class="action-strip" style="margin-top:0;">
            <button class="link-action" id="activateSandboxBtn" type="button">Activate Live WASM32 Inline</button>
            <a class="link-action secondary" id="openSandboxFull" href="../studio/" target="_blank" rel="noopener">Open Fullscreen &rarr;</a>
          </div>
        </div>
        <div id="sandboxMount">
          <img id="sandboxPoster" src="../assets/screenshots/studio_01_solid.png" alt="Pure-Vector 3D Studio preview" style="width:100%;max-height:540px;object-fit:contain;border:1px solid var(--hairline);background:#02050c;display:block;" />
        </div>
      </section>

      <section class="doc-section" id="atari">
        <div class="eyebrow">EMPIRICAL VISUAL PROOF // <span>{len(SCREENSHOT_MANIFEST)} VERIFIED RUNTIME SCREENSHOTS</span></div>
        <h2>Cross-Hardware Capture Inspector</h2>
        <p>
          Every image below is a real capture from the target runtime or hardware simulator — Atari 520STfm (Hatari 2.6.1 MC68000), Flipper Zero / E-Ink / Braille TTY / HP-GL/2, WASM32 WebGL2 Studio &amp; IDE, VectorUX Linux OS (VirtualBox <code>/dev/fb0</code>), and Unreal Engine 5.8.
        </p>

        <div class="tab-rail" id="shotFilterTabs">
          <button class="tab-btn active" data-grp="all" type="button">All ({len(SCREENSHOT_MANIFEST)})</button>
          <button class="tab-btn" data-grp="atari" type="button" id="grp-atari">Atari 520STfm 68k</button>
          <button class="tab-btn" data-grp="embedded" type="button">Flipper &middot; E-Ink &middot; TTY &middot; Plotter</button>
          <button class="tab-btn" data-grp="web" type="button">WASM32 Studio &amp; IDE</button>
          <button class="tab-btn" data-grp="linux" type="button" id="linux">Linux /dev/fb0 OS</button>
          <button class="tab-btn" data-grp="ue5" type="button" id="ue5">Unreal Engine 5.8</button>
        </div>

        <div class="shot-stage">
          <div class="shot-viewport">
            <img id="activeShotImg" src="../assets/screenshots/{first[0]}" alt="{esc(first[4])}" />
          </div>
          <div class="swap-fade" id="activeShotMeta">
            <div class="eyebrow" id="activeShotBadge">{esc(first[3])}</div>
            <h3 id="activeShotTitle" style="margin-top:0;">{esc(first[4])}</h3>
            <p id="activeShotDesc">{esc(first[5])}</p>
            <div class="action-strip">
              <button class="link-action" id="shotPrevBtn" type="button">&larr; Prev Capture</button>
              <button class="link-action" id="shotNextBtn" type="button">Next Capture &rarr;</button>
              <a class="link-action secondary" id="shotRawLink" href="../assets/screenshots/{first[0]}" target="_blank" rel="noopener">Open Full PNG</a>
            </div>
            <div class="mono muted" id="shotCounter" style="font-size:11.5px;margin-top:14px;">CAPTURE 01 / {len(SCREENSHOT_MANIFEST):02d}</div>
          </div>
        </div>

        <div class="table-wrap" style="margin-top:18px;">
          <table class="ledger-table" id="shotLedger">
            <thead><tr><th>#</th><th>Hardware Class</th><th>Capture</th><th>Verification Summary</th></tr></thead>
            <tbody id="shotLedgerBody"></tbody>
          </table>
        </div>
      </section>
    </article>
  </div>"""

    extra_js = f"""  <script>
    const SHOTS = {shots_json};
    let filtered = [...SHOTS];
    let shotIdx = 0;

    function selectShot(i) {{
      if (!filtered.length) return;
      shotIdx = ((i % filtered.length) + filtered.length) % filtered.length;
      const s = filtered[shotIdx];
      const meta = document.getElementById('activeShotMeta');
      meta.classList.add('swapping');
      setTimeout(() => {{
        document.getElementById('activeShotImg').src = s.file;
        document.getElementById('activeShotImg').alt = s.title;
        document.getElementById('activeShotBadge').textContent = s.badge;
        document.getElementById('activeShotTitle').textContent = s.title;
        document.getElementById('activeShotDesc').textContent = s.desc;
        document.getElementById('shotRawLink').href = s.file;
        document.getElementById('shotCounter').textContent = `CAPTURE ${{String(shotIdx + 1).padStart(2, '0')}} / ${{String(filtered.length).padStart(2, '0')}}`;
        document.querySelectorAll('#shotLedgerBody tr').forEach((tr, ri) => tr.classList.toggle('selected', ri === shotIdx));
        meta.classList.remove('swapping');
      }}, 120);
    }}

    function renderShotTable() {{
      const tbody = document.getElementById('shotLedgerBody');
      tbody.innerHTML = filtered.map((s, idx) =>
        `<tr data-idx="${{idx}}" style="cursor:pointer;"><td class="mono c-cyan">${{String(idx + 1).padStart(2, '0')}}</td><td class="mono">${{s.badge}}</td><td><strong>${{s.title}}</strong></td><td class="muted">${{s.desc}}</td></tr>`
      ).join('');
      tbody.querySelectorAll('tr').forEach((tr) => tr.addEventListener('click', () => selectShot(Number(tr.dataset.idx))));
      selectShot(0);
    }}

    document.getElementById('shotFilterTabs').addEventListener('click', (e) => {{
      const btn = e.target.closest('button[data-grp]');
      if (!btn) return;
      document.querySelectorAll('#shotFilterTabs button').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      const g = btn.dataset.grp;
      filtered = g === 'all' ? [...SHOTS] : SHOTS.filter((s) => s.group === g);
      renderShotTable();
    }});
    document.getElementById('shotPrevBtn').addEventListener('click', () => selectShot(shotIdx - 1));
    document.getElementById('shotNextBtn').addEventListener('click', () => selectShot(shotIdx + 1));
    renderShotTable();

    // Live WASM32 Sandbox Activation
    let currentSandbox = '../studio/';
    let sandboxLive = false;
    function mountSandbox(url) {{
      currentSandbox = url;
      document.getElementById('openSandboxFull').href = url;
      if (sandboxLive) {{
        document.getElementById('sandboxMount').innerHTML = `<iframe class="stage-frame" src="${{url}}" title="Live VectorUX WASM32 Sandbox"></iframe>`;
        document.getElementById('sandboxStatus').textContent = `LIVE // Running ${{url}} (0-Import WASM32 + WebGL2)`;
      }} else {{
        const poster = url.includes('ide') ? '../assets/screenshots/ide_01_mission_dashboard.png' : '../assets/screenshots/studio_01_solid.png';
        document.getElementById('sandboxMount').innerHTML = `<img src="${{poster}}" alt="Sandbox preview" style="width:100%;max-height:540px;object-fit:contain;border:1px solid var(--hairline);background:#02050c;display:block;" />`;
      }}
    }}
    document.getElementById('sandboxTabs').addEventListener('click', (e) => {{
      const btn = e.target.closest('button[data-sandbox]');
      if (!btn) return;
      document.querySelectorAll('#sandboxTabs button').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      mountSandbox(btn.dataset.sandbox);
    }});
    document.getElementById('activateSandboxBtn').addEventListener('click', () => {{
      sandboxLive = true;
      mountSandbox(currentSandbox);
    }});
  </script>"""

    return wrap_inner_page(
        title="Interactive Examples & Runtime Captures",
        description="Live WASM32 Pure-Vector 3D Studio, VUX-DSL IDE, and 20 verified screenshots across Atari 520STfm, Flipper Zero, Linux /dev/fb0, WebGL2, and Unreal Engine 5.8.",
        root_prefix="../",
        active="examples",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts=extra_js,
    )


# ---------------------------------------------------------------------------
# Page 4: Archify 5-Mode Interactive Architecture Explorer (/architecture/)
# ---------------------------------------------------------------------------
def build_architecture_page(ledger: dict[str, Any]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    tabs = "".join(
        f'<button class="tab-btn {"active" if idx == 0 else ""}" data-idx="{idx}" type="button">{esc(lbl)}</button>'
        for idx, (_, lbl, _, _, _) in enumerate(ARCHIFY_DIAGRAMS)
    )
    rows = "".join(
        f'<tr><td class="mono c-cyan">{esc(lbl)}</td>'
        f'<td>{esc(summary)}</td>'
        f'<td class="mono" style="font-size:11.5px;">{esc(srcs)}</td>'
        f'<td class="mono"><a href="../{href}" target="_blank" rel="noopener">Fullscreen &rarr;</a></td></tr>'
        for _, lbl, href, summary, srcs in ARCHIFY_DIAGRAMS
    )
    diags_json = json.dumps(
        [{"label": lbl, "href": f"../{href}", "summary": summary, "sources": srcs} for _, lbl, href, summary, srcs in ARCHIFY_DIAGRAMS],
        ensure_ascii=False,
    )
    first = ARCHIFY_DIAGRAMS[0]

    body = f"""  <div class="page-shell full-width">
    <article class="doc-article">
      <section class="doc-section">
        <div class="eyebrow">ARCHIFY SHOWCASE SUITE // <span>5 REPO-GROUNDED INTERACTIVE BLUEPRINTS</span></div>
        <h1>System Architecture &amp; <span class="accent-grad">Dataflow Blueprints</span></h1>
        <p>
          Every diagram below is generated via <strong>Archify (<code>quality: showcase</code>, <code>animation: trace</code>)</strong> against commit <code>1c501b91</code>, verified through <code>validate</code>, <code>deliver</code>, <code>check</code>, and Chromium <code>browser-check</code> with live pan/zoom, guided view toggles, and clickable GitHub source citations.
        </p>

        <div class="tab-rail" id="archExplorerTabs">{tabs}</div>
        <div style="display:flex;justify-content:space-between;align-items:baseline;flex-wrap:wrap;gap:12px;margin-bottom:10px;">
          <p id="archDesc" style="margin:0;max-width:820px;">{esc(first[3])}</p>
          <a class="link-action" id="archFullLink" href="../{first[2]}" target="_blank" rel="noopener">Open Fullscreen SVG &rarr;</a>
        </div>
        <div class="mono muted" id="archSrcLine" style="font-size:11.5px;margin-bottom:12px;">Sources: {esc(first[4])}</div>
        <iframe id="archFrame" class="stage-frame tall" src="../{first[2]}" title="Interactive Archify Diagram"></iframe>
      </section>

      <section class="doc-section">
        <div class="eyebrow">BLUEPRINT INVENTORY // <span>DIRECT LINKS &amp; SOURCE ANCHORS</span></div>
        <div class="table-wrap">
          <table class="ledger-table">
            <thead><tr><th>Blueprint</th><th>Architectural Scope</th><th>Verified Source Anchors</th><th>Open</th></tr></thead>
            <tbody>{rows}</tbody>
          </table>
        </div>
      </section>
    </article>
  </div>"""

    extra_js = f"""  <script>
    const DIAGS = {diags_json};
    document.getElementById('archExplorerTabs').addEventListener('click', (e) => {{
      const btn = e.target.closest('button[data-idx]');
      if (!btn) return;
      document.querySelectorAll('#archExplorerTabs button').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      const d = DIAGS[Number(btn.dataset.idx)];
      const frame = document.getElementById('archFrame');
      frame.style.opacity = '0.25';
      frame.src = d.href;
      frame.onload = () => {{ frame.style.opacity = '1'; }};
      document.getElementById('archDesc').textContent = d.summary;
      document.getElementById('archSrcLine').textContent = 'Sources: ' + d.sources;
      document.getElementById('archFullLink').href = d.href;
    }});
  </script>"""

    return wrap_inner_page(
        title="Archify Architecture Blueprints",
        description="Interactive Archify showcase blueprints for VectorUXFramework: Architecture, Dataflow, VUX-DSL Workflow, Frame Sequence, and Release Lifecycle.",
        root_prefix="../",
        active="architecture",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts=extra_js,
    )


# ---------------------------------------------------------------------------
# Page 5: Full Javadoc-Style Reference Hub (/reference/)
# ---------------------------------------------------------------------------
def build_reference_page(ledger: dict[str, Any], crate_apis: list[dict[str, Any]]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]

    toc_crates = "".join(
        f'<li><a href="#crate-{esc(c[0])}" class="sub">{esc(c[0])}</a></li>'
        for c in CRATE_SPECS
    )

    crate_sections = []
    for (cname, dname, tier, guar, desc), api in zip(CRATE_SPECS, crate_apis):
        c = api["counts"]
        rustdoc_btn = (
            f'<a class="link-action" href="../api/{dname}/index.html">Open Full {esc(cname)} rustdoc &rarr;</a>'
            if dname
            else f'<a class="link-action secondary" href="{REPO_URL}/tree/main/crates/{esc(cname)}" target="_blank" rel="noopener">Browse Source on GitHub &rarr;</a>'
        )
        mod_rows = []
        for m in api["modules"]:
            top_syms = ", ".join(f'<code>{esc(it["name"])}</code>' for it in m["items"][:8])
            if len(m["items"]) > 8:
                top_syms += f' <span class="muted">+{len(m["items"]) - 8} more</span>'
            mod_link = (
                f'<a href="../api/{dname}/{m["name"]}/index.html">{esc(m["name"])}</a>'
                if dname and m["name"] not in ("lib", "main")
                else esc(m["name"])
            )
            mod_rows.append(
                f'<tr>'
                f'<td class="mono c-cyan">{mod_link}</td>'
                f'<td class="mono muted">{m["lines"]} loc &middot; {len(m["items"])} pub</td>'
                f'<td>{esc(m["doc"] or "Module exports")}</td>'
                f'<td style="font-size:12px;">{top_syms or "<span class=muted>internal/re-export</span>"}</td>'
                f'</tr>'
            )

        wasm_block = ""
        if api["wasm_exports"]:
            w_rows = "".join(
                f'<tr><td class="mono c-em">{esc(w["name"])}</td>'
                f'<td class="mono" style="font-size:11.5px;">({esc(w["params"])}) &rarr; {esc(w["ret"])}</td>'
                f'<td>{esc(w["doc"] or ("Line " + w["line"]))}</td></tr>'
                for w in api["wasm_exports"][:40]
            )
            wasm_block = (
                f'<h4>Exported Zero-Import WASM32 C-ABI Functions ({len(api["wasm_exports"])} total)</h4>'
                f'<div class="table-wrap"><table class="ledger-table">'
                f'<thead><tr><th>Export Symbol</th><th>Signature</th><th>Description</th></tr></thead>'
                f'<tbody>{w_rows}</tbody></table></div>'
            )

        crate_sections.append(
            f'<section class="doc-section crate-block" id="crate-{esc(cname)}">'
            f'<div style="display:flex;justify-content:space-between;align-items:baseline;flex-wrap:wrap;gap:12px;">'
            f'<div><div class="eyebrow">{esc(tier)} // <span>{esc(guar)}</span></div>'
            f'<h2 style="margin-bottom:6px;">{esc(cname)}</h2></div>'
            f'{rustdoc_btn}</div>'
            f'<p>{esc(desc)}</p>'
            f'<div class="mono muted" style="font-size:12px;margin-bottom:12px;">'
            f'Lines: <strong>{api["total_lines"]:,}</strong> &middot; '
            f'Structs: <strong>{c["struct"]}</strong> &middot; '
            f'Enums: <strong>{c["enum"]}</strong> &middot; '
            f'Traits: <strong>{c["trait"]}</strong> &middot; '
            f'Public Fns: <strong>{c["fn"]}</strong></div>'
            f'<div class="table-wrap"><table class="ledger-table">'
            f'<thead><tr><th>Module</th><th>Size / Exports</th><th>Summary</th><th>Key Public Symbols</th></tr></thead>'
            f'<tbody>{"".join(mod_rows)}</tbody></table></div>'
            f'{wasm_block}</section>'
        )

    cli_rows = "".join(
        f'<tr><td class="mono c-cyan"><strong>{esc(cmd)}</strong></td>'
        f'<td class="mono" style="font-size:12px;">{esc(usage)}</td>'
        f'<td>{esc(summary)}</td></tr>'
        for cmd, usage, summary in CLI_COMMANDS
    )

    body = f"""  <div class="page-shell">
    <aside class="toc-rail" aria-label="Reference index">
      <div class="toc-title">Javadoc Reference</div>
      <ul class="toc-list">
        <li><a href="#rustdoc-gateway">Full rustdoc Portal (/api/)</a></li>
        <li><a href="#crates-index">10-Crate Symbol Index</a></li>
        {toc_crates}
        <li><a href="#cli-reference">vux CLI (12 Subcommands)</a></li>
      </ul>
    </aside>

    <article class="doc-article">
      <section class="doc-section" id="rustdoc-gateway">
        <div class="eyebrow">JAVADOC-STYLE API DOCUMENTATION // <span>AUTO-EXTRACTED + FULL RUSTDOC</span></div>
        <h1>Complete Crate, CLI &amp; <span class="accent-grad">ABI Reference</span></h1>
        <p>
          This Javadoc-style reference hub indexes every module, struct, enum, trait, function, CLI subcommand, and zero-import WASM32 ABI export straight from <code>crates/*/src/**/*.rs</code>, linked directly to the complete compiler-generated <strong><code>rustdoc</code> HTML documentation</strong> at <code>/api/</code>.
        </p>
        <div class="action-strip">
          <a class="link-action" href="../api/">Browse Full rustdoc Index (/api/) &rarr;</a>
          <a class="link-action secondary" href="../api/vux_math/index.html">vux_math</a>
          <a class="link-action secondary" href="../api/vux_font/index.html">vux_font</a>
          <a class="link-action secondary" href="../api/vux_bsp/index.html">vux_bsp</a>
          <a class="link-action secondary" href="../api/vux_render/index.html">vux_render</a>
          <a class="link-action secondary" href="../api/vux_dsl/index.html">vux_dsl</a>
        </div>
        <div style="margin-top:18px;">
          <input class="inline-input" id="refFilter" type="text" placeholder="Filter modules, structs, traits, functions, or CLI commands..." />
        </div>
      </section>

      <div id="crates-index">
        {"".join(crate_sections)}
      </div>

      <section class="doc-section" id="cli-reference">
        <div class="eyebrow">UNIFIED HOST TOOLING // <span>crates/vux-cli/src/main.rs</span></div>
        <h2><code>vux</code> Command-Line Interface (12 Subcommands)</h2>
        <div class="table-wrap">
          <table class="ledger-table">
            <thead><tr><th>Subcommand</th><th>Invocation</th><th>Capability</th></tr></thead>
            <tbody>{cli_rows}</tbody>
          </table>
        </div>
      </section>
    </article>
  </div>"""

    extra_js = """  <script>
    const rf = document.getElementById('refFilter');
    if (rf) {
      rf.addEventListener('input', () => {
        const q = rf.value.trim().toLowerCase();
        document.querySelectorAll('.doc-article tbody tr').forEach((tr) => {
          tr.style.display = tr.textContent.toLowerCase().includes(q) ? '' : 'none';
        });
      });
    }
  </script>"""

    return wrap_inner_page(
        title="API, CLI & ABI Reference",
        description="Complete Javadoc-style module and symbol reference across all 10 VectorUX Rust crates, 12 vux CLI subcommands, and WASM32 C-ABI exports.",
        root_prefix="../",
        active="reference",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts=extra_js,
    )


# ---------------------------------------------------------------------------
# Page 6: Branded /api/index.html Landing Index into Generated rustdoc
# ---------------------------------------------------------------------------
def build_api_landing_page(ledger: dict[str, Any], crate_apis: list[dict[str, Any]]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    rows = []
    for (cname, dname, tier, guar, desc), api in zip(CRATE_SPECS, crate_apis):
        if not dname:
            continue
        c = api["counts"]
        rows.append(
            f'<tr>'
            f'<td class="mono c-cyan"><strong><a href="{dname}/index.html">{esc(dname)}</a></strong></td>'
            f'<td class="mono">{esc(cname)} &middot; {esc(guar)}</td>'
            f'<td class="mono">{c["struct"]} structs / {c["enum"]} enums / {c["trait"]} traits / {c["fn"]} fns</td>'
            f'<td>{esc(desc)}</td>'
            f'</tr>'
        )
    body = f"""  <div class="page-shell full-width">
    <article class="doc-article">
      <section class="doc-section">
        <div class="eyebrow">COMPILER-GENERATED RUSTDOC // <span>8 WORKSPACE CRATES &middot; 0 WARNINGS</span></div>
        <h1>VectorUX <span class="accent-grad">rustdoc API Portal</span></h1>
        <p>
          Select any workspace crate below to enter the full Javadoc-style <code>rustdoc</code> HTML documentation with cross-crate search, trait implementor lists, and syntax-highlighted source navigation.
        </p>
        <div class="table-wrap">
          <table class="ledger-table">
            <thead><tr><th>rustdoc Module</th><th>Crate &amp; Guarantee</th><th>Public API Surface</th><th>Summary</th></tr></thead>
            <tbody>{"".join(rows)}</tbody>
          </table>
        </div>
        <div class="action-strip">
          <a class="link-action" href="vux_math/index.html">Start at vux_math &rarr;</a>
          <a class="link-action secondary" href="../reference/">Back to Unified Reference Hub</a>
        </div>
      </section>
    </article>
  </div>"""
    return wrap_inner_page(
        title="rustdoc API Portal",
        description="Full compiler-generated rustdoc API documentation for all 8 VectorUXFramework workspace crates.",
        root_prefix="../",
        active="api",
        body_html=body,
        ledger_sha=root_sha,
    )


# ---------------------------------------------------------------------------
# Page 7: Scientific Whitepaper + KaTeX + SVG Figures + Lean 4 + Ledger (/whitepaper/)
# ---------------------------------------------------------------------------
def build_whitepaper_page(ledger: dict[str, Any], lean_files: list[dict[str, Any]]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    md_text = (ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md").read_text(encoding="utf-8")
    wp_html, toc = render_whitepaper_markdown(md_text)

    toc_html = "".join(
        f'<li><a href="#{esc(hid)}" class="{"sub" if lvl == 3 else ""}">{esc(lbl)}</a></li>'
        for lvl, hid, lbl in toc
    )

    # Interactive Publication SVG Figures Strip
    fig_defs = [
        ("figures/fig1_compression_comparison.svg", "Figure 1 — VUXB v1.0 0-ULP Lossless Compression vs. JSON, CBOR & C zlib"),
        ("figures/fig2_rate_distortion_curves.svg", "Figure 2 — Closed-Loop BFOS Rate-Distortion Pareto Frontier Across Corpora"),
        ("figures/fig3_zoom_ram_scaling.svg", "Figure 3 — Analytical Zoom RAM Scaling (0 B Growth vs. 962.67x Mesh Explosion)"),
        ("figures/fig4_armv6m_flash_footprint.svg", "Figure 4 — Bare-Metal ARMv6-M (thumbv6m) Flash & SRAM Footprint Audit"),
    ]
    figs_html = "".join(
        f'<figure class="wp-figure"><img src="{src}" alt="{esc(cap)}" loading="lazy" /><figcaption>{esc(cap)}</figcaption></figure>'
        for src, cap in fig_defs
    )

    # Lean 4 interactive viewer
    lean_tabs = "".join(
        f'<button class="tab-btn {"active" if idx == 0 else ""}" data-lean="{idx}" type="button">{esc(lf["name"])} ({len(lf["theorems"])} thm)</button>'
        for idx, lf in enumerate(lean_files)
    )
    lean_json = json.dumps(
        [{"name": lf["name"], "rel": lf["rel"], "theorems": len(lf["theorems"]), "sorry": lf["sorry"], "source": lf["source"]} for lf in lean_files],
        ensure_ascii=False,
    )
    total_thms = sum(len(lf["theorems"]) for lf in lean_files)
    total_sorry = sum(lf["sorry"] for lf in lean_files)
    first_lean = lean_files[0]

    # Sealed Cryptographic Proof Ledger Table
    ledger_rows = "".join(
        f'<tr><td class="mono c-cyan">{esc(f["path"])}</td>'
        f'<td class="mono">{f["bytes"]:,} B</td>'
        f'<td class="mono muted" style="font-size:11.5px;">{esc(f["sha256"])}</td></tr>'
        for f in ledger.get("files", [])
    )

    body = f"""  <div class="page-shell">
    <aside class="toc-rail" aria-label="Whitepaper table of contents">
      <div class="toc-title">Whitepaper Contents</div>
      <ul class="toc-list">
        {toc_html}
        <li><a href="#publication-figures">Publication SVG Figures</a></li>
        <li><a href="#lean4-corpus">Lean 4 Formal Corpus</a></li>
        <li><a href="#sealed-ledger">Sealed SHA-256 Ledger</a></li>
      </ul>
    </aside>

    <article class="doc-article" id="whitepaperBody">
      <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;padding-bottom:18px;border-bottom:1px solid var(--hairline);margin-bottom:24px;">
        <div class="mono c-em" style="font-size:11.5px;">VERIFIED PUBLICATION READER // KATEX MATH + IEEEtran PDF + LEAN 4 + SHA-256 LEDGER</div>
        <div class="action-strip" style="margin-top:0;">
          <a class="link-action" href="vectorux_whitepaper.pdf">Download IEEEtran PDF (1.59 MB)</a>
          <a class="link-action secondary" href="VECTORUX_WHITEPAPER.md">Raw Markdown</a>
          <a class="link-action secondary" href="../proofs/ledger_manifest.json">Proof Manifest JSON</a>
        </div>
      </div>

      {wp_html}

      <section class="doc-section" id="publication-figures">
        <div class="eyebrow">VECTOR PUBLICATION PLATES // <span>NATIVE SVG FIGURES</span></div>
        <h2>Empirical Benchmark Figures (Fig. 1&ndash;4)</h2>
        {figs_html}
      </section>

      <section class="doc-section" id="lean4-corpus">
        <div class="eyebrow">MACHINE-CHECKED PROOFS // <span>{len(lean_files)} LEAN 4 MODULES &middot; {total_thms} THEOREMS &middot; {total_sorry} SORRY</span></div>
        <h2>Lean 4 Formal Verification Corpus (<code>formal/lean/SVGUIFormal/</code>)</h2>
        <div class="tab-rail" id="leanTabs">{lean_tabs}</div>
        <div class="mono c-em" id="leanMeta" style="font-size:12px;margin-bottom:10px;">{esc(first_lean["rel"])} &middot; {len(first_lean["theorems"])} theorems/lemmas &middot; {first_lean["sorry"]} sorry</div>
        <pre class="code-strip" id="leanCode" style="max-height:460px;overflow:auto;">{esc(first_lean["source"])}</pre>
      </section>

      <section class="doc-section" id="sealed-ledger">
        <div class="eyebrow">CRYPTOGRAPHIC EVIDENCE CHAIN // <span>{len(ledger.get("files", []))} SEALED ARTIFACTS</span></div>
        <h2>Deterministic SHA-256 Proof Ledger</h2>
        <p class="mono" style="font-size:12.5px;">
          Root Digest: <strong class="c-cyan">{esc(root_sha)}</strong> &middot; Verify locally via <code>vux whitepaper verify</code>
        </p>
        <div style="margin:10px 0;">
          <input class="inline-input" id="ledgerFilter" type="text" placeholder="Filter {len(ledger.get('files', []))} sealed proof files..." />
        </div>
        <div class="table-wrap" style="max-height:460px;overflow-y:auto;">
          <table class="ledger-table" id="ledgerTable">
            <thead><tr><th>Artifact Path</th><th>Size</th><th>SHA-256 Digest</th></tr></thead>
            <tbody>{ledger_rows}</tbody>
          </table>
        </div>
      </section>
    </article>
  </div>"""

    extra_head = '<link rel="stylesheet" href="../vendor/katex/katex.min.css" />'
    extra_scripts = f"""  <script src="../vendor/katex/katex.min.js"></script>
  <script src="../vendor/katex/auto-render.min.js"></script>
  <script>
    if (window.renderMathInElement) {{
      window.renderMathInElement(document.getElementById('whitepaperBody'), {{
        delimiters: [
          {{ left: '\\\\[', right: '\\\\]', display: true }},
          {{ left: '\\\\(', right: '\\\\)', display: false }}
        ],
        throwOnError: false
      }});
    }}
    const LEAN_FILES = {lean_json};
    document.getElementById('leanTabs').addEventListener('click', (e) => {{
      const btn = e.target.closest('button[data-lean]');
      if (!btn) return;
      document.querySelectorAll('#leanTabs button').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      const lf = LEAN_FILES[Number(btn.dataset.lean)];
      document.getElementById('leanMeta').textContent = `${{lf.rel}} · ${{lf.theorems}} theorems/lemmas · ${{lf.sorry}} sorry`;
      document.getElementById('leanCode').textContent = lf.source;
    }});
    const lfIn = document.getElementById('ledgerFilter');
    if (lfIn) {{
      lfIn.addEventListener('input', () => {{
        const q = lfIn.value.trim().toLowerCase();
        document.querySelectorAll('#ledgerTable tbody tr').forEach((tr) => {{
          tr.style.display = tr.textContent.toLowerCase().includes(q) ? '' : 'none';
        }});
      }});
    }}
  </script>"""

    return wrap_inner_page(
        title="Scientific Whitepaper & Formal Proofs",
        description="Complete VectorUX Scientific Whitepaper with KaTeX mathematical typesetting, SVG figures, IEEEtran PDF, Lean 4 formal proofs, and sealed SHA-256 ledger.",
        root_prefix="../",
        active="whitepaper",
        body_html=body,
        ledger_sha=root_sha,
        extra_head=extra_head,
        extra_scripts=extra_scripts,
    )


# ---------------------------------------------------------------------------
# Search Index Builder (assets/search-index.json)
# ---------------------------------------------------------------------------
def build_search_index(crate_apis: list[dict[str, Any]], whatwg: dict[str, Any], lean_files: list[dict[str, Any]]) -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = [
        {"title": "Home — 3D Spatial Portal & Custom GLSL Shaders", "category": "PORTAL", "url": "", "summary": "5 interactive Three.js 3D worlds, Fresnel/Thermal shaders, hardware monolith ring, crate constellation.", "featured": True},
        {"title": "Progressive Guide — All Audiences to Bare-Metal", "category": "GUIDE", "url": "guide/", "summary": "The Vector Law, 5 display classes, vux-font, OKLCH, 199 HTML specs, Q16.16 vs det_f64, Atari 520STfm.", "featured": True},
        {"title": "Interactive Examples & 20 Multi-Runtime Captures", "category": "EXAMPLES", "url": "examples/", "summary": "Live WASM32 Studio & VUX-DSL IDE sandboxes + Atari 520STfm, Flipper Zero, Linux OS, UE 5.8.", "featured": True},
        {"title": "Archify 5-Mode Interactive Blueprints", "category": "ARCHITECTURE", "url": "architecture/", "summary": "Architecture, Dataflow, VUX-DSL Workflow, Frame Sequence & Release Lifecycle SVG blueprints.", "featured": True},
        {"title": "Javadoc-Style Reference Hub (10 Crates + CLI + ABI)", "category": "REFERENCE", "url": "reference/", "summary": "Auto-extracted modules, structs, traits, functions, 12 vux CLI commands & WASM32 exports.", "featured": True},
        {"title": "Full rustdoc HTML Documentation (/api/)", "category": "RUSTDOC", "url": "api/", "summary": "Compiler-generated Rust API documentation for all 8 workspace crates.", "featured": True},
        {"title": "Scientific Whitepaper (KaTeX + IEEEtran PDF + Lean 4)", "category": "WHITEPAPER", "url": "whitepaper/", "summary": "Complete formal proofs, 4 publication SVG figures, 8 Lean 4 modules, 51-file SHA-256 ledger.", "featured": True},
        {"title": "Live Pure-Vector 3D Studio (DIR-05 WebGL2)", "category": "SANDBOX", "url": "studio/", "summary": "Zero HTML/CSS UI, 0-import WASM32, 0-bit WebGL2 depth buffer.", "featured": True},
        {"title": "Live Pure-Vector VUX-DSL IDE", "category": "SANDBOX", "url": "ide/", "summary": "Zero-DOM WebGL2 VUX-DSL code editor with IntelliSense and live preview.", "featured": True},
    ]

    for _, lbl, href, summary, _ in ARCHIFY_DIAGRAMS:
        items.append({"title": f"Archify: {lbl}", "category": "ARCHIFY", "url": href, "summary": summary, "featured": False})

    for (cname, dname, _, guar, desc), api in zip(CRATE_SPECS, crate_apis):
        url = f"api/{dname}/index.html" if dname else f"reference/#crate-{cname}"
        items.append({"title": cname, "category": f"CRATE ({guar})", "url": url, "summary": desc, "featured": False})
        for m in api["modules"]:
            if m["name"] in ("lib", "main"):
                continue
            murl = f"api/{dname}/{m['name']}/index.html" if dname else f"reference/#crate-{cname}"
            items.append({"title": f"{cname}::{m['name']}", "category": "MODULE", "url": murl, "summary": m["doc"] or f"{len(m['items'])} public symbols", "featured": False})
            for sym in m["items"][:12]:
                items.append({"title": f"{cname}::{m['name']}::{sym['name']}", "category": sym["kind"].upper(), "url": murl, "summary": sym["doc"], "featured": False})

    for cmd, usage, summary in CLI_COMMANDS:
        items.append({"title": f"vux {cmd}", "category": "CLI", "url": "reference/#cli-reference", "summary": f"{usage} — {summary}", "featured": False})

    for lf in lean_files:
        items.append({"title": f"Lean 4: {lf['name']}", "category": "FORMAL PROOF", "url": "whitepaper/#lean4-corpus", "summary": f"{len(lf['theorems'])} theorems/lemmas, {lf['sorry']} sorry", "featured": False})

    for el in whatwg.get("elements", []):
        items.append({"title": f"<{el['tag']}> HTML Element", "category": "HTML 199", "url": "guide/#html199", "summary": f"{el.get('description', '')} ({el.get('interface', '')})", "featured": False})

    return items


# ---------------------------------------------------------------------------
# Main Build Entrypoint
# ---------------------------------------------------------------------------
def build_site(doc_dir: Path, out_dir: Path) -> None:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    ledger = json.loads((ROOT / "proofs" / "ledger_manifest.json").read_text(encoding="utf-8"))
    whatwg = json.loads((ROOT / "docs" / "specs" / "whatwg_html_elements.json").read_text(encoding="utf-8"))
    crate_apis = [extract_crate_api(c[0], c[1]) for c in CRATE_SPECS]
    lean_files = extract_lean_corpus()

    # 1. Static portal CSS/JS & vendor bundles
    for fname in ("styles.css", "search.js", "ambient-shader.js", "home-3d.js"):
        shutil.copy2(PORTAL_DIR / fname, out_dir / fname)
    shutil.copytree(PORTAL_DIR / "vendor", out_dir / "vendor")

    # 2. Finalized Archify Showcase HTML diagrams
    (out_dir / "diagrams").mkdir(parents=True, exist_ok=True)
    for _, _, rel_href, _, _ in ARCHIFY_DIAGRAMS:
        src_html = PORTAL_DIR / rel_href
        if not src_html.is_file():
            raise FileNotFoundError(f"Missing finalized Archify diagram: {src_html}")
        shutil.copy2(src_html, out_dir / rel_href)

    # 3. Verified multi-runtime screenshots
    shots_out = out_dir / "assets" / "screenshots"
    shots_out.mkdir(parents=True, exist_ok=True)
    for dest_name, rel_src, *_ in SCREENSHOT_MANIFEST:
        src_png = ROOT / rel_src
        if not src_png.is_file():
            raise FileNotFoundError(f"Missing verified screenshot: {src_png}")
        shutil.copy2(src_png, shots_out / dest_name)

    # 4. Untouched DIR-05 Studio (/studio/) and Live DSL IDE (/ide/)
    (out_dir / "studio").mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "studio" / "index.html", out_dir / "studio" / "index.html")
    shutil.copy2(ROOT / "studio" / "vux_wasm_shim.wasm", out_dir / "studio" / "vux_wasm_shim.wasm")

    (out_dir / "ide").mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "studio" / "dsl_ide.html", out_dir / "ide" / "index.html")
    shutil.copy2(ROOT / "studio" / "vux_wasm_shim.wasm", out_dir / "ide" / "vux_wasm_shim.wasm")

    # 5. Whitepaper PDF, raw Markdown, and SVG figures
    wp_out = out_dir / "whitepaper"
    (wp_out / "figures").mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "docs" / "whitepaper" / "vectorux_whitepaper.pdf", wp_out / "vectorux_whitepaper.pdf")
    shutil.copy2(ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md", wp_out / "VECTORUX_WHITEPAPER.md")
    for svg in sorted((ROOT / "docs" / "whitepaper" / "figures").glob("*.svg")):
        shutil.copy2(svg, wp_out / "figures" / svg.name)

    # 6. Cryptographic proof ledger & ADR receipts
    proofs_out = out_dir / "proofs"
    (proofs_out / "adr").mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "proofs" / "ledger_manifest.json", proofs_out / "ledger_manifest.json")
    shutil.copy2(ROOT / "proofs" / "whitepaper_pdf_build.json", proofs_out / "whitepaper_pdf_build.json")
    for adr_json in sorted((ROOT / "proofs" / "adr").glob("*.json")):
        shutil.copy2(adr_json, proofs_out / "adr" / adr_json.name)

    # 7. Full generated rustdoc API HTML (/api/)
    api_out = out_dir / "api"
    if not doc_dir.is_dir() or not (doc_dir / "vux_math" / "index.html").is_file():
        raise FileNotFoundError(
            f"Missing rustdoc output in {doc_dir}. Run `cargo doc --workspace --no-deps` first."
        )
    shutil.copytree(doc_dir, api_out)
    write_utf8(api_out / "index.html", build_api_landing_page(ledger, crate_apis))

    # 8. Render all portal HTML pages
    write_utf8(out_dir / "index.html", build_home_page(ledger, crate_apis))
    write_utf8(out_dir / "guide" / "index.html", build_guide_page(ledger, whatwg))
    write_utf8(out_dir / "examples" / "index.html", build_examples_page(ledger))
    write_utf8(out_dir / "architecture" / "index.html", build_architecture_page(ledger))
    write_utf8(out_dir / "reference" / "index.html", build_reference_page(ledger, crate_apis))
    write_utf8(wp_out / "index.html", build_whitepaper_page(ledger, lean_files))

    # 9. Search index & .nojekyll
    search_items = build_search_index(crate_apis, whatwg, lean_files)
    write_utf8(out_dir / "assets" / "search-index.json", json.dumps(search_items, ensure_ascii=False, separators=(",", ":")))
    write_utf8(out_dir / ".nojekyll", "")

    total_files = sum(1 for p in out_dir.rglob("*") if p.is_file())
    print(
        f"DOCS SITE BUILT: {out_dir} | {total_files} files | "
        f"{len(SCREENSHOT_MANIFEST)} screenshots | {len(ARCHIFY_DIAGRAMS)} Archify blueprints | "
        f"{len(search_items)} search entries | 8 rustdoc crates"
    )


def main() -> int:
    ap = argparse.ArgumentParser(description="Build VectorUXFramework GitHub Pages portal.")
    ap.add_argument("--doc-dir", type=Path, default=ROOT / "target" / "doc", help="Path to cargo doc output directory")
    ap.add_argument("--out", type=Path, default=ROOT / "_site", help="Destination static site directory")
    args = ap.parse_args()
    build_site(args.doc_dir.resolve(), args.out.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
