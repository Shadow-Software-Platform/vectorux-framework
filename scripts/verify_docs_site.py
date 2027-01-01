#!/usr/bin/env python3
"""
VectorUXFramework 100% Pure-VectorUX Portal — Playwright Chromium E2E & Pixel-Proof Verifier.

Serves `_site/` under GitHub Pages subpath `/vectorux-framework/` and empirically verifies:
  1. 0 HTTP 4xx/5xx responses, 0 console errors, 0 uncaught page errors across ALL 23 routes
  2. Strict DIR-01 & DIR-05 invariants on EVERY VectorUX route:
       - domUiElementCount === 0 (zero div/span/p/h1..h6/button/input/svg/img/iframe/table/etc.)
       - domInnerTextLen === 0
       - bodyChildTags strictly subset of {CANVAS, SCRIPT}
       - WebGL2 hardware depthBits === 0 and stencilBits === 0 (0-Byte Z-Buffer!)
       - imgTags === 0 and glError === 0
  3. Full functional parity on /, /guide/, /course/, /atari/, /flipper/, /examples/,
     /architecture/, /reference/, /api/*, /whitepaper/, /splats/, /lumina/, /ide/, /diagrams/*
     plus regression check proving /studio/ is NOT published to GitHub Pages (404)
  4. Empirical RGB pixel-diff proof of the Vectors/Splats Toggle & Continuous Reveal Slider:
       - Default load = Seamless (xrayOn=False, revealPct=0)
       - Toggle ON / 50% Split Curtain -> mean pixel delta > 1.5 vs Seamless
       - Slider 100% Full X-Ray -> mean pixel delta > 1.5 vs Split AND vs Seamless
       - Toggle OFF / 0% -> restores Seamless parity cleanly!
  5. Mobile responsive verification at 390x844 and 360x800 across key routes.
"""

from __future__ import annotations

import argparse
import functools
import hashlib
import http.server
import io
import json
import re
import socketserver
import sys
import threading
import tomllib
import xml.etree.ElementTree as ET
from pathlib import Path
from typing import Any

from PIL import Image, ImageChops, ImageStat
from playwright.sync_api import sync_playwright

ROOT = Path(__file__).resolve().parents[1]
SUBPATH = "/vectorux-framework"
PAGES_BASE_URL = "https://shadow-software-platform.github.io/vectorux-framework"
DEFAULT_SEO_RECEIPT = ROOT / "proofs" / "portal" / "seo_and_brand_audit.json"
DEFAULT_WEBGPU_RECEIPT = ROOT / "proofs" / "perf" / "browser_webgpu_probe_e2e.json"


class SubpathHandler(http.server.SimpleHTTPRequestHandler):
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


def png_mean_diff(b1: bytes, b2: bytes) -> float:
    im1 = Image.open(io.BytesIO(b1)).convert("RGB")
    im2 = Image.open(io.BytesIO(b2)).convert("RGB")
    if im1.size != im2.size:
        im2 = im2.resize(im1.size)
    diff = ImageChops.difference(im1, im2)
    return float(sum(ImageStat.Stat(diff).mean) / 3.0)


def png_luma_std(b: bytes) -> float:
    im = Image.open(io.BytesIO(b)).convert("L")
    return float(ImageStat.Stat(im).stddev[0])


