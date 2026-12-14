#!/usr/bin/env python3
"""
VectorUXFramework v0.1.0 — Deterministic GitHub Pages Documentation Portal Builder.

Pure Python 3.12 stdlib (zero external pip dependencies).
Builds `_site/` containing:
  - /               : 6-World Three.js 3D + Custom GLSL Shaders + Ease-In-Out Portal (incl. World 06 Course)
  - /guide/         : Progressive Anywhere-Runtime Guide (All Audiences -> Embedded/Bare-Metal)
  - /course/        : Interactive Laymen Training Course — Module 1: Atomics of VectorUX (7 Live Labs)
  - /atari/         : Live Web Hatari v2.6.1 Atari 520STfm / 1040ST Emulator (Shadow Dojo OS v2.5.0)
  - /flipper/       : Live Flipper Zero Hardware Web Emulator (#![no_std] Q16.16 Rust WASM)
  - /examples/      : Live WASM32 Playgrounds + 20 Verified Multi-Runtime Hardware Captures
  - /architecture/  : 5 Validated Repo-Backed Archify Showcase Blueprints
  - /reference/     : Auto-Extracted Document Reference (11 Public Crates + 9 CLI Subcommands)
  - /api/           : Full cargo rustdoc HTML documentation for all 11 workspace crates
  - /whitepaper/    : Full Scientific Whitepaper (KaTeX Math + SVG Figures + IEEEtran PDF + Lean 4 + Sealed Ledger)
  - /studio/        : Untouched DIR-05 Zero-HTML/CSS WebGL2 Pure-Vector Studio
  - /ide/           : Untouched DIR-05 Pure-Vector Live VUX-DSL IDE
  - /splats/        : Live 4-Layer Planetary Gaussian Splat Observatory (Zero-CDN WebGL2 HDR16F, 0 B Z-Buf)
  - /lumina/        : Photorealistic 3D Gaussian Splatting Optical Lens (44k EWA Splats, 34.41 dB, 0 B Z-Buf)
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
    ("vux-math", "vux_math", "Tier-0 Kernel", "no_std · 0 unsafe", "Q16.16/Q2.30 fixed-point, pure-Rust det_f64, SDFs, EWA/2DGS Gaussian splats, RK4, kinematics, OKLCH, SHA-256"),
    ("vux-font", "vux_font", "Tier-0 Kernel", "no_std · 0 unsafe", "486-glyph Dual-Mode analytical vector font (6,088 B Mode 1 ROM + Mode 2 Beziers, BiDi)"),
    ("vux-bsp", "vux_bsp", "Tier-0 Kernel", "no_std · 0 unsafe", "Two-Tier N-D VUXB BFOS rate-distortion codec, .vuxs spatial splat tree, Stiefel Pade(13) projector, 0 B Render BSP"),
    ("vux-html", "vux_html", "Tier-0 Kernel", "no_std · 0 unsafe", "Complete 199-spec zero-raster WHATWG HTML + SVG 2.0 + MathML Core compiler & 87 HCI patterns"),
    ("vux-render", "vux_render", "Tier-0 Kernel", "no_std · 0 unsafe", "7 Zero-Z backends (WebGL2 SDF, RGB, 1-Bit Mono, Braille TTY, SVG, HPGL-2, Canvas2D) incl. splat_render, Screen SoR"),
    ("vux-dsl", "vux_dsl", "Tier-0 Kernel", "no_std · 0 unsafe", "Zero-unsafe VUX-DSL lexer, parser, compiler (incl. splat_view), bounded bytecode VM, NavFSM, IntelliSense & IDE"),
    ("vux-runtime", "vux_runtime", "Tier-1 Native Runtime", "std · 0 unsafe", "Production native UI runtime combining Taffy, Parley, Vello, AccessKit & 4-pass 0 B Z-buf wgpu 30 splat/UI compositor"),
    ("vux-splat", "vux_splat", "Tier-1 Clean-Room Codecs", "std · 0 external deps · 0 unsafe", "Clean-room .ply, .spz v1–v3, ratified KHR_gaussian_splatting .glb, RFC 1951/1952 gzip & 2DGS image fitter (.vux-gs2d)"),
    ("vux-genui", "vux_genui", "Tier-2 Verified GenUI", "std · 0 unsafe", "A2UI v1.0 (SplatView + INV-SPLAT-01..04), AG-UI streaming + JSON-Patch, MCP Apps & Pre-Render Verification Gate"),
    ("vux-cli", "vux", "Tier-2 Developer CLI", "std · 0 unsafe", "Unified vux developer CLI (9 subcommands incl. splat), LSP 3.17 language server, hardware simulator & dev server"),
    ("vux-desktop", "vux_desktop", "Host Runtime", "std · 0 unsafe", "Native desktop & Linux /dev/fb0 pure-vector OS compositor with 8 built-in apps"),
]

# Internal whitepaper / audit modules excluded from public developer API & CLI docs
INTERNAL_CRATE_MODULES: dict[str, set[str]] = {
    "vux-cli": {"whitepaper", "verify_adrs", "elf_audit", "datasets"},
}
INTERNAL_CRATE_TOKENS = (
    "vux-thumb-harness",
    "vux-wasm-shim",
    "verify_adrs",
    "elf_audit",
)

ARCHIFY_DIAGRAMS = [
    ("arch", "01 · System Architecture", "diagrams/anywhere-runtime-architecture.html", "Public workspace crates & 4 Anywhere Runtime execution classes with repo-pinned source citations and zero-unsafe boundaries.", "crates/vux-math/src/lib.rs · crates/vux-bsp/src/lib.rs · crates/vux-render/src/backend.rs"),
    ("dataflow", "02 · Render Dataflow", "diagrams/render-pipeline-dataflow.html", "End-to-end pure-vector dataflow from HTML 199 & VUX-DSL through SceneIR, vux-font, Exact N-D BSP, VUXB codec, and Dual Arithmetic into 6 backends.", "crates/vux-html/src/scene_ir.rs · crates/vux-bsp/src/render_bsp.rs · crates/vux-render/src/webgl2_sdf.rs"),
    ("workflow", "03 · VUX-DSL Workflow", "diagrams/vux-dsl-compile-workflow.html", "Deterministic lexing, static scope resolution, fuel-bounded bytecode VM execution, cross-ISA SHA-256 parity, and live IDE/LSP diagnostics.", "crates/vux-dsl/src/compiler.rs · crates/vux-dsl/src/vm.rs · crates/vux-cli/src/dsl_lsp.rs"),
    ("sequence", "04 · Frame Sequence", "diagrams/runtime-frame-sequence.html", "Complete DIR-05 120 FPS pure-vector frame call chain across single <canvas>, WASM32 runtime, DSL engine, Render-BSP, and WebGL2 SDF.", "studio/index.html · crates/vux-dsl/src/vm.rs · crates/vux-render/src/webgl2_sdf.rs"),
    ("lifecycle", "05 · Verification Lifecycle", "diagrams/document-release-lifecycle.html", "Cryptographic verification and release pipeline from BMAD Specs & Lean 4 through Rust CI, Cross-ISA Parity, Sealed SHA-256 Ledger, and Release v0.1.0.", "formal/lean/SVGUIFormal/Geometry.lean · proofs/ledger_manifest.json · .github/workflows/release.yml"),
]

# Source screenshots staged into _site/assets/screenshots/ (100% original copyright-free captures)
SCREENSHOT_MANIFEST = [
    ("atari_splash_solid.png", "docs/portal/assets/screenshots/atari_splash_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Shadow Dojo OS v2.5.0 Splash (Solid Vector)", "Live Hatari 2.6.1 capture on 8 MHz Motorola 68000 (512 KiB ST-RAM): analytical Hannya Mask, SSP hex crest, and runtime vux-font stroke synthesis."),
    ("atari_splash_wire.png", "docs/portal/assets/screenshots/atari_splash_wire.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Global F6 Vector Wireframe Splash", "Live global F6 Wireframe mode exposing exact stroke geometry on 1985 16-bit MC68000 hardware with zero FPU."),
    ("atari_cli_solid.png", "docs/portal/assets/screenshots/atari_cli_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Shadow Dojo OS v2.5.0 Dual-Logo CLI Shell", "Interactive bare-metal command prompt with dual analytical emblems (640x200x2bpp) running live inside /atari/."),
    ("atari_maze3d_solid.png", "docs/portal/assets/screenshots/atari_maze3d_solid.png", "atari", "Class 1A · Q12 DDA 3D", "Atari 520STfm — Dojo 3D Labyrinth (Q12 Integer DDA Raycaster)", "Walkable 3D labyrinth with wall sliding and live minimap in pure 32-bit Q12 fixed-point integer math and 0-byte Z-buffer."),
    ("atari_bsp3d_solid.png", "docs/portal/assets/screenshots/atari_bsp3d_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — VectorUX Tier-0 3D Showcase Hub (Solid)", "0-byte Z-buffer exact painter's-order 3D demo launcher running live on an 8 MHz Motorola 68000."),
    ("atari_bsp3d_wire.png", "docs/portal/assets/screenshots/atari_bsp3d_wire.png", "atari", "Class 1A · MC68000", "Atari 520STfm — 3D Showcase Hub (Global F6 Wireframe)", "Pure-integer Q16.16/Q2.30 3D wireframe projection rendered directly into 32 KB Atari ST Shifter VRAM."),
    ("atari_sm124_mono.png", "docs/portal/assets/screenshots/atari_sm124_mono.png", "atari", "Class 1A · 1-Bit Mono", "Atari 1040ST SM124 Monochrome (640x400 1-Bit)", "Automatic 1-bit paper-white monochrome vector fallback on Atari SM124 high-resolution CRT."),
    ("flipper_wasm_maze.png", "docs/portal/assets/screenshots/flipper_wasm_maze.png", "embedded", "Class 1A · Flipper Zero", "Flipper Zero Live WASM — 3D Raycast Maze (128x64 ST7567)", "Real #![no_std] Q16.16 Rust showcase rendering a walkable 3D maze + minimap into 1,024-byte 1-bit LCD VRAM (/flipper/)."),
    ("flipper_wasm_bsp.png", "docs/portal/assets/screenshots/flipper_wasm_bsp.png", "embedded", "Class 1A · Flipper Zero", "Flipper Zero Live WASM — 3D BSP Occlusion Viewer", "Zero-Z-buffer 3D BSP scene with analytical vux-font HUD running live on our browser Flipper Zero emulator."),
    ("flipper_sim_native.png", "proofs/ue_editor/hardware_matrix/flipper-zero/sim_frame.png", "embedded", "Class 1A · ARMv6-M", "Flipper Zero Hardware Profile Simulator (Class 1A)", "Bare-metal ARM Cortex-M0+ profile: 25,891 B Flash, 1,040 B SRAM, 0 soft-float symbols."),
    ("braille_tty_sim.png", "proofs/ue_editor/hardware_matrix/braille-tty/sim_frame.png", "embedded", "Class 0 · Braille TTY", "Unicode Braille Terminal (U+2800..U+28FF)", "Class 0 VT100/Kitty terminal renderer fitting inside <= 8,192 B UTF-8 frames."),
    ("studio_01_solid.png", "proofs/renders/studio_01_solid.png", "web", "Class 3 · WASM32 WebGL2", "Pure-Vector 3D Studio — Solid Analytical SDF", "Zero HTML/CSS DOM UI, 0 WASM host imports, 0-bit WebGL2 depth buffer (DIR-05)."),
    ("studio_02_occluded_wire.png", "proofs/renders/studio_02_occluded_wire.png", "web", "Class 3 · WASM32 WebGL2", "Pure-Vector 3D Studio — Occluded BSP Wireframe", "Exact Render-BSP hidden-line occlusion wireframe with 0 depth fighting."),
    ("studio_05_stiefel16d_solid.png", "proofs/renders/studio_05_stiefel16d_solid.png", "web", "Class 3 · N-D Stiefel", "16-D Stiefel Manifold Live Geodesic Projection", "Higham Pade(13) geodesic rotation slicing 16-dimensional VUXB data into 3D."),
    ("studio_06_vuxfont_mode2_wire.png", "proofs/renders/studio_06_vuxfont_mode2_wire.png", "web", "Class 3 · vux-font Mode 2", "Dual-Mode Analytical Vector Font (Mode 2 Quadratic Beziers)", "GPU banded winding evaluation directly from mathematical quadratic curves with 0 font atlases."),
    ("studio_07_webui_live_html_2d.png", "proofs/renders/studio_07_webui_live_html_2d.png", "web", "Class 3 · HTML 199", "Zero-Raster Live HTML5 + SVG + MathML Compiler (2D)", "Compiles semantic HTML5 forms, tables, SVG 2.0, and MathML Core directly into pure WebGL2 vector geometry."),
    ("studio_09_cyber_crt_eurostile.png", "proofs/renders/studio_09_cyber_crt_eurostile.png", "web", "Class 3 · HTML5 -> 3D BSP", "Live HTML5-to-3D Exploded BSP Stack (Cyber CRT Shader)", "Zero-DOM WebGL2 3D exploded HTML layer view proving 0 occlusion inversions and 0-bit depth buffer."),
    ("splats_multimodal_global.png", "docs/portal/assets/screenshots/splats_multimodal_global.png", "web", "Class 3 · Gaussian Splats", "4-Layer Planetary Gaussian Splat Observatory (Globe 3D)", "Zero-CDN HDR16F 0-byte Z-buffer WebGL2 demo fusing NSF NOIRLab light contamination, USGS M4.5+ seismic depth, NOAA SWPC OVATION oval, and 14 observatory laser beacons (/splats/)."),
    ("splats_cross_section_slab.png", "docs/portal/assets/screenshots/splats_cross_section_slab.png", "web", "Class 3 · Gaussian Splats", "Above-Sky Aurora vs. Below-Crust Seismic Cross-Section Slab", "Interactive 0-byte Z-buffer cross-section showing skyward aurora curtains & observatory sightline lasers above 0 km crust and inward -652 km subduction needles below (/splats/)."),
    ("lumina_photorealistic_3dgs.png", "docs/portal/assets/screenshots/lumina_photorealistic_3dgs.png", "web", "Class 3 · 2.5D-Lifted 3DGS", "VectorUX Lumina — 44,015 Oriented 3D Gaussian Splats (2.5D Depth-Lifted, 34.41 dB)", "Zero-CDN WebGL2 0-byte Z-buffer educational optical demo lifting a Kyoto garden plate via monocular depth into 44,015 oriented 3D Gaussians (488 KB VUXP, 0 textures, SSIM 0.9555) with live f/1.4–f/11 closed-form EWA bokeh (/lumina/)."),
    ("lumina_split_ellipsoids.png", "docs/portal/assets/screenshots/lumina_split_ellipsoids.png", "web", "Class 3 · Photorealistic 3DGS", "VectorUX Lumina — Split-Curtain Gaussian Ellipsoid Anatomy X-Ray", "Interactive split curtain peeling back the photorealistic Kyoto garden render to reveal the exact oriented 1.45-sigma Gaussian covariance ellipses underneath (/lumina/)."),
    ("vbox_v2_multitask.png", "proofs/distro/vbox_v2_multitask.png", "linux", "Class 1B · Linux /dev/fb0", "VectorUX OS 2.1 — Bare-Metal Linux Desktop", "0 Xorg, 0 Wayland, 0 GTK/Qt, 0 FreeType: 8 pure-vector desktop apps at 13.5 MB RSS."),
    ("vbox_v2_wireframe.png", "proofs/distro/vbox_v2_wireframe.png", "linux", "Class 1B · Linux /dev/fb0", "VectorUX OS 2.1 — Global F2 Desktop X-Ray", "Every OS window, glyph, and scroll surface exposed as analytical curves in /dev/fb0."),
    ("openxr_vr_sim.png", "proofs/ue_editor/hardware_matrix/openxr-vr/sim_frame.png", "xr", "Class 3 · Spatial XR", "OpenXR Spatial VR Hardware Profile Simulator", "Analytical spatial viewport rendered deterministically with 0 raster texture atlases."),
]

# Unfinished-feature and third-party copyright/trademark scrub rules for published _site/
BANNED_PORTAL_TERMS = (
    "presentron",
    "robco",
    "fallout",
    "bethesda",
    "termlink",
    "holotape",
    "nukesweeper",
    "vault-tec",
    "lcars",
    "star trek",
    "okuda",
    "javadoc",
    "vectoruxframework research",
    "systems engineering party",
)

TEXT_SCRUB_PATTERNS: list[tuple[re.Pattern[str], str]] = [
    (re.compile(r",\s*Presentron\s*`?18/18`?\s*(?:&amp;|&)\s*`?PRES-1105`?", re.I), ""),
    (re.compile(r"\badr11_hci_presentron_ptc\.json\b", re.I), "adr11_hci_engine.json"),
    (re.compile(r"\bPresentron\s+PTC\b", re.I), "HCI Engine"),
    (re.compile(r"Presentron"), "HciGraph"),
    (re.compile(r"presentron", re.I), "hci_graph"),
    (re.compile(r"\bStar Trek\s+LCARS\b", re.I), "Tactical Console"),
    (re.compile(r"\bUSS\s+ENTERPRISE\s+LCARS\b", re.I), "TACTICAL BRIDGE CONSOLE"),
    (re.compile(r"PRESET_LCARS_BRIDGE"), "PRESET_TACTICAL_CONSOLE"),
    (re.compile(r"\bOkuda\s+LCARS\b", re.I), "Swept-Frame Console"),
    (re.compile(r"Okuda", re.I), "Swept-Frame"),
    (re.compile(r"lcars-tng-classic", re.I), "tactical-amber-classic"),
    (re.compile(r"lcars-nemesis-blue", re.I), "tactical-ice-blue"),
    (re.compile(r"lcars-red-alert", re.I), "tactical-alert-red"),
    (re.compile(r"lcars-enterprise", re.I), "tactical-bridge"),
    (re.compile(r"lcars-bridge-ops", re.I), "tactical-bridge-ops"),
    (re.compile(r"lcars-engineering-warp", re.I), "tactical-engineering-ops"),
    (re.compile(r"lcars-console", re.I), "tactical-console"),
    (re.compile(r"M_VuxMaster_LCARS"), "M_VuxMaster_Tactical"),
    (re.compile(r"mat_lcars_console"), "mat_tactical_console"),
    (re.compile(r"vux_prim_lcars_elbow"), "vux_prim_swept_elbow"),
    (re.compile(r"LcarsElbowFrame"), "SweptElbowFrame"),
    (re.compile(r"LcarsTacticalSweep"), "TacticalSweep"),
    (re.compile(r"LcarsElbow"), "SweptElbow"),
    (re.compile(r"LcarsConsole"), "TacticalConsole"),
    (re.compile(r"lcars_elbow"), "swept_elbow"),
    (re.compile(r"lcars_bridge"), "tactical_console"),
    (re.compile(r"LCARS"), "TACTICAL"),
    (re.compile(r"Lcars"), "Tactical"),
    (re.compile(r"lcars", re.I), "tactical"),
    (re.compile(r"Star\s+Trek", re.I), "VectorUX"),
    (re.compile(r"ROBCO\s+UOS", re.I), "SHADOW DOJO OS"),
    (re.compile(r"ROBCO", re.I), "SHADOW DOJO"),
    (re.compile(r"Fallout", re.I), "Retro Terminal"),
    (re.compile(r"Bethesda", re.I), "SSP"),
    (re.compile(r"Termlink", re.I), "Dojo Shell"),
    (re.compile(r"Holotape", re.I), "Archive"),
    (re.compile(r"Nukesweeper", re.I), "Mineswp"),
    (re.compile(r"Vault-Tec", re.I), "Shadow Dojo"),
    (re.compile(r"\bJavadoc\b"), "Document Reference"),
    (re.compile(r"javadoc", re.I), "document reference"),
    (re.compile(r'Never use "VectorUXFramework Research\s*(?:&amp;|&|\\&|and)\s*Systems Engineering Party"[^|]*', re.I), "Sole-author attribution enforced across all repository and GitHub Pages content. "),
    (re.compile(r"VectorUXFramework\s+Research\s*(?:&amp;|&|\\&|and)\s*Systems\s+Engineering\s+Party", re.I), "Raul Astudillo Markoch"),
]


def scrub_text(text: str) -> str:
    for rx, repl in TEXT_SCRUB_PATTERNS:
        text = rx.sub(repl, text)
    return text


def is_excluded_symbol(name: str) -> bool:
    low = name.lower()
    return any(tok in low for tok in ("presentron", "lcars", "robco", "fallout", "termlink"))

CLI_COMMANDS = [
    ("compile-html", "vux compile-html <in.html> [--out|-o <out.json>] [--aria <aria.json>]", "Compile any WHATWG HTML + SVG + MathML document into canonical pure-vector SceneIR / VUXB."),
    ("render", "vux render <in.html|showcase> --backend <braille|mono1bit|png|svg|hpgl|canvas2d|webgl2|all> [--out-dir <dir>]", "Render deterministic scenes across all 7 zero-Z display backends with SHA-256 receipts."),
    ("bsp", "vux bsp <compress|encode|decode|query|project|dump-datasets> [args]", "Build Tier-1 N-D VUXB BFOS rate-distortion trees, project via Stiefel Pade(13), and run compressed O(h) queries."),
    ("screen", "vux screen <list|inspect|validate|hash|project|render|export|export-preset> [args]", "Inspect Screen System-of-Record (SoR) frame telemetry and verify geometric invariants."),
    ("dsl", "vux dsl <compile|check|fix|complete|test|journey|render|lsp> [args]", "Compile, check, autofix, test in headless VM, or launch JSON-RPC LSP 3.17 server for .vux programs."),
    ("library", "vux library <catalog|template> [args]", "Enumerate built-in 64 atomic primitives, 48 artifacts, 24 layout templates, and 18 OKLCH themes."),
    ("sim", "vux sim <profiles|run|export-flipper> [args]", "Simulate any of the 13 hardware profiles with exact display axioms and quantization."),
    ("splat", "vux splat <convert|inspect|fit2d|bench> [args]", "Convert/inspect .ply/.spz/.glb/.vuxs, fit 2DGS analytical images, and benchmark wgpu 30 parity."),
    ("serve", "vux serve [target.html|dir|showcase] [--port 8080] [--host 127.0.0.1] [--studio-dir studio]", "Launch local development server for Pure-Vector Studio (/studio/) and Live VUX-DSL IDE (/ide/)."),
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
# Rust Public API Extractor (document reference metadata directly from crates/*)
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

    excluded_mods = INTERNAL_CRATE_MODULES.get(crate_name, set())
    for rs in sorted(src_dir.glob("*.rs")):
        if is_excluded_symbol(rs.stem) or rs.stem in excluded_mods:
            continue
        lines = rs.read_text(encoding="utf-8", errors="replace").splitlines()
        total_lines += len(lines)
        mod_name = rs.stem
        mod_doc = ""
        for ln in lines[:25]:
            s = ln.strip()
            if s.startswith("//!"):
                cand = s[3:].strip()
                if cand and not cand.startswith("#"):
                    mod_doc = scrub_text(cand)
                    break

        items: list[dict[str, Any]] = []
        pending_doc = ""
        for lineno, ln in enumerate(lines, 1):
            stripped = ln.strip()
            if stripped.startswith("///"):
                d = stripped[3:].strip()
                if not pending_doc and d and not d.startswith("#"):
                    pending_doc = scrub_text(d)
                continue
            if stripped.startswith("#[") or not stripped:
                continue

            wm = WASM_EXPORT_RX.match(ln)
            if wm and crate_name == "vux-wasm-shim" and not is_excluded_symbol(wm.group(1)):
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
                    if not is_excluded_symbol(name):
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
        if is_excluded_symbol(lf.stem):
            continue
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
        ("course", "Course", f"{root_prefix}course/"),
        ("atari", "Atari ST", f"{root_prefix}atari/"),
        ("flipper", "Flipper", f"{root_prefix}flipper/"),
        ("examples", "Examples", f"{root_prefix}examples/"),
        ("architecture", "Architecture", f"{root_prefix}architecture/"),
        ("reference", "Reference", f"{root_prefix}reference/"),
        ("api", "API", f"{root_prefix}api/"),
        ("whitepaper", "Whitepaper", f"{root_prefix}whitepaper/"),
        ("splats", "Splats", f"{root_prefix}splats/"),
        ("lumina", "Lumina", f"{root_prefix}lumina/"),
        ("studio", "Studio", f"{root_prefix}studio/"),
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
    drawer_home_block = (
        """      <div class="mobile-drawer-section">
        <div class="mobile-drawer-lbl">3D Stage &amp; Shader Controls</div>
        <div class="mobile-drawer-controls">
          <button class="hud-btn" id="drawerShaderBtn" type="button">Shader: Fresnel SDF</button>
          <button class="hud-btn" id="drawerWireBtn" type="button">DIR-05 Wire: OFF</button>
        </div>
      </div>
      <div class="mobile-drawer-section">
        <div class="mobile-drawer-lbl">Jump to 3D Spatial World</div>
        <div class="mobile-worlds-grid">
          <a href="#world-01" class="active" data-world="0" data-jump="0">01 &middot; Equation</a>
          <a href="#world-02" data-world="1" data-jump="1">02 &middot; Anywhere</a>
          <a href="#world-03" data-world="2" data-jump="2">03 &middot; 11 Crates</a>
          <a href="#world-04" data-world="3" data-jump="3">04 &middot; Archify</a>
          <a href="#world-05" data-world="4" data-jump="4">05 &middot; Why BSP?</a>
          <a href="#world-06" data-world="5" data-jump="5">06 &middot; Course</a>
        </div>
      </div>"""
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
      <button class="hud-btn" id="searchBtn" type="button" aria-label="Search documentation">Search <span class="kbd-hint">[Ctrl+K]</span></button>
      <button class="hud-btn" id="themeBtn" type="button">Porcelain</button>
      <button class="hud-btn menu-toggle" id="menuBtn" type="button" aria-expanded="false" aria-controls="mobileDrawer" aria-label="Toggle navigation menu">Menu &#9776;</button>
    </div>
  </header>
  <div class="mobile-drawer-backdrop" id="mobileDrawerBackdrop" aria-hidden="true"></div>
  <nav class="mobile-drawer" id="mobileDrawer" aria-label="Mobile documentation menu" aria-hidden="true">
    <div class="mobile-drawer-section">
      <div class="mobile-drawer-lbl">Navigation ({len(nav)} Sections)</div>
      <div class="mobile-nav-grid">
        {nav_html}
      </div>
    </div>
{drawer_home_block}
  </nav>"""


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
    <div>VectorUXFramework v{VERSION} &mdash; Vectorized Framework for Anywhere Runtime &middot; Author: Raul Astudillo Markoch &middot; Rust 2024 &middot; 0 External Deps &middot; 0 Unsafe</div>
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
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />
  <title>{esc(title)} — VectorUX Framework v{VERSION}</title>
  <meta name="description" content="{esc(description)}" />
  <meta name="author" content="Raul Astudillo Markoch" />
  <link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='6' fill='%23050a14'/%3E%3Cpath d='M7 8l9 17 9-17' fill='none' stroke='%2338bdf8' stroke-width='3.2' stroke-linecap='round' stroke-linejoin='round'/%3E%3Ccircle cx='16' cy='10' r='2.3' fill='%2310b981'/%3E%3C/svg%3E" />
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
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />
  <title>VectorUX Framework v{VERSION} — Vectorized UI &amp; Data Runtime for Anywhere</title>
  <meta name="description" content="One pure-vector mathematical equation graph running identically on 8 MHz Atari 520STfm, ARMv6-M Flipper Zero, zero-import WASM32 WebGL2, bare-metal Linux, and Unreal Engine 5.8." />
  <meta name="author" content="Raul Astudillo Markoch" />
  <link rel="icon" type="image/svg+xml" href="data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E%3Crect width='32' height='32' rx='6' fill='%23050a14'/%3E%3Cpath d='M7 8l9 17 9-17' fill='none' stroke='%2338bdf8' stroke-width='3.2' stroke-linecap='round' stroke-linejoin='round'/%3E%3Ccircle cx='16' cy='10' r='2.3' fill='%2310b981'/%3E%3C/svg%3E" />
  <link rel="stylesheet" href="styles.css" />
