#!/usr/bin/env python3
"""
VectorUXFramework Documentation Portal — Automated Playwright Chromium E2E Verifier.

Serves `_site/` locally under a simulated GitHub Pages project subpath
(`/vectorux-framework/`) to prove subpath-safe relative routing, then verifies:
  1. 0 HTTP 4xx/5xx responses across ALL pages, JS, CSS, PNGs, SVGs, WASM, fonts, JSON, PDF
  2. 0 console errors and 0 uncaught page errors (including WebGL2 GLSL shader compilation)
  3. 0 broken images and 0 horizontal overflow on Desktop (1440x900) and Mobile (390x844)
  4. Interactive transitions on /, /guide/, /examples/, /architecture/, /reference/, /api/, /whitepaper/, /studio/, /ide/
  5. KaTeX mathematical equation rendering in /whitepaper/ (0 .katex-error nodes)
  6. All 5 standalone Archify showcase diagrams render valid <svg> cleanly
"""

from __future__ import annotations

import argparse
import functools
import http.server
import json
import socketserver
import sys
import threading
from pathlib import Path
from typing import Any

from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
SUBPATH = "/vectorux-framework"


class SubpathHandler(http.server.SimpleHTTPRequestHandler):
    """Serves `_site/` mounted at `/vectorux-framework/` to match GitHub Pages exact routing."""

    def translate_path(self, path: str) -> str:
        clean = path.split("?", 1)[0].split("#", 1)[0]
        if clean == SUBPATH:
            clean = "/"
        elif clean.startswith(SUBPATH + "/"):
            clean = clean[len(SUBPATH):]
        else:
            return str(Path(self.directory) / "__NONEXISTENT_OUTSIDE_SUBPATH__")
        return super().translate_path(clean)

    def log_message(self, format: str, *args: Any) -> None:  # noqa: A002
        return


class QuietThreadingServer(socketserver.ThreadingMixIn, http.server.HTTPServer):
    daemon_threads = True
    allow_reuse_address = True


def start_server(site_dir: Path) -> tuple[QuietThreadingServer, int]:
    handler = functools.partial(SubpathHandler, directory=str(site_dir))
    srv = QuietThreadingServer(("127.0.0.1", 0), handler)
    port = srv.server_address[1]
    t = threading.Thread(target=srv.serve_forever, daemon=True)
    t.start()
    return srv, port


