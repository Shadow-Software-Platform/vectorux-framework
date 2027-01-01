#!/usr/bin/env python3
"""
VectorUXFramework — 100% Pure-VectorUX GitHub Pages Portal Builder.

Pure Python 3.12 stdlib (zero external pip dependencies).
Builds `_site/` where EVERY GitHub Pages route renders 100% natively in WebGL2
with:
  - 0 HTML/CSS UI DOM elements (`domUiElementCount === 0`, `domInnerTextLen === 0`)
  - 0-Byte Hardware Z-Buffer (`depth: false`, `stencil: false`)
  - Public-domain Lengyel/Slug banded quadratic Bézier GPU typography (`vux-slug-fonts.vuxf`)
  - Quantized VUXP 2D/3D Gaussian Splat plates (`assets/splat_plates/*.vuxp`, 0 `<img>` tags)
  - Full visual & functional parity with the HTML Obsidian/Porcelain design system
  - Seamless by default (`OFF` / `0%`) until Splats & Vectors are revealed via Toggle + Slider
"""

from __future__ import annotations

import argparse
import html
from html.parser import HTMLParser
import json
import math
import os
import re
import shutil
import subprocess
import sys
import urllib.request
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
PORTAL_DIR = ROOT / "docs" / "portal"
REPO_SLUG = "Shadow-Software-Platform/vectorux-framework"
REPO_URL = f"https://github.com/{REPO_SLUG}"
PAGES_BASE_URL = "https://shadow-software-platform.github.io/vectorux-framework"
BRAND_SITE_NAME = "VUX (VectorUXFramework)"
SEO_KEYWORDS = [
    "VUX",
    "VectorUXFramework",
    "zero-DOM UI",
    "Rust GUI",
    "GenUI",
    "A2UI",
    "AG-UI",
    "MCP Apps",
    "Gaussian Splatting",
    "AccessKit",
    "no_std",
    "WebGL2",
    "ARM Cortex-M0+",
]


def resolve_release_version(cli_version: str | None = None) -> tuple[str, str]:
    """Resolve actual published GitHub Release version dynamically (zero hardcoded stale version)."""
    raw = (cli_version or os.environ.get("VUX_RELEASE_VERSION") or "").strip()
    if raw:
        ver = raw.lstrip("vV")
        return ver, f"v{ver}"

    # 1. Authoritative GitHub Releases Latest API (/releases/latest)
    try:
        headers = {
            "Accept": "application/vnd.github+json",
            "User-Agent": "VectorUXFramework-PagesBuilder",
        }
        tok = os.environ.get("GITHUB_TOKEN") or os.environ.get("GH_TOKEN") or ""
        if tok:
            headers["Authorization"] = f"Bearer {tok}"
        req = urllib.request.Request(f"https://api.github.com/repos/{REPO_SLUG}/releases/latest", headers=headers)
        with urllib.request.urlopen(req, timeout=4) as resp:
            rel = json.loads(resp.read().decode("utf-8"))
        if isinstance(rel, dict) and rel.get("tag_name") and not rel.get("draft"):
            tag = str(rel["tag_name"]).strip()
            return tag.lstrip("vV"), tag
    except Exception:
        pass

    # 2. Fallback to workspace Cargo.toml [workspace.package] version
    cargo_toml = ROOT / "Cargo.toml"
    if cargo_toml.is_file():
        m = re.search(r'(?m)^version\s*=\s*"([^"]+)"', cargo_toml.read_text(encoding="utf-8", errors="ignore"))
        if m:
            ver = m.group(1).strip()
            return ver, f"v{ver}"

    # 3. Fallback to most recent local git release tag
    try:
        tags = subprocess.check_output(
            ["git", "tag", "--list", "v*", "--sort=-creatordate"],
            cwd=str(ROOT),
            text=True,
            stderr=subprocess.DEVNULL,
        ).splitlines()
        if tags:
            tag = tags[0].strip()
            return tag.lstrip("vV"), tag
    except Exception:
        pass

    return "0.3.0", "v0.3.0"


VERSION, RELEASE_TAG = resolve_release_version()

CRATE_SPECS = [
    ("vux-math", "vux_math", "Core", "no_std · 0 unsafe", "Q16.16/Q2.30 fixed-point, pure-Rust det_f64, SDFs, EWA/2DGS Gaussian splats, RK4, kinematics, OKLCH, SHA-256"),
    ("vux-font", "vux_font", "Core", "no_std · 0 unsafe", "486-glyph Dual-Mode analytical vector font (6,088 B Mode 1 ROM + Mode 2 Beziers, BiDi)"),
    ("vux-bsp", "vux_bsp", "Core", "no_std · 0 unsafe", "Two-Tier N-D VUXB BFOS rate-distortion codec, .vuxs spatial splat tree, Stiefel Pade(13) projector, 0 B Render BSP"),
    ("vux-html", "vux_html", "Core", "no_std · 0 unsafe", "Complete 199-spec zero-raster WHATWG HTML + SVG 2.0 + MathML Core compiler & 87 HCI patterns"),
    ("vux-render", "vux_render", "Core", "no_std · 0 unsafe", "7 Zero-Z backends (WebGL2 SDF, RGB, 1-Bit Mono, Braille TTY, SVG, HPGL-2, Canvas2D), #![no_std] RGB565 scanline streaming (640 B SRAM) + DirtyRectTracker, splat_render & Screen SoR v2"),
    ("vux-dsl", "vux_dsl", "Core", "no_std · 0 unsafe", "Zero-unsafe VUX-DSL lexer, parser, cycle-safe import compiler, span-preserving ast_patch, bounded bytecode VM, NavFSM, IntelliSense & IDE"),
    ("vux-runtime", "vux_runtime", "Engine", "std · 0 unsafe", "Production native UI runtime (36 widgets, vello_gpu 0.5 4K Sparse Strips, Lengyel WGSL Slug, erf feathering, Android/iOS mobile core, accesskit_consumer A11yTreeDelta, live DSL hot-reload, Memo/Store incremental relayout, focus-bubbling Actions, BoundsTree & 0 B Z-buf wgpu 30 multi-cloud/4DGS compositor)"),
    ("vux-splat", "vux_splat", "Engine", "std · 0 external deps · 0 unsafe", "Clean-room .ply, .spz v1–v4 (RFC 8878 ZSTD + Wigner D-matrix SH), ratified KHR_gaussian_splatting .glb, 1M Hierarchical LOD Tree, analytic 3D ray-ellipsoid BVH picking & 2DGS image fitter"),
    ("vux-genui", "vux_genui", "Platform", "std · 0 unsafe", "Official externally-tagged A2UI v1.0 (21 components + @catalogId/@path/@call/@checks/@accessibility), AG-UI 1.0 HITL interrupt/resume, MCP Apps SEP-1865 (2026-01-26), SpecStream/CompactVuxGenUiCodec & Pre-Render Verification Gate"),
    ("vux-semantic", "vux_semantic", "Semantic", "std · 0 external deps · 0 unsafe", "Domain-agnostic responsive 8/12-col grids, constraint WizardFsm, CameraBasis + 3D projection, SpatialGraph, K-P-4 cinematics & pre-render gates"),
    ("vux-web", "vux_web", "Domain", "std · 0 external deps · 0 unsafe", "Domain 1 Web Replacement: Bootstrap-parity 8/12-col grid + nested subgrids, accessible wizard forms, real focus traps & CommandPalette"),
    ("vux-viz3d", "vux_viz3d", "Domain", "std · 0 external deps · 0 unsafe", "Domain 2 3D Visualization: Lambertian math surfaces/RK4 fields, 50k VUXB+Stiefel big data + SplatViewport, live 3D telemetry topology & flame bars"),
    ("vux-present3d", "vux_present3d", "Domain", "std · 0 external deps · 0 unsafe", "Domain 3 Sequenced 3D Presentation: multidimensional 3D slide constellation, diegetic 3D cards, embedded live 3D/widgets, Undo/Redo & JSON persistence"),
    ("vux-studio-core", "vux_studio_core", "Platform", "std · 0 unsafe", "VUX-Studio multi-domain bridge: GenUI A2UI/AG-UI/MCP inspector + repair loop, VAF-style 3-way-merge codegen, 5-target exporter, 13-HW matrix & R-09 sanitization"),
    ("vux-platform", "vux_platform", "Platform", "std · 0 unsafe", "Local & SaaS platform daemon: .vuxproj/ SHA-256 WAL, .vuxbundle codec, Ed25519 RFC 8032 auth/RBAC, multiplayer LWW/WS sync, WASI/Firecracker sandboxed runners, quotas & SSRF/bomb hardening"),
    ("vux-cli", "vux", "Platform", "std · 0 unsafe", "Unified vux developer CLI (14 subcommands incl. build android/ios, run --watch, platform, bundle, demo export-all, sim --all --json & splat --v4), LSP 3.17 language server, hardware simulator & dev server"),
    ("vux-desktop", "vux_desktop", "Platform", "std · 0 unsafe", "Native desktop & Linux /dev/fb0 pure-vector OS compositor with 8 built-in apps"),
]

INTERNAL_CRATE_MODULES: dict[str, set[str]] = {
    "vux-cli": {"whitepaper", "verify_adrs", "elf_audit", "datasets"},
}
INTERNAL_CRATE_TOKENS = (
    "vux-thumb-harness",
    "vux-wasm-shim",
    "vux-studio-compat-wasm",
    "verify_adrs",
    "elf_audit",
)

ARCHIFY_DIAGRAMS = [
    ("anywhere-runtime-architecture", "01 · System Architecture", "diagrams/anywhere-runtime-architecture.html", "Public workspace crates & 4 Anywhere Runtime execution classes with repo-pinned source citations and zero-unsafe boundaries.", "crates/vux-math/src/lib.rs · crates/vux-bsp/src/lib.rs · crates/vux-render/src/backend.rs"),
    ("render-pipeline-dataflow", "02 · Render Dataflow", "diagrams/render-pipeline-dataflow.html", "End-to-end pure-vector dataflow from HTML 199 & VUX-DSL through SceneIR, vux-font, Exact N-D BSP, VUXB codec, and Dual Arithmetic into 7 backends.", "crates/vux-html/src/scene_ir.rs · crates/vux-bsp/src/render_bsp.rs · crates/vux-render/src/webgl2_sdf.rs"),
    ("vux-dsl-compile-workflow", "03 · VUX-DSL Workflow", "diagrams/vux-dsl-compile-workflow.html", "Deterministic lexing, static scope resolution, fuel-bounded bytecode VM execution, cross-ISA SHA-256 parity, and live IDE/LSP diagnostics.", "crates/vux-dsl/src/compiler.rs · crates/vux-dsl/src/vm.rs · crates/vux-cli/src/dsl_lsp.rs"),
    ("runtime-frame-sequence", "04 · Frame Sequence", "diagrams/runtime-frame-sequence.html", "Complete DIR-05 120 FPS pure-vector frame call chain across single canvas, WASM32 runtime, DSL engine, Render-BSP, and WebGL2 SDF.", "studio/index.html · crates/vux-dsl/src/vm.rs · crates/vux-render/src/webgl2_sdf.rs"),
    ("document-release-lifecycle", "05 · Verification Lifecycle", "diagrams/document-release-lifecycle.html", "Cryptographic verification and release pipeline from BMAD Specs & Lean 4 through Rust CI, Cross-ISA Parity, Sealed SHA-256 Ledger, and GitHub Releases.", "formal/lean/SVGUIFormal/Geometry.lean · proofs/ledger_manifest.json · .github/workflows/release.yml"),
]

SCREENSHOT_MANIFEST = [
    ("atari_splash_solid.png", "docs/portal/assets/screenshots/atari_splash_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Shadow Dojo OS v2.5.0 Splash (Solid Vector)", "Live Hatari 2.6.1 capture on 8 MHz Motorola 68000 (512 KiB ST-RAM): analytical Hannya Mask, SSP hex crest, and runtime vux-font stroke synthesis."),
    ("atari_splash_wire.png", "docs/portal/assets/screenshots/atari_splash_wire.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Global F6 Vector Wireframe Splash", "Live global F6 Wireframe mode exposing exact stroke geometry on 1985 16-bit MC68000 hardware with zero FPU."),
    ("atari_cli_solid.png", "docs/portal/assets/screenshots/atari_cli_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — Shadow Dojo OS v2.5.0 Dual-Logo CLI Shell", "Interactive bare-metal command prompt with dual analytical emblems (640x200x2bpp) running live inside /atari/."),
    ("atari_maze3d_solid.png", "docs/portal/assets/screenshots/atari_maze3d_solid.png", "atari", "Class 1A · Q12 DDA 3D", "Atari 520STfm — Dojo 3D Labyrinth (Q12 Integer DDA Raycaster)", "Walkable 3D labyrinth with wall sliding and live minimap in pure 32-bit Q12 fixed-point integer math and 0-byte Z-buffer."),
    ("atari_bsp3d_solid.png", "docs/portal/assets/screenshots/atari_bsp3d_solid.png", "atari", "Class 1A · MC68000", "Atari 520STfm — VectorUX Tier-0 3D Showcase Hub (Solid)", "0-byte Z-buffer exact painter's-order 3D demo launcher running live on an 8 MHz Motorola 68000."),
    ("atari_bsp3d_wire.png", "docs/portal/assets/screenshots/atari_bsp3d_wire.png", "atari", "Class 1A · MC68000", "Atari 520STfm — 3D Showcase Hub (Global F6 Wireframe)", "Pure-integer Q16.16/Q2.30 3D wireframe projection rendered directly into 32 KB Atari ST Shifter VRAM."),
    ("atari_sm124_mono.png", "docs/portal/assets/screenshots/atari_sm124_mono.png", "atari", "Class 1A · 1-Bit Mono", "Atari 1040ST SM124 Monochrome (640x400 1-Bit)", "Automatic 1-bit paper-white monochrome vector fallback on Atari SM124 high-resolution CRT."),
    ("flipper_wasm_maze.png", "docs/portal/assets/screenshots/flipper_wasm_maze.png", "flipper", "Class 1A · Flipper Zero", "Flipper Zero Live WASM — 3D Raycast Maze (128x64 ST7567)", "Real #![no_std] Q16.16 Rust showcase rendering a walkable 3D maze + minimap into 1,024-byte 1-bit LCD VRAM (/flipper/)."),
    ("flipper_wasm_bsp.png", "docs/portal/assets/screenshots/flipper_wasm_bsp.png", "flipper", "Class 1A · Flipper Zero", "Flipper Zero Live WASM — 3D BSP Occlusion Viewer", "Zero-Z-buffer 3D BSP scene with analytical vux-font HUD running live on our browser Flipper Zero emulator."),
    ("flipper_sim_native.png", "proofs/ue_editor/hardware_matrix/flipper-zero/sim_frame.png", "flipper", "Class 1A · ARMv6-M", "Flipper Zero Hardware Profile Simulator (Class 1A)", "Bare-metal ARM Cortex-M0+ profile: 25,891 B Flash, 1,040 B SRAM, 0 soft-float symbols."),
    ("braille_tty_sim.png", "proofs/ue_editor/hardware_matrix/braille-tty/sim_frame.png", "os", "Class 0 · Braille TTY", "Unicode Braille Terminal (U+2800..U+28FF)", "Class 0 VT100/Kitty terminal renderer fitting inside <= 8,192 B UTF-8 frames."),
    ("studio_01_solid.png", "proofs/renders/studio_01_solid.png", "studio", "Class 3 · WASM32 WebGL2", "Pure-Vector CAD + 3DGS Studio — Optical Orrery (PBR Metal)", "Precision industrial CAD workbench with RGBA16F ACES tone-mapping, 3D Axis Triad, 0 HTML/CSS DOM UI, and 0-bit WebGL2 depth buffer (DIR-05)."),
    ("studio_02_occluded_wire.png", "proofs/renders/studio_02_occluded_wire.png", "studio", "Class 3 · WASM32 WebGL2", "Pure-Vector 3D Studio — Occluded BSP Wireframe", "Exact Render-BSP hidden-line occlusion wireframe with 0 depth fighting."),
    ("studio_05_stiefel16d_solid.png", "proofs/renders/studio_05_stiefel16d_solid.png", "studio", "Class 3 · N-D Stiefel", "16-D Stiefel Manifold Live Geodesic Projection", "Higham Pade(13) geodesic rotation slicing 16-dimensional VUXB data into 3D."),
    ("studio_06_vuxfont_mode2_wire.png", "proofs/renders/studio_06_vuxfont_mode2_wire.png", "studio", "Class 3 · vux-font Mode 2", "Dual-Mode Analytical Vector Font (Mode 2 Quadratic Beziers)", "GPU banded winding evaluation directly from mathematical quadratic curves with 0 font atlases."),
    ("studio_07_webui_live_html_2d.png", "proofs/renders/studio_07_webui_live_html_2d.png", "studio", "Class 3 · HTML 199", "Zero-Raster Live HTML5 + SVG + MathML Compiler (2D)", "Compiles semantic HTML5 forms, tables, SVG 2.0, and MathML Core directly into pure WebGL2 vector geometry."),
    ("studio_09_cyber_crt_eurostile.png", "proofs/renders/studio_09_cyber_crt_eurostile.png", "studio", "Class 3 · HTML5 -> 3D BSP", "Live HTML5-to-3D Exploded BSP Stack (Lab Scope Shader)", "Zero-DOM WebGL2 3D exploded HTML layer view proving 0 occlusion inversions and 0-bit depth buffer."),
    ("studio_10_lumina_3dgs.png", "proofs/renders/studio_10_lumina_3dgs.png", "gpu", "Class 3 · CAD + 3DGS", "Pure-Vector Studio — Scene 07 Lumina 3DGS Turntable", "1,640 deterministic oriented EWA 3D Gaussian Splats projected in zero-import WASM32 over a machined CAD turntable with 0-bit WebGL2 depth buffer."),
    ("splats_multimodal_global.png", "docs/portal/assets/screenshots/splats_multimodal_global.png", "gpu", "Class 3 · Gaussian Splats", "4-Layer Planetary Gaussian Splat Observatory (Globe 3D)", "Zero-CDN HDR16F 0-byte Z-buffer WebGL2 demo fusing NSF NOIRLab light contamination, USGS M4.5+ seismic depth, NOAA SWPC OVATION oval, and 14 observatory laser beacons (/splats/)."),
    ("splats_cross_section_slab.png", "docs/portal/assets/screenshots/splats_cross_section_slab.png", "gpu", "Class 3 · Gaussian Splats", "Above-Sky Aurora vs. Below-Crust Seismic Cross-Section Slab", "Interactive 0-byte Z-buffer cross-section showing skyward aurora curtains & observatory sightline lasers above 0 km crust and inward -652 km subduction needles below (/splats/)."),
    ("lumina_photorealistic_3dgs.png", "docs/portal/assets/screenshots/lumina_photorealistic_3dgs.png", "gpu", "Class 3 · 2.5D-Lifted 3DGS", "VectorUX Lumina — 44,015 Oriented 3D Gaussian Splats (34.41 dB)", "Zero-CDN WebGL2 0-byte Z-buffer educational optical demo lifting a Kyoto garden plate via monocular depth into 44,015 oriented 3D Gaussians (488 KB VUXP, 0 textures, SSIM 0.9555) (/lumina/)."),
    ("lumina_split_ellipsoids.png", "docs/portal/assets/screenshots/lumina_split_ellipsoids.png", "gpu", "Class 3 · Photorealistic 3DGS", "VectorUX Lumina — Split-Curtain Gaussian Ellipsoid Anatomy X-Ray", "Interactive split curtain peeling back the photorealistic Kyoto garden render to reveal the exact oriented 1.45-sigma Gaussian covariance ellipses underneath (/lumina/)."),
    ("vbox_v2_multitask.png", "proofs/distro/vbox_v2_multitask.png", "os", "Class 1B · Linux /dev/fb0", "VectorUX OS 2.1 — Bare-Metal Linux Desktop", "0 Xorg, 0 Wayland, 0 GTK/Qt, 0 FreeType: 8 pure-vector desktop apps at 13.5 MB RSS."),
    ("vbox_v2_wireframe.png", "proofs/distro/vbox_v2_wireframe.png", "os", "Class 1B · Linux /dev/fb0", "VectorUX OS 2.1 — Global F2 Desktop X-Ray", "Every OS window, glyph, and scroll surface exposed as analytical curves in /dev/fb0."),
    ("openxr_vr_sim.png", "proofs/ue_editor/hardware_matrix/openxr-vr/sim_frame.png", "studio", "Class 3 · Spatial XR", "OpenXR Spatial VR Hardware Profile Simulator", "Analytical spatial viewport rendered deterministically with 0 raster texture atlases."),
    ("domain1_web_workbench.png", "docs/portal/assets/screenshots/domain1_web_workbench.png", "domains", "Domain 1 · vux-web", "VUX-SPEC-11 Domain 1 — Web Replacement Workbench (8-Col Grid + Wizard)", "Zero-dep Bootstrap-parity 8-column responsive grid, nested subgrid, accessible WizardFsm form validation, CommandPalette & real focus-trap restoration (vux demo web)."),
    ("domain2_viz3d_math.png", "docs/portal/assets/screenshots/domain2_viz3d_math.png", "domains", "Domain 2 · vux-viz3d", "VUX-SPEC-11 Domain 2 — 3D Analytical Math Surface (0 B Z-Buffer)", "Lambertian-lit back-to-front painter-sorted 3D sinc surface with OKLCH altitude grading, pure-Rust det_f64 math, and live numeric inspector (vux demo viz3d --mode math)."),
    ("domain2_viz3d_telemetry.png", "docs/portal/assets/screenshots/domain2_viz3d_telemetry.png", "domains", "Domain 2 · vux-viz3d", "VUX-SPEC-11 Domain 2 — Live 3D Application Telemetry & Flame Bars", "6-face Lambertian 3D service mesh with cubic Bezier links, 3D waterfall flame bars, reactive Signal<u64> ingestion & live sparkline/gauge HUD (vux demo viz3d --mode telemetry)."),
    ("domain3_present3d_stage.png", "docs/portal/assets/screenshots/domain3_present3d_stage.png", "domains", "Domain 3 · vux-present3d", "VUX-SPEC-11 Domain 3 — Sequenced 3D Presentation Stage (Diegetic Cards)", "Glassmorphic 3D slide cards in 6-DOF Catmull-Rom space with native VectorDrawCmd::Text titles/bullets, HUD minimap, and reversible authoring (vux demo present3d)."),
    ("domain3_present3d_overview.png", "docs/portal/assets/screenshots/domain3_present3d_overview.png", "domains", "Domain 3 · vux-present3d", "VUX-SPEC-11 Domain 3 — Multidimensional 3D Slide Constellation Overview", "Full 3D spatial lattice of 7 interactive narrative, live-3D, and live-widget slides with 0-byte Z-buffer painter sorting and X-Ray cross-bracing (vux demo present3d --mode overview)."),
]