</head>
<body class="has-mobile-world-bar">
  <canvas id="vux-3d-stage" aria-label="Interactive Three.js 3D shader stage for VectorUX Framework"></canvas>

{render_topbar("./", "home", is_home=True)}

  <aside class="depth-rail" aria-label="3D spatial chapters">
    <a class="depth-item active" href="#world-01" data-world="0" data-jump="0">01 &middot; Equation</a>
    <a class="depth-item" href="#world-02" data-world="1" data-jump="1">02 &middot; Anywhere</a>
    <a class="depth-item" href="#world-03" data-world="2" data-jump="2">03 &middot; 11 Crates</a>
    <a class="depth-item" href="#world-04" data-world="3" data-jump="3">04 &middot; Archify</a>
    <a class="depth-item" href="#world-05" data-world="4" data-jump="4">05 &middot; Why BSP?</a>
    <a class="depth-item" href="#world-06" data-world="5" data-jump="5">06 &middot; Course</a>
  </aside>

  <nav class="mobile-world-bar" id="mobileWorldBar" aria-label="3D worlds and shader controls">
    <div class="mobile-world-steps">
      <a href="#world-01" class="active" data-world="0" data-jump="0" aria-label="World 01 Equation">01</a>
      <a href="#world-02" data-world="1" data-jump="1" aria-label="World 02 Anywhere">02</a>
      <a href="#world-03" data-world="2" data-jump="2" aria-label="World 03 Crates">03</a>
      <a href="#world-04" data-world="3" data-jump="3" aria-label="World 04 Archify">04</a>
      <a href="#world-05" data-world="4" data-jump="4" aria-label="World 05 Why BSP">05</a>
      <a href="#world-06" data-world="5" data-jump="5" aria-label="World 06 Training Course">06</a>
    </div>
    <div class="mobile-world-toggles">
      <button class="hud-btn" id="mShaderBtn" type="button">Shader: SDF</button>
      <button class="hud-btn" id="mWireBtn" type="button">Wire: OFF</button>
    </div>
  </nav>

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
          <a class="link-action" href="course/">Start Interactive Training Course &rarr;</a>
          <a class="link-action" href="lumina/">Photorealistic 3DGS Lens &rarr;</a>
          <a class="link-action" href="splats/">Explore 4-Layer Splat Observatory &rarr;</a>
          <a class="link-action" href="atari/">Boot Live Atari 520STfm &rarr;</a>
          <a class="link-action" href="flipper/">Launch Flipper Zero Emulator &rarr;</a>
          <a class="link-action secondary" href="guide/#why-bsp">Why BSP?</a>
          <a class="link-action secondary" href="studio/">Pure-Vector 3D Studio</a>
          <a class="link-action secondary" href="guide/">Progressive Guide</a>
        </div>
      </div>

      <div class="reveal" style="display:flex;flex-direction:column;gap:14px;">
        <div class="control-bar">
          <span class="c-cyan">ANALYTICAL ZOOM: <strong id="zoomLbl">1&times;</strong></span>
          <input id="zoomSlider" type="range" min="1" max="100" value="1" aria-label="Analytical zoom multiplier" />
          <span>VectorUX RAM: <strong class="c-em">23,600 B (0 B &Delta;)</strong></span>
          <span>Raster Mesh Error: <strong class="c-amb" id="rasErr">0.5 px</strong></span>
          <span class="muted desktop-only-hint">Keys: [S] shader &middot; [W] wireframe &middot; drag canvas</span>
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
          <a class="link-action secondary" id="hwLink" href="atari/">Launch Live Emulator / Captures &rarr;</a>
        </div>
      </div>

      <div class="editorial-wide reveal swap-fade" id="hwTelemetry">
        <div style="display:flex;justify-content:space-between;align-items:baseline;flex-wrap:wrap;gap:12px;">
          <div>
            <div class="eyebrow" id="hwClass" style="margin-bottom:4px;">CLASS 1A // BARE-METAL MC68000</div>
            <h2 id="hwTitle" style="font-size:22px;margin:0 0 6px;">Atari 520STfm — Shadow Dojo OS v2.5.0 (8 MHz 68000)</h2>
          </div>
          <span class="mono c-cyan" id="hwIndex" style="font-size:12px;">TARGET 01 / 07</span>
        </div>
        <p class="prose" id="hwDesc" style="margin:0 0 12px;"></p>
        <div class="metric-line" style="max-width:none;background:none;backdrop-filter:none;">
          <div><div class="metric-val" id="hwArith" style="font-size:15px;">Q16.16 / Q2.30</div><div class="metric-lbl">Arithmetic Kernel</div></div>
          <div><div class="metric-val" id="hwZbuf" style="font-size:15px;">0 Bytes</div><div class="metric-lbl">Z-Buffer Memory</div></div>
          <div><div class="metric-val" id="hwFoot" style="font-size:15px;">512 KiB ST-RAM</div><div class="metric-lbl">Verified Footprint</div></div>
          <div><div class="metric-val c-em" id="hwProof" style="font-size:15px;">Live Web Hatari 2.6.1</div><div class="metric-lbl">Empirical Receipt</div></div>
        </div>
      </div>
    </section>

    <!-- WORLD 03: 3D 11-CRATE CONSTELLATION & DOCUMENT REFERENCE RUSTDOC INDEX -->
    <section class="world-section" id="world-03">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 03 // <span>DOCUMENT REFERENCE API &amp; 3D CONSTELLATION</span></div>
        <h2>11 Public Zero-Unsafe Rust Crates in 3D Space</h2>
        <p class="prose">
          Click any polyhedron in the 3D orbital constellation or any row in the live ledger below to illuminate dependency paths across the public framework crates and jump straight into full generated <code>rustdoc</code> HTML documentation.
        </p>
        <div class="action-strip">
          <button class="link-action" id="explodeBtn" type="button">Explode Strata: OFF</button>
          <a class="link-action secondary" id="pickedCrateApiLink" href="api/vux_math/index.html">Open vux-math rustdoc &rarr;</a>
          <a class="link-action secondary" href="reference/">Full Document Reference Index</a>
        </div>
        <div class="mono c-em" id="pickedCrateHud" style="font-size:12px;margin-top:12px;">ACTIVE NODE: vux-math</div>
      </div>

      <div class="editorial-wide reveal">
        <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;margin-bottom:10px;">
          <span class="mono c-cyan" style="font-size:11px;letter-spacing:0.12em;">AUTO-EXTRACTED PUBLIC CRATE LEDGER &rarr; FULL RUSTDOC AT /api/</span>
          <input class="inline-input" id="crateSearch" type="text" placeholder="Filter 11 public crates (math, font, bsp, html, render, dsl, runtime, splat, genui)..." />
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
              <button class="tab-btn active" data-code="cli" type="button">vux CLI &amp; Native Apps</button>
              <button class="tab-btn" data-code="dsl" type="button">VUX-DSL Program</button>
              <button class="tab-btn" data-code="mcu" type="button">ARMv6-M Bare-Metal</button>
              <button class="tab-btn" data-code="bsp" type="button">Two-Tier BSP (vux-bsp)</button>
            </div>
            <button class="hud-btn" id="copyCodeBtn" type="button">Copy Snippet</button>
          </div>
          <pre class="code-strip swap-fade" id="codeBlock" style="margin-top:10px;"># Build, test &amp; launch native GPU apps or multi-backend renderer