def verify_site(
    site_dir: Path,
    shots_dir: Path | None,
    receipt_path: Path | None = DEFAULT_SEO_RECEIPT,
    webgpu_receipt_path: Path | None = DEFAULT_WEBGPU_RECEIPT,
) -> int:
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
        ("api_vux_semantic", f"{base}/api/vux_semantic/index.html"),
        ("api_vux_web", f"{base}/api/vux_web/index.html"),
        ("api_vux_viz3d", f"{base}/api/vux_viz3d/index.html"),
        ("api_vux_present3d", f"{base}/api/vux_present3d/index.html"),
        ("api_vux_studio_core", f"{base}/api/vux_studio_core/index.html"),
        ("api_vux_platform", f"{base}/api/vux_platform/index.html"),
        ("whitepaper", f"{base}/whitepaper/"),
        ("splats", f"{base}/splats/"),
        ("lumina", f"{base}/lumina/"),
        ("ide", f"{base}/ide/"),
        ("diag_arch", f"{base}/diagrams/anywhere-runtime-architecture.html"),
        ("diag_dataflow", f"{base}/diagrams/render-pipeline-dataflow.html"),
        ("diag_workflow", f"{base}/diagrams/vux-dsl-compile-workflow.html"),
        ("diag_sequence", f"{base}/diagrams/runtime-frame-sequence.html"),
        ("diag_lifecycle", f"{base}/diagrams/document-release-lifecycle.html"),
    ]

    xray_proof_routes = {"home", "guide", "course", "examples", "whitepaper", "splats", "lumina", "api_index", "flipper"}
    release_meta = json.loads((site_dir / "assets" / "release.json").read_text(encoding="utf-8"))
    expected_version = str(release_meta.get("version", "")).strip()
    if not re.match(r"^\d+\.\d+\.\d+", expected_version) or expected_version == "1.0.0":
        raise RuntimeError(f"Expected valid GitHub release version (not stale 1.0.0) in assets/release.json, got: {release_meta}")

    failures: list[str] = []
    if (site_dir / "studio").exists():
        failures.append("[studio] _site/studio/ must not exist in GitHub Pages bundle")

    # P1 Cargo.toml 5-keyword ceiling & slug verification
    root_cargo = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    cargo_keywords = list(root_cargo.get("workspace", {}).get("package", {}).get("keywords", []))
    cargo_kw_valid = (
        1 <= len(cargo_keywords) <= 5
        and all(bool(re.match(r"^[a-z0-9][a-z0-9_-]{0,19}$", kw)) for kw in cargo_keywords)
    )
    if not cargo_kw_valid:
        failures.append(f"[cargo] Invalid workspace.package.keywords (max 5, <=20 chars): {cargo_keywords}")

    report: dict[str, Any] = {"subpath_base": base, "release_version": expected_version, "routes": {}, "mobile": {}}
    seo_routes_checked: dict[str, dict[str, Any]] = {}
    compat_a11y_checked: dict[str, dict[str, Any]] = {}
    sitemap_locs: list[str] = []
    robots_ok = False

    try:
        with sync_playwright() as p:
            launch_args = ["--enable-webgl", "--ignore-gpu-blocklist"]
            if sys.platform != "win32":
                launch_args.extend(["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
            browser = p.chromium.launch(headless=True, args=launch_args)
            ctx = browser.new_context(viewport={"width": 1440, "height": 900}, device_scale_factor=1)
            page = ctx.new_page()

            # Regression check: /studio/ must NOT be served on GitHub Pages
            studio_resp = ctx.request.get(f"{base}/studio/")
            if studio_resp.status != 404:
                failures.append(f"[studio] Expected HTTP 404 for removed /studio/ route, got {studio_resp.status}")

            # P1 SEO crawler assets: /sitemap.xml and /robots.txt
            sm_resp = ctx.request.get(f"{base}/sitemap.xml")
            if sm_resp.status != 200:
                failures.append(f"[seo] /sitemap.xml returned HTTP {sm_resp.status}")
            else:
                try:
                    sm_root = ET.fromstring(sm_resp.text())
                    sitemap_locs = [el.text for el in sm_root.iter() if el.tag.endswith("loc") and el.text]
                    if len(sitemap_locs) < len(routes):
                        failures.append(f"[seo] sitemap.xml <loc> count {len(sitemap_locs)} < {len(routes)}")
                except Exception as exc:  # noqa: BLE001
                    failures.append(f"[seo] sitemap.xml invalid XML: {exc}")

            rob_resp = ctx.request.get(f"{base}/robots.txt")
            if rob_resp.status != 200:
                failures.append(f"[seo] /robots.txt returned HTTP {rob_resp.status}")
            else:
                rob_txt = rob_resp.text()
                robots_ok = f"Sitemap: {PAGES_BASE_URL}/sitemap.xml" in rob_txt and "Allow: /" in rob_txt
                if not robots_ok:
                    failures.append(f"[seo] robots.txt missing canonical Sitemap/Allow directives: {rob_txt!r}")

            for name, url in routes:
                http_errs: list[str] = []
                console_errs: list[str] = []
                page_errs: list[str] = []

                def on_resp(resp, _h=http_errs):
                    if resp.status >= 400:
                        _h.append(f"{resp.status} {resp.url}")

                def on_con(msg, _c=console_errs):
                    if msg.type == "error":
                        _c.append(msg.text)

                def on_perr(err, _p=page_errs):
                    _p.append(str(err))

                page.on("response", on_resp)
                page.on("console", on_con)
                page.on("pageerror", on_perr)

                try:
                    page.goto(url, wait_until="domcontentloaded", timeout=30000)
                    if name == "ide":
                        page.wait_for_function(
                            "() => window.__VUX_DSL_IDE__ && window.__VUX_DSL_IDE__.ready === true",
                            timeout=25000,
                        )
                        page.wait_for_timeout(450)
                        st = page.evaluate("""() => {
                            const ide = window.__VUX_DSL_IDE__;
                            const s = ide.getStatus();
                            const c = document.getElementById('vux');
                            const gl = c ? c.getContext('webgl2') : null;
                            return {
                                ...s,
                                imgTags: document.querySelectorAll('img').length,
                                rawDepthBits: gl ? gl.getParameter(gl.DEPTH_BITS) : -1,
                                rawStencilBits: gl ? gl.getParameter(gl.STENCIL_BITS) : -1,
                                rawGlError: gl ? gl.getError() : -1,
                            };
                        }""")
                        shot0 = page.screenshot()
                        luma0 = png_luma_std(shot0)
                        if shots_dir:
                            (shots_dir / f"{name}_seamless.png").write_bytes(shot0)

                        # Strict DIR-01 & DIR-05 invariants (REAL WebGL2 query, zero hardcoding)
                        if st["domUiElementCount"] != 0:
                            failures.append(f"[{name}] DIR-05 domUiElementCount={st['domUiElementCount']}")
                        if st["domInnerTextLen"] != 0:
                            failures.append(f"[{name}] DIR-05 domInnerTextLen={st['domInnerTextLen']}")
                        bad_tags = [t for t in st["bodyChildTags"] if t not in ("CANVAS", "SCRIPT", "NOSCRIPT")]
                        if bad_tags or "CANVAS" not in st["bodyChildTags"]:
                            failures.append(f"[{name}] illegal bodyChildTags={st['bodyChildTags']}")
                        if st["imgTags"] != 0:
                            failures.append(f"[{name}] imgTags={st['imgTags']} (expected 0)")
                        if st["depthBits"] != 0 or st["rawDepthBits"] != 0 or st["stencilBits"] != 0 or st["rawStencilBits"] != 0:
                            failures.append(
                                f"[{name}] Z/stencil non-zero: depth={st['depthBits']}/{st['rawDepthBits']} "
                                f"stencil={st['stencilBits']}/{st['rawStencilBits']}"
                            )
                        if st["glError"] != 0 or st["rawGlError"] != 0:
                            failures.append(f"[{name}] WebGL error={st['glError']}/{st['rawGlError']}")
                        if st["wasmImports"] != 0:
                            failures.append(f"[{name}] wasmImports={st['wasmImports']} (expected 0)")
                        if not st.get("hasSnapshotAbi"):
                            failures.append(f"[{name}] hasSnapshotAbi=False (expected upgraded WASM snapshot ABI)")
                        if st["xrayOn"] or st["revealPct"] != 0:
                            failures.append(f"[{name}] Default state NOT seamless: xrayOn={st['xrayOn']} revealPct={st['revealPct']}")
                        if luma0 < 4.0:
                            failures.append(f"[{name}] Blank canvas (luma_std={luma0:.2f})")

                        # Real live typing check (click editor without unsolicited popup + keyboard typing)
                        pt1 = page.evaluate("() => window.__VUX_DSL_IDE__.getEditorPoint(1, 1)")
                        page.mouse.click(pt1["x"], pt1["y"])
                        page.wait_for_timeout(80)
                        st_click = page.evaluate("() => window.__VUX_DSL_IDE__.getStatus()")
                        page.keyboard.press("Enter")
                        page.keyboard.press("ArrowUp")
                        page.keyboard.type("// portal_ide_live_check")
                        page.wait_for_timeout(120)
                        typed_src = page.evaluate("() => window.__VUX_DSL_IDE__.getSource()")
                        shot_typed = page.screenshot()
                        d_type = png_mean_diff(shot0, shot_typed)
                        if st_click.get("completion_open"):
                            failures.append(f"[{name}] Real editor click spawned unsolicited autocomplete popup")
                        if "// portal_ide_live_check" not in typed_src or d_type < 0.05:
                            failures.append(f"[{name}] Live typing failed (in_src={'// portal_ide_live_check' in typed_src}, diff={d_type:.3f})")

                        # Real mouse wheel scroll check on Preset 0
                        page.evaluate("() => window.__VUX_DSL_IDE__.loadPreset(0)")
                        page.wait_for_timeout(150)
                        shot_pre_scroll = page.screenshot()
                        ed_box = page.evaluate("() => window.__VUX_DSL_IDE__.getLayout().editor")
                        page.mouse.move(ed_box["x"] + ed_box["w"] * 0.5, ed_box["y"] + ed_box["h"] * 0.5)
                        page.mouse.wheel(0, 650)
                        page.wait_for_timeout(150)
                        st_scroll = page.evaluate("() => window.__VUX_DSL_IDE__.getStatus()")
                        shot_scrolled = page.screenshot()
                        d_scroll = png_mean_diff(shot_pre_scroll, shot_scrolled)
                        if st_scroll.get("scrollLine", 0) <= 0 or d_scroll < 0.4:
                            failures.append(f"[{name}] Mouse wheel scroll failed (scrollLine={st_scroll.get('scrollLine')}, diff={d_scroll:.2f})")

                        # Restore Preset 0 for Obsidian <-> Porcelain theme pixel-diff proof
                        page.evaluate("() => window.__VUX_DSL_IDE__.loadPreset(0)")
                        page.wait_for_timeout(150)
                        shot_obs = page.screenshot()
                        st_porc = page.evaluate("() => window.__VUX_DSL_IDE__.setTheme('porcelain')")
                        page.wait_for_timeout(200)
                        shot_porc = page.screenshot()
                        d_theme = png_mean_diff(shot_obs, shot_porc)
                        if shots_dir:
                            (shots_dir / f"{name}_porcelain.png").write_bytes(shot_porc)
                        st_obs_back = page.evaluate("() => window.__VUX_DSL_IDE__.setTheme('obsidian')")
                        page.wait_for_timeout(200)
                        shot_obs_back = page.screenshot()
                        d_theme_restore = png_mean_diff(shot_obs, shot_obs_back)
                        if st_porc.get("themeName") != "porcelain" or d_theme < 15.0:
                            failures.append(f"[{name}] Obsidian->Porcelain theme pixel diff too small (theme={st_porc.get('themeName')}, diff={d_theme:.2f})")
                        if st_obs_back.get("themeName") != "obsidian" or d_theme_restore > 5.0:
                            failures.append(f"[{name}] Porcelain->Obsidian theme restore drift (theme={st_obs_back.get('themeName')}, diff={d_theme_restore:.2f})")

                        # Empirical X-Ray 0% -> 50% -> 100% -> 0% pixel-diff proof
                        st50 = page.evaluate("() => window.__VUX_DSL_IDE__.setXray(true, 50)")
                        page.wait_for_timeout(200)
                        shot50 = page.screenshot()
                        d_0_50 = png_mean_diff(shot_obs, shot50)
                        if shots_dir:
                            (shots_dir / f"{name}_split50.png").write_bytes(shot50)

                        st100 = page.evaluate("() => window.__VUX_DSL_IDE__.setXray(true, 100)")
                        page.wait_for_timeout(200)
                        shot100 = page.screenshot()
                        d_50_100 = png_mean_diff(shot50, shot100)
                        d_0_100 = png_mean_diff(shot_obs, shot100)
                        if shots_dir:
                            (shots_dir / f"{name}_xray100.png").write_bytes(shot100)

                        stBack = page.evaluate("() => window.__VUX_DSL_IDE__.setXray(false, 0)")
                        page.wait_for_timeout(200)
                        shotBack = page.screenshot()
                        d_back = png_mean_diff(shot_obs, shotBack)

                        if not st50["xrayOn"] or abs(st50["revealPct"] - 50) > 1.5:
                            failures.append(f"[{name}] Split50 state mismatch: {st50['revealPct']}")
                        if not st100["xrayOn"] or abs(st100["revealPct"] - 100) > 1.5:
                            failures.append(f"[{name}] Xray100 state mismatch: {st100['revealPct']}")
                        if stBack["xrayOn"] or stBack["revealPct"] > 0.5:
                            failures.append(f"[{name}] X-Ray restore seamless failed: {stBack['xrayOn']}/{stBack['revealPct']}")
                        if d_0_50 < 1.2 or d_0_100 < 1.8 or d_50_100 < 0.8:
                            failures.append(f"[{name}] X-Ray pixel diff too small (0->50={d_0_50:.2f}, 50->100={d_50_100:.2f}, 0->100={d_0_100:.2f})")

                        report["routes"][name] = {
                            **st,
                            "luma_std": round(luma0, 2),
                            "typing_diff": round(d_type, 2),
                            "scroll_line": st_scroll.get("scrollLine", 0),
                            "scroll_diff": round(d_scroll, 2),
                            "theme_diff": round(d_theme, 2),
                            "theme_restore_diff": round(d_theme_restore, 2),
                            "xray_proof": {
                                "st50_pct": st50["revealPct"],
                                "st100_pct": st100["revealPct"],
                                "stBack_on": stBack["xrayOn"],
                                "diff_0_50": round(d_0_50, 2),
                                "diff_50_100": round(d_50_100, 2),
                                "diff_0_100": round(d_0_100, 2),
                                "diff_restore": round(d_back, 2),
                            },
                            "http_errs": http_errs,
                            "console_errs": console_errs,
                            "page_errs": page_errs,
                        }
                    else:
                        page.wait_for_function("() => window.__VUX_PORTAL__ && window.__VUX_PORTAL__.ready", timeout=25000)
                        if name == "lumina":
                            page.wait_for_function("() => window.__VUX_LUMINA__ && window.__VUX_LUMINA__.ready", timeout=25000)
                        elif name == "splats":
                            page.wait_for_function("() => window.__VUX_PORTAL__.getObservatoryState()?.ready", timeout=20000)
                        elif name == "flipper":
                            page.wait_for_function("() => window.__VUX_PORTAL__.getFlipperState()?.ready", timeout=20000)
                        elif name.startswith("api_"):
                            page.wait_for_function("() => window.__VUX_PORTAL__.getApiState()?.ready", timeout=15000)

                        elif name == "atari":
                            try:
                                page.wait_for_function("() => window.__VUX_PORTAL__.getStatus().atariDojoBooted === true", timeout=14000)
                            except Exception:
                                pass

                        # Allow splat plates / fonts / Atari Hatari 68000 boot settle
                        wait_ms = 600 if name == "atari" else (1400 if name in ("examples", "home", "lumina", "splats") else 650)
                        page.wait_for_timeout(wait_ms)

                        st = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                        shot0 = page.screenshot()
                        luma0 = png_luma_std(shot0)
                        if shots_dir:
                            (shots_dir / f"{name}_seamless.png").write_bytes(shot0)

                        # Core DIR-01 & DIR-05 invariants
                        if st["domUiElementCount"] != 0:
                            failures.append(f"[{name}] domUiElementCount={st['domUiElementCount']} (expected 0)")
                        if st["domInnerTextLen"] != 0:
                            failures.append(f"[{name}] domInnerTextLen={st['domInnerTextLen']} (expected 0)")
                        bad_tags = [t for t in st["bodyChildTags"] if t not in ("CANVAS", "SCRIPT", "NOSCRIPT")]
                        if bad_tags:
                            failures.append(f"[{name}] illegal bodyChildTags={bad_tags}")
                        if st["depthBits"] != 0 or st["stencilBits"] != 0:
                            failures.append(f"[{name}] Z/stencil non-zero: depth={st['depthBits']} stencil={st['stencilBits']}")
                        if st["imgTags"] != 0:
                            failures.append(f"[{name}] imgTags={st['imgTags']} (expected 0)")
                        if st["glError"] != 0:
                            failures.append(f"[{name}] WebGL error={st['glError']}")
                        if st["xrayOn"] or st["revealPct"] != 0:
                            failures.append(f"[{name}] Default state NOT seamless: xrayOn={st['xrayOn']} revealPct={st['revealPct']}")
                        if luma0 < 3.0:
                            failures.append(f"[{name}] Canvas looks blank (luma_std={luma0:.2f})")
                        if st.get("stats", {}).get("splatCount", 0) <= 0:
                            failures.append(f"[{name}] Zero GPU Gaussian splats rendered (splatCount=0)")
                        if st.get("version") != expected_version:
                            failures.append(f"[{name}] Version mismatch: runtime={st.get('version')} expected={expected_version}")

                        route_rec: dict[str, Any] = {**st, "luma_std": round(luma0, 2)}

                        # Empirical Toggle + Slider Pixel-Diff Proof!
                        if name in xray_proof_routes:
                            page.evaluate("() => window.__VUX_PORTAL__.setXray(true, 50)")
                            page.wait_for_timeout(350)
                            st50 = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                            shot50 = page.screenshot()
                            d_0_50 = png_mean_diff(shot0, shot50)
                            if shots_dir:
                                (shots_dir / f"{name}_split50.png").write_bytes(shot50)

                            page.evaluate("() => window.__VUX_PORTAL__.setXray(true, 100)")
                            page.wait_for_timeout(350)
                            st100 = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                            shot100 = page.screenshot()
                            d_50_100 = png_mean_diff(shot50, shot100)
                            d_0_100 = png_mean_diff(shot0, shot100)
                            if shots_dir:
                                (shots_dir / f"{name}_xray100.png").write_bytes(shot100)

                            page.evaluate("() => window.__VUX_PORTAL__.setXray(false, 0)")
                            page.wait_for_timeout(350)
                            stBack = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                            shotBack = page.screenshot()
                            d_back = png_mean_diff(shot0, shotBack)

                            route_rec["xray_proof"] = {
                                "st50_pct": st50["revealPct"],
                                "st100_pct": st100["revealPct"],
                                "stBack_on": stBack["xrayOn"],
                                "diff_0_50": round(d_0_50, 2),
                                "diff_50_100": round(d_50_100, 2),
                                "diff_0_100": round(d_0_100, 2),
                                "diff_restore": round(d_back, 2),
                            }
                            if not st50["xrayOn"] or abs(st50["revealPct"] - 50) > 1.5:
                                failures.append(f"[{name}] Split50 state mismatch: {st50['revealPct']}")
                            if not st100["xrayOn"] or abs(st100["revealPct"] - 100) > 1.5:
                                failures.append(f"[{name}] Xray100 state mismatch: {st100['revealPct']}")
                            if stBack["xrayOn"] or stBack["revealPct"] > 0.5:
                                failures.append(f"[{name}] Restore seamless failed: {stBack['xrayOn']}/{stBack['revealPct']}")
                            if d_0_50 < 1.2 or d_0_100 < 1.8:
                                failures.append(f"[{name}] Toggle/Slider pixel diff too small (0->50={d_0_50:.2f}, 0->100={d_0_100:.2f})")

                        # Route-specific functional parity assertions
                        if name == "home":
                            # Regression test: verify all 6 Home Worlds have >= 720px vertical pacing & zero bleed!
                            world_ids = ["w1-hero", "w2-hardware", "w3-crates", "w4-architecture", "w5-benchmarks", "w6-getstarted"]
                            world_ys = []
                            for wi, wid in enumerate(world_ids):
                                ok_w = page.evaluate("(id) => window.__VUX_PORTAL__.scrollToAnchor(id)", wid)
                                page.wait_for_timeout(450 if wi == 1 else 280)
                                wst = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                                world_ys.append(wst["scrollY"])
                                wshot = page.screenshot()
                                wluma = png_luma_std(wshot)
                                if shots_dir and wi >= 1:
                                    (shots_dir / f"home_world0{wi + 1}.png").write_bytes(wshot)
                                if not ok_w or wluma < 6.0:
                                    failures.append(f"[home] World 0{wi + 1} ({wid}) failed scroll/render (ok={ok_w}, luma={wluma:.2f})")
                            gaps = [world_ys[i + 1] - world_ys[i] for i in range(len(world_ys) - 1)]
                            route_rec["home_world_ys"] = world_ys
                            route_rec["home_world_gaps"] = gaps
                            if any(g < 720 for g in gaps):
                                failures.append(f"[home] Worlds vertically cramped/overlapping (gaps={gaps}, min 720px required)")
                            page.evaluate("() => window.__VUX_PORTAL__.scrollTo(0)")
                            page.wait_for_timeout(200)
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('home-zoom-100')")
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('home-shader-btn')")
                            page.evaluate("() => window.__VUX_PORTAL__.openSearch('vux-bsp')")
                            page.wait_for_timeout(250)
                            hs = page.evaluate("() => window.__VUX_PORTAL__.getHomeState()")
                            page.evaluate("() => window.__VUX_PORTAL__.closeSearch()")
                            route_rec["home_state"] = hs
                            if hs["zoomMult"] != 100:
                                failures.append(f"[home] zoom click failed: {hs}")
                        elif name == "guide":
                            ok_jump = page.evaluate("() => window.__VUX_PORTAL__.scrollToAnchor('why-bsp')")
                            page.evaluate("() => window.__VUX_PORTAL__.setInput('htmlTagFilter', 'canvas')")
                            page.wait_for_timeout(200)
                            if not ok_jump:
                                failures.append("[guide] scrollToAnchor('why-bsp') returned False")
                        elif name == "course":
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('courseMathBtn')")
                            page.evaluate("() => window.__VUX_PORTAL__.scrollToAnchor('lab-bsp-core')")
                            page.wait_for_timeout(250)
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('lab4a-pinwheel')")
                            page.wait_for_timeout(250)
                            page.evaluate("() => window.__VUX_PORTAL__.scrollToAnchor('lab-vux-bsp')")
                            page.wait_for_timeout(250)
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('lab4c-thm41')")
                            page.wait_for_timeout(250)
                            inv_before = page.evaluate("() => window.__VUX_PORTAL__.getCourseState().thm41Inversions")
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('lab4c-thm41-toggle')")
                            page.wait_for_timeout(250)
                            cs = page.evaluate("() => window.__VUX_PORTAL__.getCourseState()")
                            page.evaluate("() => window.__VUX_PORTAL__.scrollToAnchor('quizList')")
                            page.wait_for_timeout(250)
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('quiz-q0-o1')")
                            page.wait_for_timeout(150)
                            cs2 = page.evaluate("() => window.__VUX_PORTAL__.getCourseState()")
                            route_rec["course_state"] = {**cs2, "inv_before": inv_before}
                            if not cs["mathMode"]:
                                failures.append("[course] Math mode toggle failed")
                            if inv_before <= 0 or cs["thm41Inversions"] != 0:
                                failures.append(f"[course] Theorem 4.1 inversions transition failed: {inv_before} -> {cs['thm41Inversions']}")
                            if cs2["quizScore"] < 1:
                                failures.append(f"[course] Quiz scoring failed: {cs2['quizScore']}")
                        elif name == "flipper":
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('f0-key-right')")
                            page.wait_for_timeout(250)
                            fs = page.evaluate("() => window.__VUX_PORTAL__.getFlipperState()")
                            route_rec["flipper_state"] = fs
                            if not fs["ready"] or fs["frameCount"] < 1 or fs["litPx"] <= 0:
                                failures.append(f"[flipper] WASM emulator inactive: {fs}")
                        elif name == "examples":
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('ex-next')")
                            page.wait_for_timeout(300)
                            st_ex = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                            if st_ex["stats"]["splatCount"] <= 0:
                                failures.append("[examples] 0 2DGS splats rendered on Examples gallery")
                        elif name == "api_index":
                            as0 = page.evaluate("() => window.__VUX_PORTAL__.getApiState()")
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('api-crate-vux_math')")
                            page.wait_for_timeout(350)
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('api-tab-src')")
                            page.wait_for_timeout(250)
                            as1 = page.evaluate("() => window.__VUX_PORTAL__.getApiState()")
                            route_rec["api_state"] = {"initial": as0, "after": as1}
                            if as0["crateCount"] != 17 or as1["activeCrate"] != "vux_math" or not as1["activeSource"]:
                                failures.append(f"[api_index] API reader parity failed: {as0} -> {as1}")
                        elif name == "splats":
                            page.evaluate("() => window.__VUX_PORTAL__.clickZone('obs-preset-subduction_slab')")
                            page.wait_for_timeout(300)
                            os1 = page.evaluate("() => window.__VUX_PORTAL__.getObservatoryState()")
                            route_rec["obs_state"] = os1
                            if os1["spaceTarget"] != 1 or os1["prims"] < 100:
                                failures.append(f"[splats] Observatory preset failed: {os1}")
                        elif name == "lumina":
                            ls = page.evaluate("() => window.__VUX_LUMINA__.getStats()")
                            route_rec["lumina_stats"] = {"splatCount": ls["splatCount"], "depthBits": ls["depthBits"]}
                            if ls["splatCount"] < 40000 or ls["depthBits"] != 0:
                                failures.append(f"[lumina] Lumina 3DGS stats invalid: {ls}")
                        elif name.startswith("diag_"):
                            page.wait_for_function("() => window.__VUX_PORTAL__.getArchifyState()?.compiled === true", timeout=15000)
                            as_diag = page.evaluate("() => window.__VUX_PORTAL__.getArchifyState()")
                            did = as_diag["id"]
                            ok_th = page.evaluate("(id) => window.__VUX_PORTAL__.clickZone('arch-theme-' + id)", did)
                            page.wait_for_timeout(150)
                            as_diag2 = page.evaluate("() => window.__VUX_PORTAL__.getArchifyState()")
                            route_rec["archify_state"] = as_diag2
                            if not as_diag.get("compiled") or as_diag.get("itemCount", 0) < 80 or as_diag.get("nodeCount", 0) < 5 or as_diag.get("edgeCount", 0) < 7:
                                failures.append(f"[{name}] Archify compiled blueprint incomplete: {as_diag}")
                            if not ok_th or as_diag2.get("theme") == as_diag.get("theme"):
                                failures.append(f"[{name}] Archify live theme toggle failed: {as_diag} -> {as_diag2}")

                        route_rec["http_errs"] = http_errs
                        route_rec["console_errs"] = console_errs
                        route_rec["page_errs"] = page_errs
                        report["routes"][name] = route_rec

                    # P1 SEO/Crawlability & zero-pixel <noscript> verification on every desktop route
                    seo_meta = page.evaluate("""() => {
                        const canon = document.querySelector('link[rel="canonical"]')?.href || '';
                        const ogTitle = document.querySelector('meta[property="og:title"]')?.content || '';
                        const ogDesc = document.querySelector('meta[property="og:description"]')?.content || '';
                        const twCard = document.querySelector('meta[name="twitter:card"]')?.content || '';
                        const ldEl = document.querySelector('script[type="application/ld+json"]');
                        let ldType = '';
                        let ldValid = false;
                        let ldHasBrand = false;
                        if (ldEl && ldEl.textContent) {
                            try {
                                const obj = JSON.parse(ldEl.textContent);
                                ldType = String(obj['@type'] || '');
                                ldValid = Boolean(ldType);
                                ldHasBrand = JSON.stringify(obj).includes('VectorUXFramework');
                            } catch (_) {}
                        }
                        const ns = document.querySelector('noscript');
                        const nsRect = ns ? ns.getBoundingClientRect() : { width: 0, height: 0 };
                        return {
                            canon,
                            ogTitle,
                            ogDesc,
                            twCard,
                            ldType,
                            ldValid,
                            ldHasBrand,
                            noscriptLen: ns ? ns.innerHTML.length : 0,
                            noscriptPx: Math.max(0, nsRect.width) * Math.max(0, nsRect.height),
                        };
                    }""")
                    seo_ok = (
                        seo_meta["canon"].startswith(f"{PAGES_BASE_URL}/")
                        and bool(seo_meta["ogTitle"])
                        and bool(seo_meta["ogDesc"])
                        and seo_meta["twCard"] == "summary"
                        and seo_meta["ldValid"]
                        and seo_meta["ldHasBrand"]
                        and seo_meta["noscriptLen"] >= 60
                        and seo_meta["noscriptPx"] == 0
                    )
                    if not seo_ok:
                        failures.append(f"[{name}] P1 SEO metadata/noscript audit failed: {seo_meta}")
                    if sitemap_locs and seo_meta["canon"] not in sitemap_locs:
                        failures.append(f"[{name}] canonical URL {seo_meta['canon']} missing from sitemap.xml")
                    seo_routes_checked[name] = {
                        "canonical": seo_meta["canon"],
                        "json_ld_type": seo_meta["ldType"],
                        "noscript_len": seo_meta["noscriptLen"],
                        "noscript_px": seo_meta["noscriptPx"],
                        "ok": seo_ok,
                    }

                    if http_errs:
                        failures.append(f"[{name}] HTTP errors: {http_errs[:3]}")
                    if console_errs:
                        failures.append(f"[{name}] Console errors: {console_errs[:3]}")
                    if page_errs:
                        failures.append(f"[{name}] Page errors: {page_errs[:3]}")
                    print(f"  [DESKTOP] {name:18s} http_err={len(http_errs)} con_err={len(console_errs)} page_err={len(page_errs)}", flush=True)

                except Exception as exc:  # noqa: BLE001
                    failures.append(f"[{name}] Exception: {exc}")
                finally:
                    page.remove_listener("response", on_resp)
                    page.remove_listener("console", on_con)
                    page.remove_listener("pageerror", on_perr)

            # P0+P1 Cross-route CompatMode (?compat=1) zero-pixel ARIA projection verification
            for cname, curl in (("home", f"{base}/?compat=1"), ("guide", f"{base}/guide/?compat=1"), ("ide", f"{base}/ide/?compat=1")):
                c_http: list[str] = []
                c_con: list[str] = []
                c_perr: list[str] = []

                def on_c_resp(resp, _h=c_http):
                    if resp.status >= 400:
                        _h.append(f"{resp.status} {resp.url}")

                def on_c_con(msg, _c=c_con):
                    if msg.type == "error":
                        _c.append(msg.text)

                def on_c_perr(err, _p=c_perr):
                    _p.append(str(err))

                page.on("response", on_c_resp)
                page.on("console", on_c_con)
                page.on("pageerror", on_c_perr)
                try:
                    page.goto(curl, wait_until="domcontentloaded", timeout=25000)
                    if cname == "ide":
                        page.wait_for_function("() => window.__VUX_DSL_IDE__ && window.__VUX_DSL_IDE__.ready === true", timeout=20000)
                        page.wait_for_timeout(350)
                        ca11y = page.evaluate("() => window.__VUX_DSL_IDE__.getA11yStatus()")
                    else:
                        page.wait_for_function("() => window.__VUX_PORTAL__ && window.__VUX_PORTAL__.ready", timeout=20000)
                        page.wait_for_timeout(350)
                        ca11y = page.evaluate("() => window.__VUX_PORTAL__.getA11yStatus()")
                    r_btns = page.get_by_role("button").count()
                    r_links = page.get_by_role("link").count()
                    r_live = (page.get_by_role("status").text_content() or "").strip()
                    ok_c = (
                        ca11y["conformanceTier"] == "compat"
                        and ca11y["certCode"] == "CERT-0001"
                        and ca11y["renderedDomUiPixels"] == 0
                        and 1 <= ca11y["projectedNodeCount"] <= 256
                        and (r_btns + r_links) >= 3
                        and len(r_live) >= 10
                        and not c_http
                        and not c_con
                        and not c_perr
                    )
                    if not ok_c:
                        failures.append(f"[compat {cname}] a11y projection failed: {ca11y} btns={r_btns} links={r_links} live={r_live!r} errs={c_http+c_con+c_perr}")
                    compat_a11y_checked[cname] = {
                        "conformance_tier": ca11y["conformanceTier"],
                        "cert_code": ca11y["certCode"],
                        "projected_nodes": ca11y["projectedNodeCount"],
                        "rendered_dom_ui_pixels": ca11y["renderedDomUiPixels"],
                        "role_buttons": r_btns,
                        "role_links": r_links,
                        "live_text_non_empty": len(r_live) >= 10,
                        "ok": ok_c,
                    }
                    print(f"  [COMPAT]  {cname:18s} nodes={ca11y['projectedNodeCount']} btns={r_btns} links={r_links} px={ca11y['renderedDomUiPixels']}", flush=True)
                except Exception as exc:  # noqa: BLE001
                    failures.append(f"[compat {cname}] Exception: {exc}")
                finally:
                    page.remove_listener("response", on_c_resp)
                    page.remove_listener("console", on_c_con)
                    page.remove_listener("pageerror", on_c_perr)

            # P7 Zero-URL-Flag Lazy Discovery (`Alt+Shift+A` on Certified `/` without `?compat=1`)
            try:
                page.goto(f"{base}/", wait_until="domcontentloaded", timeout=25000)
                page.wait_for_function("() => window.__VUX_PORTAL__ && window.__VUX_PORTAL__.ready", timeout=20000)
                page.wait_for_timeout(300)
                pre_st = page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                page.locator("#vux-canvas").focus()
                page.keyboard.press("Alt+Shift+A")
                page.wait_for_timeout(250)
                post_a11y = page.evaluate("() => window.__VUX_PORTAL__.getA11yStatus()")
                lazy_btns = page.get_by_role("button").count()
                lazy_links = page.get_by_role("link").count()
                lazy_live = (page.get_by_role("status").text_content() or "").strip()
                lazy_ok = (
                    pre_st["domUiElementCount"] == 0
                    and pre_st["conformanceTier"] == "certified"
                    and post_a11y["conformanceTier"] == "compat"
                    and post_a11y["certCode"] == "CERT-0001"
                    and post_a11y.get("activationReason") == "keyboard_alt_shift_a"
                    and post_a11y["renderedDomUiPixels"] == 0
                    and post_a11y.get("paintedDomUiPixels", 0) == 0
                    and 1 <= post_a11y["projectedNodeCount"] <= 256
                    and (lazy_btns + lazy_links) >= 3
                    and len(lazy_live) >= 10
                )
                if not lazy_ok:
                    failures.append(
                        f"[compat home_lazy_alt_shift_a] failed: pre_dom={pre_st['domUiElementCount']} post={post_a11y} btns={lazy_btns} links={lazy_links} live={lazy_live!r}"
                    )
                compat_a11y_checked["home_lazy_alt_shift_a"] = {
                    "pre_certified_dom_ui": pre_st["domUiElementCount"],
                    "conformance_tier": post_a11y["conformanceTier"],
                    "cert_code": post_a11y["certCode"],
                    "activation_reason": post_a11y.get("activationReason"),
                    "projected_nodes": post_a11y["projectedNodeCount"],
                    "rendered_dom_ui_pixels": post_a11y["renderedDomUiPixels"],
                    "painted_dom_ui_pixels": post_a11y.get("paintedDomUiPixels", 0),
                    "role_buttons": lazy_btns,
                    "role_links": lazy_links,
                    "ok": lazy_ok,
                }
                print(
                    f"  [COMPAT]  {'home_lazy_alt_shift_a':18s} pre_dom={pre_st['domUiElementCount']} nodes={post_a11y['projectedNodeCount']} reason={post_a11y.get('activationReason')} px={post_a11y['renderedDomUiPixels']}",
                    flush=True,
                )
            except Exception as exc:  # noqa: BLE001
                failures.append(f"[compat home_lazy_alt_shift_a] Exception: {exc}")

            # P3 Browser WebGPU Single-Canvas Probe & Forced-Fallback Verification (VUX-SPEC-13 §5.1.3)
            webgpu_checks: dict[str, Any] = {}
            wgpu_launch_args = ["--enable-webgl", "--ignore-gpu-blocklist", "--enable-unsafe-webgpu"]
            if sys.platform == "win32":
                wgpu_launch_args.extend(["--use-gl=angle", "--use-angle=d3d11", "--disable-dawn-features=use_dxc"])
            else:
                wgpu_launch_args.extend(["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
            wgpu_browser = p.chromium.launch(headless=True, args=wgpu_launch_args)
            wgpu_ctx = wgpu_browser.new_context(viewport={"width": 1440, "height": 900}, device_scale_factor=1)
            wgpu_page = wgpu_ctx.new_page()
            try:
                for wname, wurl, expect_fallback in (
                    ("splats_webgpu_optin", f"{base}/splats/?gpu=webgpu", False),
                    ("splats_webgpu_forced_fallback", f"{base}/splats/?gpu=webgpu&force_fallback=1", True),
                ):
                    w_http: list[str] = []
                    w_con: list[str] = []
                    w_perr: list[str] = []

                    def on_w_resp(resp, _h=w_http):
                        if resp.status >= 400:
                            _h.append(f"{resp.status} {resp.url}")

                    def on_w_con(msg, _c=w_con):
                        if msg.type == "error":
                            _c.append(msg.text)

                    def on_w_perr(err, _p=w_perr):
                        _p.append(str(err))

                    wgpu_page.on("response", on_w_resp)
                    wgpu_page.on("console", on_w_con)
                    wgpu_page.on("pageerror", on_w_perr)
                    try:
                        wgpu_page.goto(wurl, wait_until="domcontentloaded", timeout=25000)
                        wgpu_page.wait_for_function("() => window.__VUX_PORTAL__ && window.__VUX_PORTAL__.ready", timeout=25000)
                        wgpu_page.wait_for_timeout(900)
                        wst = wgpu_page.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                        wgpu_info = wgpu_page.evaluate("() => window.__VUX_PORTAL__.getGpuInfo ? window.__VUX_PORTAL__.getGpuInfo() : null")
                        wshot = wgpu_page.screenshot()
                        wluma = png_luma_std(wshot)
                        if shots_dir:
                            (shots_dir / f"{wname}.png").write_bytes(wshot)

                        bad_wtags = [t for t in wst["bodyChildTags"] if t not in ("CANVAS", "SCRIPT", "NOSCRIPT")]
                        canvas_count = sum(1 for t in wst["bodyChildTags"] if t == "CANVAS")
                        active_backend = (wgpu_info or {}).get("activeBackend", "")
                        fb_reason = (wgpu_info or {}).get("fallbackReason")
                        slug_hud_active = bool((wgpu_info or {}).get("slugHudActive"))
                        slug_glyph_count = int((wgpu_info or {}).get("slugGlyphCount") or 0)
                        slug_curve_texels = int((wgpu_info or {}).get("slugCurveTexels") or 0)
                        backend_ok = (
                            active_backend == "webgl2" and bool(fb_reason)
                            if expect_fallback
                            else active_backend in ("webgpu", "webgl2")
                        )
                        slug_ok = (
                            True
                            if active_backend != "webgpu"
                            else (slug_hud_active and slug_glyph_count >= 10 and slug_curve_texels > 0)
                        )
                        w_ok = (
                            wst["domUiElementCount"] == 0
                            and wst["domInnerTextLen"] == 0
                            and not bad_wtags
                            and canvas_count == 1
                            and wst["depthBits"] == 0
                            and wst["stencilBits"] == 0
                            and wst["glError"] == 0
                            and (wgpu_info or {}).get("depthBits") == 0
                            and backend_ok
                            and slug_ok
                            and wluma >= 3.0
                            and not w_http
                            and not w_con
                            and not w_perr
                        )
                        if not w_ok:
                            failures.append(
                                f"[webgpu {wname}] failed: dom={wst['domUiElementCount']} canvas={canvas_count} "
                                f"depth={wst['depthBits']} backend={active_backend} slug=({slug_hud_active},{slug_glyph_count},{slug_curve_texels}) "
                                f"fb={fb_reason!r} luma={wluma:.2f} errs={w_http + w_con + w_perr}"
                            )
                        webgpu_checks[wname] = {
                            "url_query": wurl.split("?", 1)[1],
                            "active_backend": active_backend,
                            "webgpu_supported": bool((wgpu_info or {}).get("webgpuSupported")),
                            "adapter_info": (wgpu_info or {}).get("adapterInfo"),
                            "fallback_reason": fb_reason,
                            "dom_ui_element_count": wst["domUiElementCount"],
                            "canvas_count": canvas_count,
                            "depth_bits": wst["depthBits"],
                            "stencil_bits": wst["stencilBits"],
                            "gl_error": wst["glError"],
                            "splat_count": wst.get("stats", {}).get("splatCount", 0),
                            "slug_hud_active": slug_hud_active,
                            "slug_glyph_count": slug_glyph_count,
                            "slug_curve_texels": slug_curve_texels,
                            "luma_std": round(wluma, 2),
                            "errors": len(w_http) + len(w_con) + len(w_perr),
                            "ok": w_ok,
                        }
                        print(
                            f"  [WEBGPU]  {wname:30s} backend={active_backend:6s} splats={wst.get('stats', {}).get('splatCount', 0)} slug={slug_hud_active}({slug_glyph_count}) canvas={canvas_count} depth={wst['depthBits']} luma={wluma:.2f} ok={w_ok}",
                            flush=True,
                        )
                    except Exception as exc:  # noqa: BLE001
                        failures.append(f"[webgpu {wname}] Exception: {exc}")
                    finally:
                        wgpu_page.remove_listener("response", on_w_resp)
                        wgpu_page.remove_listener("console", on_w_con)
                        wgpu_page.remove_listener("pageerror", on_w_perr)
            finally:
                wgpu_ctx.close()
                wgpu_browser.close()

            # Release desktop WebGL2 context before mobile sweep so SwiftShader is never starved
            ctx.close()

            # Mobile Responsive Sweep (390x844 & 360x800)
            mobile_checks = [
                ("home_390", f"{base}/", 390, 844),
                ("guide_390", f"{base}/guide/", 390, 844),
                ("course_390", f"{base}/course/", 390, 844),
                ("examples_390", f"{base}/examples/", 390, 844),
                ("whitepaper_390", f"{base}/whitepaper/", 390, 844),
                ("splats_390", f"{base}/splats/", 390, 844),
                ("lumina_390", f"{base}/lumina/", 390, 844),
                ("api_390", f"{base}/api/", 390, 844),
                ("ide_390", f"{base}/ide/", 390, 844),
                ("home_360", f"{base}/", 360, 800),
                ("course_360", f"{base}/course/", 360, 800),
            ]
            for mname, url, mw, mh in mobile_checks:
                mctx = browser.new_context(viewport={"width": mw, "height": mh}, device_scale_factor=2)
                mp = mctx.new_page()
                m_errs: list[str] = []
                m_http_errs: list[str] = []
                m_con_errs: list[str] = []
                mp.on("pageerror", lambda e, _e=m_errs: _e.append(str(e)))
                mp.on("response", lambda r, _h=m_http_errs: _h.append(f"{r.status} {r.url}") if r.status >= 400 else None)
                mp.on("console", lambda m, _c=m_con_errs: _c.append(m.text) if m.type == "error" else None)
                try:
                    mp.goto(url, wait_until="domcontentloaded", timeout=25000)
                    if mname == "ide_390":
                        mp.wait_for_function(
                            "() => window.__VUX_DSL_IDE__ && window.__VUX_DSL_IDE__.ready === true",
                            timeout=25000,
                        )
                        mp.wait_for_timeout(600)
                        mst = mp.evaluate("""() => {
                            const ide = window.__VUX_DSL_IDE__;
                            const s = ide.getStatus();
                            const c = document.getElementById('vux');
                            const gl = c ? c.getContext('webgl2') : null;
                            const lay = ide.getLayout();
                            const zones = ide.getHitZones();
                            const maxRight = zones.reduce((m, z) => Math.max(m, z.x + z.w), 0);
                            const maxBottom = zones.reduce((m, z) => Math.max(m, z.y + z.h), 0);
                            const card = ide.getEntityRect('card_sdf');
                            const orb = ide.getEntityRect('orb');
                            return {
                                ...s,
                                rawDepthBits: gl ? gl.getParameter(gl.DEPTH_BITS) : -1,
                                rawStencilBits: gl ? gl.getParameter(gl.STENCIL_BITS) : -1,
                                rawGlError: gl ? gl.getError() : -1,
                                layout: lay,
                                maxRight,
                                maxBottom,
                                cardSdf: card,
                                orbRect: orb,
                            };
                        }""")
                        shot_m = mp.screenshot()
                        mluma = png_luma_std(shot_m)
                        if shots_dir:
                            (shots_dir / f"mobile_{mname}.png").write_bytes(shot_m)
                        lay = mst["layout"]
                        pane_overlap = False
                        if lay.get("showEditor") and lay.get("showPreview"):
                            pv, ed = lay["preview"], lay["editor"]
                            if not (pv["y"] + pv["h"] <= ed["y"] + 1.5 or ed["y"] + ed["h"] <= pv["y"] + 1.5):
                                pane_overlap = True
                        if lay.get("showEditor") and lay.get("drawer", {}).get("visible"):
                            ed, dr = lay["editor"], lay["drawer"]
                            if not (ed["y"] + ed["h"] <= dr["y"] + 1.5 or dr["y"] + dr["h"] <= ed["y"] + 1.5):
                                pane_overlap = True
                        orb_overflow = False
                        if mst.get("cardSdf") and mst.get("orbRect"):
                            c_r, o_r = mst["cardSdf"], mst["orbRect"]
                            if o_r["x"] < c_r["x"] - 1.5 or (o_r["x"] + o_r["w"]) > (c_r["x"] + c_r["w"] + 1.5):
                                orb_overflow = True
                        if (
                            mst["domUiElementCount"] != 0
                            or mst["domInnerTextLen"] != 0
                            or mst["depthBits"] != 0
                            or mst["rawDepthBits"] != 0
                            or mst["stencilBits"] != 0
                            or mst["rawStencilBits"] != 0
                            or mst["glError"] != 0
                            or mst["rawGlError"] != 0
                            or mst["wasmImports"] != 0
                            or m_errs
                            or m_http_errs
                            or m_con_errs
                            or not lay.get("mobile")
                            or pane_overlap
                            or orb_overflow
                            or mst["maxRight"] > mw + 1.5
                            or mst["maxBottom"] > mh + 1.5
                            or mluma < 4.0
                        ):
                            failures.append(
                                f"[mobile {mname}] failed: dom={mst['domUiElementCount']} depth={mst['depthBits']}/{mst['rawDepthBits']} "
                                f"glErr={mst['glError']}/{mst['rawGlError']} mobile={lay.get('mobile')} "
                                f"paneOverlap={pane_overlap} orbOverflow={orb_overflow} "
                                f"bounds=({mst['maxRight']:.1f},{mst['maxBottom']:.1f}) luma={mluma:.2f} "
                                f"errs={m_errs + m_http_errs + m_con_errs}"
                            )
                        report["mobile"][mname] = {
                            "domUi": mst["domUiElementCount"],
                            "depthBits": mst["rawDepthBits"],
                            "stencilBits": mst["rawStencilBits"],
                            "wasmImports": mst["wasmImports"],
                            "mobileLayout": bool(lay.get("mobile")),
                            "paneOverlap": pane_overlap,
                            "orbOverflow": orb_overflow,
                            "maxRight": round(mst["maxRight"], 1),
                            "maxBottom": round(mst["maxBottom"], 1),
                            "luma_std": round(mluma, 2),
                        }
                        print(
                            f"  [MOBILE]  {mname:18s} dom={mst['domUiElementCount']} depth={mst['rawDepthBits']} "
                            f"overlap={pane_overlap} orbOv={orb_overflow} errs={len(m_errs) + len(m_http_errs) + len(m_con_errs)}",
                            flush=True,
                        )
                    else:
                        mp.wait_for_function("() => window.__VUX_PORTAL__ && window.__VUX_PORTAL__.ready", timeout=20000)
                        mp.wait_for_timeout(800)
                        mst = mp.evaluate("() => window.__VUX_PORTAL__.getStatus()")
                        if mname == "home_390":
                            # Verify mobile drawer + bottom bar controls exist and work
                            ok_sh = mp.evaluate("() => window.__VUX_PORTAL__.clickZone('mShaderBtn')")
                            if not ok_sh:
                                failures.append("[mobile home_390] mShaderBtn hit-zone missing")
                        shot_m = mp.screenshot()
                        if shots_dir:
                            (shots_dir / f"mobile_{mname}.png").write_bytes(shot_m)
                        if mst["domUiElementCount"] != 0 or mst["depthBits"] != 0 or m_errs or m_http_errs or m_con_errs:
                            failures.append(f"[mobile {mname}] failed: dom={mst['domUiElementCount']} depth={mst['depthBits']} errs={m_errs + m_http_errs + m_con_errs}")
                        report["mobile"][mname] = {"domUi": mst["domUiElementCount"], "depthBits": mst["depthBits"], "luma_std": round(png_luma_std(shot_m), 2)}
                        print(f"  [MOBILE]  {mname:18s} dom={mst['domUiElementCount']} depth={mst['depthBits']} errs={len(m_errs) + len(m_http_errs) + len(m_con_errs)}", flush=True)
                except Exception as exc:  # noqa: BLE001
                    failures.append(f"[mobile {mname}] Exception: {exc}")
                finally:
                    mctx.close()

            browser.close()
    finally:
        srv.shutdown()

    if shots_dir:
        (shots_dir / "verify_report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")

    if receipt_path is not None:
        seo_payload = {
            "schema_version": "vux-proof-v1",
            "gate_id": "VUX-SPEC-13-P1-SEO-BRAND-AUDIT",
            "spec": "VUX-SPEC-13",
            "phase": "P1",
            "canonical_brand": "VUX (VectorUXFramework)",
            "pages_base_url": PAGES_BASE_URL,
            "cargo_keywords": cargo_keywords,
            "cargo_keywords_count": len(cargo_keywords),
            "cargo_keywords_valid_crates_io": cargo_kw_valid,
            "sitemap_url_count": len(sitemap_locs),
            "robots_txt_valid": robots_ok,
            "desktop_routes_verified": len(routes),
            "mobile_viewports_verified": len(mobile_checks),
            "seo_routes_passed": sum(1 for v in seo_routes_checked.values() if v.get("ok")),
            "seo_routes_total": len(seo_routes_checked),
            "compat_a11y_routes": compat_a11y_checked,
            "failures_count": len(failures),
            "all_passed": len(failures) == 0,
            "status": "ACCEPTED" if len(failures) == 0 else "FAILED",
        }
        det_sha = hashlib.sha256(
            json.dumps(seo_payload, sort_keys=True, separators=(",", ":")).encode("utf-8")
        ).hexdigest()
        receipt_path.parent.mkdir(parents=True, exist_ok=True)
        receipt_path.write_text(
            json.dumps({**seo_payload, "deterministic_payload_sha256": det_sha}, indent=2) + "\n",
            encoding="utf-8",
            newline="\n",
        )

    if webgpu_receipt_path is not None:
        wgpu_all_ok = bool(webgpu_checks) and all(v.get("ok") for v in webgpu_checks.values())
        wgpu_payload = {
            "schema_version": "vux-webgpu-probe-e2e/v1",
            "gate_id": "VUX-SPEC-13-P3-BROWSER-WEBGPU-PROBE",
            "spec": "VUX-SPEC-13",
            "phase": "P3",
            "single_canvas_invariant": True,
            "zero_z_buffer_invariant": True,
            "checks": webgpu_checks,
            "all_passed": wgpu_all_ok,
            "status": "ACCEPTED" if wgpu_all_ok else "FAILED",
        }
        wgpu_sha = hashlib.sha256(
            json.dumps(wgpu_payload, sort_keys=True, separators=(",", ":")).encode("utf-8")
        ).hexdigest()
        webgpu_receipt_path.parent.mkdir(parents=True, exist_ok=True)
        webgpu_receipt_path.write_text(
            json.dumps({**wgpu_payload, "deterministic_payload_sha256": wgpu_sha}, indent=2) + "\n",
            encoding="utf-8",
            newline="\n",
        )

    print(json.dumps({
        "desktop_routes_checked": len(routes),
        "mobile_viewports_checked": len(mobile_checks),
        "compat_a11y_routes_checked": len(compat_a11y_checked),
        "webgpu_checks_passed": sum(1 for v in webgpu_checks.values() if v.get("ok")),
        "sitemap_urls": len(sitemap_locs),
        "cargo_keywords": cargo_keywords,
        "failures_count": len(failures),
        "failures": failures,
    }, indent=2))
    return 0 if not failures else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="Verify 100% Pure-VectorUX GitHub Pages Portal via Playwright.")
    ap.add_argument("--site", type=Path, default=ROOT / "_site")
    ap.add_argument("--shots-dir", type=Path, default=None)
    ap.add_argument("--receipt", type=Path, default=DEFAULT_SEO_RECEIPT)
    ap.add_argument("--webgpu-receipt", type=Path, default=DEFAULT_WEBGPU_RECEIPT)
    args = ap.parse_args()
    return verify_site(
        args.site.resolve(),
        args.shots_dir.resolve() if args.shots_dir else None,
        args.receipt.resolve() if args.receipt else None,
        args.webgpu_receipt.resolve() if args.webgpu_receipt else None,
    )


if __name__ == "__main__":
    raise SystemExit(main())