CLI_COMMANDS = [
    ("demo", "vux demo <web|viz3d|present3d|export-all> [--mode <math|bigdata|telemetry|overview|live3d>] [--snapshot out.png] [--svg out.svg] [--out-dir dir] [--wireframe]", "Launch native GPU windows, deterministic headless proofs, or unified 5-target export bundles for VUX-SPEC-11/12."),
    ("compile-html", "vux compile-html <in.html> [--out|-o <out.json>] [--aria <aria.json>]", "Compile any WHATWG HTML + SVG + MathML document into canonical pure-vector SceneIR / VUXB."),
    ("render", "vux render <in.html|showcase> --backend <braille|mono1bit|png|svg|hpgl|canvas2d|webgl2|all> [--out-dir <dir>]", "Render deterministic scenes across all 7 zero-Z display backends with SHA-256 receipts."),
    ("bsp", "vux bsp <compress|encode|decode|query|project|dump-datasets> [args]", "Build Tier-1 N-D VUXB BFOS rate-distortion trees, project via Stiefel Pade(13), and run compressed O(h) queries."),
    ("screen", "vux screen <list|inspect|validate|hash|project|render|export|export-preset|migrate> [args]", "Inspect Screen System-of-Record (SoR v2) frame telemetry, migrate v1->v2, and verify geometric invariants."),
    ("dsl", "vux dsl <compile|check|fix|complete|test|journey|render|codegen|lsp> [args]", "Compile, check, autofix, run headless VM, regenerate 3-way-merged Rust code (`codegen`), or launch JSON-RPC LSP 3.17 for .vuxdsl programs."),
    ("library", "vux library <catalog|template> [args]", "Enumerate built-in 64 atomic primitives, 48 artifacts, 24 layout templates, and 18 OKLCH themes."),
    ("sim", "vux sim <profiles|run|export-flipper> [--all --json] [args]", "Simulate single or all 13 hardware profiles (--all --json) with exact display axioms and 0 B Z-buffer."),
    ("splat", "vux splat <convert|inspect|fit2d|bench> [--v4] [--warm-frames N] [args]", "Convert/inspect .ply/.spz v1-v4/.glb/.vuxs, fit 2DGS analytical images, and benchmark warm steady-state wgpu 30 throughput."),
    ("build", "vux build --platform <android|ios> --app <app.vuxdsl|dir> --out-dir <dir> [--bundle-id <id>] [--check] [--json]", "Generate sanitized native Android (Gradle/Manifest/cdylib) & iOS (Info.plist/Project.yml/Swift/staticlib) mobile scaffolds for aarch64 targets."),
    ("run", "vux run <app.vuxdsl> [--width W] [--height H] [--snapshot out.png] [--svg out.svg] [--wireframe] [--watch]", "Run any .vuxdsl application directly in native GPU window or headless export mode with live zero-recompile --watch hot-reload."),
    ("serve", "vux serve [target.html|dir|showcase] [--port 8080] [--host 127.0.0.1] [--studio-dir studio]", "Launch local dev server for Pure-Vector Studio (/workbench, /studio/), Live GPU Slug VUX-DSL IDE (/ide/, /dsl), and CWE-22/59 confined /vux/* portal assets."),
    ("platform", "vux platform [init|verify-wal|verify-e2e] [--project dir] [--host 127.0.0.1] [--port 8787]", "Run local/SaaS VUX-Studio platform daemon (.vuxproj/ WAL, Ed25519/RBAC, LWW/WS sync, WASI/Firecracker sandboxes) or generate sealed E2E parity receipts."),
    ("bundle", "vux bundle <export|import|diff|push|pull> [args]", "Create, verify, diff, push, and pull deterministic bomb-safe/zip-slip-safe .vuxbundle project archives."),
]

BANNED_PORTAL_TERMS = (
    "presentron", "robco", "fallout", "bethesda", "termlink", "holotape",
    "nukesweeper", "vault-tec", "lcars", "star trek", "okuda", "javadoc",
    "vectoruxframework research", "systems engineering party",
)

DIR01_BANNED_TOKENS = (
    "fillText", "strokeText", "measureText", "drawImage", "putImageData", "<text", "tailwindcss",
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
    (re.compile(r"VectorUXFramework\s+Research\s*(?:&amp;|&|\\&|and)\s*Systems\s+Engineering\s+Party", re.I), "Raul Astudillo Markoch"),
    (re.compile(r"\bvux-wasm-shim\b"), "WASM32 Runtime"),
    (re.compile(r"\bvux-thumb-harness\b"), "ARMv6-M Harness"),
]


def scrub_text(text: str) -> str:
    for rx, repl in TEXT_SCRUB_PATTERNS:
        text = rx.sub(repl, text)
    return text


def is_excluded_symbol(name: str) -> bool:
    low = name.lower()
    return any(tok in low for tok in ("presentron", "lcars", "robco", "fallout", "termlink"))