cargo test --workspace --release
cargo run -p vux-runtime --example counter_todo --release
cargo run -p vux-cli --release -- render showcase --backend all
cargo run -p vux-cli --release -- dsl lsp</pre>
        </div>
      </div>
    </section>

    <!-- WORLD 05: WHY BSP? TWO-TIER N-D -> 3D INNOVATION & WHITEPAPER -->
    <section class="world-section" id="world-05">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 05 // <span>WHY BSP? THE TWO-TIER ARCHITECTURAL BREAKTHROUGH</span></div>
        <h2>Why Binary Space Partitioning &mdash; And Why It Is Innovative</h2>
        <p class="prose">
          Most modern engines split UI visibility, data compression, and 3D analytics across three incompatible silos (Z-buffers, gzip/JSON, and t-SNE/UMAP). VectorUX uses a <strong>decoupled Two-Tier BSP</strong> so one mathematical structure eliminates hardware depth buffers, answers spatial queries <em>inside</em> compressed streams without decompression, and stays 60&nbsp;FPS dynamic via <code>0.010&nbsp;ms</code> slab updates.
        </p>
        <div class="action-strip">
          <a class="link-action" href="guide/#why-bsp">Read Deep-Dive: Why BSP? &rarr;</a>
          <a class="link-action" href="course/#ch-bsp">Interactive BSP Masterclass &rarr;</a>
          <a class="link-action secondary" href="whitepaper/">Open Full KaTeX Whitepaper</a>
          <a class="link-action secondary" href="whitepaper/vectorux_whitepaper.pdf">Download IEEEtran PDF</a>
        </div>
      </div>

      <div class="editorial-wide reveal">
        <div class="split-3" style="margin-bottom:20px;">
          <div>
            <div class="mono c-cyan" style="font-size:11px;letter-spacing:0.12em;margin-bottom:6px;">01 // 0-BYTE Z-BUFFER ANYWHERE</div>
            <p class="prose" style="font-size:13.5px;margin:0;">
              A 1080p 32-bit Z-buffer burns <strong>8.3 MB</strong> of VRAM and still breaks translucent modals. VectorUX's <strong>Tier-2 Render-BSP</strong> emits exact painter's order in <strong>&le; 512 B</strong> of stack SRAM with <strong>0 occlusion inversions</strong> — enabling identical 3D UI on an 8&nbsp;MHz Atari ST, a 1,024&nbsp;B Flipper Zero LCD, pen plotters, and WebGL2.
            </p>
          </div>
          <div class="split-divider">
            <div class="mono c-em" style="font-size:11px;letter-spacing:0.12em;margin-bottom:6px;">02 // COMPRESS + QUERY WITHOUT UNZIPPING</div>
            <p class="prose" style="font-size:13.5px;margin:0;">
              <strong>Tier-1 Data-BSP (<code>VUXB</code>)</strong> puts compressed leaves directly inside an <em>N</em>-D hyperplane tree pruned by exact BFOS dynamic programming. It beats JSON by <strong>3.4&ndash;6.1&times;</strong> and host C <code>zlib</code> by <strong>1.15&ndash;1.72&times;</strong>, while answering range queries in <strong>47&ndash;168 &mu;s</strong> by scanning just <strong>0.83%&ndash;2.65%</strong> of bytes.
            </p>
          </div>
          <div class="split-divider">
            <div class="mono c-amb" style="font-size:11px;letter-spacing:0.12em;margin-bottom:6px;">03 // DECOUPLED + 60 FPS DYNAMIC</div>
            <p class="prose" style="font-size:13.5px;margin:0;">
              Projecting an <em>N</em>-D BSP directly to 3D causes <strong>1,616</strong> visibility inversions (Theorem 4.1). Decoupling Tier-1 from Tier-2 via <strong>Stiefel Pad&eacute;(13) geodesics</strong> + two-level dynamic slabs gives <strong>0 inversions</strong>, <strong>0.010 ms</strong> moving UI updates (<strong>161&times;</strong> faster than rebuild), and <strong>2.50 ms</strong> live <em>N</em>-D rotation.
            </p>
          </div>
        </div>

        <div class="table-wrap" style="margin:0;">
          <table class="ledger-table" style="font-size:12.5px;">
            <thead>
              <tr><th>Capability</th><th>Conventional Stack (Z-Buffer + JSON/gzip + t-SNE)</th><th>VectorUX Two-Tier BSP (<code>vux-bsp</code>)</th></tr>
            </thead>
            <tbody>
              <tr><td class="mono c-cyan">3D Visibility &amp; Transparency</td><td>8.3 MB Z-buffer @ 1080p; Z-fighting; fails on alpha modals &amp; 1-bit displays</td><td><strong>0 B Z-buffer</strong> (&le; 512 B Q30 stack); exact order &amp; transparency on MC68000 to WebGL2</td></tr>
              <tr><td class="mono c-cyan">Compressed Spatial Queries</td><td>Must decompress 100% of gzip/JSON before filtering or indexing</td><td><strong>0.83%&ndash;2.65% bytes scanned</strong> via <code>right_skip_bytes</code>; <strong>1.1&ndash;2.6 &mu;s</strong> point / <strong>47&ndash;168 &mu;s</strong> range</td></tr>
              <tr><td class="mono c-cyan">Dynamic UI &amp; N-D Rotation</td><td>Static 1990s BSP myth or non-invertible t-SNE/UMAP point clouds</td><td><strong>0.010 ms</strong> dynamic UI slabs (161&times; faster); <strong>0.0025 ms</strong> traversal; invertible Stiefel geodesics</td></tr>
              <tr><td class="mono c-cyan">Honest Physics Limits</td><td>Hidden blow-up or silent quality degradation</td><td>Automatic <code>0x04</code> raw fallback at Shannon noise floor; oblique PCA only where variance spreads diagonally (<strong>+16.38%</strong> on A2)</td></tr>
            </tbody>
          </table>
        </div>
      </div>
    </section>

    <!-- WORLD 06: INTERACTIVE TRAINING COURSE — ATOMICS OF VECTORUX -->
    <section class="world-section" id="world-06">
      <div class="editorial-block reveal">
        <div class="eyebrow">WORLD 06 // <span>INTERACTIVE TRAINING COURSE &middot; ALL AGES</span></div>
        <h2>Learn Everything About VectorUX &mdash; <span class="accent-grad">From First Principles</span></h2>
        <p class="prose">
          Written by <strong>Raul Astudillo Markoch</strong> so a curious 10-year-old and a veteran graphics engineer can both master every idea without losing a single technical detail. Play with <strong>7 live 60&nbsp;FPS animated labs</strong> covering Vectors, 130 years of Display History, the Doom-to-VectorUX Law, John Carmack's BSP &amp; VectorUX Two-Tier BSP, and Gaussian Splats.
        </p>
        <div class="action-strip">
          <a class="link-action" href="course/">Launch Module 1: Atomics of VectorUX &rarr;</a>
          <a class="link-action secondary" href="course/#ch-bsp">Jump to BSP Masterclass</a>
          <a class="link-action secondary" href="course/#ch-splats">Jump to Gaussian Splats</a>
        </div>
      </div>

      <div class="editorial-wide reveal">
        <div style="display:flex;justify-content:space-between;align-items:baseline;flex-wrap:wrap;gap:12px;margin-bottom:12px;">
          <span class="mono c-em" style="font-size:11px;letter-spacing:0.12em;">MODULE 01 SYLLABUS // INTRODUCTION TO THE ATOMICS OF VECTORUX (5 LESSONS + 7 LIVE LABS + MASTERY CHECK)</span>
          <a class="mono c-cyan" href="course/" style="font-size:11.5px;">OPEN FULL COURSE &rarr;</a>
        </div>
        <div class="table-wrap" style="margin:0;">
          <table class="ledger-table" style="font-size:12.5px;">
            <thead>
              <tr><th>Lesson</th><th>Topic</th><th>Interactive Animated Labs</th><th>Launch</th></tr>
            </thead>
            <tbody>
              <tr><td class="mono c-cyan">1.1</td><td><strong>What Are Vectors?</strong> (Recipes vs. Pixel Mosaics)</td><td>1000&times; Infinite Magnifier + Draggable B&eacute;zier String Art &amp; SDF Sonar</td><td class="mono"><a href="course/#ch-vectors">Open &rarr;</a></td></tr>
              <tr><td class="mono c-cyan">1.2</td><td><strong>How Do Displays Work?</strong> (130-Year History)</td><td>6-Era Hardware Time Machine (XY CRT, Plotter, Braille, Atari ST, Flipper 1-Bit, OLED)</td><td class="mono"><a href="course/#ch-displays">Open &rarr;</a></td></tr>
              <tr><td class="mono c-cyan">1.3</td><td><strong>The VectorUX Law</strong> (Doom Law &rarr; Paper Blueprint)</td><td>On-Paper Equation Sketchpad + &ldquo;Can It Run VectorUX?&rdquo; A1&ndash;A4 Axiom Tester</td><td class="mono"><a href="course/#ch-law">Open &rarr;</a></td></tr>
              <tr><td class="mono c-cyan">1.4</td><td><strong>Deep Dive: BSP</strong> (Painter &rarr; Carmack Doom &rarr; VectorUX)</td><td>Live BSP Builder + Tree + Doom 1D Occlusion Engine + VUXB Skip-Jump &amp; Glass Slab</td><td class="mono"><a href="course/#ch-bsp">Open &rarr;</a></td></tr>
              <tr><td class="mono c-cyan">1.5</td><td><strong>Gaussian Splats</strong> (Glowing Bell-Curve Clouds)</td><td>Single-Splat Bell Curve &amp; 1-Bit Bayer + 3D Orbiting Splat Sculptor w/ 50% X-Ray</td><td class="mono"><a href="course/#ch-splats">Open &rarr;</a></td></tr>
            </tbody>
          </table>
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
      <button class="toc-toggle" type="button" aria-expanded="false">
        <span>On This Page &mdash; Progressive Guide (18)</span>
        <span class="toc-chevron" aria-hidden="true">&#9662;</span>
      </button>
      <ul class="toc-list">
        <li><a href="#everyone">1. For Everyone (Plain English)</a></li>
        <li><a href="#vector-law" class="sub">The Vector Law Axiom</a></li>
        <li><a href="#why-bsp">2. Why BSP? (Core Innovation)</a></li>
        <li><a href="#bsp-no-zbuf" class="sub">Why Not a Z-Buffer?</a></li>
        <li><a href="#bsp-unified" class="sub">Compress + Query + Visualize</a></li>
        <li><a href="#bsp-two-tier" class="sub">Two-Tier Separation (Thm 4.1)</a></li>
        <li><a href="#bsp-dynamic" class="sub">60 FPS Dynamic Slabs</a></li>
        <li><a href="#bsp-comparison" class="sub">Traditional vs. VectorUX BSP</a></li>
        <li><a href="#designers">3. For Designers &amp; UX</a></li>
        <li><a href="#display-classes" class="sub">5 Display Classes</a></li>
        <li><a href="#typography-color" class="sub">vux-font &amp; OKLCH Color</a></li>
        <li><a href="#developers">4. For Application Developers</a></li>
        <li><a href="#quickstart" class="sub">Quick Start &amp; CLI</a></li>
        <li><a href="#vux-dsl" class="sub">VUX-DSL Reactive Language</a></li>
        <li><a href="#html199" class="sub">199-Spec HTML/SVG/MathML</a></li>
        <li><a href="#embedded">5. For Embedded &amp; Bare-Metal</a></li>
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
          <a class="link-action" href="../atari/">Boot Live Atari 520STfm &rarr;</a>
          <a class="link-action" href="../flipper/">Launch Live Flipper Zero &rarr;</a>
          <a class="link-action secondary" href="../studio/">Live WebGL2 Studio</a>
          <a class="link-action secondary" href="../examples/">Inspect 20 Hardware Captures</a>
        </div>
      </section>

      <section class="doc-section" id="why-bsp">
        <div class="eyebrow">ARCHITECTURAL BREAKTHROUGH // <span>WHY BINARY SPACE PARTITIONING (BSP)?</span></div>
        <h2>Why VectorUX Uses BSP &mdash; And What Makes It Innovative</h2>
        <p>
          When most engineers hear <em>Binary Space Partitioning (BSP)</em>, they picture 1990s 3D video game maps that took twenty minutes to compile and could never move. So why would a modern Rust framework choose BSP as its foundational geometry and data structure?
        </p>
        <p>
          <strong>Because VectorUX solves three hard problems at once that conventional stacks break apart:</strong> (1) exact 3D &amp; layered UI visibility on devices with <strong>0 bytes of Z-buffer</strong>, (2) <strong>zero-decompression spatial queries</strong> directly inside a compressed high-dimensional file, and (3) smooth, invertible <strong><em>N</em>-D &rarr; 3D visual exploration</strong> at 60&nbsp;FPS. No Z-buffer, no BVH, and no gzip/JSON + t-SNE stack can do all three inside one deterministic <code>#![no_std]</code> kernel.
        </p>

        <h3 id="bsp-no-zbuf">2.1 Why Not Just Use a Hardware Z-Buffer?</h3>
        <p>
          A traditional Z-buffer stores a per-pixel depth value across the whole screen. At <code>1920&times;1080&times;32-bit</code>, that costs <strong>8.3&nbsp;MB of VRAM</strong> before you draw a single widget, demands GPU depth hardware, suffers from floating-point Z-fighting on thin UI layers, and <em>still fails</em> on semi-transparent panels (glass cards, shadows, tooltips) because Z-buffers cannot sort alpha-blended fragments. Worse, an 8&nbsp;MHz Atari 520STfm, a Flipper Zero with <strong>1,024&nbsp;B</strong> of 1-bit LCD VRAM, a 1016&nbsp;DPI pen plotter, or a Braille terminal simply <strong>does not have a Z-buffer</strong>.
        </p>
        <p>
          VectorUX's <strong>Tier-2 Render-BSP (<code>vux_bsp::RenderBsp3D</code> / <code>RenderBspSliceQ30</code>)</strong> partitions 3D panels and primitives along oriented planes so an iterative explicit-stack traversal (<code>MAX_RENDER_BSP_DEPTH = 64</code>, <strong>&le; 512&nbsp;B SRAM</strong> on integer Q30) emits every surface in exact back-to-front or front-to-back visibility order for <em>any</em> camera angle:
        </p>
        <ul>
          <li><strong>Zero Z-buffer hardware required:</strong> Identical exact 3D occlusion runs live in <a href="../atari/">Web Hatari (MC68000)</a>, <a href="../flipper/">Flipper Zero (ARMv6-M)</a>, and <a href="../studio/">WebGL2</a> (verified <code>DEPTH_BITS = 0</code>).</li>
          <li><strong>Perfect analytical transparency &amp; 0% Z-fighting:</strong> Translucent overlays and coplanar panels composite strictly back-to-front (with explicit coplanar emission when the camera lies exactly on a split plane, achieving <strong>0 occlusion inversions</strong> across 36 camera poses).</li>
          <li><strong>Front-to-back hidden-line clipping:</strong> Physical vector pen plotters (HP-GL/2) and occluded wireframe views skip hidden rear strokes instead of scribbling over foreground geometry.</li>
        </ul>

        <h3 id="bsp-unified">2.2 One Tree Unifies Compression, Spatial Indexing &amp; 3D Visualization</h3>
        <p>
          In conventional data applications, high-dimensional datasets (telemetry streams, sensor matrices, embeddings, frame states) are trapped in a three-way split: an opaque compressed archive (<code>gzip</code>/<code>brotli</code>/JSON) that must be fully unzipped to inspect a single row, a separate spatial index (KD-tree/R-tree) rebuilt in RAM, and a non-invertible scatter projection (t-SNE/UMAP) for 3D visualization.
        </p>
        <p>
          VectorUX's <strong>Tier-1 Data-BSP (<code>VUXB</code> v1.0)</strong> merges all three into a single wire format. It recursively splits <em>N</em>-dimensional space using candidate <code>AxisAligned</code>, <code>SparseKAxis</code>, or <code>ObliquePca</code> hyperplanes, prunes the tree to the exact globally optimal rate-distortion frontier via <code>O(|T_0|)</code> <strong>BFOS dynamic programming</strong>, and stores bit-exact adaptive columnar residuals inside each leaf:
        </p>
        <ul>
          <li><strong>Beats general-purpose compressors on structured manifolds:</strong> Lossless <code>0-ULP</code> <code>VUXB</code> is <strong>3.4&ndash;6.1&times; smaller than JSON</strong> and beats host C <code>lz4</code> and <code>zlib</code> by <strong>1.15&ndash;1.72&times;</strong> on structured 16D&ndash;32D datasets (<code>A1&ndash;A4</code>), while bounded-error lossy mode reaches <strong>140&times;&ndash;711&times;</strong> compression.</li>
          <li><strong>Query <em>inside</em> the compressed file without decompressing it:</strong> Every internal node embeds an exact <code>right_skip_bytes</code> offset and bounding box. <code>VuxbView::query_point</code> and <code>query_range</code> skip entire irrelevant subtrees in <code>O(1)</code> pointer hops — answering point queries in <strong>1.1&ndash;2.6&nbsp;&mu;s</strong> and range queries in <strong>47&ndash;168&nbsp;&mu;s</strong> while touching just <strong>0.83%&ndash;2.65%</strong> of the compressed file.</li>
          <li><strong>Built-in safety &amp; honest physics floor:</strong> Strict slice-shrinking decoding prevents malicious cycles and OOM bombs (<code>0</code> panics across 100,000 fuzz mutations), and pure i.i.d. noise automatically triggers <code>0x04 IncompressibleRawFallbackLeaf</code> (<code>0.999&times;</code>, zero blow-up) instead of fighting the Shannon entropy bound.</li>
        </ul>

        <h3 id="bsp-two-tier">2.3 The Key Architectural Innovation: Decoupling Tier 1 from Tier 2 (Theorem 4.1)</h3>
        <p>
          A subtle geometric trap defeats naive multi-dimensional BSP renderers: you <strong>cannot</strong> traverse an <em>N</em>-dimensional Data-BSP directly in painter's order after projecting its leaves into 3D. Whenever a high-dimensional split normal has <em>any</em> component orthogonal to the 3D viewing frame, points from the front and back <em>N</em>-D half-spaces project onto overlapping 3D regions — causing severe visual occlusion glitches (empirically <strong>1,616 occlusion inversions</strong> in VectorUX's negative control).
        </p>
        <p>
          VectorUX solves this with strict <strong>Two-Tier Coupled Decoupling</strong> bridged by a smooth manifold projector:
        </p>
        <div class="split-3" style="margin:14px 0 18px;">
          <div>
            <h4>Tier 1: N-D Data BSP (<code>T_N</code>)</h4>
            <p style="font-size:13.5px;">Lives in <code>R^N</code>. Owns BFOS compression, adaptive columnar leaves, SHA-256 integrity, and <code>O(h)</code> streaming queries without touching camera geometry.</p>
          </div>
          <div class="split-divider">
            <h4>Bridge: Stiefel Pad&eacute;(13)</h4>
            <p style="font-size:13.5px;">Rotates smoothly across hidden dimensions <code>4..N</code> along exact <code>SO(N)</code> geodesics in <code>O(N)</code> time (<code>||Y^T Y - I|| = 0.0</code>), mapping extra axes into OKLCH color &amp; superquadric shape.</p>
          </div>
          <div class="split-divider">
            <h4>Tier 2: 3D Render BSP (<code>T_3D</code>)</h4>
            <p style="font-size:13.5px;">Lives strictly in <code>R^3</code>. Partitions the projected 3D leaves or UI surfaces cleanly along 3D planes, guaranteeing <strong>0 occlusion inversions</strong> and <strong>0 B Z-buffer</strong>.</p>
          </div>
        </div>

        <h3 id="bsp-dynamic">2.4 Busting the &ldquo;Static 1990s BSP&rdquo; Myth: Real-Time 60/120 FPS UI</h3>
        <p>
          Classic game BSP trees were slow because they merged static world triangles and dynamic moving entities into one giant monolithic compile. VectorUX separates them using a <strong>Two-Level Static Backdrop + Dynamic Slab</strong> architecture (<code>vux_bsp::DynamicSlab</code>):
        </p>
        <ul>
          <li><strong>Static UI Backdrop:</strong> Builds a 2,000-primitive screen layout in <strong>2.454&nbsp;ms</strong> (max depth <code>11</code>, split ratio <code>1.0</code>).</li>
          <li><strong>Dynamic Moving UI Slabs:</strong> Moving dialogs, tooltips, popovers, cursors, and dragging cards update in <strong>0.010&nbsp;ms</strong> (32 slabs) to <strong>0.015&nbsp;ms</strong> (64 slabs) — <strong>161.5&times; faster</strong> than rebuilding — and full desktop back-to-front traversal completes in <strong>0.0025&nbsp;ms</strong>.</li>
          <li><strong>Live <em>N</em>-D Data Rotation:</strong> Even when rotating a 16-dimensional dataset live along a Stiefel geodesic, <code>RenderBsp3D::build_stiefel_leaves</code> rebuilds 512 projected 3D leaf volumes in <strong>2.502&nbsp;ms</strong> median (<strong>2.813&nbsp;ms</strong> p99) — well inside a 16.6&nbsp;ms 60&nbsp;FPS frame budget.</li>
        </ul>

        <h3 id="bsp-comparison">2.5 Side-by-Side: Conventional Stack vs. VectorUX Two-Tier BSP</h3>
        <div class="table-wrap">
          <table>
            <thead>
              <tr><th>Dimension</th><th>Conventional UI / Data Stack</th><th>VectorUX Two-Tier BSP (<code>vux-bsp</code>)</th></tr>
            </thead>
            <tbody>
              <tr><td class="mono c-cyan">Depth Memory</td><td>8.3 MB Z-buffer @ 1080p; impossible on MCUs / Atari ST / plotters</td><td><strong>0 B Z-buffer</strong> (&le; 512 B Q30 stack SRAM) across all 7 display backends</td></tr>
              <tr><td class="mono c-cyan">Alpha &amp; Overlays</td><td>Requires separate OIT / depth-peeling passes; Z-fighting risk</td><td><strong>Exact back-to-front order</strong> by construction; 0 occlusion inversions</td></tr>
              <tr><td class="mono c-cyan">Data File &amp; Index</td><td>Separate gzip/JSON archive + separate RAM KD-tree/R-tree</td><td><strong>One <code>VUXB</code> file</strong>: 3.4&ndash;6.1&times; smaller than JSON + <code>1.1&ndash;168 &mu;s</code> queries scanning &lt; 2.7% bytes</td></tr>
              <tr><td class="mono c-cyan">High-D Exploration</td><td>Static non-invertible t-SNE / UMAP projections</td><td><strong>Invertible Stiefel Pad&eacute;(13) geodesics</strong> + <code>2.50 ms</code> live 3D BSP leaf updates</td></tr>
              <tr><td class="mono c-cyan">Interactive UI Motion</td><td>Assumed &ldquo;too slow to rebuild&rdquo;</td><td><strong>0.010 ms</strong> two-level dynamic slab updates (161&times; faster than rebuild)</td></tr>
            </tbody>
          </table>
        </div>

        <pre><code>// Real vux-bsp API: compress once, query without decompressing, render with 0 B Z-buffer
use vux_bsp::{{DataBspConfig, DecodeBudget, RenderBsp3D, VuxbView, encode_vuxb}};

let mut diags = Vec::new();
let vuxb_bytes = encode_vuxb(&amp;records, count, dims, &amp;DataBspConfig::default(), &amp;mut diags)?;
let view = VuxbView::parse(&amp;vuxb_bytes)?;
let (hits, matched, stats) = view.query_range(&amp;min_b, &amp;max_b, &amp;DecodeBudget::default())?;
let render_tree = RenderBsp3D::build_static(&amp;prims, 2.0)?; // 0 B Z-buffer exact order</code></pre>

        <div class="action-strip">
          <a class="link-action" href="../course/#ch-bsp">Interactive BSP Training Course (Module 1) &rarr;</a>
          <a class="link-action" href="../atari/">See 0-Byte Z-Buffer BSP on 8 MHz Atari ST &rarr;</a>
          <a class="link-action" href="../flipper/">See 0-Byte Z-Buffer BSP on Flipper Zero &rarr;</a>
          <a class="link-action secondary" href="../api/vux_bsp/index.html">Open vux_bsp rustdoc</a>
          <a class="link-action secondary" href="../whitepaper/#4-two-tier-coupled-bsp-compression-native-3d-visualizati">Read Formal Proofs (Section 4)</a>
        </div>
      </section>

      <section class="doc-section" id="designers">
        <div class="eyebrow">TIER 3 // <span>FOR DESIGNERS &amp; UX ARCHITECTS</span></div>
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
        <div class="eyebrow">TIER 4 // <span>FOR APPLICATION &amp; WEB DEVELOPERS</span></div>
        <h2>Public Rust Workspace &amp; Live Developer Tooling</h2>
        <p>
          Every public crate enforces <code>#![forbid(unsafe_code)]</code>. Tier-0 core kernel crates (<code>vux-math</code>, <code>vux-font</code>, <code>vux-bsp</code>, <code>vux-html</code>, <code>vux-render</code>, <code>vux-dsl</code>) and the clean-room codec crate (<code>vux-splat</code>) carry <strong>zero external runtime dependencies</strong>, while Tier-1/2 host crates (<code>vux-runtime</code>, <code>vux-genui</code>) add production native GPU rendering, 4-pass <code>0 B</code> Z-buffer Gaussian splatting, OpenType shaping, OS accessibility, and Verified GenUI protocols.
        </p>

        <h3 id="quickstart">Quick Start</h3>
        <pre><code># Clone and run the full workspace test suite