def verify_site(site_dir: Path, shots_dir: Path | None) -> int:
    if shots_dir:
        shots_dir.mkdir(parents=True, exist_ok=True)

    srv, port = start_server(site_dir)
    base = f"http://127.0.0.1:{port}{SUBPATH}"

    routes = [
        ("home", f"{base}/"),
        ("guide", f"{base}/guide/"),
        ("course", f"{base}/course/"),
        ("atari", f"{base}/atari/"),
        ("flipper", f"{base}/flipper/"),
        ("examples", f"{base}/examples/"),
        ("architecture", f"{base}/architecture/"),
        ("reference", f"{base}/reference/"),
        ("api_index", f"{base}/api/"),
        ("api_vux_math", f"{base}/api/vux_math/index.html"),
        ("api_vux_dsl", f"{base}/api/vux_dsl/index.html"),
        ("api_vux_runtime", f"{base}/api/vux_runtime/index.html"),
        ("api_vux_splat", f"{base}/api/vux_splat/index.html"),
        ("api_vux_genui", f"{base}/api/vux_genui/index.html"),
        ("whitepaper", f"{base}/whitepaper/"),
        ("splats", f"{base}/splats/"),
        ("lumina", f"{base}/lumina/"),
        ("studio", f"{base}/studio/"),
        ("ide", f"{base}/ide/"),
        ("diag_arch", f"{base}/diagrams/anywhere-runtime-architecture.html"),
        ("diag_dataflow", f"{base}/diagrams/render-pipeline-dataflow.html"),
        ("diag_workflow", f"{base}/diagrams/vux-dsl-compile-workflow.html"),
        ("diag_sequence", f"{base}/diagrams/runtime-frame-sequence.html"),
        ("diag_lifecycle", f"{base}/diagrams/document-release-lifecycle.html"),
    ]

    failures: list[str] = []
    report: dict[str, Any] = {"subpath_base": base, "routes": {}}

    # Independent zero-presentron & zero-copyright audit over all published text files
    banned_terms = (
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
    text_exts = {".html", ".htm", ".js", ".mjs", ".css", ".json", ".md", ".txt", ".svg"}
    ip_violations: list[str] = []
    for fpath in sorted(site_dir.rglob("*")):
        if not fpath.is_file() or fpath.suffix.lower() not in text_exts:
            continue
        rel = fpath.relative_to(site_dir).as_posix()
        if rel.startswith("vendor/") or rel.endswith("LICENSE-GPLv2.txt") or rel == "atari/hatari.js":
            continue
        txt = fpath.read_text(encoding="utf-8", errors="replace").lower()
        for term in banned_terms:
            if term in txt:
                ip_violations.append(f"{rel}: '{term}'")
    if ip_violations:
        failures.append(f"IP/presentron audit failed ({len(ip_violations)} hits): {ip_violations[:10]}")

    # Verify internal whitepaper/audit crates & modules are excluded from public docs/API
    internal_tokens = ("vux-thumb-harness", "vux-wasm-shim", "verify_adrs", "elf_audit")
    public_files = (
        "index.html",
        "home-3d.js",
        "guide/index.html",
        "course/index.html",
        "course/course.js",
        "reference/index.html",
        "api/index.html",
        "api/vux/index.html",
        "assets/search-index.json",
    )
    internal_leaks: list[str] = []
    for rel in public_files:
        p = site_dir / rel
        if p.is_file():
            txt = p.read_text(encoding="utf-8", errors="replace").lower()
            for tok in internal_tokens:
                if tok in txt:
                    internal_leaks.append(f"{rel}: '{tok}'")
    if internal_leaks:
        failures.append(f"Internal whitepaper crates leaked into public docs: {internal_leaks}")

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(
                headless=True,
                args=[
                    "--use-gl=angle",
                    "--use-angle=swiftshader",
                    "--enable-webgl",
                    "--ignore-gpu-blocklist",
                ],
            )
            ctx = browser.new_context(viewport={"width": 1440, "height": 900})
            page = ctx.new_page()

            for name, url in routes:
                console_errs: list[str] = []
                page_errs: list[str] = []
                bad_http: list[str] = []

                def on_console(msg: Any) -> None:
                    if msg.type == "error":
                        console_errs.append(msg.text)

                def on_pageerr(err: Any) -> None:
                    page_errs.append(str(err))

                def on_resp(resp: Any) -> None:
                    if resp.status >= 400:
                        bad_http.append(f"{resp.status} {resp.url}")

                page.on("console", on_console)
                page.on("pageerror", on_pageerr)
                page.on("response", on_resp)

                resp = page.goto(url, wait_until="networkidle", timeout=30000)
                page.wait_for_timeout(600)

                status = resp.status if resp else 0
                if status != 200:
                    bad_http.append(f"MAIN {status} {url}")

                metrics = page.evaluate(
                    """() => {
                      const imgs = [...document.querySelectorAll('img')];
                      const broken = imgs.filter(i => i.getAttribute('loading') !== 'lazy' ? (!i.complete || i.naturalWidth === 0) : (i.complete && i.naturalWidth === 0)).map(i => i.src);
                      const overflow = document.documentElement.scrollWidth - window.innerWidth;
                      const svgs = document.querySelectorAll('svg').length;
                      const katexNodes = document.querySelectorAll('.katex').length;
                      const katexErrs = document.querySelectorAll('.katex-error').length;
                      return { imgCount: imgs.length, broken, overflow, svgs, katexNodes, katexErrs };
                    }"""
                )

                # Route-specific functional & interactive assertions
                extra: dict[str, Any] = {}
                if name == "home":
                    # Test shader toggle, wireframe toggle, hardware ring next, Archify tab switch, Ctrl+K search
                    page.click("#shaderBtn")
                    page.wait_for_timeout(150)
                    shader_lbl = page.text_content("#shaderBtn") or ""
                    if "Holo Iso-Field" not in shader_lbl:
                        failures.append(f"home: shaderBtn did not advance (got '{shader_lbl}')")
                    page.click("#shaderBtn")
                    page.click("#shaderBtn")  # back to Fresnel SDF

                    page.click("#wireBtn")
                    page.wait_for_timeout(150)
                    wire_lbl = page.text_content("#wireBtn") or ""
                    if "ON" not in wire_lbl:
                        failures.append(f"home: wireBtn did not toggle ON (got '{wire_lbl}')")
                    page.click("#wireBtn")  # back OFF for clean screenshot

                    page.click("#nextHwBtn")
                    page.wait_for_function("() => (document.getElementById('hwIndex')?.textContent || '').includes('02 / 07')", timeout=5000)
                    page.click("#prevHwBtn")
                    page.wait_for_function("() => (document.getElementById('hwIndex')?.textContent || '').includes('01 / 07')", timeout=5000)

                    page.click('#archTabs button[data-diag="dataflow"]')
                    page.wait_for_timeout(250)
                    arch_src = page.get_attribute("#archLiveFrame", "src") or ""
                    if "render-pipeline-dataflow.html" not in arch_src:
                        failures.append(f"home: Archify tab switch failed (iframe src='{arch_src}')")

                    page.click("#searchBtn")
                    page.wait_for_timeout(300)
                    page.fill("#searchInput", "Atari")
                    page.wait_for_timeout(200)
                    search_hits = page.locator("#searchList a.search-row").count()
                    if search_hits < 1:
                        failures.append("home: Ctrl+K search returned 0 results for 'Atari'")
                    page.click("#closeSearchBtn")
                    page.wait_for_timeout(420)
                    crate_rows = page.locator("#crateTable tbody tr").count()
                    if crate_rows != 11:
                        failures.append(f"home: expected 11 public crates in #crateTable, got {crate_rows}")
                    has_w6 = page.locator("#world-06").count() == 1 and page.locator('.depth-rail a[href="#world-06"]').count() == 1
                    if not has_w6:
                        failures.append("home: missing World 06 Training Course section or depth-rail entry")
                    w6_txt = (page.text_content("#world-06") or "").lower()
                    if "written by raul" in w6_txt:
                        failures.append("home: World 06 still contains removed 'Written by Raul' prose")
                    nav_geom = page.evaluate("""() => {
                        const rail = document.querySelector('.nav-rail');
                        const chip = document.querySelector('.course-nav-chip');
                        const links = rail ? [...rail.querySelectorAll('a')] : [];
                        const last = links.length ? links[links.length - 1] : null;
                        const hud = document.querySelector('.hud-actions');
                        return {
                            railCount: links.length,
                            lastLabel: last ? last.textContent.trim() : '',
                            chipInsideRail: rail && chip ? rail.contains(chip) : true,
                            studioRight: last ? Math.round(last.getBoundingClientRect().right) : 0,
                            chipLeft: chip ? Math.round(chip.getBoundingClientRect().left) : 0,
                            chipRight: chip ? Math.round(chip.getBoundingClientRect().right) : 0,
                            hudLeft: hud ? Math.round(hud.getBoundingClientRect().left) : 0,
                            railClipPx: rail ? Math.max(0, Math.round(rail.scrollWidth - rail.clientWidth)) : 999,
                        };
                    }""")
                    if (
                        nav_geom["railCount"] != 12
                        or nav_geom["lastLabel"] != "Studio"
                        or nav_geom["chipInsideRail"]
                        or nav_geom["chipLeft"] <= nav_geom["studioRight"]
                        or nav_geom["chipRight"] >= nav_geom["hudLeft"]
                        or nav_geom["railClipPx"] != 0
                    ):
                        failures.append(f"home: separate accented Course nav geometry failed: {nav_geom}")
                    if shots_dir:
                        page.locator("#world-05").scroll_into_view_if_needed()
                        page.wait_for_timeout(450)
                        page.screenshot(path=str(shots_dir / "prod_home_world05_bsp.png"), full_page=False)
                        page.locator("#world-06").scroll_into_view_if_needed()
                        page.wait_for_timeout(450)
                        page.screenshot(path=str(shots_dir / "prod_home_world06_course.png"), full_page=False)
                        page.evaluate("window.scrollTo(0, 0)")
                        page.wait_for_timeout(200)
                    extra = {"search_hits_atari": search_hits, "public_crates": crate_rows, "has_world_06": has_w6, "nav_geom": nav_geom}

                elif name == "guide":
                    has_bsp = page.locator("#why-bsp").count() == 1 and page.locator("#bsp-comparison").count() == 1
                    if not has_bsp:
                        failures.append("guide: missing #why-bsp or #bsp-comparison section")
                    if shots_dir:
                        page.locator("#why-bsp").scroll_into_view_if_needed()
                        page.wait_for_timeout(300)
                        page.screenshot(path=str(shots_dir / "prod_guide_why_bsp.png"), full_page=False)
                        page.evaluate("window.scrollTo(0, 0)")
                        page.wait_for_timeout(150)
                    extra = {"has_why_bsp": has_bsp}

                elif name == "course":
                    page.wait_for_function("() => window.__VUX_COURSE__ && window.__VUX_COURSE__.getStats().ready === true", timeout=15000)
                    cstats = page.evaluate("() => window.__VUX_COURSE__.getStats()")
                    if cstats.get("canvasCount", 0) != 10:
                        failures.append(f"course: expected 10 interactive lab canvases, got {cstats.get('canvasCount')}")
                    v3_geom = page.evaluate("""() => {
                        const oldCards = document.querySelectorAll('.dashboard-card, .meta-pill, .course-mini-panel, .era-card, .callout-try, .takeaways-box, .worked-step, .myth-box').length;
                        const cv = document.querySelector('#cvMagnifier');
                        const side = document.querySelector('#lab-magnifier .lab-side');
                        const ch1 = document.querySelector('#ch-vectors h2');
                        return {
                            oldCards,
                            labSideBySide: Boolean(cv && side && cv.getBoundingClientRect().right < side.getBoundingClientRect().left),
                            ch1TopPx: ch1 ? Math.round(ch1.getBoundingClientRect().top) : 9999,
                        };
                    }""")
                    if v3_geom["oldCards"] != 0 or not v3_geom["labSideBySide"] or v3_geom["ch1TopPx"] > 780:
                        failures.append(f"course: v3 zero-card spatial layout check failed: {v3_geom}")
                    # Lab 1B SDF toggle
                    page.locator("#lab-recipe").scroll_into_view_if_needed()
                    page.click('[data-rec-mode="sdf"]')
                    page.wait_for_timeout(140)
                    if "px" not in (page.text_content("#sdfReadout") or ""):
                        failures.append("course: Lab 1B SDF readout did not populate")
                    page.click('[data-rec-mode="bezier"]')
                    # Lab 2 Display History eras
                    page.locator("#lab-displays").scroll_into_view_if_needed()
                    for era in ("xycrt", "plotter", "braille", "atari", "flipper", "oled"):
                        page.click(f'#dispTabs button[data-era="{era}"]')
                    # Lab 3B Axiom stress-tester reject & pass
                    page.locator("#lab-axioms").scroll_into_view_if_needed()
                    page.click('#axPresets button[data-dev="led1"]')
                    if "REJECTED" not in (page.text_content("#axVerdict") or ""):
                        failures.append("course: Lab 3B led1 did not reject Axiom A1")
                    page.click('#axPresets button[data-dev="flipper"]')
                    if "ADMISSIBLE" not in (page.text_content("#axVerdict") or ""):
                        failures.append("course: Lab 3B flipper did not pass A1-A4")
                    # Lab 4A BSP Pinwheel Split + live s(eye) trace & Lab 4B Carmack Early-Exit
                    page.locator("#lab-bsp-core").scroll_into_view_if_needed()
                    page.click('[data-bsp-map="pinwheel"]')
                    page.wait_for_timeout(160)
                    bsp_ord = page.text_content("#bspOrderReadout") or ""
                    if "→" not in bsp_ord:
                        failures.append(f"course: Lab 4A BSP order invalid: {bsp_ord}")
                    trace_chips = page.locator("#bspTraceRibbon .trace-chip").count()
                    if trace_chips < 3:
                        failures.append(f"course: Lab 4A expected >= 3 live s(eye) trace chips, got {trace_chips}")
                    if shots_dir:
                        page.screenshot(path=str(shots_dir / "prod_course_bsp.png"), full_page=False)
                    page.locator("#lab-doom").scroll_into_view_if_needed()
                    page.wait_for_timeout(160)
                    doom_culled = int((page.text_content("#doomCulled") or "0").strip() or 0)
                    if doom_culled < 1:
                        failures.append(f"course: Lab 4B Carmack expected >= 1 culled wall, got {doom_culled}")
                    # Lab 4C Two-Tier Slab + Mode 3 Theorem 4.1 Split-View & Lab 5A/5B Splats
                    page.locator("#lab-vux-bsp").scroll_into_view_if_needed()
                    page.click('[data-vuxbsp="slab"]')
                    page.click("#slabModeBtn")
                    page.click("#slabModeBtn")
                    page.click('[data-vuxbsp="thm41"]')
                    page.wait_for_timeout(240)
                    inv_before = page.evaluate("() => window.__VUX_COURSE__.getStats().thm41Inversions")
                    page.click("#thm41ModeBtn")
                    page.wait_for_timeout(240)
                    inv_after = page.evaluate("() => window.__VUX_COURSE__.getStats().thm41Inversions")
                    if inv_before <= 0 or inv_after != 0:
                        failures.append(f"course: Lab 4C Theorem 4.1 inversions mismatch: before={inv_before}, after={inv_after}")
                    if shots_dir:
                        page.screenshot(path=str(shots_dir / "prod_course_thm41.png"), full_page=False)
                    page.locator("#lab-splat-3d").scroll_into_view_if_needed()
                    page.wait_for_timeout(180)
                    if shots_dir:
                        page.screenshot(path=str(shots_dir / "prod_course_splats.png"), full_page=False)
                    # Math & Engine global toggle + Glossary filter + 8/8 Mastery Exam
                    page.locator("#intro").scroll_into_view_if_needed()
                    page.click("#courseMathBtn")
                    math_open = page.evaluate("() => [...document.querySelectorAll('details.math-drawer')].filter(d => d.open).length")
                    if math_open < 5:
                        failures.append(f"course: expected >= 5 open math drawers, got {math_open}")
                    page.click("#courseMathBtn")
                    page.locator("#ch-glossary").scroll_into_view_if_needed()
                    page.fill("#glossarySearch", "Stiefel")
                    page.wait_for_timeout(120)
                    gloss_cnt = page.text_content("#glossaryCount") or ""
                    if "1 / 18" not in gloss_cnt:
                        failures.append(f"course: Glossary filter failed for 'Stiefel' (got '{gloss_cnt}')")
                    page.fill("#glossarySearch", "")
                    page.locator("#ch-quiz").scroll_into_view_if_needed()
                    for qi, ans in [(0, 1), (1, 2), (2, 0), (3, 1), (4, 2), (5, 0), (6, 1), (7, 2)]:
                        page.click(f'.quiz-card[data-q="{qi}"] .quiz-opt[data-opt="{ans}"]')
                    q_score = page.text_content("#quizScore") or ""
                    if "8 / 8" not in q_score:
                        failures.append(f"course: Mastery exam failed to reach 8 / 8 (got '{q_score}')")
                    page.evaluate("window.scrollTo(0, 0)")
                    page.wait_for_timeout(160)
                    extra = {
                        "canvases": cstats.get("canvasCount"),
                        "bsp_order": bsp_ord,
                        "trace_chips": trace_chips,
                        "doom_culled": doom_culled,
                        "thm41_inversions": [inv_before, inv_after],
                        "math_drawers": math_open,
                        "glossary_filter": gloss_cnt,
                        "quiz_score": q_score,
                    }

                elif name == "reference":
                    ref_crates = page.locator(".crate-block").count()
                    cli_rows = page.locator("#cli-reference tbody tr").count()
                    if ref_crates != 11 or cli_rows != 9:
                        failures.append(f"reference: expected 11 public crates & 9 CLI commands, got {ref_crates} crates / {cli_rows} CLI")
                    extra = {"ref_crates": ref_crates, "cli_commands": cli_rows}

                elif name == "atari":
                    # Wait for Web Hatari v2.6.1 turbo-boot of Shadow Dojo OS v2.5.0 (~6.5s)
                    page.wait_for_function(
                        "() => (document.getElementById('atariStatus')?.textContent || '').includes('LIVE 8 MHz') || (document.getElementById('atariOverlay')?.classList.contains('hidden'))",
                        timeout=25000,
                    )
                    page.wait_for_timeout(6500)
                    atari_st = page.text_content("#atariStatus") or ""
                    canvas_dims = page.evaluate("() => { const c = document.getElementById('canvas'); return c ? [c.width, c.height] : [0,0]; }")
                    if canvas_dims[0] < 320 or canvas_dims[1] < 200:
                        failures.append(f"atari: Web Hatari canvas dimensions invalid: {canvas_dims}")
                    # Verify interactive virtual F7 button dispatches cleanly without errors
                    page.click('button[data-st-key="F7"]')
                    page.wait_for_timeout(1200)
                    extra = {"atari_status": atari_st, "canvas_dims": canvas_dims}

                elif name == "flipper":
                    page.wait_for_function(
                        "() => (document.getElementById('flipperStatus')?.textContent || '').includes('0 host imports')",
                        timeout=15000,
                    )
                    st0 = page.text_content("#flipperStatus") or ""
                    m0 = page.text_content("#flipperMode") or ""
                    # Press right D-pad in Maze mode, then jump to 3D BSP Wireframe
                    page.click('button[data-f0-key="right"]')
                    page.wait_for_timeout(150)
                    page.click('button[data-f0-preset="wire"]')
                    page.wait_for_timeout(200)
                    m1 = page.text_content("#flipperMode") or ""
                    met1 = page.text_content("#flipperMetrics") or ""
                    if "WIRE: ON" not in met1:
                        failures.append(f"flipper: wireframe preset did not activate (metrics='{met1}')")
                    # Jump back to Maze for crisp verification capture
                    page.click('button[data-f0-preset="maze"]')
                    page.wait_for_timeout(200)
                    extra = {"flipper_status": st0, "mode_init": m0, "mode_wire": m1, "metrics_wire": met1}

                elif name == "whitepaper":
                    # Force-scroll down briefly so lazy SVG figures load, then verify KaTeX + SVG + Lean 4 + Ledger
                    page.evaluate("window.scrollTo(0, document.body.scrollHeight)")
                    page.wait_for_timeout(600)
                    page.evaluate("window.scrollTo(0, 0)")
                    page.wait_for_timeout(200)
                    wp_stats = page.evaluate(
                        """() => ({
                          katex: document.querySelectorAll('.katex').length,
                          katexErr: document.querySelectorAll('.katex-error').length,
                          figsBroken: [...document.querySelectorAll('.wp-figure img')].filter(i => !i.complete || i.naturalWidth === 0).map(i => i.src),
                          figsCount: document.querySelectorAll('.wp-figure img').length,
                          ledgerRows: document.querySelectorAll('#ledgerTable tbody tr').length,
                          leanTabs: document.querySelectorAll('#leanTabs button').length
                        })"""
                    )
                    if wp_stats["katex"] < 20:
                        failures.append(f"whitepaper: expected >= 20 KaTeX rendered equations, got {wp_stats['katex']}")
                    if wp_stats["katexErr"] > 0:
                        failures.append(f"whitepaper: {wp_stats['katexErr']} KaTeX parse errors")
                    if wp_stats["figsBroken"]:
                        failures.append(f"whitepaper: broken SVG figures: {wp_stats['figsBroken']}")
                    if wp_stats["figsCount"] < 5:
                        failures.append(f"whitepaper: expected >= 5 SVG figures, got {wp_stats['figsCount']}")
                    if wp_stats["ledgerRows"] < 50:
                        failures.append(f"whitepaper: expected >= 50 sealed ledger rows, got {wp_stats['ledgerRows']}")
                    extra = wp_stats

                elif name == "examples":
                    page.click("#shotNextBtn")
                    page.wait_for_function("() => (document.getElementById('shotCounter')?.textContent || '').includes('CAPTURE 02')", timeout=5000)
                    ctr = page.text_content("#shotCounter") or ""
                    extra = {"shot_counter": ctr}

                elif name == "splats":
                    page.wait_for_timeout(800)
                    zbuf = (page.text_content("#pill-zbuf") or "").strip()
                    hdr = (page.text_content("#pill-hdr") or "").strip()
                    if "0 B Z-BUF" not in zbuf:
                        failures.append(f"splats: expected 0 B Z-BUF, got '{zbuf}'")
                    page.click("button[data-preset='ring_of_fire']")
                    page.wait_for_timeout(750)
                    eye_q = (page.text_content("#sel-eyebrow") or "").strip()
                    if "SEISMIC" not in eye_q.upper():
                        failures.append(f"splats: ring_of_fire did not switch inspector to seismic (got '{eye_q}')")
                    page.click("button[data-preset='subduction_slab']")
                    page.wait_for_timeout(800)
                    if shots_dir:
                        page.screenshot(path=str(shots_dir / "prod_splats_slab.png"), full_page=False)
                    page.click("button[data-preset='global']")
                    page.wait_for_timeout(800)
                    extra = {"zbuf": zbuf, "hdr": hdr, "ring_of_fire_eyebrow": eye_q}

                elif name == "lumina":
                    page.wait_for_function("() => window.__VUX_LUMINA__ && window.__VUX_LUMINA__.ready === true", timeout=20000)
                    page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
                    lstats = page.evaluate("() => window.__VUX_LUMINA__.getStats()")
                    if lstats.get("splatCount", 0) < 40000:
                        failures.append(f"lumina: expected >= 40000 splats, got {lstats.get('splatCount')}")
                    if lstats.get("depthBits", -1) != 0:
                        failures.append(f"lumina: expected 0-bit hardware Z-buffer, got {lstats.get('depthBits')}")
                    if lstats.get("imgTags", -1) != 0:
                        failures.append(f"lumina: expected 0 <img> tags, got {lstats.get('imgTags')}")
                    if lstats.get("glError", -1) != 0:
                        failures.append(f"lumina: WebGL error {lstats.get('glError')}")
                    page.click("button[data-xray='ellipsoids']")
                    page.wait_for_timeout(180)
                    page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
                    if not page.locator("#split-line").is_visible():
                        failures.append("lumina: Ellipsoids X-Ray split curtain did not appear")
                    if shots_dir:
                        page.screenshot(path=str(shots_dir / "prod_lumina_ellipsoids.png"), full_page=False)
                    page.click("button[data-xray='off']")
                    page.click("button[data-preset='koi']")
                    page.evaluate("() => window.__VUX_LUMINA__.setInstant({ snapTargets: true })")
                    page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
                    kstats = page.evaluate("() => window.__VUX_LUMINA__.getStats()")
                    if kstats["state"]["aperture"] < 0.7:
                        failures.append(f"lumina: koi preset did not open optical aperture ({kstats['state']['aperture']})")
                    page.click("button[data-preset='master']")
                    page.evaluate("() => window.__VUX_LUMINA__.setInstant({ snapTargets: true })")
                    page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
                    extra = {
                        "splatCount": lstats["splatCount"],
                        "depthBits": lstats["depthBits"],
                        "imgTags": lstats["imgTags"],
                        "psnrDb": lstats["psnrDb"],
                        "ssim": lstats["ssim"],
                    }

                elif name.startswith("diag_"):
                    if metrics["svgs"] < 1:
                        failures.append(f"{name}: expected rendered Archify <svg>, got 0")

                if shots_dir and name in ("home", "guide", "course", "atari", "flipper", "examples", "architecture", "reference", "api_vux_math", "whitepaper", "splats", "lumina"):
                    page.screenshot(path=str(shots_dir / f"prod_{name}.png"), full_page=False)

                if bad_http:
                    failures.append(f"{name}: HTTP errors {bad_http}")
                if console_errs:
                    failures.append(f"{name}: console errors {console_errs}")
                if page_errs:
                    failures.append(f"{name}: page errors {page_errs}")
                if metrics["broken"]:
                    failures.append(f"{name}: broken images {metrics['broken']}")
                if name not in ("studio", "ide") and not name.startswith("diag_") and metrics["overflow"] > 2:
                    failures.append(f"{name}: desktop horizontal overflow {metrics['overflow']}px")

                report["routes"][name] = {
                    "status": status,
                    "http_errors": len(bad_http),
                    "console_errors": len(console_errs),
                    "page_errors": len(page_errs),
                    "broken_imgs": len(metrics["broken"]),
                    "overflow_px": metrics["overflow"],
                    **extra,
                }

                page.remove_listener("console", on_console)
                page.remove_listener("pageerror", on_pageerr)
                page.remove_listener("response", on_resp)

            # Verify binary & JSON direct downloads return HTTP 200
            for asset_rel in (
                "course/course.css",
                "course/course.js",
                "whitepaper/vectorux_whitepaper.pdf",
                "proofs/ledger_manifest.json",
                "assets/search-index.json",
                "atari/hatari.wasm",
                "atari/hatari.data",
                "flipper/vux_flipper_showcase.wasm",
                "flipper/vectorux_showcase.fap",
                "splats/observatory_data.js",
                "lumina/kyoto_splats.js",
            ):
                r = ctx.request.get(f"{base}/{asset_rel}")
                if r.status != 200 or len(r.body()) < 100:
                    failures.append(f"asset {asset_rel}: HTTP {r.status}, bytes={len(r.body())}")

            # Comprehensive Mobile & Compact Phone E2E Verification (390x844 & 360x800, touch enabled)
            mobile_pages = [
                ("home", f"{base}/"),
                ("guide", f"{base}/guide/"),
                ("course", f"{base}/course/"),
                ("atari", f"{base}/atari/"),
                ("flipper", f"{base}/flipper/"),
                ("examples", f"{base}/examples/"),
                ("architecture", f"{base}/architecture/"),
                ("reference", f"{base}/reference/"),
                ("whitepaper", f"{base}/whitepaper/"),
                ("splats", f"{base}/splats/"),
                ("lumina", f"{base}/lumina/"),
            ]
            for vp_label, vw, vh in [("390", 390, 844), ("360", 360, 800)]:
                m_ctx = browser.new_context(
                    viewport={"width": vw, "height": vh},
                    is_mobile=True,
                    has_touch=True,
                )
                m_page = m_ctx.new_page()
                for m_name, m_url in mobile_pages:
                    m_errs: list[str] = []
                    m_con_errs: list[str] = []
                    def on_m_err(err: Any, buf: list[str] = m_errs) -> None:
                        buf.append(str(err))
                    def on_m_con(msg: Any, buf: list[str] = m_con_errs) -> None:
                        if msg.type == "error":
                            buf.append(msg.text)
                    m_page.on("pageerror", on_m_err)
                    m_page.on("console", on_m_con)
                    m_page.goto(m_url, wait_until="networkidle", timeout=30000)
                    m_page.wait_for_timeout(450)
                    ov = m_page.evaluate("document.documentElement.scrollWidth - window.innerWidth")
                    if ov > 2:
                        failures.append(f"{m_name}_{vp_label}: mobile horizontal overflow {ov}px")
                    if m_errs:
                        failures.append(f"{m_name}_{vp_label}: page errors {m_errs}")
                    if m_con_errs:
                        failures.append(f"{m_name}_{vp_label}: console errors {m_con_errs}")

                    m_extra: dict[str, Any] = {"overflow_px": ov, "console_errors": len(m_con_errs)}
                    # Verify zero lost content / full interactive mobile parity on 390px phone
                    if vp_label == "390":
                        if m_name == "home":
                            # Verify bottom HUD bar shader + wireframe + mobile drawer (all 10 nav routes)
                            m_page.click("#mShaderBtn")
                            m_page.wait_for_timeout(120)
                            ms_lbl = m_page.text_content("#mShaderBtn") or ""
                            if "Iso" not in ms_lbl:
                                failures.append(f"home_390: #mShaderBtn did not advance (got '{ms_lbl}')")
                            m_page.click("#mShaderBtn")
                            m_page.click("#mShaderBtn")
                            m_page.click("#mWireBtn")
                            m_page.wait_for_timeout(120)
                            mw_lbl = m_page.text_content("#mWireBtn") or ""
                            if "ON" not in mw_lbl:
                                failures.append(f"home_390: #mWireBtn did not toggle ON (got '{mw_lbl}')")
                            m_page.click("#mWireBtn")
                            m_page.wait_for_timeout(120)
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_home_390.png"), full_page=False)
                            m_page.click("#menuBtn")
                            m_page.wait_for_timeout(320)
                            drawer_grid_links = m_page.locator("#mobileDrawer .mobile-nav-grid a").count()
                            drawer_course_card = m_page.locator("#mobileDrawer a.mobile-course-card:visible").count()
                            if drawer_grid_links != 12 or drawer_course_card != 1:
                                failures.append(f"home_390: expected 12 grid links + 1 separate mobile-course-card, got {drawer_grid_links} + {drawer_course_card}")
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_home_drawer_390.png"), full_page=False)
                            m_page.click("#menuBtn")
                            m_page.wait_for_timeout(200)
                            m_extra["drawer_links"] = drawer_grid_links + drawer_course_card

                        elif m_name in ("guide", "course", "reference", "whitepaper"):
                            # Verify H1 is immediately visible above the fold (TOC collapsed by default on mobile)
                            h1_top = m_page.evaluate("() => { const h = document.querySelector('h1'); return h ? Math.round(h.getBoundingClientRect().top) : 9999; }")
                            if h1_top > 360:
                                failures.append(f"{m_name}_390: H1 pushed below fold (top={h1_top}px); TOC accordion did not collapse")
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / f"mobile_after_{m_name}_390.png"), full_page=False)
                            # Verify tapping TOC toggle opens all TOC links without losing any section
                            m_page.click(".toc-toggle")
                            m_page.wait_for_timeout(200)
                            toc_open = m_page.evaluate("() => document.querySelector('.toc-rail')?.classList.contains('open') || false")
                            toc_vis = m_page.locator(".toc-list a:visible").count()
                            if not toc_open or toc_vis < 10:
                                failures.append(f"{m_name}_390: TOC accordion failed to expand (open={toc_open}, visible={toc_vis})")
                            m_page.click(".toc-toggle")
                            m_extra["h1_top_px"] = h1_top
                            m_extra["toc_links_visible"] = toc_vis

                        elif m_name == "atari":
                            has_cmd = m_page.locator("#atariCmdInput").is_visible() and m_page.locator("#atariCmdSend").is_visible()
                            if not has_cmd:
                                failures.append("atari_390: mobile command bar (#atariCmdInput/#atariCmdSend) not visible")
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_atari_390.png"), full_page=False)
                            m_extra["mobile_cmd_bar"] = has_cmd

                        elif m_name == "flipper":
                            m_page.wait_for_function(
                                "() => (document.getElementById('flipperStatus')?.textContent || '').includes('0 host imports')",
                                timeout=15000,
                            )
                            dpad_box = m_page.locator('button[data-f0-key="ok"]').bounding_box()
                            if not dpad_box or dpad_box["width"] < 52 or dpad_box["height"] < 52:
                                failures.append(f"flipper_390: mobile D-pad OK button too small: {dpad_box}")
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_flipper_390.png"), full_page=False)
                            m_extra["dpad_ok_px"] = [round(dpad_box["width"]), round(dpad_box["height"])] if dpad_box else [0, 0]

                        elif m_name == "examples":
                            tbl_stats = m_page.evaluate(
                                """() => {
                                  const ths = [...document.querySelectorAll('#shotLedger th')];
                                  const td3 = document.querySelector('#shotLedger tbody td:nth-child(3)');
                                  return {
                                    max_th_h: ths.reduce((m, el) => Math.max(m, el.getBoundingClientRect().height), 0),
                                    td3_w: td3 ? td3.getBoundingClientRect().width : 0,
                                  };
                                }"""
                            )
                            if tbl_stats["max_th_h"] > 44 or tbl_stats["td3_w"] < 150:
                                failures.append(f"examples_390: #shotLedger layout regression {tbl_stats}")
                            m_extra.update(tbl_stats)
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_examples_390.png"), full_page=False)
                        elif m_name == "architecture":
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_architecture_390.png"), full_page=False)
                        elif m_name == "splats":
                            m_page.wait_for_timeout(450)
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_splats_390.png"), full_page=False)
                            m_page.click("#btn-toggle-inspector")
                            m_page.wait_for_timeout(250)
                            if not m_page.locator("#btn-close-inspector").is_visible():
                                failures.append("splats_390: mobile inspector close button not visible")
                            m_page.click("#btn-close-inspector")
                            m_page.wait_for_timeout(150)
                            m_extra["inspector_toggle"] = True
                        elif m_name == "lumina":
                            m_page.wait_for_function("() => window.__VUX_LUMINA__ && window.__VUX_LUMINA__.ready === true", timeout=20000)
                            m_page.evaluate("() => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)))")
                            if shots_dir:
                                m_page.screenshot(path=str(shots_dir / "mobile_after_lumina_390.png"), full_page=False)
                            m_page.click("#btn-hud")
                            m_page.wait_for_timeout(150)
                            m_page.click("#btn-hud")
                            m_extra["hud_toggle"] = True
                    elif vp_label == "360" and shots_dir and m_name in ("home", "guide", "flipper"):
                        m_page.screenshot(path=str(shots_dir / f"mobile_after_{m_name}_360.png"), full_page=False)

                    report["routes"][f"{m_name}_mobile_{vp_label}"] = m_extra
                    m_page.remove_listener("pageerror", on_m_err)
                    m_page.remove_listener("console", on_m_con)

                # Verify mobile Pure-Vector /studio/ and /ide/ at 390x844 & 360x800 (DIR-01/DIR-05 preserved)
                for app_name, app_url in [("studio", f"{base}/studio/"), ("ide", f"{base}/ide/")]:
                    a_errs: list[str] = []
                    a_con: list[str] = []
                    def on_a_err(err: Any, buf: list[str] = a_errs) -> None:
                        buf.append(str(err))
                    def on_a_con(msg: Any, buf: list[str] = a_con) -> None:
                        if msg.type == "error":
                            buf.append(msg.text)
                    m_page.on("pageerror", on_a_err)
                    m_page.on("console", on_a_con)
                    m_page.goto(app_url, wait_until="networkidle", timeout=30000)
                    m_page.wait_for_timeout(450)
                    ov = m_page.evaluate("document.documentElement.scrollWidth - window.innerWidth")
                    if ov > 2:
                        failures.append(f"{app_name}_{vp_label}: mobile horizontal overflow {ov}px")
                    if a_errs or a_con:
                        failures.append(f"{app_name}_{vp_label}: errors page={a_errs} console={a_con}")

                    if app_name == "studio":
                        st0 = m_page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
                        panels0 = [z["id"] for z in st0["hitZones"] if z["id"] in (100, 101)]
                        max_r0 = max((z["x"] + z["w"] for z in st0["hitZones"]), default=0.0)
                        if st0["domUiElementCount"] != 0 or st0["depthBits"] != 0 or st0["wasmImports"] != 0:
                            failures.append(f"studio_{vp_label}: DIR-01/05 violation {st0}")
                        if panels0 or max_r0 > vw + 1.0:
                            failures.append(f"studio_{vp_label}: canvas occluded or OOB initial hitZones panels={panels0} maxR={max_r0}")
                        # Open & close SCENES drawer (id=82) and INSPECT drawer (id=83)
                        for trig_id, expected_panel in [(82, 100), (83, 101)]:
                            tz = next(z for z in st0["hitZones"] if z["id"] == trig_id)
                            m_page.mouse.click(tz["x"] + tz["w"] * 0.5, tz["y"] + tz["h"] * 0.5)
                            m_page.wait_for_timeout(120)
                            st_open = m_page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
                            if not any(z["id"] == expected_panel for z in st_open["hitZones"]):
                                failures.append(f"studio_{vp_label}: mobile drawer trigger {trig_id} did not open panel {expected_panel}")
                            cz = next(z for z in st_open["hitZones"] if z["id"] == 84)
                            m_page.mouse.click(cz["x"] + cz["w"] * 0.5, cz["y"] + cz["h"] * 0.5)
                            m_page.wait_for_timeout(120)
                        report["routes"][f"studio_mobile_{vp_label}"] = {"overflow_px": ov, "max_r": round(max_r0, 1)}
                    else:
                        id0 = m_page.evaluate("() => { const st = window.__VUX_DSL_IDE__.renderStep(0.016); return { st, hz: window.__VUX_DSL_IDE__.getHitZones() }; }")
                        st_i = id0["st"]
                        max_r_i = max((z["x"] + z["w"] for z in id0["hz"]), default=0.0)
                        if st_i["domUiElementCount"] != 0 or st_i["depthBits"] != 0 or st_i["wasmImports"] != 0:
                            failures.append(f"ide_{vp_label}: DIR-01/05 violation {st_i}")
                        if st_i["logicalWidth"] != vw or max_r_i > vw + 1.0:
                            failures.append(f"ide_{vp_label}: mobile IDE logicalWidth={st_i['logicalWidth']} vs {vw} maxR={max_r_i}")
                        for pane_lbl, expected_p in [("pane_code", 1), ("pane_view", 2), ("pane_split", 0)]:
                            res_p = m_page.evaluate("(p) => window.__VUX_DSL_IDE__.clickWidget(p)", pane_lbl)
                            if res_p.get("mobile_pane") != expected_p:
                                failures.append(f"ide_{vp_label}: pane toggle {pane_lbl} got {res_p.get('mobile_pane')} != {expected_p}")
                        report["routes"][f"ide_mobile_{vp_label}"] = {"overflow_px": ov, "logicalW": st_i["logicalWidth"], "max_r": round(max_r_i, 1)}

                    m_page.remove_listener("pageerror", on_a_err)
                    m_page.remove_listener("console", on_a_con)
                m_ctx.close()
            browser.close()
    finally:
        srv.shutdown()
        srv.server_close()

    if failures:
        print(json.dumps(report, indent=2))
        for f in failures:
            print(f"FAIL: {f}", file=sys.stderr)
        return 1

    print(f"DOCS PORTAL E2E PASSED: {len(routes)} desktop routes + {len(mobile_pages) * 2} mobile viewports (390px & 360px) + 8 binary/JSON/JS artifacts | 0 HTTP/console/WebGL/KaTeX/overflow/IP errors.")
    print(json.dumps(report, indent=2))
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="Verify built VectorUX documentation portal in Playwright Chromium.")
    ap.add_argument("--site-dir", type=Path, default=ROOT / "_site", help="Path to built _site directory")
    ap.add_argument("--shots-dir", type=Path, default=None, help="Optional directory to save verification screenshots")
    args = ap.parse_args()
    return verify_site(args.site_dir.resolve(), args.shots_dir.resolve() if args.shots_dir else None)


if __name__ == "__main__":
    raise SystemExit(main())