def write_utf8(path: Path, text: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def slugify(text: str) -> str:
    s = re.sub(r"[^a-zA-Z0-9\s-]", "", text).strip().lower()
    s = re.sub(r"[\s_-]+", "-", s)
    return s or "section"


# ---------------------------------------------------------------------------
# Minimal 100% Zero-DOM VectorUX HTML Shell Generator
# ---------------------------------------------------------------------------
FAVICON_DATA = (
    "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'%3E"
    "%3Crect width='32' height='32' rx='6' fill='%23050a14'/%3E"
    "%3Cpath d='M7 8l9 17 9-17' fill='none' stroke='%2338bdf8' stroke-width='3.2' stroke-linecap='round' stroke-linejoin='round'/%3E"
    "%3Ccircle cx='16' cy='10' r='2.3' fill='%2310b981'/%3E%3C/svg%3E"
)


def _canonical_url(canonical_path: str) -> str:
    clean = canonical_path.lstrip("/")
    if not clean or clean == "index.html":
        return f"{PAGES_BASE_URL}/"
    if clean.endswith("/index.html"):
        return f"{PAGES_BASE_URL}/{clean[:-len('index.html')]}"
    return f"{PAGES_BASE_URL}/{clean}"


def _build_route_json_ld(*, title: str, description: str, route: str, canonical_url: str) -> str:
    clean_title = scrub_text(title)
    clean_desc = scrub_text(description)
    if route in ("home", "reference", "api", "ide"):
        doc: dict[str, Any] = {
            "@context": "https://schema.org",
            "@type": "SoftwareSourceCode",
            "name": f"{clean_title} — {BRAND_SITE_NAME}",
            "alternateName": ["VUX", "VectorUXFramework"],
            "description": clean_desc,
            "url": canonical_url,
            "codeRepository": REPO_URL,
            "programmingLanguage": "Rust",
            "runtimePlatform": ["Native Desktop (wgpu 30 / AccessKit)", "WebAssembly (wasm32 WebGL2)", "ARM Cortex-M0+ (thumbv6m no_std)"],
            "license": "https://spdx.org/licenses/MIT.html",
            "version": VERSION,
            "author": {"@type": "Person", "name": "Raul Astudillo Markoch"},
            "keywords": SEO_KEYWORDS,
        }
    elif route in ("guide", "course", "whitepaper", "architecture", "diagram"):
        doc = {
            "@context": "https://schema.org",
            "@type": "TechArticle",
            "headline": f"{clean_title} — {BRAND_SITE_NAME}",
            "description": clean_desc,
            "url": canonical_url,
            "isPartOf": {"@type": "SoftwareSourceCode", "name": BRAND_SITE_NAME, "codeRepository": REPO_URL},
            "author": {"@type": "Person", "name": "Raul Astudillo Markoch"},
            "keywords": SEO_KEYWORDS,
        }
    else:
        doc = {
            "@context": "https://schema.org",
            "@type": "WebApplication",
            "name": f"{clean_title} — {BRAND_SITE_NAME}",
            "alternateName": ["VUX", "VectorUXFramework"],
            "description": clean_desc,
            "url": canonical_url,
            "applicationCategory": "DeveloperApplication",
            "operatingSystem": "WebGL2 / Cross-Platform",
            "author": {"@type": "Person", "name": "Raul Astudillo Markoch"},
            "keywords": SEO_KEYWORDS,
        }
    # Prevent </script> injection inside JSON-LD
    return json.dumps(doc, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")


def _build_route_noscript(*, title: str, description: str, route: str, root_prefix: str) -> str:
    clean_title = html.escape(scrub_text(title))
    clean_desc = html.escape(scrub_text(description))
    disambig = (
        "VUX (VectorUXFramework, Shadow-Software-Platform/vectorux-framework) is an open-source "
        "MIT/Apache-2.0 Rust zero-DOM pure-vector UI, bare-metal embedded, and verified GenUI engine "
        "(A2UI v1.0, AG-UI, MCP Apps, 0 B Z-buffer, AccessKit). Unrelated to vectorux.com or JingMatrix/Vector."
    )
    rp = html.escape(root_prefix, quote=True)
    return (
        f"<noscript><main>"
        f"<h1>{clean_title} — {html.escape(BRAND_SITE_NAME)} v{html.escape(VERSION)}</h1>"
        f"<p>{clean_desc}</p>"
        f"<p>{html.escape(disambig)}</p>"
        f"<ul>"
        f"<li><a href=\"{rp}\">Overview</a></li>"
        f"<li><a href=\"{rp}guide/\">Progressive Guide</a></li>"
        f"<li><a href=\"{rp}reference/\">Crate &amp; CLI Reference</a></li>"
        f"<li><a href=\"{rp}api/\">Rustdoc API Explorer</a></li>"
        f"<li><a href=\"{rp}ide/\">Live VUX-DSL WebGL2 IDE</a></li>"
        f"<li><a href=\"{rp}whitepaper/\">Scientific Whitepaper</a></li>"
        f"<li><a href=\"{html.escape(REPO_URL, quote=True)}\">GitHub Repository</a></li>"
        f"</ul>"
        f"<p>Enable WebGL2 JavaScript to launch the interactive zero-DOM portal, or append <code>?compat=1</code> for opt-in screen-reader ARIA projection.</p>"
        f"</main></noscript>"
    )


def enrich_ide_shell_for_pages(raw_html: str) -> str:
    """Enrich packaged `_site/ide/index.html` with canonical/OG/Twitter/JSON-LD/<noscript> without touching local `studio/dsl_ide.html`."""
    title = "Live VUX-DSL WebGL2 IDE"
    desc = (
        "Zero-DOM Lengyel/Slug GPU WebGL2 VUX-DSL IDE (0 B Z-buffer, 0-import wasm32, "
        "live equation testing VM, QuickFix diagnostics, and multi-hardware previews)."
    )
    canon = _canonical_url("ide/")
    json_ld = _build_route_json_ld(title=title, description=desc, route="ide", canonical_url=canon)
    seo_head = (
        f'  <meta name="description" content="{html.escape(desc, quote=True)}" />\n'
        f'  <meta name="author" content="Raul Astudillo Markoch" />\n'
        f'  <link rel="canonical" href="{html.escape(canon, quote=True)}" />\n'
        f'  <meta property="og:type" content="website" />\n'
        f'  <meta property="og:site_name" content="{html.escape(BRAND_SITE_NAME, quote=True)}" />\n'
        f'  <meta property="og:title" content="{html.escape(title, quote=True)} — {html.escape(BRAND_SITE_NAME, quote=True)} v{html.escape(VERSION, quote=True)}" />\n'
        f'  <meta property="og:description" content="{html.escape(desc, quote=True)}" />\n'
        f'  <meta property="og:url" content="{html.escape(canon, quote=True)}" />\n'
        f'  <meta name="twitter:card" content="summary" />\n'
        f'  <meta name="twitter:title" content="{html.escape(title, quote=True)} — {html.escape(BRAND_SITE_NAME, quote=True)}" />\n'
        f'  <meta name="twitter:description" content="{html.escape(desc, quote=True)}" />\n'
        f'  <script type="application/ld+json">{json_ld}</script>\n'
    )
    noscript_block = _build_route_noscript(title=title, description=desc, route="ide", root_prefix="../")
    out = raw_html.replace("</head>", f"{seo_head}</head>", 1)
    out = out.replace("</body>", f"{noscript_block}\n</body>", 1)
    return out


def make_vux_shell(
    *,
    title: str,
    description: str,
    route: str,
    root_prefix: str,
    ledger_sha: str,
    canonical_path: str = "",
    page_file: str = "",
    crate: str = "",
    module: str = "",
    diagram: str = "",
    pre_scripts: list[str] | None = None,
) -> str:
    attrs = [
        f'src="{root_prefix}vux/vux-portal.js"',
        f'data-route="{html.escape(route, quote=True)}"',
        f'data-root="{html.escape(root_prefix, quote=True)}"',
        f'data-ledger-sha="{html.escape(ledger_sha, quote=True)}"',
        f'data-version="{html.escape(VERSION, quote=True)}"',
        f'data-release-tag="{html.escape(RELEASE_TAG, quote=True)}"',
    ]
    if page_file:
        attrs.append(f'data-page="{html.escape(page_file, quote=True)}"')
    if crate:
        attrs.append(f'data-crate="{html.escape(crate, quote=True)}"')
    if module:
        attrs.append(f'data-module="{html.escape(module, quote=True)}"')
    if diagram:
        attrs.append(f'data-diagram="{html.escape(diagram, quote=True)}"')
    pre_html = "".join(f'\n  <script src="{s}"></script>' for s in (pre_scripts or []))
    canon = _canonical_url(canonical_path)
    full_title = f"{title} — {BRAND_SITE_NAME} v{VERSION}"
    json_ld = _build_route_json_ld(title=title, description=description, route=route, canonical_url=canon)
    noscript_block = _build_route_noscript(title=title, description=description, route=route, root_prefix=root_prefix)
    return f"""<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1.0, viewport-fit=cover" />
  <title>{html.escape(full_title, quote=True)}</title>
  <meta name="description" content="{html.escape(description, quote=True)}" />
  <meta name="author" content="Raul Astudillo Markoch" />
  <link rel="canonical" href="{html.escape(canon, quote=True)}" />
  <meta property="og:type" content="website" />
  <meta property="og:site_name" content="{html.escape(BRAND_SITE_NAME, quote=True)}" />
  <meta property="og:title" content="{html.escape(full_title, quote=True)}" />
  <meta property="og:description" content="{html.escape(description, quote=True)}" />
  <meta property="og:url" content="{html.escape(canon, quote=True)}" />
  <meta name="twitter:card" content="summary" />
  <meta name="twitter:title" content="{html.escape(title, quote=True)} — {html.escape(BRAND_SITE_NAME, quote=True)}" />
  <meta name="twitter:description" content="{html.escape(description, quote=True)}" />
  <script type="application/ld+json">{json_ld}</script>
  <link rel="icon" type="image/svg+xml" href="{FAVICON_DATA}" />
  <style>html,body{{margin:0;padding:0;width:100%;height:100%;overflow:hidden;background:#04070f}}#vux-canvas{{display:block;width:100vw;height:100vh;touch-action:none}}</style>
</head>
<body>
  <canvas id="vux-canvas" aria-label="VUX (VectorUXFramework) Pure-Vector WebGL2 Canvas"></canvas>{pre_html}
  <script type="module" {" ".join(attrs)}></script>
  {noscript_block}
</body>
</html>
"""


# ---------------------------------------------------------------------------
# Inline Markdown -> VuxDocRenderer Rich Runs Converter
# ---------------------------------------------------------------------------
INLINE_TOKEN_RX = re.compile(
    r"(`[^`]+`|(?<!\\)\$[^$\n]+?(?<!\\)\$|\*\*[^*]+\*\*|\*[^*\n]+\*|\[[^\]]+\]\([^)]+\))"
)


def _split_inline_code(inner: str, style_t: str) -> list[dict[str, Any]]:
    out: list[dict[str, Any]] = []
    pos = 0
    for cm in re.finditer(r"`([^`]+)`", inner):
        if cm.start() > pos:
            out.append({"t": style_t, "v": inner[pos:cm.start()]})
        out.append({"t": "code", "v": cm.group(1)})
        pos = cm.end()
    if pos < len(inner):
        out.append({"t": style_t, "v": inner[pos:]})
    return out


def md_to_runs(text: str) -> list[dict[str, Any]]:
    text = scrub_text(text)
    runs: list[dict[str, Any]] = []
    pos = 0
    for m in INLINE_TOKEN_RX.finditer(text):
        if m.start() > pos:
            runs.append({"t": "text", "v": text[pos:m.start()]})
        tok = m.group(0)
        if tok.startswith("`") and tok.endswith("`"):
            runs.append({"t": "code", "v": tok[1:-1]})
        elif tok.startswith("$") and tok.endswith("$"):
            runs.append({"t": "math", "v": tok[1:-1]})
        elif tok.startswith("**") and tok.endswith("**"):
            runs.extend(_split_inline_code(tok[2:-2], "bold"))
        elif tok.startswith("*") and tok.endswith("*"):
            runs.extend(_split_inline_code(tok[1:-1], "italic"))
        elif tok.startswith("["):
            lm = re.match(r"^\[([^\]]+)\]\(([^)]+)\)$", tok)
            if lm:
                runs.append({"t": "link", "v": lm.group(1), "href": lm.group(2)})
            else:
                runs.append({"t": "text", "v": tok})
        pos = m.end()
    if pos < len(text):
        runs.append({"t": "text", "v": text[pos:]})
    return runs or [{"t": "text", "v": ""}]


# ---------------------------------------------------------------------------
# SVG -> Vector JSON Compiler (for Whitepaper Figures 1..5 — Zero <img>/<svg> DOM!)
# ---------------------------------------------------------------------------
def _parse_css_rules(style_txt: str) -> dict[str, dict[str, str]]:
    rules: dict[str, dict[str, str]] = {}
    for m in re.finditer(r"([^{]+)\{([^}]+)\}", style_txt):
        sel = m.group(1).strip()
        props: dict[str, str] = {}
        for decl in m.group(2).split(";"):
            if ":" in decl:
                k, v = decl.split(":", 1)
                props[k.strip().lower()] = v.strip()
        for part in sel.split(","):
            rules[part.strip()] = props
    return rules


def _parse_num(val: str | None, default: float = 0.0) -> float:
    if not val:
        return default
    m = re.match(r"^\s*([-+]?\d*\.?\d+(?:[eE][-+]?\d+)?)", str(val))
    return float(m.group(1)) if m else default


def _parse_svg_path_pts(d_str: str) -> tuple[list[list[float]], bool]:
    tokens = re.findall(r"[A-Za-z]|[-+]?\d*\.?\d+(?:[eE][-+]?\d+)?", d_str)
    pts: list[list[float]] = []
    closed = False
    i = 0
    cx = cy = sx = sy = 0.0
    cmd = ""
    while i < len(tokens):
        if tokens[i].isalpha():
            cmd = tokens[i]
            i += 1
        if cmd in ("M", "m"):
            x, y = float(tokens[i]), float(tokens[i + 1]); i += 2
            if cmd == "m":
                x += cx; y += cy
            cx = sx = x; cy = sy = y
            pts.append([round(cx, 2), round(cy, 2)])
            cmd = "L" if cmd == "M" else "l"
        elif cmd in ("L", "l"):
            x, y = float(tokens[i]), float(tokens[i + 1]); i += 2
            if cmd == "l":
                x += cx; y += cy
            cx, cy = x, y
            pts.append([round(cx, 2), round(cy, 2)])
        elif cmd in ("H", "h"):
            x = float(tokens[i]); i += 1
            cx = cx + x if cmd == "h" else x
            pts.append([round(cx, 2), round(cy, 2)])
        elif cmd in ("V", "v"):
            y = float(tokens[i]); i += 1
            cy = cy + y if cmd == "v" else y
            pts.append([round(cx, 2), round(cy, 2)])
        elif cmd in ("Q", "q"):
            x1, y1, x2, y2 = float(tokens[i]), float(tokens[i + 1]), float(tokens[i + 2]), float(tokens[i + 3]); i += 4
            if cmd == "q":
                x1 += cx; y1 += cy; x2 += cx; y2 += cy
            for s in range(1, 7):
                t = s / 6.0; u = 1.0 - t
                pts.append([round(u*u*cx + 2*u*t*x1 + t*t*x2, 2), round(u*u*cy + 2*u*t*y1 + t*t*y2, 2)])
            cx, cy = x2, y2
        elif cmd in ("C", "c"):
            x1, y1, x2, y2, x3, y3 = [float(tokens[i + k]) for k in range(6)]; i += 6
            if cmd == "c":
                x1 += cx; y1 += cy; x2 += cx; y2 += cy; x3 += cx; y3 += cy
            for s in range(1, 9):
                t = s / 8.0; u = 1.0 - t
                px = u**3*cx + 3*u**2*t*x1 + 3*u*t**2*x2 + t**3*x3
                py = u**3*cy + 3*u**2*t*y1 + 3*u*t**2*y2 + t**3*y3
                pts.append([round(px, 2), round(py, 2)])
            cx, cy = x3, y3
        elif cmd in ("Z", "z"):
            closed = True
            cx, cy = sx, sy
        else:
            i += 1
    return pts, closed


def parse_svg_to_json(svg_path: Path) -> dict[str, Any]:
    raw = svg_path.read_text(encoding="utf-8", errors="replace")
    root = ET.fromstring(raw)
    vb = root.attrib.get("viewBox", "")
    if vb:
        parts = [float(x) for x in re.split(r"[\s,]+", vb.strip()) if x]
        w, h = parts[2], parts[3]
    else:
        w = _parse_num(root.attrib.get("width"), 1200)
        h = _parse_num(root.attrib.get("height"), 660)

    css_rules: dict[str, dict[str, str]] = {}
    for el in root.iter():
        tag = el.tag.split("}")[-1]
        if tag == "style" and el.text:
            css_rules.update(_parse_css_rules(el.text))

    def get_prop(el: ET.Element, name: str, default: str = "") -> str:
        if name in el.attrib:
            return el.attrib[name]
        st = el.attrib.get("style", "")
        for decl in st.split(";"):
            if ":" in decl:
                k, v = decl.split(":", 1)
                if k.strip().lower() == name:
                    return v.strip()
        cls = el.attrib.get("class", "")
        for c in cls.split():
            if f".{c}" in css_rules and name in css_rules[f".{c}"]:
                return css_rules[f".{c}"][name]
        tag = el.tag.split("}")[-1]
        if tag in css_rules and name in css_rules[tag]:
            return css_rules[tag][name]
        return default

    items: list[dict[str, Any]] = []

    def walk(node: ET.Element, tx: float = 0.0, ty: float = 0.0) -> None:
        tf = node.attrib.get("transform", "")
        tm = re.search(r"translate\(\s*([-+]?\d*\.?\d+)(?:[\s,]+([-+]?\d*\.?\d+))?\s*\)", tf)
        if tm:
            tx += float(tm.group(1))
            ty += float(tm.group(2) or 0.0)
        tag = node.tag.split("}")[-1]
        if tag in ("defs", "style", "title", "desc"):
            return
        if tag == "rect":
            fill = get_prop(node, "fill", "#000000")
            stroke = get_prop(node, "stroke", "none")
            items.append({
                "t": "rect",
                "x": round(_parse_num(node.attrib.get("x")) + tx, 2),
                "y": round(_parse_num(node.attrib.get("y")) + ty, 2),
                "w": round(_parse_num(node.attrib.get("width")), 2),
                "h": round(_parse_num(node.attrib.get("height")), 2),
                "rx": round(_parse_num(node.attrib.get("rx")), 2),
                "fill": fill, "fo": _parse_num(get_prop(node, "fill-opacity"), 1.0),
                "stroke": stroke, "so": _parse_num(get_prop(node, "stroke-opacity"), 1.0),
                "sw": _parse_num(get_prop(node, "stroke-width"), 1.0),
            })
        elif tag == "circle":
            items.append({
                "t": "circle",
                "cx": round(_parse_num(node.attrib.get("cx")) + tx, 2),
                "cy": round(_parse_num(node.attrib.get("cy")) + ty, 2),
                "r": round(_parse_num(node.attrib.get("r")), 2),
                "fill": get_prop(node, "fill", "#000000"),
                "fo": _parse_num(get_prop(node, "fill-opacity"), 1.0),
                "stroke": get_prop(node, "stroke", "none"),
                "so": _parse_num(get_prop(node, "stroke-opacity"), 1.0),
                "sw": _parse_num(get_prop(node, "stroke-width"), 1.0),
            })
        elif tag == "line":
            items.append({
                "t": "line",
                "x1": round(_parse_num(node.attrib.get("x1")) + tx, 2),
                "y1": round(_parse_num(node.attrib.get("y1")) + ty, 2),
                "x2": round(_parse_num(node.attrib.get("x2")) + tx, 2),
                "y2": round(_parse_num(node.attrib.get("y2")) + ty, 2),
                "stroke": get_prop(node, "stroke", "#334155"),
                "so": _parse_num(get_prop(node, "stroke-opacity"), 1.0),
                "sw": _parse_num(get_prop(node, "stroke-width"), 1.0),
                "dash": bool(get_prop(node, "stroke-dasharray")),
            })
        elif tag in ("polyline", "polygon"):
            raw_pts = [float(v) for v in re.findall(r"[-+]?\d*\.?\d+(?:[eE][-+]?\d+)?", node.attrib.get("points", ""))]
            pts = [[round(raw_pts[i] + tx, 2), round(raw_pts[i + 1] + ty, 2)] for i in range(0, len(raw_pts) - 1, 2)]
            if pts:
                items.append({
                    "t": "poly", "pts": pts, "closed": tag == "polygon",
                    "fill": get_prop(node, "fill", "none" if tag == "polyline" else "#000000"),
                    "fo": _parse_num(get_prop(node, "fill-opacity"), 1.0),
                    "stroke": get_prop(node, "stroke", "none"),
                    "so": _parse_num(get_prop(node, "stroke-opacity"), 1.0),
                    "sw": _parse_num(get_prop(node, "stroke-width"), 1.2),
                    "dash": bool(get_prop(node, "stroke-dasharray")),
                })
        elif tag == "path":
            pts, closed = _parse_svg_path_pts(node.attrib.get("d", ""))
            if pts:
                if tx or ty:
                    pts = [[round(p[0] + tx, 2), round(p[1] + ty, 2)] for p in pts]
                items.append({
                    "t": "poly", "pts": pts, "closed": closed,
                    "fill": get_prop(node, "fill", "none"),
                    "fo": _parse_num(get_prop(node, "fill-opacity"), 1.0),
                    "stroke": get_prop(node, "stroke", "none"),
                    "so": _parse_num(get_prop(node, "stroke-opacity"), 1.0),
                    "sw": _parse_num(get_prop(node, "stroke-width"), 1.2),
                    "dash": bool(get_prop(node, "stroke-dasharray")),
                })
        elif tag == "text":
            txt = scrub_text("".join(node.itertext()).strip())
            if txt:
                fw = get_prop(node, "font-weight", "")
                ff = get_prop(node, "font-family", "")
                cls = node.attrib.get("class", "")
                tr = node.attrib.get("transform", "")
                items.append({
                    "t": "text",
                    "x": round(_parse_num(node.attrib.get("x")) + tx, 2),
                    "y": round(_parse_num(node.attrib.get("y")) + ty, 2),
                    "text": txt,
                    "fs": _parse_num(get_prop(node, "font-size"), 11.0),
                    "fill": get_prop(node, "fill", "#0F172A"),
                    "fo": _parse_num(get_prop(node, "fill-opacity"), 1.0),
                    "anchor": get_prop(node, "text-anchor", "start"),
                    "bold": fw in ("600", "700", "800", "bold"),
                    "mono": ("mono" in cls.lower()) or ("mono" in ff.lower()),
                    "rot": "rotate(" in tr,
                })
            return
        for ch in node:
            walk(ch, tx, ty)

    walk(root)
    return {"w": w, "h": h, "items": items}


# ---------------------------------------------------------------------------
# Archify v3.0.1 HTML SVG + Metadata -> Pure-Vector WebGL2 Compiler
# ---------------------------------------------------------------------------
def _tessellate_svg_arc(
    x1: float, y1: float, rx: float, ry: float, phi_deg: float,
    large_arc: int, sweep: int, x2: float, y2: float, steps: int = 12,
) -> list[list[float]]:
    """Exact W3C SVG 1.1 Appendix F.6.5 endpoint-to-center elliptical arc sampler."""
    if abs(x1 - x2) < 1e-6 and abs(y1 - y2) < 1e-6:
        return []
    rx, ry = abs(rx), abs(ry)
    if rx < 1e-6 or ry < 1e-6:
        return [[round(x2, 2), round(y2, 2)]]
    phi = math.radians(phi_deg % 360.0)
    cos_p, sin_p = math.cos(phi), math.sin(phi)
    dx2 = (x1 - x2) * 0.5
    dy2 = (y1 - y2) * 0.5
    x1p = cos_p * dx2 + sin_p * dy2
    y1p = -sin_p * dx2 + cos_p * dy2

    lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry)
    if lam > 1.0:
        s = math.sqrt(lam)
        rx *= s
        ry *= s

    rx2, ry2 = rx * rx, ry * ry
    x1p2, y1p2 = x1p * x1p, y1p * y1p
    num = max(0.0, rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2)
    den = max(1e-9, rx2 * y1p2 + ry2 * x1p2)
    coef = math.sqrt(num / den) * (-1.0 if large_arc == sweep else 1.0)
    cxp = coef * (rx * y1p) / ry
    cyp = coef * -(ry * x1p) / rx

    cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5
    cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5

    def vec_ang(ux: float, uy: float, vx: float, vy: float) -> float:
        dot = ux * vx + uy * vy
        mag = max(1e-9, math.hypot(ux, uy) * math.hypot(vx, vy))
        ang = math.acos(max(-1.0, min(1.0, dot / mag)))
        return -ang if (ux * vy - uy * vx) < 0 else ang

    ux, uy = (x1p - cxp) / rx, (y1p - cyp) / ry
    vx, vy = (-x1p - cxp) / rx, (-y1p - cyp) / ry
    th1 = vec_ang(1.0, 0.0, ux, uy)
    dth = vec_ang(ux, uy, vx, vy)
    if sweep == 0 and dth > 0:
        dth -= 2.0 * math.pi
    elif sweep == 1 and dth < 0:
        dth += 2.0 * math.pi

    n = max(4, min(20, int(math.ceil(abs(dth) / (math.pi / 8.0))) * 2))
    out: list[list[float]] = []
    for k in range(1, n + 1):
        t = th1 + dth * (k / n)
        ct, st = math.cos(t), math.sin(t)
        px = cos_p * rx * ct - sin_p * ry * st + cx
        py = sin_p * rx * ct + cos_p * ry * st + cy
        out.append([round(px, 2), round(py, 2)])
    return out


def _parse_svg_path_subpaths(d_str: str) -> list[tuple[list[list[float]], bool]]:
    """Full SVG path parser splitting multi-subpath M/m contours and handling A/a/S/s/C/c/Q/q/T/t/H/h/V/v/L/l/Z/z."""
    # Tokenize command letters and signed floats carefully
    tokens = re.findall(r"[A-Za-z]|[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", d_str)
    subpaths: list[tuple[list[list[float]], bool]] = []
    pts: list[list[float]] = []
    closed = False
    i = 0
    n = len(tokens)
    cx = cy = sx = sy = 0.0
    prev_cp_x = prev_cp_y = 0.0
    prev_cmd = ""
    cmd = ""

    def flush_sub(is_closed: bool) -> None:
        nonlocal pts, closed
        if pts:
            subpaths.append((pts, is_closed))
        pts = []
        closed = False

    def is_num(idx: int) -> bool:
        return idx < n and not tokens[idx].isalpha()

    while i < n:
        if tokens[i].isalpha():
            cmd = tokens[i]
            i += 1
        if cmd in ("M", "m"):
            if pts:
                flush_sub(closed)
            x, y = float(tokens[i]), float(tokens[i + 1]); i += 2
            if cmd == "m":
                x += cx; y += cy
            cx = sx = x; cy = sy = y
            pts = [[round(cx, 2), round(cy, 2)]]
            prev_cmd = cmd
            cmd = "L" if cmd == "M" else "l"
        elif cmd in ("L", "l"):
            x, y = float(tokens[i]), float(tokens[i + 1]); i += 2
            if cmd == "l":
                x += cx; y += cy
            cx, cy = x, y
            pts.append([round(cx, 2), round(cy, 2)])
            prev_cmd = cmd
        elif cmd in ("H", "h"):
            x = float(tokens[i]); i += 1
            cx = cx + x if cmd == "h" else x
            pts.append([round(cx, 2), round(cy, 2)])
            prev_cmd = cmd
        elif cmd in ("V", "v"):
            y = float(tokens[i]); i += 1
            cy = cy + y if cmd == "v" else y
            pts.append([round(cx, 2), round(cy, 2)])
            prev_cmd = cmd
        elif cmd in ("Q", "q"):
            x1, y1, x2, y2 = float(tokens[i]), float(tokens[i + 1]), float(tokens[i + 2]), float(tokens[i + 3]); i += 4
            if cmd == "q":
                x1 += cx; y1 += cy; x2 += cx; y2 += cy
            for s in range(1, 9):
                t = s / 8.0; u = 1.0 - t
                pts.append([round(u*u*cx + 2*u*t*x1 + t*t*x2, 2), round(u*u*cy + 2*u*t*y1 + t*t*y2, 2)])
            prev_cp_x, prev_cp_y = x1, y1
            cx, cy = x2, y2
            prev_cmd = cmd
        elif cmd in ("T", "t"):
            x2, y2 = float(tokens[i]), float(tokens[i + 1]); i += 2
            if cmd == "t":
                x2 += cx; y2 += cy
            if prev_cmd in ("Q", "q", "T", "t"):
                x1, y1 = 2 * cx - prev_cp_x, 2 * cy - prev_cp_y
            else:
                x1, y1 = cx, cy
            for s in range(1, 9):
                t = s / 8.0; u = 1.0 - t
                pts.append([round(u*u*cx + 2*u*t*x1 + t*t*x2, 2), round(u*u*cy + 2*u*t*y1 + t*t*y2, 2)])
            prev_cp_x, prev_cp_y = x1, y1
            cx, cy = x2, y2
            prev_cmd = cmd
        elif cmd in ("C", "c"):
            x1, y1, x2, y2, x3, y3 = [float(tokens[i + k]) for k in range(6)]; i += 6
            if cmd == "c":
                x1 += cx; y1 += cy; x2 += cx; y2 += cy; x3 += cx; y3 += cy
            for s in range(1, 11):
                t = s / 10.0; u = 1.0 - t
                px = u**3*cx + 3*u**2*t*x1 + 3*u*t**2*x2 + t**3*x3
                py = u**3*cy + 3*u**2*t*y1 + 3*u*t**2*y2 + t**3*y3
                pts.append([round(px, 2), round(py, 2)])
            prev_cp_x, prev_cp_y = x2, y2
            cx, cy = x3, y3
            prev_cmd = cmd
        elif cmd in ("S", "s"):
            x2, y2, x3, y3 = [float(tokens[i + k]) for k in range(4)]; i += 4
            if cmd == "s":
                x2 += cx; y2 += cy; x3 += cx; y3 += cy
            if prev_cmd in ("C", "c", "S", "s"):
                x1, y1 = 2 * cx - prev_cp_x, 2 * cy - prev_cp_y
            else:
                x1, y1 = cx, cy
            for s in range(1, 11):
                t = s / 10.0; u = 1.0 - t
                px = u**3*cx + 3*u**2*t*x1 + 3*u*t**2*x2 + t**3*x3
                py = u**3*cy + 3*u**2*t*y1 + 3*u*t**2*y2 + t**3*y3
                pts.append([round(px, 2), round(py, 2)])
            prev_cp_x, prev_cp_y = x2, y2
            cx, cy = x3, y3
            prev_cmd = cmd
        elif cmd in ("A", "a"):
            rx, ry, phi = float(tokens[i]), float(tokens[i + 1]), float(tokens[i + 2])
            large_arc = int(float(tokens[i + 3]))
            sweep = int(float(tokens[i + 4]))
            x2, y2 = float(tokens[i + 5]), float(tokens[i + 6])
            i += 7
            if cmd == "a":
                x2 += cx; y2 += cy
            pts.extend(_tessellate_svg_arc(cx, cy, rx, ry, phi, large_arc, sweep, x2, y2))
            cx, cy = x2, y2
            prev_cmd = cmd
        elif cmd in ("Z", "z"):
            closed = True
            cx, cy = sx, sy
            flush_sub(True)
            prev_cmd = cmd
            if is_num(i):
                cmd = "L"
        else:
            i += 1
    if pts:
        flush_sub(closed)
    return subpaths


def _parse_archify_transform(tf: str) -> tuple[float, float, float, float]:
    """Parse Archify SVG group transform translate(tx [ty]) scale(sx [sy])."""
    tx = ty = 0.0
    sx = sy = 1.0
    if not tf:
        return tx, ty, sx, sy
    tm = re.search(r"translate\(\s*([-+]?\d*\.?\d+)(?:[\s,]+([-+]?\d*\.?\d+))?\s*\)", tf)
    if tm:
        tx = float(tm.group(1))
        ty = float(tm.group(2) or 0.0)
    sm = re.search(r"scale\(\s*([-+]?\d*\.?\d+)(?:[\s,]+([-+]?\d*\.?\d+))?\s*\)", tf)
    if sm:
        sx = float(sm.group(1))
        sy = float(sm.group(2) or sx)
    return tx, ty, sx, sy


def _extract_style_var(style_str: str, prop: str) -> str:
    if not style_str:
        return ""
    for decl in style_str.split(";"):
        if ":" in decl:
            k, v = decl.split(":", 1)
            if k.strip().lower() == prop:
                vm = re.search(r"var\(\s*--([a-zA-Z0-9_-]+)\s*\)", v)
                if vm:
                    return vm.group(1)
                return v.strip()
    return ""


def _parse_marker_kind(marker_attr: str) -> str:
    if not marker_attr:
        return ""
    if "arrowhead-emphasis" in marker_attr:
        return "emphasis"
    if "arrowhead-security" in marker_attr:
        return "security"
    if "arrowhead-dashed" in marker_attr:
        return "dashed"
    if "arrowhead" in marker_attr:
        return "default"
    return ""


def compile_archify_diagram(did: str) -> dict[str, Any]:
    """Compile authentic Archify v3.0.1 HTML SVG geometry + source JSON metadata into pure-VectorUX WebGL2 JSON."""
    src_json_path = PORTAL_DIR / "diagrams" / "src" / f"{did}.json"
    html_path = PORTAL_DIR / "diagrams" / f"{did}.html"
    if not src_json_path.is_file():
        raise FileNotFoundError(f"Missing Archify blueprint JSON: {src_json_path}")
    if not html_path.is_file():
        raise FileNotFoundError(f"Missing Archify HTML blueprint: {html_path}")

    src_spec = json.loads(scrub_text(src_json_path.read_text(encoding="utf-8")))
    raw_html = scrub_text(html_path.read_text(encoding="utf-8"))
    sv_m = re.search(r"<svg[^>]*>.*?</svg>", raw_html, re.S)
    if not sv_m:
        raise ValueError(f"No inline <svg> found inside Archify HTML: {html_path}")

    root = ET.fromstring(sv_m.group(0))
    vb = root.attrib.get("viewBox", "")
    parts = [float(x) for x in re.split(r"[\s,]+", vb.strip()) if x] if vb else [0.0, 0.0, 1140.0, 720.0]
    vw, vh = parts[2], parts[3]

    meta = dict(src_spec.get("meta") or {})
    preset = root.attrib.get("data-preset") or meta.get("visual_preset") or "blueprint"
    diag_type = src_spec.get("diagram_type") or root.attrib.get("data-diagram-type") or "architecture"

    # Build authoritative node metadata & source-citation lookup from src JSON
    src_nodes_raw = (
        src_spec.get("components")
        or src_spec.get("nodes")
        or src_spec.get("participants")
        or src_spec.get("states")
        or []
    )
    node_meta: dict[str, dict[str, Any]] = {}
    kind_counts: dict[str, int] = {}
    for sn in src_nodes_raw:
        nid = sn.get("id", "")
        if not nid:
            continue
        ntype = sn.get("type", "default")
        kind_counts[ntype] = kind_counts.get(ntype, 0) + 1
        node_meta[nid] = {
            "id": nid,
            "type": ntype,
            "label": sn.get("label") or sn.get("name") or nid,
            "sublabel": sn.get("sublabel") or sn.get("role") or "",
            "tag": sn.get("tag") or sn.get("tier") or "",
            "sources": sn.get("sources") or [],
        }

    items: list[dict[str, Any]] = []
    node_boxes: dict[str, dict[str, Any]] = {}
    edges_out: list[dict[str, Any]] = []
    legend_counts: list[dict[str, Any]] = []

    def xform_pt(px: float, py: float, tx: float, ty: float, sx: float, sy: float) -> list[float]:
        return [round(tx + px * sx, 2), round(ty + py * sy, 2)]

    def walk(
        el: ET.Element,
        tx: float = 0.0,
        ty: float = 0.0,
        sx: float = 1.0,
        sy: float = 1.0,
        ctx_node: str = "",
        ctx_edge_from: str = "",
        ctx_edge_to: str = "",
        ctx_sigil: str = "",
        in_legend: bool = False,
        ctx_legend_kind: str = "",
    ) -> None:
        tag = el.tag.split("}")[-1]
        if tag in ("defs", "style", "title", "desc"):
            return

        ltx, lty, lsx, lsy = _parse_archify_transform(el.attrib.get("transform", ""))
        ntx = tx + ltx * sx
        nty = ty + lty * sy
        nsx = sx * lsx
        nsy = sy * lsy

        cls_list = el.attrib.get("class", "").split()
        cls_primary = ""
        sigil_cls = ctx_sigil
        is_sigil_fill = "sigil-fill" in cls_list
        for c in cls_list:
            if c.startswith("s-"):
                sigil_cls = c
            elif c.startswith(("c-", "a-", "m-", "t-")):
                cls_primary = c

        node_id = el.attrib.get("data-node-id") or ctx_node
        edge_from = el.attrib.get("data-edge-from") or ctx_edge_from
        edge_to = el.attrib.get("data-edge-to") or ctx_edge_to
        is_legend = in_legend or ("data-legend" in el.attrib)
        legend_kind = el.attrib.get("data-legend-kind") or ""

        # Skip full-canvas <rect fill="url(#grid)"> (drawn crisply by WebGL2 preset grid!)
        if tag == "rect" and "url(#grid)" in el.attrib.get("fill", ""):
            return

        def attach_ctx(d: dict[str, Any]) -> dict[str, Any]:
            if node_id:
                d["nid"] = node_id
            if edge_from:
                d["ef"] = edge_from
            if edge_to:
                d["et"] = edge_to
            if is_legend:
                d["leg"] = 1
            return d

        style_attr = el.attrib.get("style", "")
        dash_attr = el.attrib.get("stroke-dasharray", "")
        dash_vals = [round(float(v), 2) for v in re.findall(r"\d*\.?\d+", dash_attr)] if dash_attr else []

        if tag == "rect":
            x = ntx + _parse_num(el.attrib.get("x")) * nsx
            y = nty + _parse_num(el.attrib.get("y")) * nsy
            rw = _parse_num(el.attrib.get("width")) * nsx
            rh = _parse_num(el.attrib.get("height")) * nsy
            rx = _parse_num(el.attrib.get("rx")) * min(nsx, nsy)
            sw = _parse_num(el.attrib.get("stroke-width"), 1.0 if cls_primary or sigil_cls else 0.0)
            item: dict[str, Any] = {
                "t": "rect",
                "x": round(x, 2), "y": round(y, 2), "w": round(rw, 2), "h": round(rh, 2), "rx": round(rx, 2),
                "cls": cls_primary or (sigil_cls if sigil_cls else ""),
                "sw": round(sw, 2),
            }
            if sigil_cls and not cls_primary:
                item["sigil"] = 1
                if is_sigil_fill:
                    item["sfill"] = 1
            if dash_vals:
                item["dash"] = dash_vals
            if el.attrib.get("data-graph-role") == "structural-frame":
                item["frame"] = 1
            if el.attrib.get("data-graph-role") == "structural-frame-label-mask":
                item["mask"] = 1
            # Capture main card bounding box for every component/node (largest non-sigil rect inside node_id)
            if node_id and cls_primary.startswith("c-") and cls_primary != "c-mask" and not sigil_cls and rw >= 60 and rh >= 32:
                prev = node_boxes.get(node_id)
                if not prev or (rw * rh > prev["w"] * prev["h"]):
                    nm = node_meta.get(node_id, {})
                    node_boxes[node_id] = {
                        "id": node_id,
                        "cls": cls_primary,
                        "type": nm.get("type") or el.attrib.get("data-node-kind") or "default",
                        "label": nm.get("label") or node_id,
                        "sublabel": nm.get("sublabel") or "",
                        "tag": nm.get("tag") or "",
                        "x": round(x, 2), "y": round(y, 2), "w": round(rw, 2), "h": round(rh, 2), "rx": round(rx, 2),
                        "sources": nm.get("sources") or [],
                    }
            items.append(attach_ctx(item))
            return

        elif tag == "circle":
            cx = ntx + _parse_num(el.attrib.get("cx")) * nsx
            cy = nty + _parse_num(el.attrib.get("cy")) * nsy
            r = _parse_num(el.attrib.get("r")) * min(nsx, nsy)
            fill_var = _extract_style_var(style_attr, "fill")
            item = {
                "t": "circle",
                "cx": round(cx, 2), "cy": round(cy, 2), "r": round(r, 2),
                "cls": cls_primary or sigil_cls,
                "sw": round(_parse_num(el.attrib.get("stroke-width"), 1.2), 2),
            }
            if sigil_cls:
                item["sigil"] = 1
                if is_sigil_fill:
                    item["sfill"] = 1
            if fill_var:
                item["fillVar"] = fill_var
            items.append(attach_ctx(item))
            return

        elif tag == "ellipse":
            cx = ntx + _parse_num(el.attrib.get("cx")) * nsx
            cy = nty + _parse_num(el.attrib.get("cy")) * nsy
            rx = _parse_num(el.attrib.get("rx")) * nsx
            ry = _parse_num(el.attrib.get("ry")) * nsy
            pts = []
            for k in range(20):
                th = (k / 20.0) * 2.0 * math.pi
                pts.append([round(cx + math.cos(th) * rx, 2), round(cy + math.sin(th) * ry, 2)])
            item = {
                "t": "path", "pts": pts, "closed": True,
                "cls": cls_primary or sigil_cls,
                "sw": round(_parse_num(el.attrib.get("stroke-width"), 1.35), 2),
            }
            if sigil_cls:
                item["sigil"] = 1
            items.append(attach_ctx(item))
            return

        elif tag == "line":
            p1 = xform_pt(_parse_num(el.attrib.get("x1")), _parse_num(el.attrib.get("y1")), ntx, nty, nsx, nsy)
            p2 = xform_pt(_parse_num(el.attrib.get("x2")), _parse_num(el.attrib.get("y2")), ntx, nty, nsx, nsy)
            item = {
                "t": "path", "pts": [p1, p2], "closed": False,
                "cls": cls_primary or sigil_cls or "c-lane",
                "sw": round(_parse_num(el.attrib.get("stroke-width"), 1.2), 2),
            }
            if dash_vals:
                item["dash"] = dash_vals
            if sigil_cls:
                item["sigil"] = 1
            items.append(attach_ctx(item))
            return

        elif tag == "path":
            d_str = el.attrib.get("d", "")
            subpaths = _parse_svg_path_subpaths(d_str)
            is_underlay = el.attrib.get("data-graph-role") == "automatic-crossover-underlay"
            marker_end = _parse_marker_kind(el.attrib.get("marker-end", ""))
            sw = _parse_num(el.attrib.get("stroke-width"), 1.35 if sigil_cls else 1.5)
            fill_var = _extract_style_var(style_attr, "fill")
            stroke_var = _extract_style_var(style_attr, "stroke")
            if not stroke_var and el.attrib.get("stroke", "").startswith("var(--"):
                sm = re.search(r"var\(\s*--([a-zA-Z0-9_-]+)\s*\)", el.attrib.get("stroke", ""))
                if sm:
                    stroke_var = sm.group(1)

            for sp_idx, (sp_pts, sp_closed) in enumerate(subpaths):
                if len(sp_pts) < 2:
                    continue
                tpts = [xform_pt(p[0], p[1], ntx, nty, nsx, nsy) for p in sp_pts]
                item = {
                    "t": "path", "pts": tpts, "closed": sp_closed,
                    "cls": cls_primary or sigil_cls,
                    "sw": round(sw, 2),
                }
                if is_underlay:
                    item["underlay"] = 1
                if marker_end and sp_idx == len(subpaths) - 1:
                    item["arrow"] = marker_end
                if dash_vals:
                    item["dash"] = dash_vals
                if sigil_cls:
                    item["sigil"] = 1
                    if is_sigil_fill:
                        item["sfill"] = 1
                if fill_var:
                    item["fillVar"] = fill_var
                if stroke_var:
                    item["strokeVar"] = stroke_var
                if el.attrib.get("fill") == "none":
                    item["nofill"] = 1
                items.append(attach_ctx(item))

                # Register routed edge polyline for live Archify trace pulses & node-path highlighting
                if not is_underlay and not is_legend and edge_from and edge_to and len(tpts) >= 2:
                    edges_out.append({
                        "from": edge_from,
                        "to": edge_to,
                        "label": el.attrib.get("data-edge-label", ""),
                        "cls": cls_primary or "a-default",
                        "pts": tpts,
                    })
            return

        elif tag == "text":
            txt = scrub_text("".join(el.itertext()).strip())
            if txt:
                px, py = xform_pt(_parse_num(el.attrib.get("x")), _parse_num(el.attrib.get("y")), ntx, nty, nsx, nsy)
                fw = el.attrib.get("font-weight", "")
                fs = _parse_num(el.attrib.get("font-size"), 10.0) * min(nsx, nsy)
                item = {
                    "t": "text",
                    "x": px, "y": py,
                    "text": txt,
                    "cls": cls_primary or "t-primary",
                    "fs": round(fs, 2),
                    "anchor": el.attrib.get("text-anchor", "start"),
                    "bold": fw in ("600", "650", "700", "800", "bold"),
                }
                if el.attrib.get("writing-mode") == "vertical-rl":
                    item["vert"] = 1
                if "data-boundary-label" in el.attrib:
                    item["blabel"] = 1
                if ctx_legend_kind:
                    cnt = kind_counts.get(ctx_legend_kind, 0)
                    if cnt > 0:
                        item["lcnt"] = cnt
                items.append(attach_ctx(item))
            return

        next_leg_kind = legend_kind or ctx_legend_kind
        for ch in el:
            walk(ch, ntx, nty, nsx, nsy, node_id, edge_from, edge_to, sigil_cls, is_legend, next_leg_kind)

    walk(root)

    return {
        "schema_version": 3,
        "archify_compiled": True,
        "id": did,
        "diagram_type": diag_type,
        "preset": preset,
        "viewBox": [vw, vh],
        "meta": {
            "title": meta.get("title") or did,
            "subtitle": meta.get("subtitle") or "",
            "views": meta.get("views") or [],
            "repository": meta.get("repository") or {},
        },
        "nodes": list(node_boxes.values()),
        "edges": edges_out,
        "legendCounts": legend_counts,
        "cards": src_spec.get("cards") or [],
        "items": items,
    }


# ---------------------------------------------------------------------------
# Rust Public API + Source Extractor (Replaces HTML rustdoc with 100% Pure Vector)
# ---------------------------------------------------------------------------
PUB_ITEM_RX = re.compile(
    r"^\s*pub\s+(?:const\s+)?(?:async\s+)?(?:extern\s+\"C\"\s+)?(struct|enum|trait|fn|type|const)\s+([a-zA-Z_][a-zA-Z0-9_]*)"
)


def extract_crate_api(crate_name: str, doc_crate: str, stratum: str, guar: str, summary: str) -> dict[str, Any]:
    src_dir = ROOT / "crates" / crate_name / "src"
    excluded_mods = INTERNAL_CRATE_MODULES.get(crate_name, set())
    modules: list[dict[str, Any]] = []
    all_items: list[dict[str, Any]] = []
    sources: list[dict[str, str]] = []
    counts = {"struct": 0, "enum": 0, "trait": 0, "fn": 0, "type": 0, "const": 0}
    total_lines = 0

    for rs in sorted(src_dir.glob("*.rs")):
        if is_excluded_symbol(rs.stem) or rs.stem in excluded_mods:
            continue
        raw_txt = scrub_text(rs.read_text(encoding="utf-8", errors="replace"))
        lines = raw_txt.splitlines()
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

        mod_items: list[dict[str, Any]] = []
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
            if ln.lstrip().startswith("pub ") and not ln.lstrip().startswith("pub(crate)"):
                m = PUB_ITEM_RX.match(ln)
                if m:
                    kind, name = m.group(1), m.group(2)
                    if not is_excluded_symbol(name):
                        sig = stripped.split("{")[0].strip().rstrip(";").strip()
                        if len(sig) > 96:
                            sig = sig[:95] + "…"
                        counts[kind] = counts.get(kind, 0) + 1
                        item = {
                            "kind": kind,
                            "name": name,
                            "module": mod_name,
                            "sig": sig,
                            "doc": pending_doc[:180],
                            "file": rs.name,
                            "line": lineno,
                        }
                        mod_items.append(item)
                        all_items.append(item)
            pending_doc = ""

        modules.append({
            "name": mod_name,
            "file": rs.name,
            "lines": len(lines),
            "doc": mod_doc[:160],
            "item_count": len(mod_items),
        })
        # Cap individual embedded source preview to 420 lines so payloads stay super fast
        sources.append({
            "file": rs.name,
            "code": "\n".join(lines[:420]),
        })

    return {
        "crate_name": crate_name,
        "doc_name": doc_crate,
        "stratum": stratum,
        "guarantees": guar,
        "summary": summary,
        "total_lines": total_lines,
        "counts": counts,
        "item_count": len(all_items),
        "module_count": len(modules),
        "modules": modules,
        "items": all_items,
        "sources": sources,
    }


def extract_lean_corpus() -> list[dict[str, Any]]:
    lean_dir = ROOT / "formal" / "lean" / "SVGUIFormal"
    out = []
    for lf in sorted(lean_dir.glob("*.lean")):
        if is_excluded_symbol(lf.stem):
            continue
        txt = scrub_text(lf.read_text(encoding="utf-8", errors="replace"))
        theorems = re.findall(r"^\s*(?:theorem|lemma)\s+([a-zA-Z0-9_']+)", txt, re.M)
        sorry_cnt = len(re.findall(r"\bsorry\b", re.sub(r"--.*", "", txt)))
        out.append({
            "name": lf.name,
            "rel": f"formal/lean/SVGUIFormal/{lf.name}",
            "lines": len(txt.splitlines()),
            "theorems": len(theorems),
            "sorry": sorry_cnt,
            "source": txt,
        })
    return out


# ---------------------------------------------------------------------------
# Course HTML Parser -> Lossless VuxDocRenderer JSON Blocks + 8 Quiz Items
# ---------------------------------------------------------------------------
class CourseHtmlToBlocks(HTMLParser):
    """Exact Course v3 Borderless Swiss Monograph HTML -> VectorUX block compiler."""

    def __init__(self) -> None:
        super().__init__(convert_charrefs=True)
        self.blocks: list[dict[str, Any]] = []
        self.toc: list[dict[str, Any]] = []
        self.quiz_items: list[dict[str, Any]] = []
        self._depth = 0
        self._skip_until_depth: int | None = None
        self._target_stack: list[tuple[int, list[dict[str, Any]]]] = [(0, self.blocks)]
        self._section_count = 0

        self._in_toc = False
        self._toc_sub = False
        self._toc_href = ""
        self._toc_buf: list[str] = []

        self._cur_tag: str | None = None
        self._cur_id: str | None = None
        self._cur_runs: list[dict[str, Any]] = []
        self._inline_stack: list[tuple[str, str | None]] = []

        self._in_masthead = False
        self._masthead_depth = -1
        self._masthead_split: dict[str, Any] | None = None

        self._split_stack: list[tuple[int, dict[str, Any]]] = []
        self._in_meta_inline = False
        self._meta_depth = -1
        self._in_action_strip = False
        self._action_depth = -1
        self._action_items: list[dict[str, Any]] = []
        self._action_cur: dict[str, Any] | None = None
        self._action_buf: list[str] = []

        self._in_list: str | None = None
        self._list_items: list[list[dict[str, Any]]] = []
        self._in_li = False

        self._in_table = False
        self._table_id = ""
        self._table_headers: list[str] = []
        self._table_rows: list[dict[str, Any]] = []
        self._cur_row: list[list[dict[str, Any]]] = []
        self._in_th = False
        self._in_td = False
        self._th_buf: list[str] = []

        self._in_details = False
        self._det_summary = ""
        self._det_body: list[dict[str, Any]] = []
        self._in_summary = False

        self._in_pre = False
        self._pre_buf: list[str] = []

        self._in_quiz_card = False
        self._quiz_depth = -1
        self._cur_quiz: dict[str, Any] = {}
        self._in_quiz_q = False
        self._quiz_q_buf: list[str] = []
        self._in_quiz_opt = False
        self._cur_opt_why = ""
        self._opt_buf: list[str] = []

        self._in_margin: str | None = None
        self._margin_depth = -1
        self._margin_tag = ""
        self._margin_paras: list[list[dict[str, Any]]] = []
        self._margin_worked: list[list[dict[str, Any]]] = []
        self._in_margin_tag = False
        self._in_worked_row = False

        self._in_swiss = False
        self._swiss_depth = -1
        self._swiss_cols = 3
        self._swiss_cells: list[dict[str, Any]] = []
        self._cur_cell: dict[str, Any] | None = None
        self._cell_depth = -1
        self._cell_field: str | None = None
        self._cell_buf: list[str] = []

        self._in_takeaway = False
        self._takeaway_depth = -1
        self._takeaway_head = ""
        self._in_takeaway_head = False
        self._takeaway_cells: list[dict[str, Any]] = []
        self._in_takeaway_item = False
        self._takeaway_item_depth = -1
        self._takeaway_num = ""
        self._in_takeaway_num = False

    def _emit(self, blk: dict[str, Any]) -> None:
        self._target_stack[-1][1].append(blk)

    def _flush_runs(self) -> list[dict[str, Any]]:
        out = [r for r in self._cur_runs if r.get("v") or r.get("t") == "br"]
        self._cur_runs = []
        if not any((r.get("v") or "").strip() for r in out if r.get("t") != "br"):
            return []
        if out and out[0].get("t") != "br":
            out[0] = dict(out[0], v=out[0].get("v", "").lstrip())
        if out and out[-1].get("t") != "br":
            out[-1] = dict(out[-1], v=out[-1].get("v", "").rstrip())
        return [r for r in out if r.get("v") or r.get("t") == "br"]

    def _add_text(self, txt: str) -> None:
        if not txt:
            return
        cleaned = re.sub(r"\s+", " ", txt)
        if not cleaned:
            return
        t_type = "text"
        href = None
        for st, hr in reversed(self._inline_stack):
            if st == "code":
                t_type = "code"; break
            if st == "a":
                t_type = "link"; href = hr; break
            if st == "strong":
                t_type = "bold"; break
            if st == "em":
                t_type = "italic"; break
            if st == "grad":
                t_type = "grad"; break
            if st == "span-em":
                t_type = "em"; break
        run: dict[str, Any] = {"t": t_type, "v": scrub_text(cleaned)}
        if href:
            run["href"] = href
        self._cur_runs.append(run)

    @staticmethod
    def _normalize_course_href(href: str) -> str:
        if not href:
            return ""
        if href.startswith("#"):
            return f"course/{href}"
        if href.startswith("../"):
            return href[3:]
        return href

    def handle_starttag(self, tag: str, attrs_list: list[tuple[str, str | None]]) -> None:
        void_tags = {"br", "hr", "img", "input", "meta", "link"}
        if tag not in void_tags:
            self._depth += 1
        d = self._depth

        attrs = dict(attrs_list)
        cls = (attrs.get("class") or "").split()
        el_id = attrs.get("id") or ""

        if self._skip_until_depth is not None:
            return

        if self._in_pre:
            return

        # Skip sticky ribbon & roadmap rail (drawn natively in vux-portal.js / VuxDocView)
        if "course-sticky-ribbon" in cls or "roadmap-rail" in cls or "exam-scorebar" in cls:
            self._skip_until_depth = d
            return

        # TOC rail extraction
        if tag == "aside" and "toc-rail" in cls:
            self._in_toc = True
            return
        if self._in_toc:
            if tag == "a":
                self._toc_href = (attrs.get("href") or "").lstrip("#")
                self._toc_sub = "sub" in cls
                self._toc_buf = []
            return

        # Course v3 Zero-Card Academy Masthead (Left hero + Right 264px Telemetry Rail)
        if "course-masthead" in cls:
            split_blk: dict[str, Any] = {
                "type": "editorialSplit", "rightPx": 264, "gap": 28, "left": [], "right": [],
            }
            self._emit(split_blk)
            self._in_masthead = True
            self._masthead_depth = d
            self._masthead_split = split_blk
            self._target_stack.append((d, split_blk["left"]))
            return

        if "telemetry-rail" in cls or "dashboard-card" in cls:
            dash = {"type": "custom", "widgetId": "course:dashboard", "height": 204}
            if self._in_masthead and self._masthead_split is not None:
                self._masthead_split["right"].append(dash)
            else:
                self._emit(dash)
            self._skip_until_depth = d
            return

        # Meta-inline single-line hairline stats strip
        if "meta-inline" in cls:
            self._in_meta_inline = True
            self._meta_depth = d
            self._cur_runs = []
            self._inline_stack.clear()
            return
        if self._in_meta_inline:
            if tag == "strong":
                self._inline_stack.append(("span-em", None))
            elif "meta-sep" in cls:
                self._cur_runs.append({"t": "muted", "v": "  /  "})
                self._skip_until_depth = d
            return

        # Action strip links
        if "action-strip" in cls:
            self._in_action_strip = True
            self._action_depth = d
            self._action_items = []
            return
        if self._in_action_strip:
            if tag == "a":
                self._action_cur = {
                    "label": "",
                    "href": self._normalize_course_href(attrs.get("href") or ""),
                    "secondary": "secondary" in cls,
                }
                self._action_buf = []
            return

        # Editorial 2-column reading split (.editorial-main left + .margin-note / .myth-stack right)
        if "editorial-split" in cls:
            ratio = 0.50 if "wide-right" in cls else 0.568
            split_blk = {"type": "editorialSplit", "ratio": ratio, "gap": 28, "left": [], "right": []}
            self._emit(split_blk)
            self._split_stack.append((d, split_blk))
            return
        if "editorial-main" in cls and self._split_stack:
            self._target_stack.append((d, self._split_stack[-1][1]["left"]))
            return
        if "myth-stack" in cls and self._split_stack:
            self._target_stack.append((d, self._split_stack[-1][1]["right"]))
            return

        # Margin notes & Myth/Reality borderless hairline callouts
        if any(c in cls for c in ("margin-note", "myth-line", "callout-analogy", "callout-worked", "callout-try")):
            if "myth" in cls:
                acc = "rose"
            elif "cyan" in cls or "callout-worked" in cls:
                acc = "cyan"
            elif "amber" in cls or "callout-try" in cls:
                acc = "amber"
            else:
                acc = "emerald"
            if self._split_stack and tag == "aside" and "margin-note" in cls:
                self._target_stack.append((d, self._split_stack[-1][1]["right"]))
            self._in_margin = acc
            self._margin_depth = d
            self._margin_tag = ""
            self._margin_paras = []
            self._margin_worked = []
            self._cur_runs = []
            self._inline_stack.clear()
            return
        if self._in_margin is not None:
            if "callout-tag" in cls:
                self._in_margin_tag = True
                return
            if "worked-row" in cls:
                self._in_worked_row = True
                self._cur_runs = []
                self._inline_stack.clear()
                return
            if tag in ("p", "li"):
                self._cur_runs = []
                self._inline_stack.clear()
                return
            if tag in ("code", "strong", "em", "a"):
                self._inline_stack.append((tag, self._normalize_course_href(attrs.get("href") or "")))
            elif tag == "br":
                self._cur_runs.append({"t": "br"})
            return

        # Swiss multi-column borderless grids (.swiss-grid-2/3/4)
        if any(c in cls for c in ("swiss-grid-2", "swiss-grid-3", "swiss-grid-4")):
            cols = 2 if "swiss-grid-2" in cls else (4 if "swiss-grid-4" in cls else 3)
            self._in_swiss = True
            self._swiss_depth = d
            self._swiss_cols = cols
            self._swiss_cells = []
            return
        if self._in_swiss:
            if "swiss-cell" in cls:
                self._cur_cell = {"kicker": "", "accent": "em", "title": "", "runs": [], "spec": ""}
                self._cell_depth = d
                return
            if self._cur_cell is not None:
                if "swiss-kicker" in cls:
                    self._cell_field = "kicker"
                    self._cur_cell["accent"] = "cyan" if "cyan" in cls else ("amb" if "amb" in cls else "em")
                    self._cell_buf = []
                elif tag == "h4":
                    self._cell_field = "title"
                    self._cell_buf = []
                elif tag == "p":
                    self._cell_field = "p"
                    self._cur_runs = []
                    self._inline_stack.clear()
                elif "swiss-spec" in cls:
                    self._cell_field = "spec"
                    self._cell_buf = []
                elif self._cell_field == "p" and tag in ("code", "strong", "em", "a"):
                    self._inline_stack.append((tag, self._normalize_course_href(attrs.get("href") or "")))
            return

        # Chapter Key Takeaway Strips
        if "takeaway-strip" in cls:
            self._in_takeaway = True
            self._takeaway_depth = d
            self._takeaway_head = ""
            self._takeaway_cells = []
            return
        if self._in_takeaway:
            if "takeaway-head" in cls:
                self._in_takeaway_head = True
            elif "takeaway-item" in cls:
                self._in_takeaway_item = True
                self._takeaway_item_depth = d
                self._takeaway_num = ""
                self._cur_runs = []
                self._inline_stack.clear()
            elif "takeaway-num" in cls:
                self._in_takeaway_num = True
            elif self._in_takeaway_item and tag in ("code", "strong", "em", "a"):
                self._inline_stack.append((tag, self._normalize_course_href(attrs.get("href") or "")))
            return

        # Interactive Lab Workbenches
        if "lab-box" in cls:
            lid = attrs.get("data-lab-id") or "lab1a"
            self._emit({"type": "custom", "id": el_id or f"lab-{lid}", "widgetId": f"course:{lid}", "height": 340})
            self._skip_until_depth = d
            return

        # Quiz cards extraction
        if "quiz-card" in cls:
            self._in_quiz_card = True
            self._quiz_depth = d
            self._cur_quiz = {
                "q": int(attrs.get("data-q") or len(self.quiz_items)),
                "ans": int(attrs.get("data-ans") or 0),
                "question": "",
                "options": [],
            }
            return
        if self._in_quiz_card:
            if "quiz-q" in cls:
                self._in_quiz_q = True
                self._quiz_q_buf = []
            elif "quiz-opt" in cls:
                self._in_quiz_opt = True
                self._cur_opt_why = scrub_text(attrs.get("data-why") or "")
                self._opt_buf = []
            return

        if el_id == "quizList":
            self._emit({"type": "custom", "id": "quizList", "widgetId": "course:quiz", "height": 1400})
            return

        if tag == "section" and el_id:
            self._section_count += 1
            if self._section_count == 1:
                self._emit({"type": "anchor", "id": el_id})
            else:
                self._emit({"type": "divider", "id": el_id})
            return

        if tag == "input" and el_id == "glossarySearch":
            self._emit({
                "type": "input",
                "inputId": "glossarySearch",
                "placeholder": attrs.get("placeholder") or "Filter 18 atomic terms...",
                "width": 480,
            })
            return

        if tag == "details":
            self._in_details = True
            self._det_summary = ""
            self._det_body = []
            self._inline_stack.clear()
            return
        if self._in_details and tag == "summary":
            self._in_summary = True
            return

        if tag == "pre":
            self._in_pre = True
            self._pre_buf = []
            self._inline_stack.clear()
            return

        if tag == "table":
            self._in_table = True
            self._table_id = el_id
            self._table_headers = []
            self._table_rows = []
            self._inline_stack.clear()
            return
        if self._in_table:
            if tag == "tr":
                self._cur_row = []
                self._inline_stack.clear()
            elif tag == "th":
                self._in_th = True
                self._th_buf = []
            elif tag == "td":
                self._in_td = True
                self._cur_runs = []
                self._inline_stack.clear()
            elif tag in ("code", "strong", "em", "a"):
                self._inline_stack.append((tag, self._normalize_course_href(attrs.get("href") or "")))
            return

        if tag in ("ul", "ol"):
            self._in_list = tag
            self._list_items = []
            self._inline_stack.clear()
            return
        if tag == "li":
            self._in_li = True
            self._cur_runs = []
            self._inline_stack.clear()
            return

        if tag in ("h1", "h2", "h3", "h4", "p") and not self._in_details:
            self._cur_tag = tag
            self._cur_id = el_id or None
            self._cur_runs = []
            self._inline_stack.clear()
            return

        if "eyebrow" in cls:
            self._cur_tag = "eyebrow"
            self._cur_id = el_id or None
            self._cur_runs = []
            self._inline_stack.clear()
            return

        if tag == "span" and "accent-grad" in cls:
            self._inline_stack.append(("grad", None))
        elif tag == "span" and self._cur_tag == "eyebrow":
            self._inline_stack.append(("span-em", None))
        elif tag in ("code", "strong", "em", "a"):
            self._inline_stack.append((tag, self._normalize_course_href(attrs.get("href") or "")))
        elif tag == "br":
            if self._in_details:
                self._det_body.append({"t": "br"})
            else:
                self._cur_runs.append({"t": "br"})

    def handle_endtag(self, tag: str) -> None:
        void_tags = {"br", "hr", "img", "input", "meta", "link"}
        d = self._depth
        if tag not in void_tags:
            self._depth = max(0, self._depth - 1)

        if self._skip_until_depth is not None:
            if d == self._skip_until_depth:
                self._skip_until_depth = None
            return

        if self._in_toc:
            if tag == "a" and self._toc_href:
                lbl = re.sub(r"\s+", " ", "".join(self._toc_buf)).strip()
                if lbl:
                    self.toc.append({"id": self._toc_href, "label": lbl, "sub": self._toc_sub})
                self._toc_href = ""
            elif tag == "aside":
                self._in_toc = False
            return

        if self._in_meta_inline:
            if tag == "strong" and self._inline_stack and self._inline_stack[-1][0] == "span-em":
                self._inline_stack.pop()
            elif d == self._meta_depth:
                runs = self._flush_runs()
                if runs:
                    self._emit({"type": "metaInline", "runs": runs})
                self._in_meta_inline = False
                self._meta_depth = -1
            return

        if self._in_action_strip:
            if tag == "a" and self._action_cur is not None:
                self._action_cur["label"] = scrub_text(re.sub(r"\s+", " ", "".join(self._action_buf)).strip())
                if self._action_cur["label"]:
                    self._action_items.append(self._action_cur)
                self._action_cur = None
            elif d == self._action_depth:
                if self._action_items:
                    self._emit({"type": "actions", "items": self._action_items})
                self._in_action_strip = False
                self._action_depth = -1
            return

        if self._in_margin is not None:
            if self._in_margin_tag and tag == "span":
                self._in_margin_tag = False
                return
            if self._in_worked_row and tag == "div":
                runs = self._flush_runs()
                if runs:
                    self._margin_worked.append(runs)
                self._in_worked_row = False
                return
            if tag in ("p", "li") and self._cur_runs:
                runs = self._flush_runs()
                if runs:
                    self._margin_paras.append(runs)
                return
            if tag in ("code", "strong", "em", "a") and self._inline_stack and self._inline_stack[-1][0] == tag:
                self._inline_stack.pop()
                return
            if d == self._margin_depth:
                leftover = self._flush_runs()
                if leftover:
                    self._margin_paras.append(leftover)
                blk: dict[str, Any] = {
                    "type": "marginNote",
                    "borderless": True,
                    "accent": self._in_margin,
                    "tag": scrub_text(re.sub(r"\s+", " ", self._margin_tag).strip()),
                    "paragraphs": self._margin_paras,
                }
                if self._margin_worked:
                    blk["workedRows"] = self._margin_worked
                self._emit(blk)
                self._in_margin = None
                self._margin_depth = -1
                if self._target_stack and self._target_stack[-1][0] == d:
                    self._target_stack.pop()
            return

        if self._in_swiss:
            if self._cur_cell is not None:
                if self._cell_field == "kicker" and tag == "span":
                    self._cur_cell["kicker"] = scrub_text(re.sub(r"\s+", " ", "".join(self._cell_buf)).strip())
                    self._cell_field = None
                elif self._cell_field == "title" and tag == "h4":
                    self._cur_cell["title"] = scrub_text(re.sub(r"\s+", " ", "".join(self._cell_buf)).strip())
                    self._cell_field = None
                elif self._cell_field == "spec" and tag == "div":
                    self._cur_cell["spec"] = scrub_text(re.sub(r"\s+", " ", "".join(self._cell_buf)).strip())
                    self._cell_field = None
                elif self._cell_field == "p" and tag == "p":
                    self._cur_cell["runs"] = self._flush_runs()
                    self._cell_field = None
                elif self._cell_field == "p" and tag in ("code", "strong", "em", "a") and self._inline_stack and self._inline_stack[-1][0] == tag:
                    self._inline_stack.pop()
                elif d == self._cell_depth:
                    self._swiss_cells.append(self._cur_cell)
                    self._cur_cell = None
                    self._cell_depth = -1
            if d == self._swiss_depth:
                if self._swiss_cells:
                    self._emit({"type": "swissGrid", "cols": self._swiss_cols, "cells": self._swiss_cells})
                self._in_swiss = False
                self._swiss_depth = -1
            return

        if self._in_takeaway:
            if self._in_takeaway_head and tag == "div":
                self._in_takeaway_head = False
            elif self._in_takeaway_num and tag == "span":
                self._in_takeaway_num = False
            elif self._in_takeaway_item and tag in ("code", "strong", "em", "a") and self._inline_stack and self._inline_stack[-1][0] == tag:
                self._inline_stack.pop()
            elif self._in_takeaway_item and d == self._takeaway_item_depth:
                self._takeaway_cells.append({
                    "kicker": scrub_text(self._takeaway_num.strip()),
                    "accent": "cyan",
                    "runs": self._flush_runs(),
                })
                self._in_takeaway_item = False
                self._takeaway_item_depth = -1
            elif d == self._takeaway_depth:
                if self._takeaway_head.strip():
                    self._emit({"type": "eyebrow", "left": scrub_text(self._takeaway_head.strip())})
                if self._takeaway_cells:
                    self._emit({"type": "swissGrid", "cols": min(3, len(self._takeaway_cells)), "cells": self._takeaway_cells})
                self._in_takeaway = False
                self._takeaway_depth = -1
            return

        if self._in_quiz_card:
            if tag == "div" and self._in_quiz_q:
                self._cur_quiz["question"] = scrub_text(re.sub(r"\s+", " ", "".join(self._quiz_q_buf)).strip())
                self._in_quiz_q = False
            elif tag == "button" and self._in_quiz_opt:
                self._cur_quiz["options"].append({
                    "text": scrub_text(re.sub(r"\s+", " ", "".join(self._opt_buf)).strip()),
                    "why": self._cur_opt_why,
                })
                self._in_quiz_opt = False
            elif d == self._quiz_depth:
                if len(self._cur_quiz.get("options", [])) >= 3:
                    self.quiz_items.append(self._cur_quiz)
                self._in_quiz_card = False
                self._quiz_depth = -1
            return

        if self._in_pre:
            if tag == "pre":
                self._emit({"type": "code", "code": scrub_text("".join(self._pre_buf).strip()), "copyable": True})
                self._in_pre = False
            return

        if self._in_details:
            if tag == "summary":
                self._in_summary = False
            elif tag == "details":
                self._det_body.extend(self._flush_runs())
                self._emit({
                    "type": "details",
                    "detailsId": slugify(self._det_summary)[:40],
                    "summary": scrub_text(self._det_summary.strip()),
                    "runs": self._det_body or [{"t": "text", "v": ""}],
                })
                self._in_details = False
            elif tag in ("code", "strong", "em", "a") and self._inline_stack and self._inline_stack[-1][0] == tag:
                self._inline_stack.pop()
            return

        if self._in_table:
            if tag == "th":
                self._table_headers.append(re.sub(r"\s+", " ", "".join(self._th_buf)).strip())
                self._in_th = False
            elif tag == "td":
                self._cur_row.append(self._flush_runs())
                self._in_td = False
            elif tag == "tr":
                if self._cur_row:
                    self._table_rows.append({"cells": self._cur_row})
                    self._cur_row = []
            elif tag == "table":
                blk = {
                    "type": "table",
                    "headers": self._table_headers,
                    "rows": self._table_rows,
                    "maxRows": 40,
                }
                if self._table_id == "glossaryTable":
                    blk["filterInputId"] = "glossarySearch"
                    blk["colWeights"] = [0.20, 0.36, 0.36, 0.08]
                self._emit(blk)
                self._in_table = False
            elif tag in ("code", "strong", "em", "a") and self._inline_stack and self._inline_stack[-1][0] == tag:
                self._inline_stack.pop()
            return

        if self._in_list:
            if tag == "li":
                runs = self._flush_runs()
                if runs:
                    self._list_items.append(runs)
                self._in_li = False
            elif tag in ("ul", "ol"):
                if self._list_items:
                    self._emit({"type": "list", "ordered": tag == "ol", "items": self._list_items})
                self._in_list = None
            elif tag in ("code", "strong", "em", "a") and self._inline_stack and self._inline_stack[-1][0] == tag:
                self._inline_stack.pop()
            return

        if self._cur_tag and (tag == self._cur_tag or (self._cur_tag == "eyebrow" and tag == "div")):
            runs = self._flush_runs()
            if runs:
                blk = {"type": self._cur_tag, "runs": runs}
                if self._cur_tag == "h1":
                    blk["size"] = 44
                    blk["vwFactor"] = 0.033
                elif self._cur_tag == "h2":
                    blk["size"] = 28
                if self._cur_id:
                    blk["id"] = self._cur_id
                self._emit(blk)
            self._cur_tag = None
            self._cur_id = None
            return

        if tag in ("code", "strong", "em", "a", "span") and self._inline_stack:
            if tag == "span" and self._inline_stack[-1][0] in ("grad", "span-em"):
                self._inline_stack.pop()
            elif tag == self._inline_stack[-1][0]:
                self._inline_stack.pop()

        # Close container target scopes
        if self._target_stack and len(self._target_stack) > 1 and self._target_stack[-1][0] == d:
            self._target_stack.pop()
        if self._in_masthead and d == self._masthead_depth:
            self._in_masthead = False
            self._masthead_depth = -1
            self._masthead_split = None
        if self._split_stack and self._split_stack[-1][0] == d:
            self._split_stack.pop()

    def handle_data(self, data: str) -> None:
        if self._skip_until_depth is not None:
            return
        if self._in_toc:
            if self._toc_href:
                self._toc_buf.append(data)
            return
        if self._in_meta_inline:
            self._add_text(data)
            return
        if self._in_action_strip:
            if self._action_cur is not None:
                self._action_buf.append(data)
            return
        if self._in_margin is not None:
            if self._in_margin_tag:
                self._margin_tag += data
            else:
                self._add_text(data)
            return
        if self._in_swiss:
            if self._cell_field in ("kicker", "title", "spec"):
                self._cell_buf.append(data)
            elif self._cell_field == "p":
                self._add_text(data)
            return
        if self._in_takeaway:
            if self._in_takeaway_head:
                self._takeaway_head += data
            elif self._in_takeaway_num:
                self._takeaway_num += data
            elif self._in_takeaway_item:
                self._add_text(data)
            return
        if self._in_quiz_card:
            if self._in_quiz_q:
                self._quiz_q_buf.append(data)
            elif self._in_quiz_opt:
                self._opt_buf.append(data)
            return
        if self._in_pre:
            self._pre_buf.append(data)
            return
        if self._in_details:
            if self._in_summary:
                self._det_summary += data
            else:
                self._add_text(data)
            return
        if self._in_table:
            if self._in_th:
                self._th_buf.append(data)
            elif self._in_td:
                self._add_text(data)
            return
        if self._in_li or self._cur_tag:
            self._add_text(data)


# ---------------------------------------------------------------------------
# Whitepaper Markdown -> VuxDocRenderer Blocks Compiler
# ---------------------------------------------------------------------------
def compile_whitepaper_blocks(md_text: str, ledger: dict[str, Any], lean_files: list[dict[str, Any]]) -> dict[str, Any]:
    lines = scrub_text(md_text).splitlines()
    blocks: list[dict[str, Any]] = []
    toc: list[dict[str, Any]] = []
    seen_ids: dict[str, int] = {}

    pdf_mb = (ROOT / "docs" / "whitepaper" / "vectorux_whitepaper.pdf").stat().st_size / (1024 * 1024)
    blocks.append({"type": "eyebrow", "left": "VERIFIED PUBLICATION READER", "right": "ANALYTICAL GPU MATH + IEEEtran PDF + LEAN 4 + SHA-256 LEDGER"})
    blocks.append({
        "type": "actions",
        "items": [
            {"label": f"Download IEEEtran PDF ({pdf_mb:.2f} MiB)", "href": "whitepaper/vectorux_whitepaper.pdf"},
            {"label": "Raw Markdown", "href": "whitepaper/VECTORUX_WHITEPAPER.md", "secondary": True},
            {"label": "Proof Manifest JSON", "href": "proofs/ledger_manifest.json", "secondary": True},
        ],
    })
    blocks.append({"type": "divider"})

    i, n = 0, len(lines)
    while i < n:
        s = lines[i].strip()
        if not s:
            i += 1
            continue
        if s.startswith("```"):
            buf = []
            i += 1
            while i < n and not lines[i].strip().startswith("```"):
                buf.append(lines[i]); i += 1
            i += 1
            blocks.append({"type": "code", "code": "\n".join(buf), "copyable": True})
            continue
        if s.startswith("$$"):
            if s.endswith("$$") and len(s) > 4:
                blocks.append({"type": "mathBlock", "latex": s[2:-2].strip()})
                i += 1
                continue
            buf = [s[2:]]
            i += 1
            while i < n:
                if lines[i].strip().endswith("$$"):
                    buf.append(lines[i].strip()[:-2]); i += 1; break
                buf.append(lines[i]); i += 1
            blocks.append({"type": "mathBlock", "latex": " ".join(x.strip() for x in buf).strip()})
            continue
        if re.match(r"^-{3,}$", s):
            blocks.append({"type": "divider"}); i += 1; continue
        hm = re.match(r"^(#{1,4})\s+(.*)$", s)
        if hm:
            lvl = len(hm.group(1))
            raw_title = hm.group(2).strip()
            clean = re.sub(r"\\(?:mathcal|mathbf|mathrm|text|operatorname)\{([^}]*)\}", r"\1", raw_title)
            clean = re.sub(r"[`*$\\{}]", "", clean.replace(r"\to", "→"))
            base = slugify(clean)[:54]
            cnt = seen_ids.get(base, 0); seen_ids[base] = cnt + 1
            hid = base if cnt == 0 else f"{base}-{cnt}"
            if lvl in (2, 3):
                toc.append({"id": hid, "label": clean, "sub": lvl == 3})
            blocks.append({"type": f"h{lvl}", "id": hid, "runs": md_to_runs(raw_title)})
            i += 1
            continue
        im = re.match(r"^!\[([^\]]*)\]\(([^)]+)\)$", s)
        if im:
            alt, src = im.group(1), im.group(2)
            stem = Path(src).stem
            blocks.append({
                "type": "svgFigure",
                "svgUrl": f"assets/svg_figures/{stem}.json",
                "caption": alt,
                "height": 360,
            })
            i += 1
            continue
        if "|" in s and i + 1 < n and re.match(r"^\|?[\s:-]+\|[\s|:-]+$", lines[i + 1].strip()):
            headers = [c.strip() for c in s.strip("|").split("|")]
            i += 2
            rows = []
            while i < n and "|" in lines[i] and lines[i].strip():
                cells = [md_to_runs(c.strip()) for c in lines[i].strip().strip("|").split("|")]
                rows.append({"cells": cells})
                i += 1
            blocks.append({"type": "table", "headers": headers, "rows": rows, "maxRows": 50})
            continue
        if s.startswith(">"):
            bq = []
            while i < n and lines[i].strip().startswith(">"):
                bq.append(lines[i].strip()[1:].strip()); i += 1
            blocks.append({"type": "blockquote", "runs": md_to_runs(" ".join(bq))})
            continue
        if re.match(r"^[-*]\s+", s):
            items = []
            while i < n and re.match(r"^[-*]\s+", lines[i].strip()):
                items.append(md_to_runs(re.sub(r"^[-*]\s+", "", lines[i].strip()))); i += 1
            blocks.append({"type": "list", "ordered": False, "items": items})
            continue
        if re.match(r"^\d+\.\s+", s):
            items = []
            while i < n and re.match(r"^\d+\.\s+", lines[i].strip()):
                items.append(md_to_runs(re.sub(r"^\d+\.\s+", "", lines[i].strip()))); i += 1
            blocks.append({"type": "list", "ordered": True, "items": items})
            continue
        p_lines = [s]; i += 1
        while (
            i < n and lines[i].strip()
            and not lines[i].strip().startswith(("#", "```", "$$", ">", "- ", "* ", "|", "!["))
            and not re.match(r"^\d+\.\s+", lines[i].strip())
            and not re.match(r"^-{3,}$", lines[i].strip())
        ):
            p_lines.append(lines[i].strip()); i += 1
        blocks.append({"type": "p", "runs": md_to_runs(" ".join(p_lines))})

    # Publication SVG Figures Gallery
    blocks.append({"type": "divider", "id": "publication-figures"})
    blocks.append({"type": "eyebrow", "left": "VECTOR PUBLICATION PLATES", "right": "PURE-WEBGL2 ANALYTICAL FIGURES"})
    blocks.append({"type": "h2", "text": "Empirical Benchmark Figures (Fig. 1–5)"})
    fig_defs = [
        ("fig1_compression_comparison", "Figure 1 — VUXB v1.0 0-ULP Lossless Compression vs. JSON, CBOR & C zlib"),
        ("fig2_rate_distortion_curves", "Figure 2 — Closed-Loop BFOS Rate-Distortion Pareto Frontier Across Corpora"),
        ("fig3_zoom_ram_scaling", "Figure 3 — Analytical Zoom RAM Scaling (0 B Growth vs. 962.67× Mesh Explosion)"),
        ("fig4_armv6m_flash_footprint", "Figure 4 — Bare-Metal ARMv6-M (thumbv6m) Flash & SRAM Footprint Audit"),
        ("fig5_gaussian_splat_benchmarks", "Figure 5 — Clean-Room Gaussian Splat Compression, 2DGS Image Fit PSNR, and wgpu 30 Parity"),
    ]
    for stem, cap in fig_defs:
        blocks.append({"type": "svgFigure", "svgUrl": f"assets/svg_figures/{stem}.json", "caption": cap, "height": 520})

    # Lean 4 Interactive Corpus
    total_thms = sum(lf["theorems"] for lf in lean_files)
    total_sorry = sum(lf["sorry"] for lf in lean_files)
    blocks.append({"type": "divider", "id": "lean4-corpus"})
    blocks.append({"type": "eyebrow", "left": "MACHINE-CHECKED PROOFS", "right": f"{len(lean_files)} LEAN 4 MODULES · {total_thms} THEOREMS · {total_sorry} SORRY"})
    blocks.append({"type": "h2", "text": "Lean 4 Formal Verification Corpus (formal/lean/SVGUIFormal/)"})
    blocks.append({"type": "custom", "widgetId": "whitepaper:lean4-viewer", "height": 420})

    # Sealed SHA-256 Proof Ledger
    root_sha = ledger["deterministic_ledger_root_sha256"]
    blocks.append({"type": "divider", "id": "sealed-ledger"})
    blocks.append({"type": "eyebrow", "left": "CRYPTOGRAPHIC EVIDENCE CHAIN", "right": f"{len(ledger.get('files', []))} SEALED ARTIFACTS"})
    blocks.append({"type": "h2", "text": "Deterministic SHA-256 Proof Ledger"})
    blocks.append({"type": "p", "runs": [{"t": "mono", "v": f"Root Digest: {root_sha}"}]})
    blocks.append({"type": "input", "inputId": "ledgerFilter", "placeholder": f"Filter {len(ledger.get('files', []))} sealed proof files...", "width": 460})
    blocks.append({
        "type": "table",
        "filterInputId": "ledgerFilter",
        "headers": ["Artifact Path", "Size", "SHA-256 Digest"],
        "colWeights": [0.46, 0.14, 0.40],
        "maxRows": 60,
        "rows": [
            {"cells": [[{"t": "cyan", "v": f["path"]}], [{"t": "mono", "v": f"{f['bytes']:,} B"}], [{"t": "muted", "v": f["sha256"][:32] + "…"}]]}
            for f in ledger.get("files", [])
        ],
    })

    toc.extend([
        {"id": "publication-figures", "label": "Publication SVG Figures", "sub": False},
        {"id": "lean4-corpus", "label": "Lean 4 Formal Corpus", "sub": False},
        {"id": "sealed-ledger", "label": "Sealed SHA-256 Ledger", "sub": False},
    ])
    return {"tocTitle": "ON THIS PAGE — WHITEPAPER", "toc": toc, "blocks": blocks, "leanModules": lean_files}


# ---------------------------------------------------------------------------
# Portal Page Payload Builders (Home, Guide, Examples, Architecture, Reference, Atari, Flipper)
# ---------------------------------------------------------------------------
def build_home_payload(crate_apis: list[dict[str, Any]]) -> dict[str, Any]:
    crate_rows = [
        {
            "cells": [
                [{"t": "link", "v": api["crate_name"], "href": f"api/{api['doc_name']}/index.html"}],
                [{"t": "mono", "v": f"{api['module_count']} mods / {api['item_count']} pub"}],
                [{"t": "text", "v": api["summary"]}],
                [{"t": "link", "v": "API →", "href": f"api/{api['doc_name']}/index.html"}],
            ]
        }
        for api in crate_apis
    ]
    blocks = [
        # WORLD 01 — Analytical Equation Hero + Full-Width Zoom Control + 4-Col Metrics
        {
            "type": "worldSection",
            "id": "w1-hero",
            "top": [
                {"type": "eyebrow", "left": "THE VECTOR LAW", "right": f"ANYWHERE RUNTIME {RELEASE_TAG}", "versionEyebrow": True},
                {"type": "h1", "hero": True, "runs": [{"t": "bold", "v": "One Mathematical Graph."}, {"t": "br"}, {"t": "grad", "v": "Every Display on Earth."}]},
                {"type": "p", "size": 15.2, "runs": md_to_runs(
                    "**For everyone:** normal apps freeze text and buttons into flat pixel grids that blur when zoomed and break across devices. "
                    "**VectorUX** keeps every glyph, layout, and 3D surface as live math — running the same zero-dependency core from a "
                    "**1985 8 MHz Atari 520STfm** and a pocket **Flipper Zero** to **WebGL2**, bare-metal **Linux**, and **Unreal Engine 5.8**."
                )},
                {
                    "type": "actions",
                    "items": [
                        {"label": "Start Interactive Training Course →", "href": "course/"},
                        {"label": "Photorealistic 3DGS Lens →", "href": "lumina/"},
                        {"label": "Explore 4-Layer Splat Observatory →", "href": "splats/"},
                        {"label": "Boot Live Atari 520STfm →", "href": "atari/"},
                        {"label": "Launch Flipper Zero Emulator →", "href": "flipper/"},
                        {"label": "Why BSP?", "href": "guide/#why-bsp", "secondary": True},
                        {"label": "Progressive Guide", "href": "guide/", "secondary": True},
                    ],
                },
            ],
            "bottomTransparent": True,
            "bottom": [
                {"type": "custom", "widgetId": "home:world1-controls", "height": 42},
                {
                    "type": "metrics",
                    "items": [
                        {"parts": [{"v": "0"}, {"v": "deps", "c": "cyan", "sm": True}, {"v": "/"}, {"v": "0"}, {"v": "unsafe", "c": "cyan", "sm": True}], "label": "Pure Rust 2024 Core"},
                        {"parts": [{"v": "0"}, {"v": "Bytes", "c": "cyan", "sm": True}], "label": "Z-Buffer Across 7 Backends"},
                        {"parts": [{"v": "25,891"}, {"v": "B", "c": "cyan", "sm": True}], "label": "ARMv6-M Flash (0 FPU)"},
                        {"parts": [{"v": "199"}, {"v": "Specs", "c": "cyan", "sm": True}], "label": "Zero-Raster HTML/SVG/MathML"},
                    ],
                },
            ],
        },
        # WORLD 02 — Holographic 3D Display Ring (Right Stage) + Opaque Bottom Hardware Telemetry Deck
        {
            "type": "worldSection",
            "id": "w2-hardware",
            "top": [
                {"type": "eyebrow", "left": "WORLD 02", "right": "HOLOGRAPHIC 3D DISPLAY RING · 2DGS PLATES"},
                {"type": "h2", "text": "Verified Live Across 7 Runtime Targets"},
                {"type": "p", "size": 14.8, "runs": md_to_runs("Click any floating 3D hardware monolith on the right — or step around the carousel below — to inspect real verified captures rendered natively as VUXP 2D Gaussian Splats (`0` HTML `<img>` tags). Toggle **Vectors** in the top bar and slide `0%..100%` to reveal every Bézier curve, SDF wireframe, and Gaussian ellipsoid underneath.")},
                {
                    "type": "actions",
                    "items": [
                        {"label": f"Inspect All {len(SCREENSHOT_MANIFEST)} Captures →", "href": "examples/"},
                        {"label": "Boot Live Atari 520STfm", "href": "atari/", "secondary": True},
                        {"label": "Launch Flipper Zero", "href": "flipper/", "secondary": True},
                    ],
                },
            ],
            "bottom": [
                {"type": "custom", "widgetId": "home:world2-hw", "height": 184},
            ],
        },
        # WORLD 03 — 11-Crate 3D Constellation (Right Stage) + Opaque Bottom Public Crate Ledger
        {
            "type": "worldSection",
            "id": "w3-crates",
            "top": [
                {"type": "eyebrow", "left": "WORLD 03", "right": "PURE-VECTOR API & 3D CONSTELLATION"},
                {"type": "h2", "text": f"{len(crate_apis)} Public Zero-Unsafe Rust Crates in 3D Space"},
                {"type": "p", "size": 14.8, "runs": md_to_runs("Click any polyhedron in the 3D orbital constellation on the right or filter the live crate ledger below to illuminate dependency paths and jump directly into full pure-VectorUX Rust API documentation and source code.")},
                {
                    "type": "actions",
                    "items": [
                        {"label": "Open Full API Portal (/api/) →", "href": "api/"},
                        {"label": "Complete Crate Reference", "href": "reference/", "secondary": True},
                    ],
                },
            ],
            "bottom": [
                {"type": "custom", "widgetId": "home:world3-crates", "height": 108},
                {"type": "input", "inputId": "crateSearch", "placeholder": f"Filter {len(crate_apis)} public crates (math, font, bsp, semantic, web, viz3d, present3d)...", "width": 560},
                {"type": "table", "filterInputId": "crateSearch", "headers": ["Crate", "Surface", "Responsibility", "API"], "colWeights": [0.16, 0.17, 0.57, 0.10], "rows": crate_rows},
            ],
        },
        # WORLD 04 — Archify 5-Mode Blueprints & Developer Quickstart
        {
            "type": "worldSection",
            "id": "w4-architecture",
            "top": [
                {"type": "eyebrow", "left": "WORLD 04", "right": "ARCHIFY 5-MODE INTERACTIVE BLUEPRINTS"},
                {"type": "h2", "text": "Interactive Repo-Grounded Architecture"},
                {"type": "p", "size": 14.8, "runs": md_to_runs(f"All five Archify showcase blueprints render natively in pure WebGL2 with live pan/zoom, guided layer filters, dark/paper mode toggle, and repo-pinned source citations across all {len(crate_apis)} workspace crates.")},
                {
                    "type": "actions",
                    "items": [
                        {"label": "Explore Full Blueprint Suite →", "href": "architecture/"},
                        {"label": "Open Live VUX-DSL IDE", "href": "ide/", "secondary": True},
                    ],
                },
            ],
            "bottom": [
                {"type": "custom", "widgetId": "home:archify-tabs", "height": 560},
                {
                    "type": "custom",
                    "widgetId": "home:code-tabs",
                    "height": 204,
                    "snippets": [
                        {"label": "vux CLI & Multi-Domain Demos", "code": "# Run 649/649 release tests & launch VUX-SPEC-11..14 apps\ncargo test --workspace --release\ncargo run --release -p vux-runtime --example live_dashboard_1000 -- --bench-frames 60\ncargo run --release -p vux-cli -- demo web\ncargo run --release -p vux-cli -- demo viz3d --mode telemetry\ncargo run --release -p vux-cli -- demo present3d --mode overview"},
                        {"label": "VUX-DSL Program", "code": "tokens atelier {\n  bg: oklch(0.14, 0.02, 255, 1.0)\n  accent: oklch(0.72, 0.16, 220, 1.0)\n}\nscreen telemetry_panel {\n  panel width: 640 height: 360 depth: 12.0 {\n    heading \"ANYWHERE RUNTIME TELEMETRY\"\n    metric label: \"Z-Buffer\" value: \"0 B\"\n  }\n}"},
                        {"label": "ARMv6-M Bare-Metal", "code": "// #![no_std] Q16.16 Flipper Zero / Cortex-M0+ (25,895 B Flash, 1,040 B SRAM)\nuse vux_math::q16::Q16;\nuse vux_render::mono_1bit::Mono1BitFb;\nlet mut fb = Mono1BitFb::<128, 64>::new(); // 1,024 B exact VRAM, 0 B Z-Buf"},
                        {"label": "Two-Tier BSP (vux-bsp)", "code": "use vux_bsp::{DataBspConfig, DecodeBudget, RenderBsp3D, VuxbView, encode_vuxb};\nlet vuxb = encode_vuxb(&records, count, dims, &DataBspConfig::default(), &mut diags)?;\nlet view = VuxbView::parse(&vuxb)?;\nlet (hits, matched, stats) = view.query_range(&min_b, &max_b, &DecodeBudget::default())?;"},
                    ],
                },
            ],
        },
        # WORLD 05 — Why BSP? Two-Tier Architectural Breakthrough
        {
            "type": "worldSection",
            "id": "w5-benchmarks",
            "top": [
                {"type": "eyebrow", "left": "WORLD 05", "right": "WHY BSP? THE TWO-TIER ARCHITECTURAL BREAKTHROUGH"},
                {"type": "h2", "text": "Why Binary Space Partitioning — And Why It Is Innovative"},
                {"type": "p", "size": 14.8, "runs": md_to_runs("VectorUX unifies 0-byte Z-buffer visibility, compressed `O(h)` spatial queries without decompression, and smooth 60 FPS dynamic UI slabs inside one deterministic `#![no_std]` Rust kernel.")},
                {
                    "type": "actions",
                    "items": [
                        {"label": "Read Deep-Dive: Why BSP? →", "href": "guide/#why-bsp"},
                        {"label": "Interactive BSP Masterclass →", "href": "course/#ch-bsp"},
                        {"label": "Open Scientific Whitepaper", "href": "whitepaper/", "secondary": True},
                    ],
                },
            ],
            "bottom": [
                {
                    "type": "swissGrid",
                    "cols": 3,
                    "cells": [
                        {"kicker": "01 // 0-BYTE Z-BUFFER", "title": "Exact 3D Anywhere", "accent": "cyan", "runs": md_to_runs("Eliminates 8.3 MB 1080p Z-buffers; emits exact painter's order in `<= 512 B` stack SRAM with **0 inversions** from Atari ST to WebGL2.")},
                        {"kicker": "02 // ZERO-UNZIP VUXB", "title": "Compress + Query", "accent": "em", "runs": md_to_runs("Beats JSON by **3.4–6.1×** and C `zlib` by **1.15–1.72×**, answering range queries in **47–168 μs** touching **0.83–2.65%** of bytes.")},
                        {"kicker": "03 // DECOUPLED DYNAMIC", "title": "60 FPS + Stiefel", "accent": "amb", "runs": md_to_runs("Decouples Tier-1 (`T_N`) from Tier-2 (`T_3D`) via Stiefel Padé(13) (**0 inversions**) + **0.010 ms** dynamic slabs (**161× faster**).")},
                    ],
                },
            ],
        },
        # WORLD 06 — Interactive Training Course · All Ages
        {
            "type": "worldSection",
            "id": "w6-getstarted",
            "top": [
                {"type": "eyebrow", "left": "WORLD 06", "right": "INTERACTIVE TRAINING COURSE · ALL AGES"},
                {"type": "h2", "runs": [{"t": "bold", "v": "Learn VectorUX — "}, {"t": "grad", "v": "From First Principles"}]},
                {"type": "p", "size": 14.8, "runs": md_to_runs("Crafted for both curious 10-year-olds and veteran graphics engineers: **5 deep chapters**, **10 interactive 60 FPS animated labs (11 modes)**, an **18-term searchable atomic glossary**, and an **8-scenario mastery exam**.")},
                {"type": "actions", "items": [{"label": "Launch Module 1 Training Academy →", "href": "course/", "active": True}, {"label": "Open VUX-DSL IDE", "href": "ide/", "secondary": True}]},
            ],
            "bottom": [
                {
                    "type": "table",
                    "headers": ["Lesson", "Topic", "Interactive Animated Labs", "Open"],
                    "colWeights": [0.10, 0.34, 0.44, 0.12],
                    "rows": [
                        {"cells": [[{"t": "cyan", "v": "1.1"}], md_to_runs("**What Are Vectors?** Coordinates, Curves & SDFs"), md_to_runs("1000× Magnifier + Draggable Bézier & SDF Sonar"), [{"t": "link", "v": "Open →", "href": "course/#ch-vectors"}]]},
                        {"cells": [[{"t": "cyan", "v": "1.2"}], md_to_runs("**How Displays Work** (130-Year History)"), md_to_runs("6-Era Time Machine (CRT, Plotter, Atari, E-Ink, Flipper Bayer, OLED)"), [{"t": "link", "v": "Open →", "href": "course/#ch-displays"}]]},
                        {"cells": [[{"t": "cyan", "v": "1.3"}], md_to_runs("**The VectorUX Law** (Axioms A1–A4)"), md_to_runs("On-Paper 164 B Blueprint + 8-Device Axiom Stress-Tester"), [{"t": "link", "v": "Open →", "href": "course/#ch-law"}]]},
                        {"cells": [[{"t": "cyan", "v": "1.4"}], md_to_runs("**Deep Dive: BSP** (Painter → Doom → Two-Tier)"), md_to_runs("Live BSP Pinwheel + Doom solidsegs + VUXB Skip-Jump + Glass Slab + Thm 4.1"), [{"t": "link", "v": "Open →", "href": "course/#ch-bsp"}]]},
                        {"cells": [[{"t": "cyan", "v": "1.5"}], md_to_runs("**Gaussian Splats** (Bell Curves & Codecs)"), md_to_runs("Single-Splat Bell Curve & 1-Bit Bayer + 3D Orbiting Splat Sculptor"), [{"t": "link", "v": "Open →", "href": "course/#ch-splats"}]]},
                    ],
                },
            ],
        },
    ]
    return {"fullWidth": False, "transparent": True, "homeStage": True, "blocks": blocks}


def build_guide_payload(whatwg: dict[str, Any]) -> dict[str, Any]:
    elements = whatwg.get("elements", [])
    input_types = whatwg.get("input_types", [])
    toc = [
        {"id": "everyone", "label": "1. For Everyone", "sub": False},
        {"id": "vector-law", "label": "The Vector Law Axiom", "sub": True},
        {"id": "why-bsp", "label": "2. Why BSP? (Innovation)", "sub": False},
        {"id": "bsp-no-zbuf", "label": "Why Not a Z-Buffer?", "sub": True},
        {"id": "bsp-unified", "label": "Compress + Query + 3D", "sub": True},
        {"id": "bsp-two-tier", "label": "Two-Tier (Theorem 4.1)", "sub": True},
        {"id": "bsp-dynamic", "label": "60 FPS Dynamic Slabs", "sub": True},
        {"id": "designers", "label": "3. For Designers & UX", "sub": False},
        {"id": "display-classes", "label": "5 Display Classes", "sub": True},
        {"id": "developers", "label": "4. For Developers", "sub": False},
        {"id": "multidomain", "label": "Multi-Domain (SPEC-11)", "sub": True},
        {"id": "platform-plan", "label": "Local + SaaS Platform (SPEC-12)", "sub": True},
        {"id": "html199", "label": "199-Spec HTML Matrix", "sub": True},
        {"id": "embedded", "label": "5. Embedded & Retro", "sub": False},
        {"id": "atari-case", "label": "Atari 520STfm Study", "sub": True},
    ]
    blocks: list[dict[str, Any]] = [
        {"type": "eyebrow", "id": "everyone", "left": "PROGRESSIVE DOCUMENTATION", "right": "START HERE FOR ALL AUDIENCES"},
        {"type": "h1", "runs": [{"t": "bold", "v": "VectorUX: A Vectorized Framework for "}, {"t": "grad", "v": "Anywhere Runtime"}]},
        {"type": "p", "runs": md_to_runs("Most user interfaces are drawn like photographs: text is stamped into small image tiles, icons are fixed pixel grids, and 3D views require a heavy gaming GPU and megabytes of depth-buffer memory. When you zoom in, move to an e-ink reader, boot a minimalist Linux console, or target a 1980s or pocket microcontroller, those pixel stacks collapse.")},
        {"type": "p", "runs": md_to_runs("**VectorUX takes the opposite approach.** Every letter, button, scrollbar, chart, and 3D surface stays as pure mathematical equations (curves, planes, and Signed Distance Fields) all the way to the physical display. Because the scene is compact mathematics rather than pre-baked pixels, one single UI definition renders crisply from **1× to 1000× zoom with 0 bytes of extra RAM** — on a 1985 8 MHz Atari 520STfm, a Flipper Zero pocket device, a browser WebGL2 canvas, a bare-metal Linux framebuffer, or Unreal Engine 5.8.")},
        {"type": "blockquote", "id": "vector-law", "runs": md_to_runs("**The Vector Law:** \"If a device has a display satisfying minimal separability, contrast, temporal realizability, and deterministic addressability axioms, it can render any finite VectorUX Equation Graph with deterministically bounded geometric error and zero raster assets.\"")},
        {"type": "actions", "items": [
            {"label": "Boot Live Atari 520STfm →", "href": "atari/"},
            {"label": "Launch Live Flipper Zero →", "href": "flipper/"},
            {"label": f"Inspect {len(SCREENSHOT_MANIFEST)} Hardware & Domain Captures", "href": "examples/", "secondary": True},
        ]},
        {"type": "divider", "id": "why-bsp"},
        {"type": "eyebrow", "left": "ARCHITECTURAL BREAKTHROUGH", "right": "WHY BINARY SPACE PARTITIONING (BSP)?"},
        {"type": "h2", "text": "Why VectorUX Uses BSP — And What Makes It Innovative"},
        {"type": "p", "runs": md_to_runs("When most engineers hear *Binary Space Partitioning (BSP)*, they picture 1990s 3D video game maps that took twenty minutes to compile and could never move. So why would a modern Rust framework choose BSP as its foundational geometry and data structure?")},
        {"type": "p", "runs": md_to_runs("**Because VectorUX solves three hard problems at once that conventional stacks break apart:** (1) exact 3D & layered UI visibility on devices with **0 bytes of Z-buffer**, (2) **zero-decompression spatial queries** directly inside a compressed high-dimensional file (`VUXB`), and (3) smooth invertible **N-D → 3D** exploration at 60 FPS.")},
        {"type": "h3", "id": "bsp-no-zbuf", "text": "2.1 Why Not Just Use a Hardware Z-Buffer?"},
        {"type": "p", "runs": md_to_runs("A 1080p 32-bit Z-buffer burns **8.3 MB of VRAM**, suffers from Z-fighting on thin UI cards, breaks semi-transparent modals, and cannot exist on an 8 MHz Atari 520STfm, a 1,024 B Flipper Zero LCD, a pen plotter, or a Braille terminal. Tier-2 `RenderBsp3D` / `RenderBspSliceQ30` walks an explicit `<= 512 B` SRAM stack emitting exact back-to-front or front-to-back order with **0 occlusion inversions**.")},
        {"type": "h3", "id": "bsp-unified", "text": "2.2 One Tree Unifies Compression, Spatial Indexing & 3D Visualization"},
        {"type": "p", "runs": md_to_runs("Tier-1 `VUXB v1.0` prunes `AxisAligned`, `SparseKAxis`, and `ObliquePca` hyperplanes via exact `O(|T_0|)` **BFOS Dynamic Programming**. Lossless `0-ULP` `VUXB` is **3.4–6.1× smaller than JSON** and beats host C `zlib` by **1.15–1.72×**, while `right_skip_bytes` answers point queries in **1.1–2.6 μs** and range queries in **47–168 μs** touching just **0.83%–2.65%** of bytes.")},
        {"type": "h3", "id": "bsp-two-tier", "text": "2.3 Decoupling Tier 1 from Tier 2 (Theorem 4.1)"},
        {"type": "p", "runs": md_to_runs("Projecting an N-D Data-BSP directly to 3D produces **1,616 occlusion inversions** whenever `n_perp != 0`. Decoupling Tier-1 (`T_N`) from Tier-2 (`T_3D`) across an `O(N)` **Stiefel Padé(13)** geodesic (`||Y^T Y - I|| = 0.0`) guarantees **0 inversions** across all 36 orbital poses.")},
        {"type": "h3", "id": "bsp-dynamic", "text": "2.4 Real-Time 60/120 FPS Dynamic Slabs"},
        {"type": "p", "runs": md_to_runs("VectorUX separates a static 2,000-primitive UI backdrop (`2.454 ms` build) from moving `DynamicSlab` modals & tooltips updating in **0.010 ms** (**161.5× faster** than rebuild) with **0.0025 ms** traversal.")},
        {"type": "code", "copyable": True, "code": "use vux_bsp::{DataBspConfig, DecodeBudget, RenderBsp3D, VuxbView, encode_vuxb};\nlet mut diags = Vec::new();\nlet vuxb = encode_vuxb(&records, count, dims, &DataBspConfig::default(), &mut diags)?;\nlet view = VuxbView::parse(&vuxb)?;\nlet (hits, matched, stats) = view.query_range(&min_b, &max_b, &DecodeBudget::default())?;\nlet render_tree = RenderBsp3D::build_static(&prims, 2.0)?; // 0 B Z-buffer"},
        {"type": "divider", "id": "designers"},
        {"type": "eyebrow", "left": "TIER 3", "right": "FOR DESIGNERS & UX ARCHITECTS"},
        {"type": "h2", "text": "One Design Language Across Five Hardware Classes"},
        {
            "type": "table",
            "id": "display-classes",
            "headers": ["Class", "Backend Module", "Target Displays", "Arithmetic", "Z-Buffer"],
            "colWeights": [0.12, 0.22, 0.36, 0.18, 0.12],
            "rows": [
                {"cells": [[{"t": "cyan", "v": "Class 0"}], [{"t": "mono", "v": "braille_tty"}], [{"t": "text", "v": "VT100/Kitty TTY, Braille U+2800..U+28FF"}], [{"t": "mono", "v": "Q16.16"}], [{"t": "em", "v": "0 B"}]]},
                {"cells": [[{"t": "cyan", "v": "Class 1A"}], [{"t": "mono", "v": "mono_1bit"}], [{"t": "text", "v": "Flipper Zero ARMv6-M, Atari SM124, E-Ink"}], [{"t": "mono", "v": "100% Integer"}], [{"t": "em", "v": "0 B"}]]},
                {"cells": [[{"t": "cyan", "v": "Class 1B"}], [{"t": "mono", "v": "rgb_raster"}], [{"t": "text", "v": "Linux /dev/fb0 OS, Atari 520STfm RGB"}], [{"t": "mono", "v": "det_f64/Q16"}], [{"t": "em", "v": "0 B"}]]},
                {"cells": [[{"t": "cyan", "v": "Class 2"}], [{"t": "mono", "v": "svg, hpgl, canvas2d"}], [{"t": "text", "v": "SVG 2.0, 1016 DPI HP-GL/2 Pen Plotters"}], [{"t": "mono", "v": "det_f64"}], [{"t": "em", "v": "0 B"}]]},
                {"cells": [[{"t": "cyan", "v": "Class 3"}], [{"t": "mono", "v": "webgl2_sdf"}], [{"t": "text", "v": "WebGL2 GLSL 300 es, Unreal Engine 5.8, XR"}], [{"t": "mono", "v": "det_f64→f32"}], [{"t": "em", "v": "0 B"}]]},
            ],
        },
        {"type": "divider", "id": "developers"},
        {"type": "eyebrow", "left": "TIER 4", "right": "FOR APPLICATION & WEB DEVELOPERS"},
        {"type": "h2", "id": "multidomain", "text": "Domain-Agnostic Semantic Layer & Three Production UI Domains (VUX-SPEC-11)"},
        {"type": "p", "runs": md_to_runs("Built with **zero external crates** and `#![forbid(unsafe_code)]`, `vux-semantic` provides reusable mathematical contracts (responsive 8/12-column grids, constraint `WizardFsm`, 3D `CameraBasis` with exact near-plane clipping, `SpatialGraph`, `K-P-4` cinematics, and pre-render gates) powering three cleanly isolated domains launchable directly via `vux demo`: **Domain 1 (`vux-web`)** Bootstrap-parity responsive web replacement, **Domain 2 (`vux-viz3d`)** analytical 3D math, 50k `VUXB`+Stiefel big data & live 3D telemetry, and **Domain 3 (`vux-present3d`)** multidimensional 3D sequenced presentations with diegetic 3D slide cards, embedded live scenes, and reversible JSON-persisted authoring.")},
        {"type": "code", "copyable": True, "code": "# Launch Domains 1–3 directly with the unified vux binary (or add --snapshot / --svg / --wireframe)\ncargo run --release -p vux-cli -- demo web\ncargo run --release -p vux-cli -- demo viz3d --mode bigdata --dataset-size 50000\ncargo run --release -p vux-cli -- demo viz3d --mode telemetry\ncargo run --release -p vux-cli -- demo present3d --mode live3d"},
        {"type": "h2", "id": "platform-plan", "text": "Full Local + SaaS Pure-Vector UI-Building Platform Roadmap (VUX-SPEC-12)"},
        {"type": "p", "runs": md_to_runs("`VUX-SPEC-12` (`docs/specs/12_VECTORUX_PLATFORM_LOCAL_SAAS_SPEC_AND_PLAN.md`) specifies **`VUX-Studio`**, a unified visual canvas, bidirectional `VUX-DSL` v2 AST editor, and live `vux-genui` authoring workbench engineered for exact parity across single-user local mode (`vux platform`) and multi-tenant SaaS deployment. The specification enforces strict 4-ring dependency governance (`DIR-02`/`ADR-19`), Dual-WASM pure-vector rendering (`0` HTML DOM UI, `0 B` Z-buffer, `0`-import ring-buffer ABI), server-authoritative property-level LWW multiplayer sync, `.vuxbundle` offline portability, asymmetric Ed25519 SaaS capability tokens, WASI/Firecracker sandboxed exports, and a gated **`P0`–`P7`** implementation plan. **Phase `P0` is complete** (`584/584` release tests, `0` `\beval(` hits, `live_dashboard_1000 --bench-frames 60` at `gpu_p95 = 7.62 ms` / `cpu_p95 = 6.88 ms` / `0 B` Z-buffer, `VUX-STRESS-01..06` resolved, `thumbv6m` `15/15`, `wasm32` `9/9 + 9/9`).")},
        {"type": "h2", "id": "html199", "text": f"Complete 199-Specification Zero-Raster HTML + SVG + MathML Catalog"},
        {"type": "p", "runs": md_to_runs(f"`vux-html` compiles **{len(elements)} WHATWG HTML elements** + **{len(input_types)} `<input>` states** + 7 modern interactive APIs + 26 SVG 2.0 Core + 28 MathML Core elements directly into pure-vector SceneIR with zero OS widgets.")},
        {"type": "input", "inputId": "htmlTagFilter", "placeholder": f"Filter {len(elements)} WHATWG HTML elements (e.g. canvas, dialog, table, input, math)...", "width": 520},
        {
            "type": "table",
            "filterInputId": "htmlTagFilter",
            "headers": ["Tag", "Specification Description", "Categories", "DOM Interface"],
            "colWeights": [0.14, 0.42, 0.24, 0.20],
            "maxRows": 50,
            "rows": [
                {"cells": [[{"t": "cyan", "v": f"<{e['tag']}>"}], [{"t": "text", "v": e.get("description", "")}], [{"t": "mono", "v": e.get("categories", "")}], [{"t": "muted", "v": e.get("interface", "")}]]}
                for e in elements
            ],
        },
        {"type": "divider", "id": "embedded"},
        {"type": "eyebrow", "left": "TIER 5", "right": "BARE-METAL & RETRO SYSTEMS"},
        {"type": "h2", "text": "Deterministic Dual-Arithmetic: Q16.16 Integer vs. det_f64"},
        {
            "type": "swissGrid",
            "cols": 2,
            "cells": [
                {"kicker": "CLASS 0 / 1A · INTEGER", "title": "Q16.16 / Q2.30 (#![no_std])", "accent": "cyan", "runs": md_to_runs("Unsigned-magnitude RNE rounding, Q32.32 dots, Q46 BSP tests (`0/50,000` sign flips). Verified ARMv6-M ELF32: **25,891 B Flash**, **1,040 B SRAM**, **0 soft-float symbols**.")},
                {"kicker": "CLASS 1B / 2 / 3 · FLOAT", "title": "Pure-Rust det_f64", "accent": "em", "runs": md_to_runs("Zero OS `libm`, zero hardware FMA, 54-bit `sqrt_f64` (`<= 0.5 ULP`), 1280-bit Payne-Hanek trig (`<= 1.0 ULP`). **100.0% SHA-256 bit-parity** across `x86_64` and 0-import `wasm32`.")},
            ],
        },
        {"type": "h3", "id": "atari-case", "text": "Flagship Retro Verification: Atari 520STfm (8 MHz MC68000, 512 KiB ST-RAM)"},
        {"type": "p", "runs": md_to_runs("The entire `SHADOW DOJO OS / SSP-68K v2.5.0` environment on a 1985 Atari 520STfm runs on pure VectorUX Q16.16/Q12 integer math and `vux-font` runtime stroke synthesis — including analytical Hannya Mask emblems, a walkable 3D Q12 DDA labyrinth, global `F6` wireframe mode, interactive `F7` 0-byte Z-buffer 3D BSP projection, and automatic SM124 1-bit monochrome fallback.")},
    ]
    return {"tocTitle": "ON THIS PAGE — PROGRESSIVE GUIDE", "toc": toc, "blocks": blocks}


def build_examples_payload() -> dict[str, Any]:
    gallery_items = [
        {"plate": Path(fname).stem, "category": grp, "target": badge, "title": title, "summary": desc}
        for fname, _, grp, badge, title, desc in SCREENSHOT_MANIFEST
    ]
    blocks = [
        {"type": "eyebrow", "left": "EMPIRICAL VISUAL PROOF", "right": f"{len(SCREENSHOT_MANIFEST)} VERIFIED RUNTIME SCREENSHOTS"},
        {"type": "h1", "size": 36, "runs": [{"t": "bold", "v": "Cross-Hardware Capture Inspector"}]},
        {"type": "p", "runs": md_to_runs("Every capture below is a real output from the target runtime or hardware simulator — VUX-SPEC-11 Domains 1–3 (`vux-web`, `vux-viz3d`, `vux-present3d`), Atari 520STfm / 1040ST (Hatari 2.6.1 MC68000 running Shadow Dojo OS v2.5.0), Flipper Zero Q16.16 WASM, WebGL2 Studio, VectorUX Linux `/dev/fb0`, and OpenXR spatial VR — rendered natively as quantized VUXP 2D Gaussian Splats (`0` HTML `<img>` tags).")},
        {"type": "custom", "widgetId": "examples:gallery", "height": 760},
    ]
    return {"fullWidth": True, "blocks": blocks, "galleryItems": gallery_items}


def build_architecture_payload() -> dict[str, Any]:
    diag_objs = [
        {"id": did, "label": lbl, "route": route, "summary": summary, "sources": sources}
        for did, lbl, route, summary, sources in ARCHIFY_DIAGRAMS
    ]
    blocks = [
        {"type": "eyebrow", "left": "ARCHIFY SHOWCASE SUITE", "right": "5 REPO-GROUNDED INTERACTIVE BLUEPRINTS"},
        {"type": "h1", "runs": [{"t": "bold", "v": "System Architecture & "}, {"t": "grad", "v": "Dataflow Blueprints"}]},
        {"type": "p", "runs": md_to_runs("Every diagram below is generated via **Archify** (`quality: showcase`, `animation: trace`) natively in WebGL2 with live pan/zoom, guided view toggles, dark/paper blueprint switch, and clickable repository source citations.")},
        {"type": "custom", "widgetId": "architecture:explorer", "height": 640, "diagrams": diag_objs},
        {"type": "divider"},
        {"type": "h2", "text": "Blueprint Catalog & Standalone Routes"},
        {
            "type": "table",
            "headers": ["Blueprint", "Focus", "Key Source Anchors", "Fullscreen"],
            "colWeights": [0.22, 0.36, 0.30, 0.12],
            "rows": [
                {"cells": [[{"t": "cyan", "v": lbl}], [{"t": "text", "v": summary}], [{"t": "mono", "v": sources}], [{"t": "link", "v": "Open →", "href": route}]]}
                for _, lbl, route, summary, sources in ARCHIFY_DIAGRAMS
            ],
        },
    ]
    return {"fullWidth": True, "blocks": blocks}


def build_reference_payload(crate_apis: list[dict[str, Any]]) -> dict[str, Any]:
    toc = [
        {"id": "crates-overview", "label": "Full rustdoc Portal (/api/)", "sub": False},
        {"id": "crates-list", "label": f"{len(crate_apis)}-Crate Symbol Index", "sub": False},
        *[{"id": f"crate-{api['crate_name']}", "label": api["crate_name"], "sub": True} for api in crate_apis],
        {"id": "cli-reference", "label": f"vux CLI ({len(CLI_COMMANDS)} Subcommands)", "sub": False},
    ]
    blocks: list[dict[str, Any]] = [
        {"type": "eyebrow", "id": "crates-overview", "left": "DOCUMENT REFERENCE API", "right": f"{len(crate_apis)} PUBLIC CRATES · FULL RUSTDOC"},
        {"type": "h1", "runs": [{"t": "bold", "v": "Complete Crate & "}, {"t": "grad", "v": "CLI Reference"}]},
        {"type": "p", "runs": md_to_runs(f"This document reference hub indexes every public module, struct, enum, trait, function, and developer CLI subcommand across the **{len(crate_apis)} public VectorUX workspace crates** (excluding internal verification harnesses), linked directly to the pure-VectorUX **rustdoc** documentation at `/api/`.")},
        {"type": "actions", "id": "crates-list", "items": [
            {"label": "Browse Full Rustdoc Index (/api/) →", "href": "api/"},
            *[{"label": api["crate_name"].upper(), "href": f"api/{api['doc_name']}/index.html", "secondary": True} for api in crate_apis[:7]],
        ]},
        {"type": "input", "inputId": "refFilter", "placeholder": "Filter modules, structs, traits, functions, or CLI...", "width": 520},
    ]
    for api in crate_apis:
        blocks.append({"type": "divider", "id": f"crate-{api['crate_name']}"})
        blocks.append({"type": "eyebrow", "left": f"{api['stratum'].upper()} STRATUM", "right": f"{api['guarantees']} · {api['total_lines']:,} LOC"})
        blocks.append({"type": "h2", "text": api["crate_name"]})
        blocks.append({"type": "p", "runs": [{"t": "text", "v": api["summary"]}]})
        blocks.append({"type": "p", "size": 12.5, "mono": True, "runs": md_to_runs(f"Lines: **{api['total_lines']:,}** · Structs: **{api['counts']['struct']}** · Enums: **{api['counts']['enum']}** · Traits: **{api['counts']['trait']}** · Public Fns: **{api['counts']['fn']}**")})
        blocks.append({
            "type": "table",
            "filterInputId": "refFilter",
            "headers": ["Module", "Size / Exports", "Summary", "Key Public Symbols"],
            "colWeights": [0.16, 0.14, 0.36, 0.34],
            "maxRows": 20,
            "rows": [
                {
                    "cells": [
                        [{"t": "link", "v": m["name"], "href": f"api/{api['doc_name']}/{m['name']}/index.html"}],
                        [{"t": "mono", "v": f"{m['lines']} loc · {m['item_count']} pub"}],
                        md_to_runs(m["doc"] or m["file"]),
                        [{"t": "cyan", "v": ", ".join([it["name"] for it in api["items"] if it["module"] == m["name"]][:5]) or m["name"]}],
                    ]
                }
                for m in api["modules"]
            ],
        })

    blocks.append({"type": "divider", "id": "cli-reference"})
    blocks.append({"type": "eyebrow", "left": "UNIFIED DEVELOPER CLI", "right": f"vux BINARY · {len(CLI_COMMANDS)} SUBCOMMANDS"})
    blocks.append({"type": "h2", "text": "vux CLI Reference"})
    blocks.append({
        "type": "table",
        "headers": ["Command", "Usage", "Description"],
        "colWeights": [0.16, 0.38, 0.46],
        "rows": [
            {"cells": [[{"t": "cyan", "v": f"vux {c}"}], [{"t": "code", "v": u}], [{"t": "text", "v": d}]]}
            for c, u, d in CLI_COMMANDS
        ],
    })
    return {"tocTitle": "ON THIS PAGE — DOCUMENT REFERENCE", "toc": toc, "blocks": blocks}


def build_atari_payload() -> dict[str, Any]:
    blocks = [
        {"type": "eyebrow", "left": "CLASS 1A LIVE HARDWARE EMULATOR", "right": "WEB HATARI v2.6.1 · MC68000 · EMUTOS 1.4 GPLv2"},
        {"type": "h1", "runs": [{"t": "bold", "v": "Atari 520STfm — "}, {"t": "grad", "v": "Shadow Dojo OS v2.5.0"}]},
        {"type": "p", "runs": md_to_runs("This page executes the real compiled **Motorola 68000** bare-metal operating system floppy (`atari-st-os.st`, 720 KiB FAT12) inside official **Hatari v2.6.1** compiled to single-threaded WebAssembly (zero `SharedArrayBuffer` required). Everything drawn on the Atari ST screen uses pure-integer `Q16.16` / `Q12` math, runtime `vux-font` glyph strokes, and a **0-byte Z-buffer** — zero bitmap fonts, zero FPU.")},
        {"type": "actions", "items": [
            {"label": "ATARI 520STFM · 512 KIB RGB (640×200)", "href": "atari/?monitor=rgb"},
            {"label": "ATARI 1040ST · 1 MIB SM124 MONO (640×400)", "href": "atari/?monitor=mono", "secondary": True},
            {"label": "SWITCH TO FLIPPER ZERO EMULATOR →", "href": "flipper/", "secondary": True},
        ]},
        {"type": "custom", "widgetId": "atari:emulator", "height": 680},
    ]
    return {"fullWidth": True, "blocks": blocks}


def build_flipper_payload() -> dict[str, Any]:
    blocks = [
        {"type": "eyebrow", "left": "CLASS 1A LIVE HARDWARE EMULATOR", "right": "#![NO_STD] Q16.16 RUST · 128×64 1-BIT ST7567 LCD"},
        {"type": "h1", "runs": [{"t": "bold", "v": "Flipper Zero — "}, {"t": "grad", "v": "VectorUX Q16.16 Showcase"}]},
        {"type": "p", "runs": md_to_runs("This interactive emulator executes the **actual upstream** `flipper/vectorux_showcase/rust-core` **crate** (pure `#![no_std]` Rust, `Q16.16` fixed-point integer math, zero floating-point operations, zero external dependencies, `0` WASM host imports) driving a live 128×64 monochrome ST7567 orange dot-matrix display with the exact Furi D-pad state machine from `vux_showcase.c`.")},
        {"type": "custom", "widgetId": "flipper:emulator", "height": 500},
        {"type": "actions", "items": [
            {"label": "Download Real Hardware .FAP (63.8 KB) →", "href": "flipper/vectorux_showcase.fap"},
            {"label": "Open Atari 520STfm Emulator", "href": "atari/", "secondary": True},
        ]},
    ]
    return {"fullWidth": True, "blocks": blocks}


# ---------------------------------------------------------------------------
# Search Index Builder & Compliance / DIR-01 Auditors
# ---------------------------------------------------------------------------
def build_search_index(crate_apis: list[dict[str, Any]], whatwg: dict[str, Any], lean_files: list[dict[str, Any]]) -> list[dict[str, Any]]:
    items: list[dict[str, Any]] = [
        {"title": "Overview — 6-World 3D VectorUX Spatial Portal", "category": "PORTAL", "url": "", "summary": "100% Pure-VectorUX WebGL2 portal with Toggle & Split-Curtain Reveal Slider.", "featured": True},
        {"title": "Training Course — Module 1: Atomics of VectorUX (/course/)", "category": "COURSE", "url": "course/", "summary": "All-ages academy: 5 chapters, 10 animated 60 FPS labs (11 modes), 18-term glossary, 8-scenario exam.", "featured": True},
        {"title": "Progressive Guide — All Audiences to Bare-Metal (/guide/)", "category": "GUIDE", "url": "guide/", "summary": "The Vector Law, Why BSP?, 5 display classes, 199-spec HTML matrix, Q16.16 vs det_f64.", "featured": True},
        {"title": "Live Atari 520STfm Web Hatari Emulator (/atari/)", "category": "EMULATOR", "url": "atari/", "summary": "Real 8 MHz MC68000 Shadow Dojo OS v2.5.0 running inside WebGL2 CRT phosphor shader.", "featured": True},
        {"title": "Live Flipper Zero Q16.16 Rust WASM Emulator (/flipper/)", "category": "EMULATOR", "url": "flipper/", "summary": "Zero-import #![no_std] Q16.16 Rust showcase on 128x64 ST7567 LCD with 1,024 B hex dump.", "featured": True},
        {"title": f"{len(SCREENSHOT_MANIFEST)} Multi-Runtime & Domain Captures as 2DGS Splats (/examples/)", "category": "EXAMPLES", "url": "examples/", "summary": f"All {len(SCREENSHOT_MANIFEST)} verified captures rendered natively as quantized VUXP 2D Gaussian Splat plates.", "featured": True},
        {"title": "Archify 5-Mode Pure-Vector Blueprints (/architecture/)", "category": "ARCHITECTURE", "url": "architecture/", "summary": "Interactive WebGL2 blueprints with view tabs and repo source anchors.", "featured": True},
        {"title": f"Document Reference Hub — {len(crate_apis)} Crates + {len(CLI_COMMANDS)} CLI (/reference/)", "category": "REFERENCE", "url": "reference/", "summary": "Auto-extracted crate modules, symbols, and unified vux CLI reference.", "featured": True},
        {"title": "Pure-Vector Rustdoc API & Source Explorer (/api/)", "category": "API", "url": "api/", "summary": f"Zero-DOM WebGL2 API documentation and source viewer for all {len(crate_apis)} public crates.", "featured": True},
        {"title": "Scientific Whitepaper + Lean 4 + SHA-256 Ledger (/whitepaper/)", "category": "WHITEPAPER", "url": "whitepaper/", "summary": "Analytical GPU math, 5 vector figures, IEEEtran PDF, 7 Lean 4 modules, sealed proof ledger.", "featured": True},
        {"title": "4-Layer Planetary Gaussian Splat Observatory (/splats/)", "category": "SPLATS", "url": "splats/", "summary": "Zero-DOM HDR16F 0-B Z-buf WebGL2 observatory: Light, USGS Seismic, NOAA Oval, Observatories.", "featured": True},
        {"title": "VectorUX Lumina — 44,015 3DGS Optical Lens (/lumina/)", "category": "LUMINA", "url": "lumina/", "summary": "Zero-DOM WebGL2 0-B Z-buf 44,015-splat EWA bokeh optical lens with X-Ray split curtain.", "featured": True},
        {"title": "Live VUX-DSL IDE (/ide/)", "category": "SANDBOX", "url": "ide/", "summary": "Zero-DOM WebGL2 GPU Slug VUX-DSL IDE: 6 presets, Bidirectional Inspect, Equation VM, OLED/Braille target projections, Obsidian/Porcelain & X-Ray curtain.", "featured": True},
        {"title": "VUX-SPEC-12 — Local + SaaS UI Platform Architecture & P0–P7 Plan", "category": "SPEC", "url": "guide/#platform-plan", "summary": "VUX-Studio unified visual canvas, bidirectional VUX-DSL v2 AST bridge, live vux-genui, Dual-WASM 0-DOM/0-Z runtime, LWW multiplayer, .vuxbundle portability & P0–P7 roadmap.", "featured": False},
    ]
    for _, lbl, route, summary, _ in ARCHIFY_DIAGRAMS:
        items.append({"title": f"Archify: {lbl}", "category": "ARCHIFY", "url": route, "summary": summary, "featured": False})
    for api in crate_apis:
        items.append({"title": api["crate_name"], "category": f"CRATE ({api['stratum']})", "url": f"api/{api['doc_name']}/index.html", "summary": api["summary"], "featured": False})
        for m in api["modules"]:
            if m["name"] in ("lib", "main"):
                continue
            items.append({"title": f"{api['crate_name']}::{m['name']}", "category": "MODULE", "url": f"api/{api['doc_name']}/{m['name']}/index.html", "summary": m["doc"], "featured": False})
    for cmd, usage, summary in CLI_COMMANDS:
        items.append({"title": f"vux {cmd}", "category": "CLI", "url": "reference/#cli-reference", "summary": f"{usage} — {summary}", "featured": False})
    for lf in lean_files:
        items.append({"title": f"Lean 4: {lf['name']}", "category": "FORMAL PROOF", "url": "whitepaper/#lean4-corpus", "summary": f"{lf['theorems']} theorems, {lf['sorry']} sorry", "featured": False})
    for el in whatwg.get("elements", []):
        items.append({"title": f"<{el['tag']}> HTML Element", "category": "HTML 199", "url": "guide/#html199", "summary": el.get("description", ""), "featured": False})
    return items


def sanitize_ledger_for_portal(raw_ledger: dict[str, Any]) -> dict[str, Any]:
    cleaned = dict(raw_ledger)
    clean_files = [e for e in raw_ledger.get("files", []) if not is_excluded_symbol(e.get("path", ""))]
    cleaned["files"] = clean_files
    cleaned["total_files_sealed"] = len(clean_files)
    return cleaned


NOSCRIPT_ALLOWED_TAGS = frozenset({"main", "h1", "h2", "p", "ul", "li", "a", "code"})


class _BodyTagCollector(HTMLParser):
    """Strict HTML body tag collector tracking `<noscript>` nesting depth (`DIR-05` + P1 SEO)."""

    def __init__(self) -> None:
        super().__init__()
        self.outer_tags: list[str] = []
        self.noscript_tags: list[str] = []
        self.noscript_depth: int = 0
        self.noscript_attr_violations: list[str] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        low = tag.lower()
        if self.noscript_depth > 0:
            self.noscript_tags.append(low)
            for k, _ in attrs:
                if k.lower() in ("style", "onclick", "onload", "onerror"):
                    self.noscript_attr_violations.append(f"<{low} {k}=...>")
            if low == "noscript":
                self.noscript_depth += 1
        else:
            self.outer_tags.append(low)
            if low == "noscript":
                self.noscript_depth = 1

    def handle_endtag(self, tag: str) -> None:
        if tag.lower() == "noscript" and self.noscript_depth > 0:
            self.noscript_depth -= 1


def assert_compliance_and_dir01(out_dir: Path) -> None:
    violations: list[str] = []
    if (out_dir / "studio").exists():
        violations.append("PAGES POLICY: _site/studio/ must not be published to GitHub Pages")
    for req_rel in (
        "vux/vux-ide.js",
        "vux/vux-a11y.js",
        "vux/vux-webgpu-probe.js",
        "vux/vux-slug-fonts.vuxf",
        "ide/index.html",
        "ide/vux_wasm_shim.wasm",
        "sitemap.xml",
        "robots.txt",
    ):
        if not (out_dir / req_rel).is_file():
            violations.append(f"MISSING PORTAL ASSET: _site/{req_rel} not packaged")
    # Validate sitemap.xml and robots.txt
    if (out_dir / "sitemap.xml").is_file():
        try:
            sm_root = ET.fromstring((out_dir / "sitemap.xml").read_text(encoding="utf-8"))
            locs = [el.text for el in sm_root.iter() if el.tag.endswith("loc") and el.text]
            if len(locs) < 29:
                violations.append(f"SEO SITEMAP: expected >= 29 <loc> entries, got {len(locs)}")
        except Exception as exc:  # noqa: BLE001
            violations.append(f"SEO SITEMAP INVALID XML: {exc}")
    if (out_dir / "robots.txt").is_file():
        rob = (out_dir / "robots.txt").read_text(encoding="utf-8")
        if f"Sitemap: {PAGES_BASE_URL}/sitemap.xml" not in rob:
            violations.append("SEO ROBOTS: robots.txt missing canonical Sitemap pointer")

    text_exts = {".html", ".htm", ".js", ".mjs", ".css", ".json", ".md", ".txt", ".xml"}
    for path in sorted(out_dir.rglob("*")):
        if not path.is_file() or path.suffix.lower() not in text_exts:
            continue
        rel = path.relative_to(out_dir).as_posix()
        if rel.endswith("LICENSE-GPLv2.txt") or rel == "atari/hatari.js":
            continue
        raw = path.read_text(encoding="utf-8", errors="replace")
        low = raw.lower()
        for term in BANNED_PORTAL_TERMS:
            if term in low:
                violations.append(f"BANNED TERM: {rel} contains '{term}'")
        # Enforce DIR-01 strictly on all VectorUX portal JS & HTML shells (including /ide/)
        if rel.startswith("vux/") or path.suffix.lower() == ".html":
            for tok in DIR01_BANNED_TOKENS:
                if tok in raw:
                    violations.append(f"DIR-01 BANLIST: {rel} contains '{tok}'")
            if path.suffix.lower() == ".html":
                body_m = re.search(r"<body[^>]*>(.*?)</body>", raw, re.I | re.S)
                if not body_m:
                    violations.append(f"DIR-05 SHELL: {rel} missing <body>")
                else:
                    collector = _BodyTagCollector()
                    collector.feed(body_m.group(1))
                    illegal_outer = [t for t in collector.outer_tags if t not in ("canvas", "script", "noscript")]
                    if illegal_outer:
                        violations.append(f"DIR-05 ZERO-DOM: {rel} contains illegal body tags {illegal_outer}")
                    if "canvas" not in collector.outer_tags:
                        violations.append(f"DIR-05 ZERO-DOM: {rel} missing <canvas> in <body>")
                    illegal_ns = [t for t in collector.noscript_tags if t not in NOSCRIPT_ALLOWED_TAGS]
                    if illegal_ns:
                        violations.append(f"DIR-05 NOSCRIPT: {rel} contains forbidden <noscript> tags {illegal_ns}")
                    if collector.noscript_attr_violations:
                        violations.append(f"DIR-05 NOSCRIPT ATTR: {rel} has forbidden attrs {collector.noscript_attr_violations}")
                # Enforce P1 SEO metadata on every published HTML route
                if '<link rel="canonical"' not in raw:
                    violations.append(f"SEO CANONICAL: {rel} missing <link rel=\"canonical\">")
                if 'property="og:title"' not in raw or 'property="og:description"' not in raw:
                    violations.append(f"SEO OG: {rel} missing OpenGraph og:title/og:description")
                if 'name="twitter:card"' not in raw:
                    violations.append(f"SEO TWITTER: {rel} missing twitter:card")
                ld_m = re.search(r'<script\s+type="application/ld\+json">(.*?)</script>', raw, re.I | re.S)
                if not ld_m:
                    violations.append(f"SEO JSON-LD: {rel} missing application/ld+json")
                else:
                    try:
                        ld_obj = json.loads(ld_m.group(1))
                        if "VectorUXFramework" not in json.dumps(ld_obj):
                            violations.append(f"SEO JSON-LD: {rel} missing VectorUXFramework identity")
                    except Exception as exc:  # noqa: BLE001
                        violations.append(f"SEO JSON-LD PARSE ERROR in {rel}: {exc}")
                if "<noscript>" not in raw:
                    violations.append(f"SEO NOSCRIPT: {rel} missing <noscript> crawler summary")
        # Guard against dead /studio/ portal links in generated Pages assets
        if rel.startswith(("vux/", "assets/pages/")) or rel == "assets/search-index.json":
            if re.search(r"""(?:["'](?:\.\./)?studio/["'])""", raw):
                violations.append(f"DEAD LINK: {rel} still links to removed GitHub Pages route 'studio/'")
        # Check internal crate token leaks on public developer docs (whitepaper appendix intentionally cites audit scripts)
        if rel in (
            "assets/search-index.json",
            "assets/api/manifest.json",
            "assets/pages/home.json",
            "assets/pages/guide.json",
            "assets/pages/course.json",
            "assets/pages/reference.json",
        ):
            for tok in INTERNAL_CRATE_TOKENS:
                if tok in low:
                    violations.append(f"INTERNAL LEAK: {rel} exposes '{tok}'")
    if violations:
        raise RuntimeError("Portal DIR-01/DIR-05 & governance audit FAILED:\n  " + "\n  ".join(violations[:40]))


# ---------------------------------------------------------------------------
# Main Build Entrypoint
# ---------------------------------------------------------------------------
def build_site(doc_dir: Path, out_dir: Path) -> None:
    if out_dir.exists():
        shutil.rmtree(out_dir)
    out_dir.mkdir(parents=True, exist_ok=True)

    raw_ledger = json.loads((ROOT / "proofs" / "ledger_manifest.json").read_text(encoding="utf-8"))
    ledger = sanitize_ledger_for_portal(raw_ledger)
    root_sha = ledger["deterministic_ledger_root_sha256"]
    whatwg = json.loads((ROOT / "docs" / "specs" / "whatwg_html_elements.json").read_text(encoding="utf-8"))
    crate_apis = [extract_crate_api(*spec) for spec in CRATE_SPECS]
    lean_files = extract_lean_corpus()

    # 1. Pure-VectorUX WebGL2 Runtime & Lengyel/Slug Font Bank (_site/vux/)
    shutil.copytree(PORTAL_DIR / "vux", out_dir / "vux")

    # 2. Pre-Fitted VUXP 2D Gaussian Splat Plates (_site/assets/splat_plates/)
    shutil.copytree(PORTAL_DIR / "assets" / "splat_plates", out_dir / "assets" / "splat_plates")

    # 3. Archify v3.0.1 Compiled Pure-Vector Blueprints (_site/assets/diagrams/*.json) + Zero-DOM /diagrams/*.html routes
    diag_json_dir = out_dir / "assets" / "diagrams"
    diag_json_dir.mkdir(parents=True, exist_ok=True)
    for did, lbl, rel_href, summary, _ in ARCHIFY_DIAGRAMS:
        compiled = compile_archify_diagram(did)
        write_utf8(diag_json_dir / f"{did}.json", json.dumps(compiled, ensure_ascii=False, separators=(",", ":")))
        write_utf8(
            out_dir / rel_href,
            make_vux_shell(
                title=f"Archify: {lbl}",
                description=summary,
                route="diagram",
                root_prefix="../",
                ledger_sha=root_sha,
                canonical_path=rel_href,
                diagram=did,
            ),
        )

    # 4. Whitepaper SVG Figures -> Vector JSON (_site/assets/svg_figures/*.json) + PDF/MD downloads
    svg_json_dir = out_dir / "assets" / "svg_figures"
    svg_json_dir.mkdir(parents=True, exist_ok=True)
    wp_out = out_dir / "whitepaper"
    wp_out.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ROOT / "docs" / "whitepaper" / "vectorux_whitepaper.pdf", wp_out / "vectorux_whitepaper.pdf")
    clean_wp_md = scrub_text((ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md").read_text(encoding="utf-8"))
    write_utf8(wp_out / "VECTORUX_WHITEPAPER.md", clean_wp_md)
    for svg in sorted((ROOT / "docs" / "whitepaper" / "figures").glob("*.svg")):
        parsed = parse_svg_to_json(svg)
        write_utf8(svg_json_dir / f"{svg.stem}.json", json.dumps(parsed, ensure_ascii=False, separators=(",", ":")))

    # 5. Proofs & ADR JSON receipts
    proofs_out = out_dir / "proofs"
    (proofs_out / "adr").mkdir(parents=True, exist_ok=True)
    write_utf8(proofs_out / "ledger_manifest.json", json.dumps(ledger, indent=2) + "\n")
    shutil.copy2(ROOT / "proofs" / "whitepaper_pdf_build.json", proofs_out / "whitepaper_pdf_build.json")
    for adr_json in sorted((ROOT / "proofs" / "adr").glob("*.json")):
        if not is_excluded_symbol(adr_json.name):
            shutil.copy2(adr_json, proofs_out / "adr" / adr_json.name)

    # 6. Pure-Vector DIR-05 Live VUX-DSL IDE (/ide/ + /vux/vux-ide.js) — Pure-Vector Studio is local-only via `vux serve`
    (out_dir / "ide").mkdir(parents=True, exist_ok=True)
    ide_raw = (ROOT / "studio" / "dsl_ide.html").read_text(encoding="utf-8")
    write_utf8(out_dir / "ide" / "index.html", enrich_ide_shell_for_pages(ide_raw))
    shutil.copy2(ROOT / "studio" / "vux_wasm_shim.wasm", out_dir / "ide" / "vux_wasm_shim.wasm")

    # 7. Binary Emulator & Splat Dataset Assets (NO legacy HTML/CSS files!)
    atari_out = out_dir / "atari"
    atari_out.mkdir(parents=True, exist_ok=True)
    for fname in ("hatari.js", "hatari.wasm", "hatari.data", "LICENSE-GPLv2.txt"):
        shutil.copy2(PORTAL_DIR / "emulators" / "atari" / fname, atari_out / fname)

    flipper_out = out_dir / "flipper"
    flipper_out.mkdir(parents=True, exist_ok=True)
    for fname in ("vux_flipper_showcase.wasm", "vectorux_showcase.fap"):
        shutil.copy2(PORTAL_DIR / "emulators" / "flipper" / fname, flipper_out / fname)

    splats_out = out_dir / "splats"
    splats_out.mkdir(parents=True, exist_ok=True)
    shutil.copy2(PORTAL_DIR / "splats" / "observatory_data.js", splats_out / "observatory_data.js")

    lumina_out = out_dir / "lumina"
    lumina_out.mkdir(parents=True, exist_ok=True)
    shutil.copy2(PORTAL_DIR / "lumina" / "kyoto_splats.js", lumina_out / "kyoto_splats.js")

    # 8. Pure-Vector Rustdoc API JSON Catalog + Zero-DOM HTML shells (/api/*)
    api_json_dir = out_dir / "assets" / "api"
    api_json_dir.mkdir(parents=True, exist_ok=True)
    api_out = out_dir / "api"
    api_search_index: list[dict[str, Any]] = []
    manifest_crates: list[dict[str, Any]] = []

    for api in crate_apis:
        write_utf8(api_json_dir / f"{api['doc_name']}.json", json.dumps(api, ensure_ascii=False, separators=(",", ":")))
        manifest_crates.append({
            "crate_name": api["crate_name"],
            "doc_name": api["doc_name"],
            "stratum": api["stratum"],
            "guarantees": api["guarantees"],
            "summary": api["summary"],
            "module_count": api["module_count"],
            "item_count": api["item_count"],
        })
        for it in api["items"]:
            api_search_index.append({
                "crate": api["crate_name"],
                "doc_crate": api["doc_name"],
                "module": it["module"],
                "kind": it["kind"],
                "name": it["name"],
                "path": f"{it['module']}::{it['name']}",
                "doc": it["doc"][:110],
            })
        # Emit Zero-DOM shell for /api/<doc_crate>/index.html and /api/<doc_crate>/<module>/index.html
        write_utf8(
            api_out / api["doc_name"] / "index.html",
            make_vux_shell(
                title=f"{api['crate_name']} API Reference",
                description=api["summary"],
                route="api",
                root_prefix="../../",
                ledger_sha=root_sha,
                canonical_path=f"api/{api['doc_name']}/",
                crate=api["doc_name"],
            ),
        )
        for m in api["modules"]:
            if m["name"] in ("lib", "main"):
                continue
            write_utf8(
                api_out / api["doc_name"] / m["name"] / "index.html",
                make_vux_shell(
                    title=f"{api['crate_name']}::{m['name']} API",
                    description=m["doc"] or api["summary"],
                    route="api",
                    root_prefix="../../../",
                    ledger_sha=root_sha,
                    canonical_path=f"api/{api['doc_name']}/{m['name']}/",
                    crate=api["doc_name"],
                    module=m["name"],
                ),
            )

    write_utf8(
        api_json_dir / "manifest.json",
        json.dumps({"crates": manifest_crates, "search_index": api_search_index}, ensure_ascii=False, separators=(",", ":")),
    )
    write_utf8(
        api_out / "index.html",
        make_vux_shell(
            title="Rustdoc API Reference",
            description=f"Pure-VectorUX WebGL2 Rustdoc API and source explorer for all {len(crate_apis)} public VectorUX crates.",
            route="api",
            root_prefix="../",
            ledger_sha=root_sha,
            canonical_path="api/",
        ),
    )

    # 9. Compile All Structured Page JSON Payloads (_site/assets/pages/*.json)
    pages_dir = out_dir / "assets" / "pages"
    pages_dir.mkdir(parents=True, exist_ok=True)

    course_parser = CourseHtmlToBlocks()
    course_parser.feed((PORTAL_DIR / "course" / "module1_body.html").read_text(encoding="utf-8"))
    course_payload = {
        "courseShell": True,
        "topOffset": 34,
        "tocTitle": "MODULE 01 SYLLABUS",
        "toc": course_parser.toc,
        "tocDots": True,
        "tocRoadmap": [
            "01 · Atomics of VectorUX (Live)",
            "02 · Vector Fonts & OKLCH Color",
            "03 · Zero-Raster HTML & VUX-DSL",
            "04 · Bare-Metal Q16 to WebGL2",
        ],
        "blocks": course_parser.blocks,
        "quizItems": course_parser.quiz_items,
    }

    page_payloads = {
        "home": build_home_payload(crate_apis),
        "guide": build_guide_payload(whatwg),
        "course": course_payload,
        "atari": build_atari_payload(),
        "flipper": build_flipper_payload(),
        "examples": build_examples_payload(),
        "architecture": build_architecture_payload(),
        "reference": build_reference_payload(crate_apis),
        "whitepaper": compile_whitepaper_blocks(clean_wp_md, ledger, lean_files),
    }
    for pname, payload in page_payloads.items():
        write_utf8(pages_dir / f"{pname}.json", json.dumps(payload, ensure_ascii=False, separators=(",", ":")))

    # 10. Emit 100% Zero-DOM Pure-VectorUX HTML Shells for ALL Portal Routes
    route_shells = [
        ("index.html", "Vectorized UI & Data Runtime for Anywhere", "100% Pure-VectorUX GitHub Pages Portal — Zero HTML/CSS DOM, 0 B Z-Buffer, Lengyel/Slug GPU Fonts & Gaussian Splats.", "home", "./", "home", None),
        ("guide/index.html", "Progressive Guide", "Progressive VectorUX documentation from plain English through Why BSP?, 199-spec HTML, and bare-metal Q16.16.", "guide", "../", "guide", None),
        ("course/index.html", "Training Course — Module 1: Atomics", "All-ages interactive VectorUX Training Academy with 10 animated 60 FPS labs (11 modes), 18-term glossary & 8-scenario exam.", "course", "../", "course", None),
        ("atari/index.html", "Live Atari 520STfm Emulator", "Live Web Hatari v2.6.1 MC68000 emulator running Shadow Dojo OS v2.5.0 inside VectorUX WebGL2.", "atari", "../", "atari", None),
        ("flipper/index.html", "Live Flipper Zero Emulator", "Live #![no_std] Q16.16 Rust WASM Flipper Zero emulator rendered through VectorUX ST7567 WebGL2 shader.", "flipper", "../", "flipper", None),
        ("examples/index.html", f"Interactive Examples & {len(SCREENSHOT_MANIFEST)} Captures", f"Live WebAssembly/WebGL2 sandboxes and {len(SCREENSHOT_MANIFEST)} verified multi-runtime & domain captures rendered as VUXP 2D Gaussian Splats.", "examples", "../", "examples", None),
        ("architecture/index.html", "Archify 5-Mode Blueprints", "Five repo-grounded interactive pure-VectorUX WebGL2 architecture blueprints.", "architecture", "../", "architecture", None),
        ("reference/index.html", "Document Reference Hub", f"Auto-extracted reference for all {len(crate_apis)} public VectorUX crates and {len(CLI_COMMANDS)} CLI subcommands.", "reference", "../", "reference", None),
        ("whitepaper/index.html", "Scientific Whitepaper & Formal Proofs", "Full VectorUX Scientific Whitepaper with analytical GPU math, 5 vector figures, 7 Lean 4 modules & SHA-256 ledger.", "whitepaper", "../", "whitepaper", None),
        ("splats/index.html", "4-Layer Planetary Gaussian Splat Observatory", "100% Zero-DOM HDR16F 0-B Z-buf WebGL2 planetary observatory fusing Light, USGS Seismic, NOAA Oval & Observatories.", "splats", "../", "", ["./observatory_data.js"]),
        ("lumina/index.html", "Lumina — 44,015 3DGS Optical Lens", "100% Zero-DOM 0-B Z-buf WebGL2 44,015-splat EWA bokeh optical lens with split-curtain ellipsoid X-Ray.", "lumina", "../", "", ["./kyoto_splats.js"]),
    ]
    for rel_out, title, desc, route, root_p, pfile, pre_s in route_shells:
        canon_p = "" if rel_out == "index.html" else rel_out.removesuffix("index.html")
        write_utf8(
            out_dir / rel_out,
            make_vux_shell(
                title=title,
                description=desc,
                route=route,
                root_prefix=root_p,
                ledger_sha=root_sha,
                canonical_path=canon_p,
                page_file=pfile,
                pre_scripts=pre_s,
            ),
        )

    # 11. Release Metadata, Global Search Index, Sitemap, Robots, .nojekyll, and Strict DIR-01/DIR-05 + Governance Audit
    sitemap_urls: list[str] = []
    for html_file in sorted(out_dir.rglob("*.html")):
        rel_posix = html_file.relative_to(out_dir).as_posix()
        sitemap_urls.append(_canonical_url(rel_posix))
    sitemap_lines = [
        '<?xml version="1.0" encoding="UTF-8"?>',
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">',
    ]
    for loc in sitemap_urls:
        sitemap_lines.append(f"  <url><loc>{html.escape(loc)}</loc></url>")
    sitemap_lines.append("</urlset>\n")
    write_utf8(out_dir / "sitemap.xml", "\n".join(sitemap_lines))
    write_utf8(
        out_dir / "robots.txt",
        f"User-agent: *\nAllow: /\nSitemap: {PAGES_BASE_URL}/sitemap.xml\n",
    )
    write_utf8(
        out_dir / "assets" / "release.json",
        json.dumps(
            {
                "version": VERSION,
                "tag": RELEASE_TAG,
                "repo": REPO_SLUG,
                "url": f"{REPO_URL}/releases/tag/{RELEASE_TAG}",
            },
            indent=2,
        ) + "\n",
    )
    search_items = build_search_index(crate_apis, whatwg, lean_files)
    write_utf8(out_dir / "assets" / "search-index.json", json.dumps(search_items, ensure_ascii=False, separators=(",", ":")))
    write_utf8(out_dir / ".nojekyll", "")
    assert_compliance_and_dir01(out_dir)

    total_files = sum(1 for p in out_dir.rglob("*") if p.is_file())
    total_mb = sum(p.stat().st_size for p in out_dir.rglob("*") if p.is_file()) / (1024 * 1024)
    print(
        f"PURE-VECTORUX SITE BUILT ({RELEASE_TAG}): {out_dir} | {total_files} files ({total_mb:.2f} MiB) | "
        f"{len(SCREENSHOT_MANIFEST)} VUXP 2DGS splat plates | 5 SVG figure JSONs | 5 Archify JSONs | "
        f"{len(crate_apis)} pure-Vector API crates | {len(course_parser.quiz_items)} course quiz items | "
        f"{len(search_items)} search entries | 0 HTML DOM UI | 0 DIR-01/banned violations"
    )


def main() -> int:
    global VERSION, RELEASE_TAG
    ap = argparse.ArgumentParser(description="Build 100% Pure-VectorUX GitHub Pages portal.")
    ap.add_argument("--doc-dir", type=Path, default=ROOT / "target" / "doc", help="Optional cargo doc directory (compat flag)")
    ap.add_argument("--out", type=Path, default=ROOT / "_site", help="Destination static site directory")
    ap.add_argument("--version", type=str, default=None, help="Explicit release version tag (defaults to live GitHub Release API / git tags)")
    args = ap.parse_args()
    if args.version:
        VERSION, RELEASE_TAG = resolve_release_version(args.version)
    build_site(args.doc_dir.resolve(), args.out.resolve())
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