git clone {REPO_URL}.git
cd vectorux-framework
cargo test --workspace --release

# Launch native GPU examples (Taffy + Parley + Vello + AccessKit + wgpu)
cargo run -p vux-runtime --example counter_todo --release
cargo run -p vux-genui --example genui_agent_surface --release

# Render all 7 zero-Z display backends, benchmark Gaussian splats, or start LSP
cargo run --release -p vux-cli -- render showcase --backend all
cargo run --release -p vux-cli -- splat bench --splats 1024 --width 320 --height 240
cargo run --release -p vux-cli -- dsl lsp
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
        <div class="eyebrow">TIER 5 // <span>FOR EMBEDDED, BARE-METAL &amp; RETRO SYSTEMS ENGINEERS</span></div>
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
          To prove VectorUX's Anywhere Runtime premise beyond modern hardware, the entire original <code>SHADOW DOJO OS / SSP-68K v2.5.0</code> bare-metal operating environment on a 1985 Atari 520STfm runs on pure VectorUX Q16.16/Q12 integer math and <code>vux-font</code> runtime stroke synthesis: zero bitmap fonts, zero raster logos, analytical Hannya Mask and SSP hex crest emblems, a walkable 3D Q12 DDA raycast labyrinth, global <code>F6</code> wireframe inspection, interactive <code>F7</code> 3D BSP 0-byte Z-buffer projection, and automatic SM124 1-bit monochrome fallback — runnable live in your browser via Web Hatari 2.6.1.
        </p>
        <div class="action-strip">
          <a class="link-action" href="../atari/">Run Live Atari 520STfm in Browser &rarr;</a>
          <a class="link-action" href="../flipper/">Run Live Flipper Zero in Browser &rarr;</a>
          <a class="link-action secondary" href="../examples/#atari">View All 7 Atari Captures</a>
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
        <div class="eyebrow">INTERACTIVE SANDBOXES // <span>LIVE BROWSER EMULATORS &amp; ZERO-IMPORT WASM32</span></div>
        <h1>Interactive Examples &amp; <span class="accent-grad">Multi-Runtime Captures</span></h1>
        <p>
          Boot the real MC68000 <strong>Atari 520STfm</strong> (<code>Web Hatari v2.6.1</code> running <code>SHADOW DOJO OS v2.5.0</code>), control the compiled <code>#![no_std]</code> Q16.16 <strong>Flipper Zero</strong> showcase, or launch the zero-import <strong>WebGL2 Pure-Vector 3D Studio</strong> directly in your browser below, and inspect all <strong>{len(SCREENSHOT_MANIFEST)} verified hardware captures</strong>.
        </p>

        <div class="tab-rail" id="sandboxTabs">
          <button class="tab-btn active" data-sandbox="../atari/" data-poster="../assets/screenshots/atari_splash_solid.png" type="button">01 &middot; Live Atari 520STfm (Web Hatari)</button>
          <button class="tab-btn" data-sandbox="../flipper/" data-poster="../assets/screenshots/flipper_wasm_maze.png" type="button">02 &middot; Live Flipper Zero (Q16 WASM)</button>
          <button class="tab-btn" data-sandbox="../studio/" data-poster="../assets/screenshots/studio_01_solid.png" type="button">03 &middot; Pure-Vector 3D Studio (/studio/)</button>
          <button class="tab-btn" data-sandbox="../ide/" data-poster="../assets/screenshots/studio_07_webui_live_html_2d.png" type="button">04 &middot; Live VUX-DSL IDE (/ide/)</button>
          <button class="tab-btn" data-sandbox="../splats/" data-poster="../assets/screenshots/splats_multimodal_global.png" type="button">05 &middot; 4-Layer Gaussian Splat Observatory (/splats/)</button>
          <button class="tab-btn" data-sandbox="../lumina/" data-poster="../assets/screenshots/lumina_photorealistic_3dgs.png" type="button">06 &middot; Photorealistic 3DGS Optical Lens (/lumina/)</button>
        </div>
        <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:12px;margin-bottom:10px;">
          <span class="mono c-em" id="sandboxStatus" style="font-size:12px;">READY // Click Activate Inline or Open Fullscreen to run live in-browser</span>
          <div class="action-strip" style="margin-top:0;">
            <button class="link-action" id="activateSandboxBtn" type="button">Activate Live Runtime Inline</button>
            <a class="link-action secondary" id="openSandboxFull" href="../atari/">Open Dedicated Emulator Page &rarr;</a>
          </div>
        </div>
        <div id="sandboxMount">
          <img id="sandboxPoster" src="../assets/screenshots/atari_splash_solid.png" alt="Live Atari 520STfm Shadow Dojo OS v2.5.0 preview" style="width:100%;max-height:540px;object-fit:contain;border:1px solid var(--hairline);background:#02050c;display:block;" />
        </div>
      </section>

      <section class="doc-section" id="atari">
        <div class="eyebrow">EMPIRICAL VISUAL PROOF // <span>{len(SCREENSHOT_MANIFEST)} VERIFIED RUNTIME SCREENSHOTS</span></div>
        <h2>Cross-Hardware Capture Inspector</h2>
        <p>
          Every image below is a real capture from the target runtime or hardware simulator — Atari 520STfm / 1040ST (Hatari 2.6.1 MC68000 running Shadow Dojo OS v2.5.0), Flipper Zero Q16.16 WASM &amp; Class 0 Braille TTY, WASM32 WebGL2 Studio, VectorUX Linux OS (VirtualBox <code>/dev/fb0</code>), and OpenXR spatial VR.
        </p>

        <div class="tab-rail" id="shotFilterTabs">
          <button class="tab-btn active" data-grp="all" type="button">All ({len(SCREENSHOT_MANIFEST)})</button>
          <button class="tab-btn" data-grp="atari" type="button" id="grp-atari">Atari 520STfm 68k (7)</button>
          <button class="tab-btn" data-grp="embedded" type="button">Flipper Zero &amp; Braille TTY (4)</button>
          <button class="tab-btn" data-grp="web" type="button">WebGL2 Studio &amp; Splats (10)</button>
          <button class="tab-btn" data-grp="linux" type="button" id="linux">Linux /dev/fb0 OS (2)</button>
          <button class="tab-btn" data-grp="xr" type="button" id="xr">Spatial XR (1)</button>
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
        `<tr data-idx="${{idx}}" style="cursor:pointer;"><td class="mono c-cyan" style="white-space:nowrap;">${{String(idx + 1).padStart(2, '0')}}</td><td class="mono" style="white-space:nowrap;">${{s.badge}}</td><td><strong>${{s.title}}</strong></td><td class="muted">${{s.desc}}</td></tr>`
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

    // Live Interactive Sandbox Activation (Atari Web Hatari, Flipper WASM, Studio, IDE)
    let currentSandbox = '../atari/';
    let currentPoster = '../assets/screenshots/atari_splash_solid.png';
    let sandboxLive = false;
    function mountSandbox(url, poster) {{
      currentSandbox = url;
      if (poster) currentPoster = poster;
      document.getElementById('openSandboxFull').href = url;
      if (sandboxLive) {{
        document.getElementById('sandboxMount').innerHTML = `<iframe class="stage-frame tall" src="${{url}}" title="Live VectorUX Interactive Runtime"></iframe>`;
        document.getElementById('sandboxStatus').textContent = `LIVE // Running ${{url}} directly inside browser`;
      }} else {{
        document.getElementById('sandboxMount').innerHTML = `<img src="${{currentPoster}}" alt="Runtime preview" style="width:100%;max-height:540px;object-fit:contain;border:1px solid var(--hairline);background:#02050c;display:block;" />`;
      }}
    }}
    document.getElementById('sandboxTabs').addEventListener('click', (e) => {{
      const btn = e.target.closest('button[data-sandbox]');
      if (!btn) return;
      document.querySelectorAll('#sandboxTabs button').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      mountSandbox(btn.dataset.sandbox, btn.dataset.poster);
    }});
    document.getElementById('activateSandboxBtn').addEventListener('click', () => {{
      sandboxLive = true;
      mountSandbox(currentSandbox, currentPoster);
    }});
  </script>"""

    return wrap_inner_page(
        title="Interactive Examples & Runtime Captures",
        description="Live browser Atari 520STfm Web Hatari emulator, live Flipper Zero Q16.16 WASM emulator, Pure-Vector 3D Studio, and 20 verified screenshots across all VectorUX display classes.",
        root_prefix="../",
        active="examples",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts=extra_js,
    )


# ---------------------------------------------------------------------------
# Page 3B: Live Web Hatari Atari 520STfm / 1040ST Emulator (/atari/)
# ---------------------------------------------------------------------------
def build_atari_emulator_page(ledger: dict[str, Any]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    body = """  <div class="page-shell full-width">
    <article class="doc-article">
      <section class="doc-section">
        <div class="eyebrow">CLASS 1A LIVE HARDWARE EMULATOR // <span>WEB HATARI v2.6.1 &middot; MC68000 &middot; EMUTOS 1.4 GPLv2</span></div>
        <h1>Atari 520STfm &mdash; <span class="accent-grad">Shadow Dojo OS v2.5.0</span></h1>
        <p>
          This page executes the real compiled <strong>Motorola 68000</strong> bare-metal operating system floppy (<code>atari-st-os.st</code>, 720&nbsp;KiB FAT12) inside official <strong>Hatari&nbsp;v2.6.1</strong> compiled to single-threaded WebAssembly (zero <code>SharedArrayBuffer</code> required). Everything drawn on the Atari ST screen uses pure-integer <code>Q16.16 / Q12</code> math, runtime <code>vux-font</code> glyph strokes, and a <strong>0-byte Z-buffer</strong> &mdash; zero bitmap fonts, zero FPU.
        </p>

        <div class="tab-rail" style="margin-bottom:14px;">
          <a class="tab-btn active" data-atari-profile="rgb" href="./?monitor=rgb" style="text-decoration:none;">Atari 520STfm &middot; 512 KiB RGB (640&times;200)</a>
          <a class="tab-btn" data-atari-profile="mono" href="./?monitor=mono" style="text-decoration:none;">Atari 1040ST &middot; 1 MiB SM124 Mono (640&times;400)</a>
          <a class="tab-btn" href="../flipper/" style="text-decoration:none;">Switch to Flipper Zero Emulator &rarr;</a>
        </div>

        <div class="emu-stage">
          <div>
            <div class="crt-frame">
              <canvas id="canvas" oncontextmenu="event.preventDefault()" tabindex="0" aria-label="Live Atari 520STfm Web Hatari emulator display"></canvas>
              <div class="crt-overlay" id="atariOverlay">
                <div class="eyebrow" style="margin:0;">WEB HATARI v2.6.1 // LOADING MC68000 WASM</div>
                <div class="mono" id="atariOverlayTitle" style="font-size:13px;color:var(--ink);">Downloading Hatari WASM + EmuTOS + Shadow Dojo OS floppy...</div>
              </div>
            </div>

            <form class="atari-cmd-bar" id="atariCmdForm" aria-label="Send command to Atari ST">
              <input class="inline-input" id="atariCmdInput" type="text" autocomplete="off" autocapitalize="characters" spellcheck="false" placeholder="Type Atari command (MAZE, DEMOS, SNAKE, HELP)..." aria-label="Atari ST CLI command" />
              <button class="link-action" id="atariCmdSend" type="submit">Send &crarr;</button>
            </form>

            <div class="fkey-strip" aria-label="Atari ST Function and Directional Keys">
              <button class="fkey-btn" data-st-key="F1" type="button">[F1] Archive</button>
              <button class="fkey-btn" data-st-key="F2" type="button">[F2] Cipher</button>
              <button class="fkey-btn" data-st-key="F4" type="button">[F4] Splash</button>
              <button class="fkey-btn" data-st-key="F5" type="button">[F5] Lock</button>
              <button class="fkey-btn accent" data-st-key="F6" type="button">[F6] Wireframe</button>
              <button class="fkey-btn accent" data-st-key="F7" type="button">[F7] 3D Showcase Hub</button>
              <button class="fkey-btn" data-st-key="ArrowUp" type="button" aria-label="Arrow Up">&#9650;</button>
              <button class="fkey-btn" data-st-key="ArrowLeft" type="button" aria-label="Arrow Left">&#9664;</button>
              <button class="fkey-btn" data-st-key="ArrowDown" type="button" aria-label="Arrow Down">&#9660;</button>
              <button class="fkey-btn" data-st-key="ArrowRight" type="button" aria-label="Arrow Right">&#9654;</button>
              <button class="fkey-btn" data-st-key="Enter" type="button">[ENTER]</button>
              <button class="fkey-btn" data-st-key="Escape" type="button">[ESC]</button>
            </div>

            <div class="fkey-strip" aria-label="Quick OS Command Macros">
              <span class="mono muted" style="font-size:11px;align-self:center;">CLI MACROS:</span>
              <button class="fkey-btn accent" data-st-cmd="MAZE" type="button">Run MAZE (3D Raycast)</button>
              <button class="fkey-btn accent" data-st-cmd="DEMOS" type="button">Run DEMOS (6x 3D Hub)</button>
              <button class="fkey-btn" data-st-cmd="WIREFRAME ON" type="button">WIREFRAME ON</button>
              <button class="fkey-btn" data-st-cmd="MINESWP" type="button">MINESWP</button>
              <button class="fkey-btn" data-st-cmd="SNAKE" type="button">SNAKE</button>
              <button class="fkey-btn" data-st-cmd="SELFTEST" type="button">SELFTEST</button>
            </div>
          </div>

          <div>
            <div class="mono c-em" id="atariStatus" style="font-size:12px;margin-bottom:12px;">INITIALIZING // Fetching Web Hatari v2.6.1...</div>
            <div class="action-strip" style="margin-top:0;margin-bottom:16px;">
              <button class="link-action" id="atariTurboBtn" type="button">Turbo Boot: ON</button>
              <button class="link-action secondary" id="atariResetBtn" type="button">Cold Reset</button>
              <button class="link-action secondary" id="atariFsBtn" type="button">Fullscreen</button>
            </div>

            <h4>Interactive Commands (Click Screen to Type)</h4>
            <div class="table-wrap" style="margin-top:6px;">
              <table class="ledger-table" style="font-size:12px;">
                <thead><tr><th>Input</th><th>Shadow Dojo OS Action</th></tr></thead>
                <tbody>
                  <tr><td class="mono c-cyan">F7 / DEMOS</td><td>Open 6-Scene VectorUX Tier-0 3D Showcase Hub</td></tr>
                  <tr><td class="mono c-cyan">MAZE</td><td>Walkable 3D Q12 DDA Labyrinth (WASD/Arrows + M minimap)</td></tr>
                  <tr><td class="mono c-cyan">F6</td><td>Toggle Global Pure-Vector Wireframe Mode (DIR-05)</td></tr>
                  <tr><td class="mono c-cyan">F1 / F2 / F4 / F5</td><td>Archive Browser / Cipher Matrix / Splash / Workstation Lock</td></tr>
                  <tr><td class="mono c-cyan">MINESWP / SNAKE / DOJOBRK</td><td>Built-in bare-metal userland arcade programs on FAT12 A:/</td></tr>
                </tbody>
              </table>
            </div>

            <h4>Live Machine Telemetry</h4>
            <pre class="emu-log" id="atariLog">Waiting for Web Hatari v2.6.1 runtime...</pre>
          </div>
        </div>

        <div class="metric-line" style="max-width:none;margin-top:20px;">
          <div><div class="metric-val">8 <em>MHz</em> MC68000</div><div class="metric-lbl">1985 16-Bit CPU (0 FPU)</div></div>
          <div><div class="metric-val">512 <em>KiB</em></div><div class="metric-lbl">ST-RAM (32 KB Shifter VRAM)</div></div>
          <div><div class="metric-val">0 <em>Bytes</em></div><div class="metric-lbl">Z-Buffer Across 6 3D Demos</div></div>
          <div><div class="metric-val c-em">0 <em>Bitmaps</em></div><div class="metric-lbl">100% Runtime vux-font</div></div>
        </div>

        <p class="mono muted" style="font-size:11.5px;margin-top:20px;">
          Open-Source License Compliance: Runs unmodified-license <a href="https://github.com/hatari/hatari" target="_blank" rel="noopener">Hatari v2.6.1</a> and <a href="https://github.com/emutos/emutos" target="_blank" rel="noopener">EmuTOS 1.4</a> under <a href="LICENSE-GPLv2.txt" target="_blank" rel="noopener">GNU GPLv2 (LICENSE-GPLv2.txt)</a>. Boot disk <code>atari-st-os.st</code> is original Shadow Software Platform / Shadow Dojo OS v2.5.0.
        </p>
      </section>
    </article>
  </div>"""

    return wrap_inner_page(
        title="Live Atari 520STfm Web Hatari Emulator",
        description="Run the real MC68000 Shadow Dojo OS v2.5.0 VectorUX floppy image live in your browser via Web Hatari v2.6.1 and GPLv2 EmuTOS.",
        root_prefix="../",
        active="atari",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts='  <script src="./atari-emu.js"></script>',
    )


# ---------------------------------------------------------------------------
# Page 3C: Live Flipper Zero Rust WASM Hardware Emulator (/flipper/)
# ---------------------------------------------------------------------------
def build_flipper_emulator_page(ledger: dict[str, Any]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    body = """  <div class="page-shell full-width">
    <article class="doc-article">
      <section class="doc-section">
        <div class="eyebrow">CLASS 1A LIVE HARDWARE EMULATOR // <span>#![no_std] Q16.16 RUST &middot; 128&times;64 1-BIT ST7567 LCD</span></div>
        <h1>Flipper Zero &mdash; <span class="accent-grad">VectorUX Q16.16 Showcase</span></h1>
        <p>
          This interactive emulator executes the <strong>actual upstream <code>flipper/vectorux_showcase/rust-core</code> crate</strong> (pure <code>#![no_std]</code> Rust, <code>Q16.16</code> fixed-point integer math, zero floating-point operations, zero external dependencies, <code>0</code> WASM host imports) driving a live 128&times;64 monochrome ST7567 orange dot-matrix display with the exact Furi D-pad state machine from <code>vux_showcase.c</code>.
        </p>

        <div class="tab-rail" style="margin-bottom:14px;">
          <button class="tab-btn" data-f0-preset="splash" type="button">Splash</button>
          <button class="tab-btn" data-f0-preset="menu" type="button">Menu (7 Apps)</button>
          <button class="tab-btn active" data-f0-preset="maze" type="button">3D Raycast Maze</button>
          <button class="tab-btn" data-f0-preset="bsp" type="button">3D BSP Solid</button>
          <button class="tab-btn" data-f0-preset="wire" type="button">3D BSP Wireframe</button>
          <button class="tab-btn" data-f0-preset="telemetry" type="button">Sys Telemetry</button>
        </div>

        <div class="emu-stage">
          <div>
            <div class="flipper-chassis">
              <div class="f0-lcd-bezel">
                <canvas id="flipperLcd" width="512" height="256" data-wasm-url="./vux_flipper_showcase.wasm" aria-label="Live Flipper Zero 128x64 ST7567 dot-matrix LCD"></canvas>
              </div>
              <div class="f0-controls" aria-label="Flipper Zero Hardware D-Pad Controls">
                <div class="f0-dpad">
                  <div></div>
                  <button class="f0-btn" data-f0-key="up" type="button" aria-label="D-Pad Up">UP</button>
                  <div></div>
                  <button class="f0-btn" data-f0-key="left" type="button" aria-label="D-Pad Left">LT</button>
                  <button class="f0-btn ok" data-f0-key="ok" type="button" aria-label="Center OK">OK</button>
                  <button class="f0-btn" data-f0-key="right" type="button" aria-label="D-Pad Right">RT</button>
                  <div></div>
                  <button class="f0-btn" data-f0-key="down" type="button" aria-label="D-Pad Down">DN</button>
                  <div></div>
                </div>
                <button class="f0-btn back" data-f0-key="back" type="button" aria-label="Back Button">BACK [ESC]</button>
              </div>
            </div>

            <div class="mono c-em" id="flipperStatus" style="font-size:12px;margin-top:12px;">BOOTING // Loading vux_flipper_showcase.wasm...</div>
            <div class="mono c-cyan" id="flipperMode" style="font-size:12px;margin-top:4px;">MODE: SPLASH</div>
            <div class="mono muted" id="flipperMetrics" style="font-size:11.5px;margin-top:4px;">VRAM: 1,024 B (1-bit) | Z-BUF: 0 B</div>
          </div>

          <div>
            <div class="action-strip" style="margin-top:0;margin-bottom:14px;">
              <a class="link-action" href="./vectorux_showcase.fap" download>Download Real Hardware .fap (63.8 KB) &rarr;</a>
              <a class="link-action secondary" href="../atari/">Open Atari 520STfm Emulator</a>
            </div>

            <h4>Hardware &amp; Keyboard Mapping</h4>
            <div class="table-wrap" style="margin-top:6px;">
              <table class="ledger-table" style="font-size:12px;">
                <thead><tr><th>Control</th><th>Menu / 3D Maze / 3D BSP Behavior</th></tr></thead>
                <tbody>
                  <tr><td class="mono c-cyan">UP / DOWN (W/S)</td><td>Select menu app &middot; Walk forward/back in 3D Maze &middot; Switch 6 BSP scenes</td></tr>
                  <tr><td class="mono c-cyan">LEFT / RIGHT (A/D)</td><td>Turn left/right in 3D Maze &middot; Manual orbit in 3D BSP Viewer</td></tr>
                  <tr><td class="mono c-cyan">OK (Enter / Space)</td><td>Launch selected app &middot; Toggle Maze minimap &middot; Toggle Wireframe (hold: pause spin)</td></tr>
                  <tr><td class="mono c-cyan">BACK (Esc / Bksp)</td><td>Return to 7-app launcher menu or replay vector splash</td></tr>
                </tbody>
              </table>
            </div>

            <h4>Live 1,024-Byte ST7567 Packed 1-Bit VRAM Dump</h4>
            <pre class="vram-dump" id="flipperVramHex">Waiting for first frame...</pre>
          </div>
        </div>

        <div class="metric-line" style="max-width:none;margin-top:20px;">
          <div><div class="metric-val">45,679 <em>B</em></div><div class="metric-lbl">Zero-Import WASM Core</div></div>
          <div><div class="metric-val">1,024 <em>B</em></div><div class="metric-lbl">128&times;64 1-Bit ST7567 VRAM</div></div>
          <div><div class="metric-val">25,891 <em>B</em></div><div class="metric-lbl">ARMv6-M Flash (0 soft-float)</div></div>
          <div><div class="metric-val c-em">63,804 <em>B</em></div><div class="metric-lbl">Compiled Flipper .fap Binary</div></div>
        </div>
      </section>
    </article>
  </div>"""

    return wrap_inner_page(
        title="Live Flipper Zero VectorUX Web Emulator",
        description="Interactive browser Flipper Zero 128x64 ST7567 LCD emulator running the real compiled #![no_std] Q16.16 Rust VectorUX showcase.",
        root_prefix="../",
        active="flipper",
        body_html=body,
        ledger_sha=root_sha,
        extra_scripts='  <script src="./flipper-emu.js"></script>',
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
# Page 5: Full Document Reference Hub (/reference/)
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

        bsp_callout = (
            '<div style="margin:10px 0 14px;padding:10px 14px;border-left:2px solid var(--emerald);background:rgba(52,211,153,0.06);font-size:13.5px;">'
            '<strong>Why Two-Tier BSP?</strong> Zero-byte Z-buffer visibility across 8 MHz 68000 to WebGL2 + compressed <code>O(h)</code> N-D queries without decompression. '
            '<a href="../guide/#why-bsp">Read the full BSP architectural rationale &rarr;</a></div>'
            if cname == "vux-bsp"
            else ""
        )

        crate_sections.append(
            f'<section class="doc-section crate-block" id="crate-{esc(cname)}">'
            f'<div style="display:flex;justify-content:space-between;align-items:baseline;flex-wrap:wrap;gap:12px;">'
            f'<div><div class="eyebrow">{esc(tier)} // <span>{esc(guar)}</span></div>'
            f'<h2 style="margin-bottom:6px;">{esc(cname)}</h2></div>'
            f'{rustdoc_btn}</div>'
            f'<p>{esc(desc)}</p>'
            f'{bsp_callout}'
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
      <button class="toc-toggle" type="button" aria-expanded="false">
        <span>On This Page &mdash; Document Reference ({len(CRATE_SPECS) + 3})</span>
        <span class="toc-chevron" aria-hidden="true">&#9662;</span>
      </button>
      <ul class="toc-list">
        <li><a href="#rustdoc-gateway">Full rustdoc Portal (/api/)</a></li>
        <li><a href="#crates-index">{len(CRATE_SPECS)}-Crate Symbol Index</a></li>
        {toc_crates}
        <li><a href="#cli-reference">vux CLI ({len(CLI_COMMANDS)} Subcommands)</a></li>
      </ul>
    </aside>

    <article class="doc-article">
      <section class="doc-section" id="rustdoc-gateway">
        <div class="eyebrow">DOCUMENT REFERENCE API // <span>{len(CRATE_SPECS)} PUBLIC CRATES + FULL RUSTDOC</span></div>
        <h1>Complete Crate &amp; <span class="accent-grad">CLI Reference</span></h1>
        <p>
          This document reference hub indexes every public module, struct, enum, trait, function, and developer CLI subcommand across the <strong>{len(CRATE_SPECS)} public VectorUX workspace crates</strong> (excluding internal verification harnesses), linked directly to the compiler-generated <strong><code>rustdoc</code> HTML documentation</strong> at <code>/api/</code>.
        </p>
        <div class="action-strip">
          <a class="link-action" href="../api/">Browse Full rustdoc Index (/api/) &rarr;</a>
          <a class="link-action secondary" href="../api/vux_math/index.html">vux_math</a>
          <a class="link-action secondary" href="../api/vux_font/index.html">vux_font</a>
          <a class="link-action secondary" href="../api/vux_bsp/index.html">vux_bsp</a>
          <a class="link-action secondary" href="../api/vux_render/index.html">vux_render</a>
          <a class="link-action secondary" href="../api/vux_dsl/index.html">vux_dsl</a>
          <a class="link-action secondary" href="../api/vux_runtime/index.html">vux_runtime</a>
          <a class="link-action secondary" href="../api/vux_splat/index.html">vux_splat</a>
          <a class="link-action secondary" href="../api/vux_genui/index.html">vux_genui</a>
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
        <h2><code>vux</code> Command-Line Interface ({len(CLI_COMMANDS)} Subcommands)</h2>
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
        title="API & CLI Reference",
        description=f"Complete document reference of modules and symbols across all {len(CRATE_SPECS)} public VectorUX Rust crates and {len(CLI_COMMANDS)} vux developer CLI subcommands.",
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
        <div class="eyebrow">COMPILER-GENERATED RUSTDOC // <span>{len(CRATE_SPECS)} WORKSPACE CRATES &middot; 0 WARNINGS</span></div>
        <h1>VectorUX <span class="accent-grad">rustdoc API Portal</span></h1>
        <p>
          Select any workspace crate below to enter the full document reference <code>rustdoc</code> HTML documentation with cross-crate search, trait implementor lists, and syntax-highlighted source navigation.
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
        description=f"Full compiler-generated rustdoc API documentation for all {len(CRATE_SPECS)} VectorUXFramework workspace crates.",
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
    md_text = scrub_text((ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md").read_text(encoding="utf-8"))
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
        ("figures/fig5_gaussian_splat_benchmarks.svg", "Figure 5 — Clean-Room Gaussian Splat Compression, 2DGS Image Fit PSNR, and wgpu 30 Parity"),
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

    pdf_mb = (ROOT / "docs" / "whitepaper" / "vectorux_whitepaper.pdf").stat().st_size / (1024 * 1024)
    body = f"""  <div class="page-shell">
    <aside class="toc-rail" aria-label="Whitepaper table of contents">
      <button class="toc-toggle" type="button" aria-expanded="false">
        <span>On This Page &mdash; Whitepaper ({len(toc) + 3})</span>
        <span class="toc-chevron" aria-hidden="true">&#9662;</span>
      </button>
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
          <a class="link-action" href="vectorux_whitepaper.pdf">Download IEEEtran PDF ({pdf_mb:.2f} MiB)</a>
          <a class="link-action secondary" href="VECTORUX_WHITEPAPER.md">Raw Markdown</a>
          <a class="link-action secondary" href="../proofs/ledger_manifest.json">Proof Manifest JSON</a>
        </div>
      </div>

      {wp_html}

      <section class="doc-section" id="publication-figures">
        <div class="eyebrow">VECTOR PUBLICATION PLATES // <span>NATIVE SVG FIGURES</span></div>
        <h2>Empirical Benchmark Figures (Fig. 1&ndash;5)</h2>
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
# Page 8: Interactive Laymen Training Course (/course/) — Module 1: Atomics
# ---------------------------------------------------------------------------
def build_course_page(ledger: dict[str, Any]) -> str:
    root_sha = ledger["deterministic_ledger_root_sha256"]
    body = """  <div class="page-shell">
    <aside class="toc-rail" aria-label="Module 1 Training Course syllabus">
      <button class="toc-toggle" type="button" aria-expanded="false">
        <span>Module 1 Syllabus &mdash; Atomics (17)</span>
        <span class="toc-chevron" aria-hidden="true">&#9662;</span>
      </button>
      <ul class="toc-list">
        <li><a href="#intro">00 &middot; Course Launchpad</a></li>
        <li><a href="#ch-vectors">01 &middot; What Are Vectors?</a></li>
        <li><a href="#lab-magnifier" class="sub">Lab 1A: 1000&times; Magnifier</a></li>
        <li><a href="#lab-recipe" class="sub">Lab 1B: B&eacute;zier &amp; SDF Sonar</a></li>
        <li><a href="#ch-displays">02 &middot; How Displays Work</a></li>
        <li><a href="#lab-displays" class="sub">Lab 2: 130-Yr Time Machine</a></li>
        <li><a href="#ch-law">03 &middot; The VectorUX Law</a></li>
        <li><a href="#lab-napkin" class="sub">Lab 3A: Paper Blueprint</a></li>
        <li><a href="#lab-axioms" class="sub">Lab 3B: Doom &rarr; Axiom Tester</a></li>
        <li><a href="#ch-bsp">04 &middot; Deep Dive: BSP</a></li>
        <li><a href="#bsp-part1" class="sub">4A &middot; Painter &amp; Cuts Lab</a></li>
        <li><a href="#bsp-part2" class="sub">4B &middot; Carmack's Doom Lab</a></li>
        <li><a href="#bsp-part3" class="sub">4C &middot; VectorUX Two-Tier Lab</a></li>
        <li><a href="#ch-splats">05 &middot; Gaussian Splats</a></li>
        <li><a href="#lab-splat-atom" class="sub">Lab 5A: Bell Curve &amp; 1-Bit</a></li>
        <li><a href="#lab-splat-3d" class="sub">Lab 5B: 3D Splat Sculptor</a></li>
        <li><a href="#ch-quiz">06 &middot; Mastery Check (5)</a></li>
      </ul>
      <div class="roadmap-rail">
        <div class="c-cyan" style="margin-bottom:4px;">NEXT MODULES (ROADMAP)</div>
        <div>02 &middot; Vector Fonts &amp; OKLCH Color</div>
        <div>03 &middot; Zero-Raster HTML &amp; VUX-DSL</div>
        <div>04 &middot; Bare-Metal Q16 to WebGL2</div>
      </div>
    </aside>

    <article class="doc-article">
      <section class="doc-section" id="intro" data-chapter="LAUNCHPAD">
        <div class="eyebrow">TRAINING COURSE &middot; MODULE 01 // <span>ALL AGES &middot; ZERO CONTENT LOST &middot; BY RAUL ASTUDILLO MARKOCH</span></div>
        <h1>Introduction to the <span class="accent-grad">Atomics of VectorUX</span></h1>
        <p>
          Welcome to the interactive VectorUX Training Course. Whether you are <strong>10 years old and curious how video games draw worlds</strong>, or a <strong>systems engineer dissecting zero-Z-buffer compilers</strong>, every single idea here is explained from scratch using live animations you can poke, drag, slice, and break.
        </p>

        <div class="course-toolbar">
          <div class="course-progress-wrap">
            <span id="courseProgressLabel">MODULE 1 &middot; LAUNCHPAD</span>
            <div class="course-progress-track"><div class="course-progress-fill" id="courseProgressFill"></div></div>
          </div>
          <div style="display:flex;align-items:center;gap:10px;flex-wrap:wrap;">
            <button class="course-btn em" id="courseMathBtn" type="button" aria-pressed="false">Math &amp; Engine: OFF</button>
            <a class="link-action secondary" href="../guide/#why-bsp">Back to Why BSP?</a>
          </div>
        </div>

        <div class="story-callout">
          <span class="tag">How to Use This Course</span><br />
          Play with every glowing canvas! Want just the clear intuition? Keep reading as-is. Want the exact math formulas, Rust crate names, and whitepaper proof numbers? Click <strong>Math &amp; Engine: ON</strong> above at any time!
        </div>

        <div class="split-3">
          <div class="course-mini-panel">
            <h4>1 &amp; 2 &middot; Vectors + Displays</h4>
            <p>Why math recipes crush blurry pixels, and a 130-year tour from glowing electron beams to 1-bit pocket LCDs and VR.</p>
          </div>
          <div class="course-mini-panel">
            <h4>3 &amp; 4 &middot; The Law + BSP Mastery</h4>
            <p>How &ldquo;Can it run Doom?&rdquo; inspired the VectorUX Law&mdash;plus a deep dive into Carmack's Doom BSP and VectorUX's Two-Tier BSP.</p>
          </div>
          <div class="course-mini-panel">
            <h4>5 &middot; Gaussian Splats</h4>
            <p>How soft glowing 3D bell-curve clouds paint photorealistic gardens and auroras using pure math and 0 textures.</p>
          </div>
        </div>
      </section>

      <!-- LESSON 1.1: WHAT ARE VECTORS? -->
      <section class="doc-section" id="ch-vectors" data-chapter="1.1 VECTORS">
        <div class="eyebrow">LESSON 1.1 // <span>ATOM #1: MATHEMATICAL RECIPES</span></div>
        <h2>What Are Vectors? (Recipes vs. Grids of Colored Squares)</h2>
        <p>
          Open almost any photo, website, or video game on a normal computer and zoom way in. Eventually, every smooth letter and curved button shatters into chunky little square tiles called <strong>pixels</strong> (a <em>raster</em> image).
        </p>
        <div class="story-callout">
          <span class="tag">The Mosaic vs. The Recipe</span><br />
          A <strong>pixel image</strong> is like a giant LEGO mosaic: once you glue down 1,000 square bricks, you are stuck with jagged edges forever. A <strong>vector</strong> is a <em>recipe</em>: &ldquo;Start at point A, pull smoothly toward point B, finish at point C.&rdquo; No matter how giant the screen&mdash;or how close you zoom with a microscope&mdash;the computer simply cooks the recipe fresh at razor-sharp perfection!
        </div>
        <div class="math-drawer">
          <span class="tag">Under the Hood &middot; VectorUX vux-math &amp; ADR-02</span><br />
          Raster re-baking explodes memory quadratically at O(z&sup2;) (adaptive mesh climbs from <strong>540 KB &rarr; 519.84 MB</strong> at 1000&times; zoom). VectorUX evaluates exact parametric curves (B&eacute;zier/NURBS) and implicit Signed Distance Fields (SDFs) directly from <code>PrimitiveGeom</code> at a constant <strong>23,600 B (&Delta;0 B RAM)</strong> with &le; <code>0.229 px</code> Hausdorff error from 0.25&times; to 1000&times; zoom.
        </div>

        <div class="lab-box" id="lab-magnifier">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 1A &middot; The Infinite Magnifier (1&times; to 1000&times;)</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn active" id="magAutoBtn" type="button">Auto-Zoom: ON</button>
              <button class="course-btn" id="magResetBtn" type="button">Reset 1&times;</button>
            </div>
          </div>
          <div class="lab-controls">
            <label class="ctrl-group">Zoom <input id="magSlider" type="range" min="1" max="100" value="18" aria-label="Zoom level" /> <strong id="magVal">6&times;</strong></label>
            <span class="ctrl-group">Pixel Mosaic Re-Bake RAM: <strong class="c-amb" id="magRasRam">3.2 MB</strong></span>
            <span class="ctrl-group">VectorUX Recipe RAM: <strong class="c-em">23,600 B (0 B &Delta;)</strong></span>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas" id="cvMagnifier" aria-label="Split comparison of blurry pixel zoom versus crisp vector zoom"></canvas>
          </div>
          <div class="lab-foot">
            <span>Left: <strong>Fixed Pixel Grid</strong> (jagged staircases emerge fast)</span>
            <span>Right: <strong>VectorUX Live Equation</strong> (re-evaluated fresh at every zoom)</span>
          </div>
        </div>

        <h3>Two Vector Superpowers: Curves (B&eacute;ziers) &amp; Distance Fields (SDFs)</h3>
        <p>
          VectorUX combines <strong>two</strong> mathematical recipes into one unified brain:
          <strong>(1) B&eacute;zier Curves</strong>&mdash;imagine stretching rubber strings between sliding beads (<em>De Casteljau's algorithm</em>) to draw letters, icons, and ribbons&mdash;and
          <strong>(2) Signed Distance Fields (SDFs)</strong>&mdash;imagine a bat's sonar telling any point on screen its exact distance to the nearest edge: <em>negative</em> means you are inside the shape, <em>zero</em> means you are standing right on the outline, and <em>positive</em> means you are outside!
        </p>

        <div class="lab-box" id="lab-recipe">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 1B &middot; Play With the Vector Recipe</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn active" data-rec-mode="bezier" type="button">1 &middot; B&eacute;zier String Art</button>
              <button class="course-btn" data-rec-mode="sdf" type="button">2 &middot; SDF Sonar Radar</button>
            </div>
          </div>
          <div class="lab-controls" id="recCtrlBezier">
            <button class="course-btn em active" id="bezPlayBtn" type="button">Pause t</button>
            <label class="ctrl-group">t = <input id="bezTSlider" type="range" min="0" max="100" value="50" aria-label="Bezier parameter t" /> <strong id="bezTVal">0.50</strong></label>
            <button class="course-btn active" id="bezStringsBtn" type="button">De Casteljau Strings: ON</button>
            <button class="course-btn" id="bezPolyBtn" type="button">Wang Polylines: OFF</button>
            <span class="muted">Drag P0&ndash;P3 handles!</span>
          </div>
          <div class="lab-controls" id="recCtrlSdf" style="display:none;">
            <label class="ctrl-group">Liquid Blend (s_min k) <input id="sdfKSlider" type="range" min="0" max="70" value="28" aria-label="Smooth union melt radius" /> <strong id="sdfKVal">28 px</strong></label>
            <span class="ctrl-group">Probe Distance f(p): <strong class="c-cyan" id="sdfReadout">+42.0 px (OUTSIDE)</strong></span>
            <span class="muted">Move pointer over canvas!</span>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas interactive" id="cvRecipe" aria-label="Interactive Bezier curve and Signed Distance Field playground"></canvas>
          </div>
          <div class="lab-foot" id="recFoot">
            <span>Formula: <code>B(t) = (1-t)&sup3;P0 + 3(1-t)&sup2;tP1 + 3(1-t)t&sup2;P2 + t&sup3;P3</code></span>
            <span>Every drag updates the exact live curve with 0 pixels stored.</span>
          </div>
        </div>
      </section>

      <!-- LESSON 1.2: HOW DO DISPLAYS WORK? -->
      <section class="doc-section" id="ch-displays" data-chapter="1.2 DISPLAYS">
        <div class="eyebrow">LESSON 1.2 // <span>130 YEARS OF DISPLAY HISTORY</span></div>
        <h2>How Do Displays Work? (And Why VectorUX Supports All of Them)</h2>
        <p>
          Why do most apps only run on modern phones, laptops, and browsers? Because they were engineered around <strong>one narrow type of screen</strong>: millions of glowing Red-Green-Blue pixel dots backed by a powerful graphics card.
        </p>
        <p>
          Humanity actually invented <strong>six totally different ways</strong> to turn electricity or motion into pictures&mdash;and many of the earliest displays did not even have pixels at all! Because VectorUX speaks pure math instead of baked pixels, it translates one single scene into <strong>every display ever built</strong>.
        </p>
        <div class="story-callout">
          <span class="tag">One Painting, Six Magical Brushes</span><br />
          Think of a screen as a robot artist waiting for instructions. One robot shoots a glowing lightning beam across glass (Vector CRT). Another drags a real ink pen across paper (Plotter). Another pushes tiny Braille pins up for fingertips. Another flips microscopic black-and-white magnetic beads (E-Ink). Click through time below and watch the <strong>exact same VectorUX scene</strong> transform for all six!
        </div>

        <div class="lab-box" id="lab-displays">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 2 &middot; 130-Year Display History Simulator</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn em" id="dispTourBtn" type="button">Auto-Tour Eras: OFF</button>
              <button class="course-btn active" id="dispDitherBtn" type="button" style="display:none;">4&times;4 Bayer Dither: ON</button>
            </div>
          </div>
          <div class="lab-controls" id="dispTabs">
            <button class="course-btn active" data-era="xycrt" type="button">1897 &middot; XY Vector CRT</button>
            <button class="course-btn" data-era="plotter" type="button">1959 &middot; Pen Plotter</button>
            <button class="course-btn" data-era="braille" type="button">1970s &middot; Braille TTY</button>
            <button class="course-btn" data-era="atari" type="button">1985 &middot; Raster CRT (Atari ST)</button>
            <button class="course-btn" data-era="flipper" type="button">1-Bit LCD (Flipper / E-Ink)</button>
            <button class="course-btn" data-era="oled" type="button">Modern RGB OLED &amp; XR</button>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas tall crosshair" id="cvDisplay" aria-label="Animated hardware display history simulator"></canvas>
          </div>
          <div class="lab-foot" id="dispStory">
            <span><strong class="c-em">1897&ndash;1979 XY Vector CRT (Class 2):</strong> Magnets bend a live electron beam directly along math lines&mdash;ZERO pixels, infinite line smoothness, glowing green phosphor trails!</span>
            <span class="c-cyan">Same VectorUX scene &middot; 0 raster assets</span>
          </div>
        </div>

        <div class="table-wrap">
          <table class="ledger-table">
            <thead>
              <tr><th>Era &amp; Hardware</th><th>Physical Mechanism</th><th>VectorUX Class</th><th>Key Constraint Solved</th></tr>
            </thead>
            <tbody>
              <tr><td class="mono c-cyan">1897&ndash;1979 XY CRT</td><td>Steered electron beam on glowing phosphor</td><td class="mono">Class 2</td><td>Continuous strokes, zero pixel grid</td></tr>
              <tr><td class="mono c-cyan">1959 HP-GL/2 Plotter</td><td>Motorized ink pen on paper (1016 DPI)</td><td class="mono">Class 2</td><td>Irreversible ink &rarr; Front-to-Back clipping</td></tr>
              <tr><td class="mono c-cyan">1970s Braille TTY</td><td>2&times;4 tactile pins / Unicode <code>U+2800..FF</code></td><td class="mono">Class 0</td><td>&le; 8,192 B frame, zero graphics card</td></tr>
              <tr><td class="mono c-cyan">1985 Atari 520STfm</td><td>Scanning electron beam + 512 KiB ST-RAM</td><td class="mono">Class 1A</td><td>8 MHz 68000, 0 FPU, 0 B Z-buffer (<a href="../atari/">Try live &rarr;</a>)</td></tr>
              <tr><td class="mono c-cyan">Flipper Zero / E-Ink</td><td>1-bit pixels (1,024 B VRAM) or 0 Hz magnetic ink</td><td class="mono">Class 1A</td><td>25,896 B Flash, 4&times;4 Bayer dithering (<a href="../flipper/">Try live &rarr;</a>)</td></tr>
              <tr><td class="mono c-cyan">Modern OLED / WebGL2 / XR</td><td>Millions of RGB subpixels + programmable shaders</td><td class="mono">Class 1B &amp; 3</td><td>Analytical SDFs + 0 B Z-buffer transparency (<a href="../studio/">Try Studio &rarr;</a>)</td></tr>
            </tbody>
          </table>
        </div>
        <div class="math-drawer">
          <span class="tag">Under the Hood &middot; 5 Display Classes (vux-render)</span><br />
          VectorUX maps every display to a 4-tuple <code>D = (&Omega;, &Phi;, &Gamma;, &kappa;)</code> across 7 deterministic backends (<code>braille_tty</code>, <code>mono_1bit</code>, <code>rgb_raster</code>, <code>svg_path</code>, <code>plotter_hpgl</code>, <code>canvas2d_js</code>, <code>webgl2_sdf</code>)&mdash;all verified in <code>proofs/renders/manifest.json</code> with <strong>0 Bytes</strong> of hardware Z-buffer.
        </div>
      </section>

      <!-- LESSON 1.3: WHAT DOES THE VECTORUX LAW MEAN? -->
      <section class="doc-section" id="ch-law" data-chapter="1.3 THE LAW">
        <div class="eyebrow">LESSON 1.3 // <span>ORIGIN STORY: FROM DOOM TO PURE VECTORS</span></div>
        <h2>What Does the VectorUX Law Mean?</h2>
        <p>
          You have probably heard the famous internet joke called the <strong>Doom Law</strong>:
          <em>&ldquo;If it has a display, it can run Doom.&rdquo;</em>
          Since 1993, clever engineers have gotten the classic game <em>Doom</em> running on graphing calculators, ATMs, smart refrigerators, printers, Lego bricks, and even a digital pregnancy test!
        </p>
        <div class="story-callout">
          <span class="tag">The Big Flip That Started VectorUX</span><br />
          We asked a wild follow-up question: <strong>Doom is awesome, but it is still a whole video game with megabytes of monster pictures and level maps. What if we ran something MUCH simpler than Doom&mdash;just a tiny set of pure mathematical vectors?</strong> How small could a screen get before drawing a button or a shape becomes physically impossible?
        </div>
        <p>
          To answer that, grab a sheet of graph paper and a pencil. If you wanted to describe a clean user interface <em>on paper</em> so ANY machine&mdash;from a 1959 pen plotter to a 2026 VR headset&mdash;could draw it accurately, what would it look like?
        </p>

        <div class="lab-box" id="lab-napkin">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 3A &middot; How a VectorUX Interface Looks on Paper</div>
            <span class="mono muted" style="font-size:11px;">Click or hover any recipe line on the left!</span>
          </div>
          <div class="napkin-split">
            <div class="napkin-paper" id="napkinLines">
              <div class="mono c-cyan" style="font-size:10.5px;letter-spacing:0.12em;">PAPER SPECIFICATION (4 PURE EQUATIONS &middot; 164 BYTES)</div>
              <button class="napkin-line active" data-prim="card" type="button">
                1. RoundedRect(center=(0, 0), size=(0.82, 0.56), r=0.08)
                <span class="ln-sub">Draws the smooth card frame&mdash;zero corner stairsteps at any size.</span>
              </button>
              <button class="napkin-line" data-prim="wave" type="button">
                2. CubicBezier(P0=(-0.34, 0.05), P1=(-0.12, -0.22), P2=(0.14, 0.24), P3=(0.34, -0.06))
                <span class="ln-sub">Live heartbeat/telemetry curve evaluated smoothly across the card.</span>
              </button>
              <button class="napkin-line" data-prim="dot" type="button">
                3. CircleSDF(center=(0.34, -0.06), radius=0.045, glow=OKLCH)
                <span class="ln-sub">Pulsing beacon at the tip of the wave using exact distance math.</span>
              </button>
              <button class="napkin-line" data-prim="label" type="button">
                4. VectorGlyphs(&quot;OK &middot; 98%&quot;, stroke_mode=DualAnalytical)
                <span class="ln-sub">Crisp geometric letters&mdash;no font bitmap image needed!</span>
              </button>
            </div>
            <div class="lab-canvas-wrap">
              <canvas class="lab-canvas" id="cvNapkin" aria-label="Live graph-paper blueprint rendering of four vector equations"></canvas>
            </div>
          </div>
        </div>

        <h3>The 4 Napkin Rules (Axioms A1&ndash;A4)</h3>
        <p>
          When you write that down carefully, you discover the exact mathematical boundary of the <strong>VectorUX Law</strong>. A device does <em>not</em> need color, a GPU, a Z-buffer, or even 60 FPS! It only needs to pass <strong>4 tiny rules</strong>:
          <strong>(A1)</strong> at least a <code>2&times;2</code> space so two spots are separate,
          <strong>(A2)</strong> at least <code>2</code> distinguishable states (like ink vs. paper, light vs. dark, or raised vs. flat Braille pin),
          <strong>(A3)</strong> it finishes drawing in finite time (even <code>0 Hz</code> E-Ink or paper counts!), and
          <strong>(A4)</strong> when you point to coordinate <code>(x, y)</code>, the device predictably lands within half a dot of that exact spot.
        </p>

        <div class="lab-box" id="lab-axioms">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 3B &middot; &ldquo;Can It Run VectorUX?&rdquo; Axiom Stress-Tester</div>
            <span class="verdict-badge pass" id="axVerdict">ADMISSIBLE &middot; RUNS VECTORUX</span>
          </div>
          <div class="lab-controls" id="axPresets">
            <button class="course-btn active" data-dev="flipper" type="button">Flipper Zero (128&times;64)</button>
            <button class="course-btn" data-dev="atari" type="button">Atari 520ST (640&times;200)</button>
            <button class="course-btn" data-dev="plotter" type="button">Pen Plotter (0 Hz Ink)</button>
            <button class="course-btn" data-dev="toaster" type="button">Toaster LED (16&times;8)</button>
            <button class="course-btn" data-dev="eink" type="button">E-Ink Tag (0 Hz)</button>
            <button class="course-btn" data-dev="tiny" type="button">4&times;4 Mini Grid</button>
            <button class="course-btn" data-dev="led1" type="button">1&times;1 Power LED</button>
            <button class="course-btn" data-dev="dead" type="button">1-Color Dead Screen</button>
          </div>
          <div class="lab-controls">
            <label class="ctrl-group">Width <input id="axW" type="range" min="1" max="128" value="128" /> <strong id="axWVal">128</strong></label>
            <label class="ctrl-group">Height <input id="axH" type="range" min="1" max="64" value="64" /> <strong id="axHVal">64</strong></label>
            <label class="ctrl-group">Color States <input id="axC" type="range" min="1" max="16" value="2" /> <strong id="axCVal">2</strong></label>
            <label class="ctrl-group">Refresh <strong id="axHzVal">60 Hz</strong></label>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas compact" id="cvAxiom" aria-label="Simulated target device rendering under VectorUX Law axioms"></canvas>
          </div>
          <div class="axiom-grid" id="axiomGrid">
            <div class="axiom-card pass" id="axCard1"><span><strong>A1 &middot; Separable Space</strong> (&ge; 2&times;2)</span><span class="c-em">PASS</span></div>
            <div class="axiom-card pass" id="axCard2"><span><strong>A2 &middot; Contrast</strong> (&ge; 2 states)</span><span class="c-em">PASS</span></div>
            <div class="axiom-card pass" id="axCard3"><span><strong>A3 &middot; Finite Time</strong> (incl. 0 Hz ink)</span><span class="c-em">PASS</span></div>
            <div class="axiom-card pass" id="axCard4"><span><strong>A4 &middot; Addressable</strong> (&le; &frac12;&delta; error)</span><span class="c-em">PASS</span></div>
          </div>
          <div class="lab-foot" id="axNote">
            <span><strong>Nyquist Check (Theorem 3.2):</strong> Readable ASCII letters need at least <code>5&times;7</code> dots. Drop below that and VectorUX gracefully switches to symbolic Braille!</span>
          </div>
        </div>
        <div class="math-drawer">
          <span class="tag">Under the Hood &middot; Theorem 1.1 (Vector Law Computability)</span><br />
          For any display <code>D = (&Omega;, &Phi;, &Gamma;, &kappa;)</code> satisfying <code>A1&ndash;A4</code>, every finite Equation Graph projects with bounded chordal Hausdorff error <code>&epsilon;_total &le; &frac12;&delta;_D</code> (via Wang/De Casteljau subdivision), SDF boundary precision <code>&le; &frac12;&delta;_D</code>, and deterministic global 3D visibility in <strong>0 B Z-buffer</strong> via Tier-2 Render-BSP.
        </div>
      </section>

      <!-- LESSON 1.4: INTRODUCTION TO BSP (DENSE MASTERCLASS) -->
      <section class="doc-section" id="ch-bsp" data-chapter="1.4 BSP DEEP DIVE">
        <div class="eyebrow">LESSON 1.4 // <span>DENSE DEEP DIVE &middot; THE ENGINE OF ORDER</span></div>
        <h2>Introduction to BSP: From Paper Cuts to Doom to VectorUX</h2>
        <p>
          This is the heart of the machine&mdash;so let us take our time and make sure you understand <strong>Binary Space Partitioning (BSP)</strong> so deeply you could explain it at the dinner table!
        </p>

        <h3 id="bsp-part1">Part 4A &middot; The Painter's Problem &amp; Cutting Space in Half</h3>
        <p>
          Imagine painting a sunny landscape on canvas: a distant mountain, a house in the middle, and a tree up front. If you paint the <strong>tree first</strong> and the <strong>mountain second</strong>, the mountain accidentally wipes out the tree! A real painter ALWAYS paints <strong>Back-to-Front</strong>: sky &rarr; mountain &rarr; house &rarr; tree.
        </p>
        <div class="story-callout">
          <span class="tag">The Pinwheel Trap (Why Simple Sorting Breaks!)</span><br />
          &ldquo;Wait,&rdquo; you might say, &ldquo;can't the computer just measure how far away each wall is and sort them?&rdquo; <strong>Nope!</strong> Imagine three playing cards tucked under each other in a triangle pinwheel: Card A is in front of Card B, Card B is in front of Card C, and Card C is in front of Card A! No matter which order you pick, one card will draw on top of the wrong neighbor!
        </div>
        <p>
          <strong>Enter BSP (Binary Space Partitioning), invented by Fuchs, Kedem &amp; Naylor in 1980:</strong>
          Take an infinite straight laser beam (in 2D, a line; in 3D, a flat sheet called a <em>hyperplane</em>) and slice the room into two sides: the <strong>Front (<code>+</code>)</strong> half and the <strong>Back (<code>-</code>)</strong> half.
          If a wall crosses the laser line (like in our Pinwheel Trap!), the laser cleanly <strong>splits that wall into two smaller pieces</strong> so nothing ever overlaps cyclically again! Then you repeat the cut inside each half until every pocket is completely simple&mdash;forming a <strong>Binary Tree</strong>!
        </p>
        <p>
          <strong>Here is the magic trick:</strong> Once the BSP tree is built, you NEVER have to sort walls again! No matter where the camera flies, you just stand at the top cut line and ask ONE yes/no question:
          <em>&ldquo;Am I on the Front (<code>+</code>) side or the Back (<code>-</code>) side of this line?&rdquo;</em>
          If you want <strong>Painter's Order (Back-to-Front)</strong>, always visit the <em>farther</em> side first, draw the cut wall, then visit the <em>closer</em> side! That single rule guarantees <strong>100% mathematically perfect 3D visibility from EVERY angle with 0 Bytes of Z-buffer!</strong>
        </p>

        <div class="lab-box" id="lab-bsp-core">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 4A &middot; Build &amp; Walk a Live BSP Tree</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn active" data-bsp-map="room" type="button">4-Wall Room</button>
              <button class="course-btn" data-bsp-map="corridor" type="button">L-Corridor</button>
              <button class="course-btn" data-bsp-map="pinwheel" type="button">Pinwheel Split Trap!</button>
            </div>
          </div>
          <div class="lab-controls">
            <button class="course-btn em active" data-bsp-order="btf" type="button">Back-to-Front (Painter)</button>
            <button class="course-btn" data-bsp-order="ftb" type="button">Front-to-Back (Doom)</button>
            <button class="course-btn" id="bspStepCutBtn" type="button">Step Cuts: ALL</button>
            <button class="course-btn amb" id="bspReplayBtn" type="button">&#9654; Slow-Mo Paint Replay</button>
            <span class="muted">Drag the glowing Eye around the room!</span>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas tall interactive" id="cvBspCore" aria-label="Interactive 2D BSP space partitioner, synchronized binary tree, and 1st-person painter strip"></canvas>
          </div>
          <div class="lab-foot" id="bspCoreFoot">
            <span>Signed plane test: <code>s(eye) = n &middot; eye - d</code> &rarr; decides Front vs. Back in 2 multiplications!</span>
            <span class="c-em" id="bspOrderReadout">Draw order: &mdash;</span>
          </div>
        </div>

        <h3 id="bsp-part2">Part 4B &middot; How John Carmack Used BSP in Doom (1993)</h3>
        <p>
          Jump back to <strong>1993</strong>. A typical home computer had a 25&ndash;33 MHz 386/486 CPU, <strong>4 MB of RAM</strong>, and <strong>NO 3D graphics card</strong>&mdash;zero GPU, zero Z-buffer!
          Earlier, <em>Wolfenstein 3D</em> (1992) worked only because every single wall lived on a rigid checkerboard grid at one flat height. For <em>Doom</em>, John Carmack wanted diagonal walls, grand courtyards, bridges, flickering light shafts, and stairs&mdash;running smoothly on a humble 486!
        </p>
        <div class="split-2" style="margin:14px 0 18px;">
          <div class="course-mini-panel">
            <h4>Step 1 &middot; Offline WAD BSP Compiler</h4>
            <p>Before shipping Doom, id Software ran a tool (<code>NODEBSP</code>) that sliced every level map into a 2D BSP tree of convex floor pockets (<strong>Subsectors</strong>) and wall fragments (<strong>Segs</strong>), saving the finished tree right inside <code>DOOM.WAD</code>.</p>
          </div>
          <div class="course-mini-panel">
            <h4>Step 2 &middot; Front-to-Back + 1D Column Shield</h4>
            <p>Instead of painting distant walls first (wasting precious CPU pixels that get covered up!), Carmack walked the BSP tree <strong>Front-to-Back (closest FIRST!)</strong> and kept a tiny 320-slot strip tracking which vertical screen columns were already sealed shut by solid walls!</p>
          </div>
        </div>
        <div class="story-callout">
          <span class="tag">Why Doom Was Blazingly Fast (Zero Overdraw!)</span><br />
          Think of looking through a narrow doorway into a giant castle. Once the left door frame and right door frame fill up 80% of your vision, Doom marks those screen columns <strong>&ldquo;CLOSED!&rdquo;</strong>. When the BSP tree checks rooms hiding behind those walls, Doom sees their bounding boxes lie entirely behind closed columns&mdash;and <strong>skips entire wings of the castle without drawing a single pixel!</strong>
        </div>

        <div class="lab-box" id="lab-doom">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 4B &middot; Carmack's 1993 Front-to-Back Doom Occlusion Engine</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn em active" id="doomOptBtn" type="button">Carmack Early-Exit: ON</button>
              <button class="course-btn active" id="doomSpinBtn" type="button">Auto-Look: ON</button>
            </div>
          </div>
          <div class="lab-controls">
            <label class="ctrl-group">Look Angle <input id="doomAngSlider" type="range" min="-180" max="180" value="-35" aria-label="Player look angle" /> <strong id="doomAngVal">-35&deg;</strong></label>
            <span class="ctrl-group">Walls Drawn: <strong class="c-em" id="doomDrawn">0</strong></span>
            <span class="ctrl-group">Skipped (Culled!): <strong class="c-cyan" id="doomCulled">0</strong></span>
            <span class="ctrl-group">Overdraw: <strong class="c-amb" id="doomOverdraw">0.0&times;</strong></span>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas tall interactive" id="cvDoom" aria-label="Interactive Doom front-to-back BSP traversal with 1D horizontal column occlusion bar"></canvas>
          </div>
          <div class="lab-foot">
            <span>Drag the player arrow or aim slider. Watch green <strong>1D occlusion columns</strong> lock out distant rooms behind solid walls!</span>
            <span><strong>Z-Buffer Used: 0 Bytes</strong></span>
          </div>
        </div>

        <p>
          <strong>The Catch in 1993:</strong> Because Carmack baked Doom's BSP tree offline onto disk, walls could <em>never slide sideways or rotate</em> (only move straight up and down as doors, lifts, and crushers!). For thirty years, people assumed: <em>&ldquo;BSP is an ancient trick that only works on frozen 1990s corridors.&rdquo;</em>
        </p>

        <h3 id="bsp-part3">Part 4C &middot; How VectorUX Reinvented BSP (4 Giant Leaps!)</h3>
        <p>
          VectorUX shattered that 1990s myth. Instead of throwing BSP away for heavy 8.3 MB Z-buffers, VectorUX upgraded BSP into a <strong>Two-Tier Mathematical Architecture</strong> that solves <em>four</em> modern problems at once:
        </p>
        <div class="split-2" style="margin:14px 0 18px;">
          <div class="course-mini-panel">
            <h4>Leap 1 &middot; True 3D UI &amp; Glass Transparency (0 B Z-Buf)</h4>
            <p>Hardware Z-buffers choke on see-through glass menus because a depth pixel can only remember ONE distance. VectorUX's <strong>Tier-2 Render-BSP</strong> walks full 3D tilted planes back-to-front in &le; <code>512 B</code> of stack SRAM&mdash;giving <strong>exact glass transparency</strong> from an Atari ST to WebGL2!</p>
          </div>
          <div class="course-mini-panel">
            <h4>Leap 2 &middot; Moving UI at 120 FPS (Dynamic Slabs!)</h4>
            <p>VectorUX splits a screen into a <strong>Static Backdrop BSP</strong> (built once in <code>2.7 ms</code>) plus lightweight <strong>Dynamic Slabs</strong> for moving windows, dragging cards, and popups&mdash;updating in <code>0.011 ms</code> (<strong>168&times; faster</strong> than rebuilding, <code>0</code> glitches across 500 frames!).</p>
          </div>
          <div class="course-mini-panel">
            <h4>Leap 3 &middot; Compress &amp; Search Without Unzipping (<code>VUXB</code>)</h4>
            <p>Hyperplanes work in <strong>16D or 32D data</strong> too! VectorUX's <strong>Tier-1 Data-BSP</strong> packs data <code>3.4&ndash;6.1&times;</code> smaller than JSON and stamps every branch with <code>right_skip_bytes</code>. Queries jump straight over <strong>97%+ of the compressed file</strong> without unzipping it!</p>
          </div>
          <div class="course-mini-panel">
            <h4>Leap 4 &middot; Why Two Tiers Must Stay Separate (Theorem 4.1)</h4>
            <p>Flatten a 3D two-story house onto one 2D floorplan and upstairs rooms collide with downstairs rooms! Projecting an <em>N</em>-D Data-BSP directly into 3D causes <strong>1,616 visibility bugs</strong>. VectorUX rotates data cleanly via <strong>Stiefel geodesics</strong> and builds a fresh 3D Render-BSP in <code>~1.5 ms</code> &rarr; <strong>0 bugs!</strong></p>
          </div>
        </div>

        <div class="lab-box" id="lab-vux-bsp">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 4C &middot; VectorUX Two-Tier BSP Sandbox</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn active" data-vuxbsp="skip" type="button">1 &middot; Zero-Unzip Skip-Jump (VUXB)</button>
              <button class="course-btn" data-vuxbsp="slab" type="button">2 &middot; Dynamic Glass Slab vs Z-Buf</button>
            </div>
          </div>
          <div class="lab-controls" id="vuxBspCtrlSkip">
            <span class="ctrl-group">VUXB Bytes Touched: <strong class="c-em" id="skipPct">2.4%</strong></span>
            <span class="ctrl-group">Traditional gzip/JSON: <strong class="c-amb">100.0% (Full Unzip)</strong></span>
            <span class="ctrl-group">Points Matched: <strong class="c-cyan" id="skipHits">14</strong></span>
            <span class="muted">Drag the cyan Query Box across the clusters!</span>
          </div>
          <div class="lab-controls" id="vuxBspCtrlSlab" style="display:none;">
            <button class="course-btn em active" id="slabModeBtn" type="button">VectorUX BSP (0 B Z-Buf): EXACT ALPHA</button>
            <span class="ctrl-group">Dynamic Slab Update: <strong class="c-em">0.011 ms (168&times; faster)</strong></span>
            <span class="muted">Drag the frosted glass modal over the 3D panels!</span>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas tall interactive" id="cvVuxBsp" aria-label="Interactive VectorUX VUXB skip-jump query and Dynamic Translucent UI Slab sandbox"></canvas>
          </div>
          <div class="lab-foot" id="vuxBspFoot">
            <span>Bottom byte ribbon shows glowing <code>right_skip_bytes</code> laser hops leaping straight over untouched compressed chunks!</span>
            <span>Honest limit: pure white noise falls back cleanly to <code>0x04 Raw</code> (Shannon floor).</span>
          </div>
        </div>
        <div class="math-drawer">
          <span class="tag">Under the Hood &middot; Verified Proofs (ADR-04, ADR-05, ADR-07)</span><br />
          <strong>Tier 1 (VUXB):</strong> Closed-loop BFOS DP + <code>LEAF_CODEC_ADAPTIVE_COL</code> achieves <code>0-ULP</code> lossless <strong>3.44&ndash;6.10&times;</strong> vs JSON, <strong>1.15&ndash;1.72&times;</strong> vs C <code>zlib</code>, <strong>1.61&ndash;1.76&times;</strong> vs Parquet+Zstd, answering range queries in <code>47&ndash;168 &mu;s</code> scanning <code>0.83&ndash;2.65%</code> of bytes (<code>0</code> panics across 100,000 fuzz mutations).<br />
          <strong>Tier 2 (RenderBsp3D):</strong> <code>0</code> occlusion inversions across 36 poses (vs <code>1,616</code> direct <em>N</em>-D control), <code>0.011 ms</code> 32-slab dynamic update, <code>1.111&times;</code> max split across 500 frames.
        </div>
      </section>

      <!-- LESSON 1.5: INTRODUCTION TO GAUSSIAN SPLATS -->
      <section class="doc-section" id="ch-splats" data-chapter="1.5 SPLATS">
        <div class="eyebrow">LESSON 1.5 // <span>ATOM #5: PAINTING WITH GLOWING MATH CLOUDS</span></div>
        <h2>Introduction to Gaussian Splats</h2>
        <p>
          We have seen that sharp vector curves and BSP planes are unbeatable for letters, buttons, blueprints, and 3D user interfaces.
          <strong>Wait&mdash;be honest!</strong> What happens if you try to turn a misty forest, shimmering koi pond, soft aurora sky, or fuzzy photograph into hard, sharp vector polygons? It looks stiff and blocky (in VectorUX's honest tests, hard polygonization drops to just <code>18.154 dB</code> on noisy textures!).
        </p>
        <div class="story-callout">
          <span class="tag">The Glowing Jellybean Secret</span><br />
          How do you paint fluffy clouds, glowing water, and photorealistic 3D worlds using <strong>ZERO image textures and 100% pure math</strong>? Meet the <strong>Gaussian Splat</strong>! Imagine filling 3D space with thousands of tiny, soft, translucent <strong>3D glowing jellybeans (ellipsoids)</strong>. Each jellybean is brightest in its belly and smoothly fades to invisible mist at its edges following nature's famous <strong>Bell Curve</strong> (the Gaussian function)!
        </div>
        <p>
          Every single Gaussian Splat is just <strong>five tiny math numbers</strong> (packed into <code>64 bytes</code> on GPU, or <code>36 bytes</code> in integer Q16 for microcontrollers!):
          <strong>(1) Center</strong> <code>(x, y, z)</code> where it floats,
          <strong>(2) Stretch</strong> <code>(s_x, s_y, s_z)</code> making it a round pearl, a flat pancake leaf, or a long neon laser beam,
          <strong>(3) Tilt</strong> (a 3D rotation),
          <strong>(4) Color</strong> (in perceptual OKLCH), and
          <strong>(5) Opacity &alpha;</strong> (how misty or solid it is).
          Shine your camera's eyes through thousands of these sorted back-to-front (still <strong>0 Bytes of Z-buffer!</strong>), and soft glowing reality appears out of pure equations!
        </p>

        <div class="lab-box" id="lab-splat-atom">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 5A &middot; Anatomy of One Gaussian Splat (Live Bell Curve)</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn active" id="splatRingsBtn" type="button">1&sigma;/2&sigma;/3&sigma; X-Ray: ON</button>
              <button class="course-btn amb" id="splatBayerBtn" type="button">1-Bit Flipper Bayer: OFF</button>
            </div>
          </div>
          <div class="lab-controls">
            <label class="ctrl-group">Stretch X <input id="spSx" type="range" min="18" max="115" value="76" /> <strong id="spSxVal">76</strong></label>
            <label class="ctrl-group">Stretch Y <input id="spSy" type="range" min="12" max="95" value="34" /> <strong id="spSyVal">34</strong></label>
            <label class="ctrl-group">Tilt <input id="spAng" type="range" min="-90" max="90" value="-24" /> <strong id="spAngVal">-24&deg;</strong></label>
            <label class="ctrl-group">Opacity &alpha; <input id="spAlpha" type="range" min="15" max="100" value="88" /> <strong id="spAlphaVal">0.88</strong></label>
            <label class="ctrl-group">Hue <input id="spHue" type="range" min="0" max="360" value="196" /></label>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas" id="cvSplatAtom" aria-label="Single 2D Gaussian splat ellipsoid with live synchronized 1D bell curve cross-section"></canvas>
          </div>
          <div class="lab-foot">
            <span>Left: <strong>Analytical Splat</strong> <code>G(d) = &alpha; &middot; exp(-q(d))</code> (try Flipper 1-Bit mode to see Q16 Bayer dithering!)</span>
            <span>Right: <strong>Live Bell Curve Slice</strong> across the splat center</span>
          </div>
        </div>

        <div class="lab-box" id="lab-splat-3d">
          <div class="lab-head">
            <div class="lab-title"><span class="live-dot"></span> Interactive Lab 5B &middot; 3D Gaussian Splat Cloud Sculptor (0 B Z-Buffer)</div>
            <div style="display:flex;gap:8px;flex-wrap:wrap;">
              <button class="course-btn active" data-sp-scene="lantern" type="button">Lantern &amp; Koi Pond</button>
              <button class="course-btn" data-sp-scene="aurora" type="button">Planetary Aurora Ring</button>
              <button class="course-btn em active" id="spOrbitBtn" type="button">Auto-Orbit: ON</button>
            </div>
          </div>
          <div class="lab-controls">
            <label class="ctrl-group">Splat Count <input id="spCount" type="range" min="16" max="360" value="260" aria-label="Number of 3D Gaussian splats" /> <strong id="spCountVal">260</strong></label>
            <label class="ctrl-group">Ellipsoid X-Ray Curtain <input id="spCurtain" type="range" min="0" max="100" value="50" aria-label="Split curtain X-ray reveal" /> <strong id="spCurtainVal">50%</strong></label>
            <span class="muted">Drag horizontally or vertically to orbit in 3D!</span>
          </div>
          <div class="lab-canvas-wrap">
            <canvas class="lab-canvas tall interactive" id="cvSplat3d" aria-label="Interactive 3D orbiting Gaussian Splat cloud with split-curtain ellipsoid wireframe X-ray"></canvas>
          </div>
          <div class="lab-foot">
            <span>Slide <strong>Splat Count</strong> down to 16 to see raw jellybeans, then up to 360 to watch the 3D scene crystallize!</span>
            <span>Sorted Back-to-Front &middot; <strong>0 Textures &middot; 0 B Z-Buffer</strong></span>
          </div>
        </div>
        <div class="math-drawer">
          <span class="tag">Under the Hood &middot; VectorUX Gaussian Splats (ADR-13 &amp; ADR-14)</span><br />
          3D covariance <code>&Sigma; = R(q) diag(s&sup2;) R(q)&top;</code> projects via EWA Jacobian <code>&Sigma;_2D = (J W &Sigma; W&top; J&top;) + 0.3 I</code>. Clean-room <code>vux-splat</code> (0 external deps) reads <code>.ply</code>, <code>.spz</code> v1&ndash;v3 (<code>20.83&times;</code> vs <code>.ply</code> @ 1k noisy SH-3), and ratified <code>KHR_gaussian_splatting</code> <code>.glb</code>, fits same-image <code>128&times;128</code> 2DGS at <strong>19.81 dB</strong> (beating <code>18.154 dB</code> BFOS polygons; <code>20.85 dB</code> Bayes floor), runs 4-pass <code>wgpu 30</code> zero-Z compositing at <strong>66.19 dB</strong> parity + <code>O(N)</code> 4-pass GPU LSD radix sort, indexes 10k <code>.vuxs</code> trees (<code>6.66&times;</code> KNN speedup), and executes <code>GaussianSplat2DQ16</code> on Class 1A MCUs within <strong>2.286 LSB</strong> (linked <code>11,440 B</code> Flash, 0 float). Live portal showcases: <a href="../lumina/">/lumina/</a> (44,015 2.5D depth-lifted splats, 34.41 dB, 488 KB VUXP) and <a href="../splats/">/splats/</a>.
        </div>
        <div class="action-strip">
          <a class="link-action" href="../lumina/">Explore 44,015 Splats Live in Lumina &rarr;</a>
          <a class="link-action" href="../splats/">Explore 4-Layer Planetary Splat Observatory &rarr;</a>
        </div>
      </section>

      <!-- CAPSTONE: 5-QUESTION MASTERY CHECK -->
      <section class="doc-section" id="ch-quiz" data-chapter="MASTERY CHECK">
        <div class="eyebrow">MODULE 01 CAPSTONE // <span>ATOMICS MASTERY CHECK</span></div>
        <h2>Test Your Intuition (5 Quick Scenarios)</h2>
        <p>
          No trick questions&mdash;just five fun thought experiments to lock in everything you learned across Module 1!
        </p>
        <div style="display:flex;align-items:center;justify-content:space-between;flex-wrap:wrap;gap:10px;padding:10px 14px;border:1px solid var(--hairline);background:var(--code-bg);">
          <span class="mono c-cyan" style="font-size:12px;">MODULE 1 SCORE: <strong id="quizScore">0 / 5</strong></span>
          <button class="course-btn" id="quizResetBtn" type="button">Reset Check</button>
        </div>

        <div class="quiz-list" id="quizList">
          <div class="quiz-card" data-q="0" data-ans="1">
            <div class="quiz-q">1. You zoom 1,000&times; closer into a VectorUX button. How much extra memory does the button's math recipe need?</div>
            <div class="quiz-opts">
              <button class="quiz-opt" data-opt="0" type="button">1,000,000&times; more RAM for bigger tiles</button>
              <button class="quiz-opt" data-opt="1" type="button">0 extra bytes&mdash;it just re-evaluates the equation!</button>
            </div>
            <div class="quiz-fb" data-explain="Spot on! Re-baking pixels explodes quadratically (540 KB -> 519.8 MB), whereas a mathematical recipe stays constant at 23,600 B."></div>
          </div>

          <div class="quiz-card" data-q="1" data-ans="0">
            <div class="quiz-q">2. Why can't a 1959 mechanical HP-GL/2 ink pen plotter simply draw hidden walls first and &ldquo;paint over them&rdquo; later?</div>
            <div class="quiz-opts">
              <button class="quiz-opt" data-opt="0" type="button">Physical ink on paper cannot be erased&mdash;hidden lines must be clipped Front-to-Back first!</button>
              <button class="quiz-opt" data-opt="1" type="button">Because pen plotters only understand 32-bit Z-buffers.</button>
            </div>
            <div class="quiz-fb" data-explain="Exactly! Real ink is irreversible. That is why VectorUX's BSP can walk Front-to-Back to clip occluded strokes before the pen touches paper."></div>
          </div>

          <div class="quiz-card" data-q="2" data-ans="1">
            <div class="quiz-q">3. Under the VectorUX Law (Axioms A1&ndash;A4), can a 0 Hz E-Ink price tag that only changes once a week run VectorUX? What about a 1&times;1 single blinking power LED?</div>
            <div class="quiz-opts">
              <button class="quiz-opt" data-opt="0" type="button">Neither&mdash;VectorUX requires at least 60 Hz and RGB color.</button>
              <button class="quiz-opt" data-opt="1" type="button">E-Ink PASSES (0 Hz finite update &ge; 2&times;2); the 1&times;1 LED FAILS Axiom A1 (cannot separate two points)!</button>
            </div>
            <div class="quiz-fb" data-explain="Nailed it! Axiom A3 explicitly permits 0 Hz bistable displays like E-Ink and paper, while Axiom A1 requires at least a 2x2 separable space."></div>
          </div>

          <div class="quiz-card" data-q="3" data-ans="0">
            <div class="quiz-q">4. How did John Carmack's Doom BSP avoid wasting 486 CPU cycles drawing hidden rooms behind solid walls?</div>
            <div class="quiz-opts">
              <button class="quiz-opt" data-opt="0" type="button">Front-to-Back BSP traversal + a 1D screen column occlusion bar that stopped early once columns filled.</button>
              <button class="quiz-opt" data-opt="1" type="button">By allocating an 8.3 MB hardware 32-bit Z-buffer on the GPU.</button>
            </div>
            <div class="quiz-fb" data-explain="Yes! 1993 PCs had no GPU or Z-buffer. Front-to-Back BSP + 1D column occlusion achieved 0x overdraw—and VectorUX extends BSP into full 3D glass UI, dynamic 0.011 ms slabs, and zero-unzip VUXB data search!"></div>
          </div>

          <div class="quiz-card" data-q="4" data-ans="1">
            <div class="quiz-q">5. Why does VectorUX add Gaussian Splats alongside sharp vector curves?</div>
            <div class="quiz-opts">
              <button class="quiz-opt" data-opt="0" type="button">To store regular JPEG photographs inside bitmap textures.</button>
              <button class="quiz-opt" data-opt="1" type="button">Soft bell-curve 3D ellipsoids paint misty, glowing, photorealistic scenes in pure math with 0 textures and 0 B Z-buffer!</button>
            </div>
            <div class="quiz-fb" data-explain="Bingo! Sharp vectors excel at crisp UI &amp; typography, while Gaussian Splats outperform BFOS polygons on soft natural scenes (19.81 dB same-image 2DGS &amp; 34.41 dB Lumina) using 100% analytical math across GPUs AND 1-bit Flipper Bayer dithering!"></div>
          </div>
        </div>

        <div class="action-strip" style="margin-top:24px;">
          <a class="link-action" href="../atari/">Test on Live 1985 Atari 520STfm &rarr;</a>
          <a class="link-action" href="../flipper/">Test on Live Flipper Zero &rarr;</a>
          <a class="link-action" href="../lumina/">Explore 44k Splats in Lumina &rarr;</a>
          <a class="link-action secondary" href="../studio/">Open Pure-Vector 3D Studio</a>
          <a class="link-action secondary" href="../whitepaper/">Read Full Scientific Whitepaper</a>
        </div>
      </section>
    </article>
  </div>"""
    return wrap_inner_page(
        title="Training Course — Module 1: Atomics of VectorUX",
        description="Interactive all-ages VectorUX Training Course by Raul Astudillo Markoch with 7 live 60 FPS animated math labs covering Vectors, 130 years of Display History, the Doom-to-VectorUX Law, John Carmack's BSP & VectorUX Two-Tier BSP, and Gaussian Splats.",
        root_prefix="../",
        active="course",
        body_html=body,
        ledger_sha=root_sha,
        extra_head='<link rel="stylesheet" href="course.css" />',
        extra_scripts='<script src="course.js"></script>',
    )


# ---------------------------------------------------------------------------
# Search Index Builder (assets/search-index.json)
# ---------------------------------------------------------------------------
def build_search_index(crate_apis: list[dict[str, Any]], whatwg: dict[str, Any], lean_files: list[dict[str, Any]]) -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = [
        {"title": "Home — 3D Spatial Portal & Custom GLSL Shaders", "category": "PORTAL", "url": "", "summary": "6 interactive Three.js 3D worlds (incl. World 06 Course), Fresnel/Thermal shaders, hardware monolith ring, 11-crate constellation.", "featured": True},
        {"title": "Training Course — Module 1: Introduction to the Atomics of VectorUX (/course/)", "category": "COURSE", "url": "course/", "summary": "All-ages interactive course with 7 live animated labs: Vectors, 130-Year Display History, Doom-to-VectorUX Law, Carmack & VectorUX BSP, and Gaussian Splats.", "featured": True},
        {"title": "Course 1.1: What Are Vectors? (1000x Magnifier, Bézier String Art & SDF Sonar)", "category": "COURSE", "url": "course/#ch-vectors", "summary": "Interactive pixel mosaic vs. live math recipe magnifier, draggable De Casteljau Bézier curves, and smooth-union SDF sonar.", "featured": False},
        {"title": "Course 1.2: How Do Displays Work? (130-Year Hardware History Simulator)", "category": "COURSE", "url": "course/#ch-displays", "summary": "Interactive 6-era display simulator: XY Vector CRT, HP-GL/2 Pen Plotter, Braille TTY, Atari 520STfm CRT, Flipper Zero 1-Bit Bayer LCD, and RGB OLED.", "featured": False},
        {"title": "Course 1.3: The VectorUX Law (From Doom Law to On-Paper Blueprint & A1–A4 Axioms)", "category": "COURSE", "url": "course/#ch-law", "summary": "Origin from the Doom Law, interactive paper blueprint specification, and live device admissibility tester for Axioms A1–A4.", "featured": False},
        {"title": "Course 1.4: Deep Dive Into BSP (Painter, John Carmack's Doom & VectorUX Two-Tier BSP)", "category": "COURSE", "url": "course/#ch-bsp", "summary": "Build & walk a live BSP tree, test Carmack's 1993 1D column occlusion engine, explore VUXB right_skip_bytes jumps and Dynamic Glass Slabs.", "featured": False},
        {"title": "Course 1.5: Introduction to Gaussian Splats (Bell Curve, 1-Bit Bayer & 3D Splat Cloud)", "category": "COURSE", "url": "course/#ch-splats", "summary": "Interactive single-splat bell curve & 1-bit Flipper Bayer renderer plus 3D orbiting splat cloud with 50% ellipsoid X-ray curtain.", "featured": False},
        {"title": "Gaussian Splatting (ADR-13 & ADR-14) — EWA, 2DGS, .vuxs & Clean-Room Codecs", "category": "GAUSSIAN SPLATS", "url": "reference/#crate-vux-splat", "summary": "Zero-external-dep vux-splat (.ply/.spz/.glb/gzip + 2DGS fitter), Stiefel VUXB marginals, 4-pass 0 B Z-buf wgpu 30 compositor.", "featured": True},
        {"title": "Live 4-Layer Planetary Gaussian Splat Observatory (/splats/)", "category": "GAUSSIAN SPLATS", "url": "splats/", "summary": "Interactive 0 B Z-buf HDR16F WebGL2 demo fusing NSF NOIRLab light contamination, USGS M4.5+ seismic depth, NOAA SWPC OVATION oval, and 14 dark-sky observatory laser beacons.", "featured": True},
        {"title": "VectorUX Lumina — 2.5D Depth-Lifted 3D Gaussian Splatting Optical Lens (/lumina/)", "category": "GAUSSIAN SPLATS", "url": "lumina/", "summary": "Zero-CDN 0 B Z-buf WebGL2 educational optical demo rendering 44,015 monocular depth-lifted 3D Gaussians (34.41 dB PSNR, SSIM 0.9555, 488 KB VUXP, 0 textures) with click-anywhere closed-form EWA bokeh and split-curtain ellipsoid X-Ray.", "featured": True},
        {"title": "Why BSP? — Zero-Z Visibility, Compressed O(h) Queries & Two-Tier Innovation", "category": "ARCHITECTURE", "url": "guide/#why-bsp", "summary": "Why VectorUX uses decoupled Two-Tier BSP (VUXB + 0 B Z-buffer Render-BSP + Stiefel Padé(13) + 0.010 ms dynamic slabs).", "featured": True},
        {"title": "Live Atari 520STfm Web Hatari Emulator (/atari/)", "category": "EMULATOR", "url": "atari/", "summary": "Run real MC68000 Shadow Dojo OS v2.5.0 (512 KiB RGB & SM124 1-Bit Mono) directly in browser via Hatari v2.6.1.", "featured": True},
        {"title": "Live Flipper Zero Hardware Web Emulator (/flipper/)", "category": "EMULATOR", "url": "flipper/", "summary": "Run real #![no_std] Q16.16 Rust showcase on interactive 128x64 ST7567 LCD with D-pad & 1,024 B VRAM dump.", "featured": True},
        {"title": "Progressive Guide — All Audiences to Bare-Metal", "category": "GUIDE", "url": "guide/", "summary": "The Vector Law, Why BSP?, 5 display classes, vux-font, OKLCH, 199 HTML specs, Q16.16 vs det_f64, Shadow Dojo OS.", "featured": True},
        {"title": "Interactive Examples & 20 Multi-Runtime Captures", "category": "EXAMPLES", "url": "examples/", "summary": "Live Atari ST, Flipper Zero, Studio & IDE sandboxes + 20 verified screenshots across all display classes.", "featured": True},
        {"title": "Archify 5-Mode Interactive Blueprints", "category": "ARCHITECTURE", "url": "architecture/", "summary": "Architecture, Dataflow, VUX-DSL Workflow, Frame Sequence & Release Lifecycle SVG blueprints.", "featured": True},
        {"title": "Document Reference Hub (11 Public Crates + CLI)", "category": "REFERENCE", "url": "reference/", "summary": "Auto-extracted modules, structs, traits, functions & 9 vux developer CLI commands.", "featured": True},
        {"title": "Full rustdoc HTML Documentation (/api/)", "category": "RUSTDOC", "url": "api/", "summary": "Compiler-generated Rust API documentation for all 11 public workspace crates.", "featured": True},
        {"title": "Scientific Whitepaper (KaTeX + IEEEtran PDF + Lean 4)", "category": "WHITEPAPER", "url": "whitepaper/", "summary": "Complete formal proofs, 5 publication SVG figures, 7 Lean 4 modules, SHA-256 proof ledger.", "featured": True},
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
# Published Portal Sanitization (Unfinished Features + Third-Party IP Scrub)
# ---------------------------------------------------------------------------
def sanitize_ledger_for_portal(raw_ledger: dict[str, Any]) -> dict[str, Any]:
    cleaned = dict(raw_ledger)
    clean_files = [
        entry
        for entry in raw_ledger.get("files", [])
        if not is_excluded_symbol(entry.get("path", ""))
    ]
    cleaned["files"] = clean_files
    cleaned["total_files_sealed"] = len(clean_files)
    return cleaned


def sanitize_api_tree(api_out: Path) -> None:
    # 1. Remove unfinished-feature, third-party-preset, and internal whitepaper/audit rustdoc files
    presentron_dir = api_out / "vux_html" / "presentron"
    if presentron_dir.is_dir():
        shutil.rmtree(presentron_dir)
    for internal_mod in INTERNAL_CRATE_MODULES.get("vux-cli", set()):
        mod_dir = api_out / "vux" / internal_mod
        if mod_dir.is_dir():
            shutil.rmtree(mod_dir)
        src_html = api_out / "src" / "vux" / f"{internal_mod}.rs.html"
        if src_html.is_file():
            src_html.unlink()
    for path in list(api_out.rglob("*")):
        if path.is_file() and is_excluded_symbol(path.name):
            path.unlink()

    # 2. Clean remaining HTML/JS/JSON files inside /api/ without breaking syntax
    presentron_row_rx = re.compile(
        r"<(?:li|dt|tr)[^>]*>[^<]*(?:<[^>]+>[^<]*)*?(?:presentron|verify_adrs|elf_audit)(?:<[^>]+>[^<]*)*?</(?:li|dt|tr)>(?:\s*<dd[^>]*>.*?</dd>)?",
        re.I | re.S,
    )
    vux_internal_row_rx = re.compile(
        r"<(?:li|dt|tr)[^>]*>[^<]*(?:<[^>]+>[^<]*)*?(?:whitepaper|verify_adrs|elf_audit|datasets)(?:<[^>]+>[^<]*)*?</(?:li|dt|tr)>(?:\s*<dd[^>]*>.*?</dd>)?",
        re.I | re.S,
    )
    for path in api_out.rglob("*"):
        if not path.is_file() or path.suffix.lower() not in (".html", ".js", ".json", ".txt", ".css"):
            continue
        raw = path.read_text(encoding="utf-8", errors="replace")
        rel_api = path.relative_to(api_out).as_posix()
        low = raw.lower()
        needs_vux_strip = rel_api.startswith("vux/") and path.suffix.lower() == ".html"
        needs_scrub = any(term in low for term in BANNED_PORTAL_TERMS)
        if not needs_vux_strip and not needs_scrub:
            continue
        cleaned = raw
        if path.suffix.lower() == ".html":
            cleaned = presentron_row_rx.sub("", cleaned)
            if needs_vux_strip:
                cleaned = vux_internal_row_rx.sub("", cleaned)
        cleaned = scrub_text(cleaned)
        path.write_text(cleaned, encoding="utf-8", newline="\n")


def assert_zero_banned_terms(out_dir: Path) -> None:
    violations: list[str] = []
    text_exts = {".html", ".htm", ".js", ".mjs", ".css", ".json", ".md", ".txt", ".svg"}
    for path in sorted(out_dir.rglob("*")):
        if not path.is_file() or path.suffix.lower() not in text_exts:
            continue
        # Skip third-party GPL license file text & vendored minified KaTeX/Three bundles
        rel = path.relative_to(out_dir).as_posix()
        if rel.startswith("vendor/") or rel.endswith("LICENSE-GPLv2.txt") or rel == "atari/hatari.js":
            continue
        body = path.read_text(encoding="utf-8", errors="replace").lower()
        for term in BANNED_PORTAL_TERMS:
            if term in body:
                violations.append(f"{rel} contains '{term}'")
    # Verify internal whitepaper/audit crates never leak into public developer docs or crate index
    public_doc_files = [
        "index.html",
        "home-3d.js",
        "guide/index.html",
        "course/index.html",
        "course/course.js",
        "reference/index.html",
        "api/index.html",
        "api/vux/index.html",
        "assets/search-index.json",
    ]
    for rel in public_doc_files:
        p = out_dir / rel
        if not p.is_file():
            continue
        body = p.read_text(encoding="utf-8", errors="replace").lower()
        for tok in INTERNAL_CRATE_TOKENS:
            if tok in body:
                violations.append(f"{rel} exposes internal whitepaper crate/module '{tok}'")
    if violations:
        raise RuntimeError(
            "Portal compliance audit failed — prohibited unfinished/copyright/internal terms found:\n  "
            + "\n  ".join(violations[:40])
        )


# ---------------------------------------------------------------------------
# Main Build Entrypoint
# ---------------------------------------------------------------------------
def build_site(doc_dir: Path, out_dir: Path) -> None:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    raw_ledger = json.loads((ROOT / "proofs" / "ledger_manifest.json").read_text(encoding="utf-8"))
    ledger = sanitize_ledger_for_portal(raw_ledger)
    whatwg = json.loads((ROOT / "docs" / "specs" / "whatwg_html_elements.json").read_text(encoding="utf-8"))
    crate_apis = [extract_crate_api(c[0], c[1]) for c in CRATE_SPECS]
    lean_files = extract_lean_corpus()

    # 1. Static portal CSS/JS & vendor bundles
    for fname in ("styles.css", "search.js", "ambient-shader.js", "home-3d.js"):
        shutil.copy2(PORTAL_DIR / fname, out_dir / fname)
    shutil.copytree(PORTAL_DIR / "vendor", out_dir / "vendor")

    # 2. Finalized Archify Showcase HTML diagrams (hide internal harness label in sequence view)
    (out_dir / "diagrams").mkdir(parents=True, exist_ok=True)
    for _, _, rel_href, _, _ in ARCHIFY_DIAGRAMS:
        src_html = PORTAL_DIR / rel_href
        if not src_html.is_file():
            raise FileNotFoundError(f"Missing finalized Archify diagram: {src_html}")
        if rel_href.endswith("runtime-frame-sequence.html"):
            txt = src_html.read_text(encoding="utf-8", errors="replace").replace("vux-wasm-shim", "WASM32 Runtime")
            write_utf8(out_dir / rel_href, txt)
        else:
            shutil.copy2(src_html, out_dir / rel_href)

    # 3. Verified multi-runtime screenshots (100% original copyright-free captures)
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

    # 4B. Live Browser Emulators: Web Hatari (/atari/) & Flipper Zero WASM (/flipper/)
    atari_out = out_dir / "atari"
    atari_out.mkdir(parents=True, exist_ok=True)
    for fname in ("hatari.js", "hatari.wasm", "hatari.data", "atari-emu.js", "LICENSE-GPLv2.txt"):
        src_f = PORTAL_DIR / "emulators" / "atari" / fname
        if not src_f.is_file():
            raise FileNotFoundError(f"Missing Web Hatari asset: {src_f}")
        shutil.copy2(src_f, atari_out / fname)

    flipper_out = out_dir / "flipper"
    flipper_out.mkdir(parents=True, exist_ok=True)
    for fname in ("vux_flipper_showcase.wasm", "vectorux_showcase.fap", "flipper-emu.js"):
        src_f = PORTAL_DIR / "emulators" / "flipper" / fname
        if not src_f.is_file():
            raise FileNotFoundError(f"Missing Flipper Zero emulator asset: {src_f}")
        shutil.copy2(src_f, flipper_out / fname)

    # 4C. Live 4-Layer Planetary Gaussian Splat Observatory (/splats/)
    splats_out = out_dir / "splats"
    splats_out.mkdir(parents=True, exist_ok=True)
    for fname in ("index.html", "observatory_data.js"):
        src_f = PORTAL_DIR / "splats" / fname
        if not src_f.is_file():
            raise FileNotFoundError(f"Missing Gaussian Splat demo asset: {src_f}")
        shutil.copy2(src_f, splats_out / fname)

    # 4D. VectorUX Lumina — Photorealistic 3D Gaussian Splatting Optical Lens (/lumina/)
    lumina_out = out_dir / "lumina"
    lumina_out.mkdir(parents=True, exist_ok=True)
    for fname in ("index.html", "kyoto_splats.js"):
        src_f = PORTAL_DIR / "lumina" / fname
        if not src_f.is_file():
            raise FileNotFoundError(f"Missing Lumina 3DGS demo asset: {src_f}")
        shutil.copy2(src_f, lumina_out / fname)

    # 4E. Interactive Laymen Training Course (/course/) — Module 1: Atomics of VectorUX
    course_out = out_dir / "course"
    course_out.mkdir(parents=True, exist_ok=True)
    for fname in ("course.css", "course.js"):
        src_f = PORTAL_DIR / "course" / fname
        if not src_f.is_file():
            raise FileNotFoundError(f"Missing Training Course asset: {src_f}")
        shutil.copy2(src_f, course_out / fname)

    # 5. Whitepaper PDF, scrubbed Markdown, and SVG figures
    wp_out = out_dir / "whitepaper"
    (wp_out / "figures").mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "docs" / "whitepaper" / "vectorux_whitepaper.pdf", wp_out / "vectorux_whitepaper.pdf")
    clean_wp_md = scrub_text((ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md").read_text(encoding="utf-8"))
    write_utf8(wp_out / "VECTORUX_WHITEPAPER.md", clean_wp_md)
    for svg in sorted((ROOT / "docs" / "whitepaper" / "figures").glob("*.svg")):
        shutil.copy2(svg, wp_out / "figures" / svg.name)

    # 6. Portal-cleaned cryptographic proof ledger & ADR receipts
    proofs_out = out_dir / "proofs"
    (proofs_out / "adr").mkdir(parents=True, exist_ok=True)
    write_utf8(proofs_out / "ledger_manifest.json", json.dumps(ledger, indent=2) + "\n")
    shutil.copy2(ROOT / "proofs" / "whitepaper_pdf_build.json", proofs_out / "whitepaper_pdf_build.json")
    for adr_json in sorted((ROOT / "proofs" / "adr").glob("*.json")):
        if is_excluded_symbol(adr_json.name):
            continue
        shutil.copy2(adr_json, proofs_out / "adr" / adr_json.name)

    # 7. Full generated rustdoc API HTML (/api/) sanitized for published portal
    api_out = out_dir / "api"
    if not doc_dir.is_dir() or not (doc_dir / "vux_math" / "index.html").is_file():
        raise FileNotFoundError(
            f"Missing rustdoc output in {doc_dir}. Run `cargo doc --workspace --no-deps` first."
        )
    shutil.copytree(doc_dir, api_out)
    sanitize_api_tree(api_out)
    write_utf8(api_out / "index.html", build_api_landing_page(ledger, crate_apis))

    # 8. Render all portal HTML pages
    write_utf8(out_dir / "index.html", build_home_page(ledger, crate_apis))
    write_utf8(out_dir / "guide" / "index.html", build_guide_page(ledger, whatwg))
    write_utf8(course_out / "index.html", build_course_page(ledger))
    write_utf8(atari_out / "index.html", build_atari_emulator_page(ledger))
    write_utf8(flipper_out / "index.html", build_flipper_emulator_page(ledger))
    write_utf8(out_dir / "examples" / "index.html", build_examples_page(ledger))
    write_utf8(out_dir / "architecture" / "index.html", build_architecture_page(ledger))
    write_utf8(out_dir / "reference" / "index.html", build_reference_page(ledger, crate_apis))
    write_utf8(wp_out / "index.html", build_whitepaper_page(ledger, lean_files))

    # 9. Search index, .nojekyll, and automated zero-presentron/zero-copyright audit
    search_items = build_search_index(crate_apis, whatwg, lean_files)
    write_utf8(out_dir / "assets" / "search-index.json", json.dumps(search_items, ensure_ascii=False, separators=(",", ":")))
    write_utf8(out_dir / ".nojekyll", "")
    assert_zero_banned_terms(out_dir)

    total_files = sum(1 for p in out_dir.rglob("*") if p.is_file())
    print(
        f"DOCS SITE BUILT: {out_dir} | {total_files} files | "
        f"{len(SCREENSHOT_MANIFEST)} screenshots | 2 live hardware emulators (/atari/, /flipper/) | "
        f"{len(ARCHIFY_DIAGRAMS)} Archify blueprints | {len(search_items)} search entries | {len(CRATE_SPECS)} rustdoc crates | 0 prohibited terms"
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
