#!/usr/bin/env python3
"""
VectorUXFramework — Production WASM32 + WebGL2 Pure-Vector Studio & `vux serve` E2E Proof Harness.

Verifies live in headless Playwright Chromium (1280x720) served directly by a real spawned
zero-dependency `vux serve` process:
  1. Zero HTML/CSS UI chrome on screen (DIR-05): 0 DOM UI elements, 0 innerText chars,
     body.children == ["CANVAS", "SCRIPT"], 0 banned tokens (fillText/drawImage/tailwindcss/<text).
  2. Zero hardware Z-buffer (DIR-01): WebGL2 DEPTH_BITS == 0, STENCIL_BITS == 0.
  3. Zero-import WASM32 runtime (DIR-02): imports == 0, zero console/page/GLSL errors.
  4. Zero per-frame heap leak across 120 live interactive WASM frames (delta arena head == 0 B).
  5. 100% deterministic frame SHA-256 repeatability in live browser WASM32.
  6. Interactive pure-vector hit-testing via real mouse clicks on WASM-reported hit zones.
  7. Empirical gl.readPixels hidden-line occlusion proof on Scene 04 (OCCLUSION LAB):
     OCCLUDED WIRE obscures hidden geometry behind opaque tessellation while X-RAY WIRE reveals it.
  8. Spatial dock alignment & closed-outline vector foundry glyph triangulation.
  9. Live `vux serve` auto-connect + real on-disk HTML file edit hot-reload (`rev 1 -> rev 2`).
 10. `2D FLATTEN UI` zero-sort O(N) fast path + exact `sceneOpaqueTris + sceneTransTris == sceneTris`.
 11. All 5 procedural GLSL 300 es shaders (01..05 WEB UI) + all 4 closed-outline fonts verified live.
 12. Writes immutable deterministic receipt to proofs/renders/studio_wasm32_webgl2_e2e.json
     plus 9 visual verification PNGs in proofs/renders/.
"""

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from collections import deque
from datetime import datetime, timezone
from pathlib import Path
from playwright.sync_api import sync_playwright

WORKSPACE = Path(__file__).resolve().parent.parent
STUDIO_DIR = WORKSPACE / "studio"
STUDIO_HTML = STUDIO_DIR / "index.html"
PROOFS_RENDERS = WORKSPACE / "proofs" / "renders"
RECEIPT_PATH = PROOFS_RENDERS / "studio_wasm32_webgl2_e2e.json"
VUX_BIN = WORKSPACE / "target" / "release" / ("vux.exe" if os.name == "nt" else "vux")

BANNED_PATTERNS = [
    "fillText",
    "strokeText",
    "measureText",
    "drawImage",
    "putImageData",
    "tailwindcss",
    "<text",
]

LIVE_HTML_V1 = """<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <title>VectorUX Live Web UI</title>
  <style>
    body { background-color: #f8fafc; color: #0f172a; font-size: 16px; padding: 14px; }
    header { background-color: #ffffff; border-color: #cbd5e1; border-width: 1px; border-radius: 10px; padding: 12px; margin: 6px; --vux-depth: 10px; }
    main { display: flex; gap: 22px; padding: 10px; background-color: #f8fafc; }
    section { background-color: #ffffff; border-color: #e2e8f0; border-width: 1px; border-radius: 8px; padding: 14px; width: 310px; --vux-depth: 8px; }
    form { background-color: #ffffff; padding: 4px; }
    input { background-color: #f8fafc; color: #334155; border-color: #cbd5e1; }
    table { background-color: #ffffff; border-color: #e2e8f0; }
    th { background-color: #f1f5f9; color: #475569; border-color: #e2e8f0; }
    td { background-color: #ffffff; color: #334155; border-color: #e2e8f0; }
    details { background-color: #eff6ff; color: #1e3a8a; border-color: #93c5fd; padding: 6px; }
    summary { color: #2563eb; }
    button { background-color: #2563eb; color: #ffffff; border-radius: 6px; padding: 6px; }
  </style>
</head>
<body>
  <header>
    <h1>VectorUX Equation Architecture</h1>
    <p>Live HTML5 + CSS-3D + SVG + MathML Served by vux serve</p>
  </header>
  <main>
    <section>
      <h2>Interactive Vector Form</h2>
      <form>
        <input type="text" value="Stiefel V3(R32)">
        <input type="range" min="0" max="100" value="68">
        <input type="checkbox" checked>
        <progress value="78" max="100"></progress>
        <button type="submit">Inspect Cell</button>
      </form>
      <table>
        <thead><tr><th>Class</th><th>Backend</th><th>Z-Buf</th></tr></thead>
        <tbody>
          <tr><td>0</td><td>Braille TTY</td><td>0 B</td></tr>
          <tr><td>1A</td><td>Mono 1-bit</td><td>0 B</td></tr>
          <tr><td>3</td><td>WebGL2 SDF</td><td>0 B</td></tr>
        </tbody>
      </table>
    </section>
    <section>
      <h2>SVG 2.0 &amp; MathML Core</h2>
      <svg width="240" height="108" viewBox="0 0 240 108">
        <rect x="6" y="6" width="228" height="96" rx="10" fill="#0284c7" stroke="#bae6fd" stroke-width="2"/>
        <circle cx="68" cy="54" r="28" fill="#f59e0b" stroke="#fef3c7" stroke-width="2"/>
        <path d="M 114 82 Q 156 16 212 74" fill="none" stroke="#ffffff" stroke-width="3"/>
      </svg>
      <math><mrow><mi>J</mi><mo>=</mo><mi>D</mi><mo>+</mo><mi>λ</mi><mi>R</mi></mrow></math>
      <details open><summary>BSP Invariant</summary><p>0 Occlusion Inversions</p></details>
    </section>
  </main>
</body>
</html>
"""

LIVE_HTML_V2 = LIVE_HTML_V1.replace(
    "Live HTML5 + CSS-3D + SVG + MathML Served by vux serve",
    "HOT-RELOAD REV #2 VERIFIED LIVE IN ZERO-IMPORT WASM32",
)


def canonical_json(obj) -> str:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"))


def sha256_bytes(b: bytes) -> str:
    return hashlib.sha256(b).hexdigest()


def wait_frames(page, n=6):
    page.evaluate(
        f"""() => new Promise(resolve => {{
            let c = 0;
            function step() {{
                if (++c >= {n}) resolve();
                else requestAnimationFrame(step);
            }}
            requestAnimationFrame(step);
        }})"""
    )


def click_widget(page, snap, widget_id: int):
    z = next((h for h in snap["hitZones"] if h["id"] == widget_id), None)
    assert z is not None, f"Widget id={widget_id} missing from WASM hitZones"
    cx = z["x"] + z["w"] * 0.5
    cy = z["y"] + z["h"] * 0.5
    page.mouse.click(cx, cy)
    wait_frames(page, 6)
    return page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")


def start_vux_serve(target_html: Path):
    assert VUX_BIN.is_file(), f"Missing release CLI binary at {VUX_BIN}"
    proc = subprocess.Popen(
        [str(VUX_BIN), "serve", str(target_html), "--port", "0", "--studio-dir", str(STUDIO_DIR)],
        cwd=str(WORKSPACE),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    log_tail: deque[str] = deque(maxlen=60)
    url_box: list[str] = []
    ready_ev = threading.Event()

    def _drain() -> None:
        assert proc.stdout is not None
        for line in proc.stdout:
            log_tail.append(line.rstrip())
            if not url_box:
                m = re.search(r"http://127\.0\.0\.1:(\d+)/", line)
                if m:
                    url_box.append(f"http://127.0.0.1:{m.group(1)}/")
                    ready_ev.set()

    t = threading.Thread(target=_drain, daemon=True)
    t.start()
    if not ready_ev.wait(timeout=15.0) or not url_box:
        proc.terminate()
        raise RuntimeError(
            f"Timed out waiting for vux serve startup banner (rc={proc.poll()}). Tail:\n"
            + "\n".join(log_tail)
        )
    return proc, url_box[0], log_tail


def main():
    t0 = time.perf_counter()
    PROOFS_RENDERS.mkdir(parents=True, exist_ok=True)

    html_src = STUDIO_HTML.read_text(encoding="utf-8")
    banned_hits = [tok for tok in BANNED_PATTERNS if tok in html_src]
    static_banlist_clean = len(banned_hits) == 0

    tmp_dir = Path(tempfile.mkdtemp(prefix="vux_serve_e2e_"))
    live_file = tmp_dir / "live_showcase.html"
    live_file.write_text(LIVE_HTML_V1, encoding="utf-8")

    proc, url, serve_log_tail = start_vux_serve(live_file)
    console_errors = []
    page_errors = []

    try:
        with sync_playwright() as p:
            launch_args = ["--enable-webgl", "--ignore-gpu-blocklist", "--use-gl=angle"]
            if sys.platform != "win32":
                launch_args.extend(["--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
            browser = p.chromium.launch(
                headless=True,
                args=launch_args,
            )
            page = browser.new_page(viewport={"width": 1280, "height": 720})
            page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
            page.on("pageerror", lambda e: page_errors.append(str(e)))

            page.goto(url, wait_until="load", timeout=45000)
            try:
                page.wait_for_function(
                    "() => window.__VUX_STUDIO__ && window.__VUX_STUDIO__.ready === true && window.__VUX_STUDIO__.getSnapshot().liveServerConnected === true",
                    timeout=45000,
                )
            except Exception as exc:
                diag = page.evaluate("() => ({ hasStudio: !!window.__VUX_STUDIO__, ready: window.__VUX_STUDIO__ && window.__VUX_STUDIO__.ready })")
                raise RuntimeError(
                    f"Studio boot timeout: {exc}\n"
                    f"diag={diag}\nconsole_errors={console_errors}\npage_errors={page_errors}\n"
                    f"vux_serve_tail={list(serve_log_tail)[-15:]}"
                ) from exc
            wait_frames(page, 8)

            # 1. Live `vux serve` initial capture: Scene 05 LIVE HTML + 05 WEB UI + 2D FLATTEN: ON
            snap_live_v1 = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
            p7 = PROOFS_RENDERS / "studio_07_webui_live_html_2d.png"
            page.screenshot(path=str(p7))

            # 2. Mutate live HTML on disk and verify real automatic hot-reload (`rev 1 -> rev 2`)!
            live_file.write_text(LIVE_HTML_V2, encoding="utf-8")
            page.wait_for_function(
                "() => window.__VUX_STUDIO__.getSnapshot().liveHtmlRev >= 2",
                timeout=20000,
            )
            wait_frames(page, 6)
            snap_live_v2 = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
            hot_reload_ok = (
                snap_live_v1["liveServerConnected"]
                and snap_live_v1["liveHtmlRev"] == 1
                and snap_live_v2["liveHtmlRev"] >= 2
                and snap_live_v1["frameSha256"] != snap_live_v2["frameSha256"]
            )

            # 3. Measure 2D FLATTEN vs 3D BSP on Scene 05 LIVE HTML (`05 WEB UI`)
            page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setLoopPaused(true);
                s.setParam(1, 4, false);       // Scene 05: LIVE HTML
                s.setParam(12, 4, false);      // Shader 05: WEB UI
                s.setParam(14, 1, false);      // 2D FLATTEN: ON
                s.setParam(3, 0, false);       // auto_orbit = false
            }""")
            snap_s5_2d = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setParam(14, 0, false);      // 2D FLATTEN: OFF (3D BSP)
                s.setParam(4, 0.34, true);     // yaw
                s.setParam(5, 0.20, true);     // pitch
                s.setParam(15, 1.45, true);    // z_explode
            }""")
            snap_s5_3d = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            p8 = PROOFS_RENDERS / "studio_08_webui_live_html_3d.png"
            page.screenshot(path=str(p8))

            flatten_ok = (
                snap_s5_2d["flatten2d"] is True
                and snap_s5_2d["sortBypassed"] is True
                and snap_s5_3d["flatten2d"] is False
                and snap_s5_3d["sortBypassed"] is False
                and snap_s5_2d["sceneTris"] < snap_s5_3d["sceneTris"]
                and (snap_s5_2d["sceneOpaqueTris"] + snap_s5_2d["sceneTransTris"] == snap_s5_2d["sceneTris"])
                and (snap_s5_3d["sceneOpaqueTris"] + snap_s5_3d["sceneTransTris"] == snap_s5_3d["sceneTris"])
            )

            # 4. Exercise ALL 5 shaders (0..4) & ALL 4 closed-outline fonts (0..3) live in WebGL2
            shader_font_ok = True
            for sh in range(5):
                for fn in range(4):
                    page.evaluate(
                        f"() => {{ const s = window.__VUX_STUDIO__; s.setParam(12, {sh}, false); s.setParam(13, {fn}, false); }}"
                    )
                    st_sf = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
                    if st_sf["shaderPreset"] != sh or st_sf["fontStyle"] != fn or st_sf["glyphTris"] < 1000:
                        shader_font_ok = False
            # Capture stylized Shader 03 CYBER CRT + Font 02 EUROSTILE CYBER on Scene 05 3D
            page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setParam(1, 4, false);
                s.setParam(12, 2, false);      // 03 CYBER CRT
                s.setParam(13, 1, false);      // 02 EUROSTILE CYBER
                s.setParam(14, 0, false);      // 3D BSP
                s.setParam(4, 0.32, true);
                s.setParam(5, 0.20, true);
            }""")
            page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            p9 = PROOFS_RENDERS / "studio_09_cyber_crt_eurostile.png"
            page.screenshot(path=str(p9))

            # 5. Deterministic Scene 01 SOLID (`01 PBR METAL` CAD default, `01 NEO GEOMETRIC`, 3D) + 120-frame zero-leak audit
            page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setParam(1, 0, false);       // Scene 01: OPTICAL ORRERY CAD Assembly
                s.setParam(0, 0, false);       // Mode 0: SOLID
                s.setParam(12, 0, false);      // Shader 01: PBR METAL (CAD default)
                s.setParam(13, 0, false);      // Font 01: NEO GEOMETRIC
                s.setParam(14, 0, false);      // 3D mode
                s.setParam(3, 0, false);       // auto_orbit = false
                s.setParam(4, 0.56, true);
                s.setParam(5, 0.30, true);
                s.setParam(6, 0.80, true);
                s.setParam(7, 0, false);       // BSP datum OFF by default
                s.setParam(8, 0, false);       // Structural CAD B-Rep contours (ALL-TRI OFF)
                s.setParam(15, 1.0, true);     // z_explode = 1.0
                s.setParam(20, 0, false);      // Clean CAD assembly on Scene 01 (3DGS ON in Scene 07)
                s.setParam(21, 1, false);      // CAD ground grid ON
                s.setParam(22, 1, false);      // 35mm optical halation ON
            }""")
            pair = page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.stepDeterministicFrame();
                const a = s.stepDeterministicFrame();
                const b = s.stepDeterministicFrame();
                return { a, b };
            }""")
            snap_a = pair["a"]
            snap_b = pair["b"]
            wasm_det_match = snap_a["frameSha256"] == snap_b["frameSha256"]

            leak_audit = page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                const snapBefore = s.getSnapshot();
                const headBefore = snapBefore.arenaLiveHeadBytes;
                const cacheHitsBefore = snapBefore.uiCacheHitsTotal || 0;
                const times = [];
                for (let i = 0; i < 120; i++) {
                    const st = s.stepDeterministicFrame();
                    times.push(st.wasmFrameMs);
                }
                const after = s.getSnapshot();
                times.sort((a, b) => a - b);
                return {
                    headBefore,
                    headAfter: after.arenaLiveHeadBytes,
                    peakBytes: after.arenaPeakBytes,
                    deltaHeadBytes: after.arenaLiveHeadBytes - headBefore,
                    cacheHitsBefore,
                    cacheHitsAfter: after.uiCacheHitsTotal || 0,
                    deltaUiCacheHits: (after.uiCacheHitsTotal || 0) - cacheHitsBefore,
                    medianFrameMs: times[60],
                    p99FrameMs: times[118],
                };
            }""")
            page.evaluate("() => window.__VUX_STUDIO__.setLoopPaused(false)")
            wait_frames(page, 4)

            left_dock = next(z for z in snap_a["hitZones"] if z["id"] == 100)
            right_dock = next(z for z in snap_a["hitZones"] if z["id"] == 101)
            spatial_ok = (left_dock["x"] + left_dock["w"] < 640.0) and (right_dock["x"] > 640.0)

            # Capture 1: Scene 01 SOLID VECTOR (05 WEB UI)
            p1 = PROOFS_RENDERS / "studio_01_solid.png"
            page.screenshot(path=str(p1))

            # Click pure-vector button WIDGET_MODE_1 (id=2 -> OCCLUDED WIRE)
            snap_w1 = click_widget(page, snap_a, 2)
            p2 = PROOFS_RENDERS / "studio_02_occluded_wire.png"
            page.screenshot(path=str(p2))

            # Click pure-vector button WIDGET_MODE_2 (id=3 -> X-RAY WIRE)
            snap_w2 = click_widget(page, snap_w1, 3)
            p3 = PROOFS_RENDERS / "studio_03_xray_wire.png"
            page.screenshot(path=str(p3))

            # Click Scene 04 (id=7 -> OCCLUSION LAB) & switch back to OCCLUDED WIRE (id=2)
            snap_s4 = click_widget(page, snap_w2, 7)
            snap_s4 = click_widget(page, snap_s4, 2)
            page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setParam(4, 0.22, true);
                s.setParam(5, 0.16, true);
                s.setParam(6, 0.60, true);
            }""")
            wait_frames(page, 6)
            p4 = PROOFS_RENDERS / "studio_04_occlusion_lab_wire.png"
            page.screenshot(path=str(p4))

            # Background-relative ink pixel sampler (works for BOTH daylight 05 WEB UI & dark shaders!)
            def sample_roi_ink(x0, y0, w, h):
                return page.evaluate(f"""() => {{
                    const c = document.getElementById('vux');
                    const gl = c.getContext('webgl2');
                    const bgPx = new Uint8Array(4);
                    gl.readPixels(300, 120, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, bgPx);
                    const px = new Uint8Array({w} * {h} * 4);
                    gl.readPixels({x0}, {y0}, {w}, {h}, gl.RGBA, gl.UNSIGNED_BYTE, px);
                    let lit = 0, bg = 0;
                    for (let i = 0; i < px.length; i += 4) {{
                        const dr = Math.abs(px[i] - bgPx[0]);
                        const dg = Math.abs(px[i+1] - bgPx[1]);
                        const db = Math.abs(px[i+2] - bgPx[2]);
                        if (dr > 18 || dg > 18 || db > 18) lit++;
                        else bg++;
                    }}
                    return {{ lit, bg, total: {w} * {h}, bgRgb: [bgPx[0], bgPx[1], bgPx[2]] }};
                }}""")

            occ_roi = sample_roi_ink(500, 290, 140, 140)
            snap_s4_xray = click_widget(page, snap_s4, 3)
            xray_roi = sample_roi_ink(500, 290, 140, 140)

            # Capture 5: Scene 02 STIEFEL 16D SOLID (id=5, mode=0 -> id=1)
            snap_s2 = click_widget(page, snap_s4_xray, 5)
            snap_s2 = click_widget(page, snap_s2, 1)
            page.evaluate("() => { window.__VUX_STUDIO__.setParam(4, 0.42, true); window.__VUX_STUDIO__.setParam(5, 0.24, true); }")
            wait_frames(page, 6)
            p5 = PROOFS_RENDERS / "studio_05_stiefel16d_solid.png"
            page.screenshot(path=str(p5))

            # Capture 6: Scene 03 VUX-FONT 3D Mode 2 (id=6, OCCLUDED WIRE id=2)
            snap_s3 = click_widget(page, snap_s2, 6)
            snap_s3 = click_widget(page, snap_s3, 2)
            page.evaluate("() => { window.__VUX_STUDIO__.setParam(4, 0.16, true); window.__VUX_STUDIO__.setParam(5, 0.10, true); }")
            wait_frames(page, 6)
            p6 = PROOFS_RENDERS / "studio_06_vuxfont_mode2_wire.png"
            page.screenshot(path=str(p6))

            # Capture 10: Scene 07 LUMINA 3DGS Photometric Turntable Scan (id=85, SOLID id=1) + TOP snap (id=87)
            snap_s7 = click_widget(page, snap_s3, 85)
            snap_s7 = click_widget(page, snap_s7, 1)
            page.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setParam(4, 0.48, true);
                s.setParam(5, 0.30, true);
                s.setParam(6, 0.80, true);
            }""")
            wait_frames(page, 6)
            snap_s7 = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
            p10 = PROOFS_RENDERS / "studio_10_lumina_3dgs.png"
            page.screenshot(path=str(p10))
            snap_s7_top = click_widget(page, snap_s7, 87)
            lumina_3dgs_ok = (
                snap_s7["sceneIndex"] == 6
                and snap_s7.get("splatCount", 0) >= 1500
                and snap_s7["depthBits"] == 0
                and snap_s7.get("glError", 0) == 0
                and snap_s7_top["frameSha256"] != snap_s7["frameSha256"]
            )

            # 6. Opt-in Hardware Z-Buffer (?bench_zbuf=1) comparison measurement on identical Scene 01 120-frame loop
            zbuf_url = url + ("&" if "?" in url else "?") + "bench_zbuf=1"
            page_z = browser.new_page(viewport={"width": 1280, "height": 720})
            page_z.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
            page_z.on("pageerror", lambda e: page_errors.append(str(e)))
            page_z.goto(zbuf_url, wait_until="load", timeout=45000)
            page_z.wait_for_function(
                "() => window.__VUX_STUDIO__ && window.__VUX_STUDIO__.ready === true",
                timeout=45000,
            )
            wait_frames(page_z, 6)
            zbuf_audit = page_z.evaluate("""() => {
                const s = window.__VUX_STUDIO__;
                s.setLoopPaused(true);
                s.setParam(1, 0, false);
                s.setParam(0, 0, false);
                s.setParam(12, 0, false);
                s.setParam(13, 0, false);
                s.setParam(14, 0, false);
                s.setParam(3, 0, false);
                s.setParam(4, 0.56, true);
                s.setParam(5, 0.30, true);
                s.setParam(6, 0.80, true);
                s.stepDeterministicFrame();
                const times = [];
                for (let i = 0; i < 120; i++) {
                    const st = s.stepDeterministicFrame();
                    times.push(st.wasmFrameMs);
                }
                const after = s.getSnapshot();
                times.sort((a, b) => a - b);
                return {
                    depthBits: after.depthBits,
                    benchZbuf: after.benchZbuf,
                    glError: after.glError,
                    medianFrameMs: times[60],
                    p99FrameMs: times[118],
                };
            }""")
            page_z.close()

            browser.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            proc.kill()
        try:
            live_file.unlink(missing_ok=True)
            tmp_dir.rmdir()
        except OSError:
            pass

    hit_testing_ok = (
        snap_w1["renderMode"] == 1
        and snap_w2["renderMode"] == 2
        and snap_s4["sceneIndex"] == 3
        and snap_s4["renderMode"] == 1
        and snap_s2["sceneIndex"] == 1
        and snap_s2["renderMode"] == 0
        and snap_s3["sceneIndex"] == 2
        and snap_s3["renderMode"] == 1
    )
    extra_xray_px = xray_roi["lit"] - occ_roi["lit"]
    ui_cache_ok = (
        leak_audit["deltaUiCacheHits"] >= 100
        and snap_w1["uiStaticGen"] > snap_a["uiStaticGen"]
        and snap_w1["uiCacheHit"] is True
    )
    zbuf_opt_in_ok = (
        zbuf_audit["benchZbuf"] is True
        and zbuf_audit["depthBits"] >= 16
        and zbuf_audit["glError"] == 0
    )
    p99_within_16ms = leak_audit["p99FrameMs"] <= 16.0

    checks = [
        {
            "name": "dir05_zero_html_css_dom_ui_elements",
            "measured": snap_a["domUiElementCount"],
            "threshold": "== 0 (with body children == [CANVAS, SCRIPT] and innerText == 0)",
            "unit": "elements",
            "passed": snap_a["domUiElementCount"] == 0
            and snap_a["domInnerTextLen"] == 0
            and snap_a["bodyChildTags"] == ["CANVAS", "SCRIPT"],
        },
        {
            "name": "dir05_static_js_banlist_clean",
            "measured": len(banned_hits),
            "threshold": "== 0 banned tokens (fillText/drawImage/tailwindcss/<text)",
            "unit": "violations",
            "passed": static_banlist_clean,
        },
        {
            "name": "dir01_webgl2_zero_hardware_z_buffer",
            "measured": snap_a["depthBits"],
            "threshold": "== 0 (DEPTH_BITS == 0 and STENCIL_BITS == 0)",
            "unit": "bits",
            "passed": snap_a["depthBits"] == 0 and snap_a["stencilBits"] == 0,
        },
        {
            "name": "dir02_wasm32_zero_host_imports",
            "measured": snap_a["wasmImports"],
            "threshold": "== 0",
            "unit": "imports",
            "passed": snap_a["wasmImports"] == 0,
        },
        {
            "name": "zero_console_and_page_errors",
            "measured": len(console_errors) + len(page_errors) + (1 if snap_a.get("glError", 0) != 0 else 0),
            "threshold": "== 0 (console, page, and WebGL2 gl.getError() == 0)",
            "unit": "errors",
            "passed": len(console_errors) == 0 and len(page_errors) == 0 and snap_a.get("glError", 0) == 0,
        },
        {
            "name": "wasm32_120_frame_zero_arena_memory_leak",
            "measured": leak_audit["deltaHeadBytes"],
            "threshold": "== 0 B leaked across 120 consecutive live frames",
            "unit": "bytes",
            "passed": leak_audit["deltaHeadBytes"] == 0,
        },
        {
            "name": "wasm32_live_frame_sha256_bit_determinism",
            "measured": 1 if wasm_det_match else 0,
            "threshold": "== 1",
            "unit": "bool",
            "passed": wasm_det_match,
        },
        {
            "name": "pure_vector_hit_testing_mode_and_scene_switches",
            "measured": 1 if hit_testing_ok else 0,
            "threshold": "== 1 (all 6 real mouse clicks switched WASM state cleanly)",
            "unit": "bool",
            "passed": hit_testing_ok,
        },
        {
            "name": "dir05_tessellation_occlusion_vs_xray_wire_pixels",
            "measured": extra_xray_px,
            "threshold": ">= 500 extra hidden wireframe pixels revealed in X-RAY WIRE vs OCCLUDED WIRE",
            "unit": "pixels",
            "passed": extra_xray_px >= 500,
        },
        {
            "name": "spatial_dock_alignment_and_vux_font_triangulation",
            "measured": snap_a["glyphTris"],
            "threshold": ">= 1000 closed-outline UI glyph triangles with left dock < W/2 and right dock > W/2",
            "unit": "triangles",
            "passed": spatial_ok and snap_a["glyphTris"] >= 1000,
        },
        {
            "name": "vux_serve_live_html_auto_connect_and_hot_reload",
            "measured": snap_live_v2["liveHtmlRev"],
            "threshold": ">= 2 after live on-disk HTML edit",
            "unit": "revisions",
            "passed": hot_reload_ok,
        },
        {
            "name": "flatten_2d_zero_sort_fast_path_and_tri_sum_identity",
            "measured": snap_s5_3d["sceneTris"] - snap_s5_2d["sceneTris"],
            "threshold": "> 0 fewer scene triangles with sortBypassed == true and OPQ+TRN == sceneTris",
            "unit": "triangles_saved",
            "passed": flatten_ok,
        },
        {
            "name": "all_5_glsl_shaders_and_4_closed_outline_fonts_verified",
            "measured": 20 if shader_font_ok else 0,
            "threshold": "== 20 (5 shaders x 4 closed-outline fonts)",
            "unit": "combinations",
            "passed": shader_font_ok,
        },
        {
            "name": "ui_static_cache_hits_and_button_invalidation",
            "measured": leak_audit["deltaUiCacheHits"],
            "threshold": ">= 100 cache hits in 120 frames + uiStaticGen bump on click",
            "unit": "hits",
            "passed": ui_cache_ok,
        },
        {
            "name": "opt_in_bench_zbuf_comparison_verified",
            "measured": zbuf_audit["depthBits"],
            "threshold": ">= 16 DEPTH_BITS when ?bench_zbuf=1 (default remains 0)",
            "unit": "bits",
            "passed": zbuf_opt_in_ok,
        },
        {
            "name": "certified_120_frame_p99_within_16ms",
            "measured": 1 if p99_within_16ms else 0,
            "threshold": "== 1 (wasm_120_frame_p99_ms <= 16.0 ms)",
            "unit": "bool",
            "passed": p99_within_16ms,
        },
        {
            "name": "scene07_lumina_3dgs_splats_and_cad_camera_snap",
            "measured": snap_s7.get("splatCount", 0),
            "threshold": ">= 1500 oriented EWA 3DGS splats on Scene 07 with 0-bit Z-buffer and live TOP camera snap",
            "unit": "splats",
            "passed": lumina_3dgs_ok,
        },
    ]

    passed_count = sum(1 for c in checks if c["passed"])
    failed_count = len(checks) - passed_count
    all_passed = failed_count == 0

    det_payload = {
        "schema_version": "vux-proof-v1",
        "gate_id": "STUDIO-WASM32-WEBGL2-DIR05-E2E",
        "directives_verified": ["DIR-01", "DIR-02", "DIR-05"],
        "viewport": [1280, 720],
        "wasm_artifact": {
            "size_bytes": snap_a["wasmBytes"],
            "import_count": snap_a["wasmImports"],
            "arena_peak_bytes": leak_audit["peakBytes"],
            "arena_delta_120_frames_bytes": leak_audit["deltaHeadBytes"],
        },
        "scene1_solid_metrics": {
            "scene_tris": snap_a["sceneTris"],
            "ui_tris": snap_a["uiTris"],
            "opaque_tris": snap_a["opaqueTris"],
            "trans_tris": snap_a["transTris"],
            "vux_font_glyph_tris": snap_a["glyphTris"],
            "bsp_max_depth": snap_a["bspMaxDepth"],
            "frame_sha256": snap_a["frameSha256"],
        },
        "scene2_stiefel16d_bsp_depth": snap_s2["bspMaxDepth"],
        "scene3_vuxfont_mode2_scene_tris": snap_s3["sceneTris"],
        "scene4_occlusion_roi": {
            "occluded_wire_lit_px": occ_roi["lit"],
            "xray_wire_lit_px": xray_roi["lit"],
            "extra_hidden_wire_px_revealed": extra_xray_px,
        },
        "scene5_live_html_metrics": {
            "hot_reload_rev_before": snap_live_v1["liveHtmlRev"],
            "hot_reload_rev_after": snap_live_v2["liveHtmlRev"],
            "flatten_2d_scene_tris": snap_s5_2d["sceneTris"],
            "bsp_3d_scene_tris": snap_s5_3d["sceneTris"],
            "flatten_2d_sort_bypassed": snap_s5_2d["sortBypassed"],
            "dom_nodes_compiled": snap_s5_2d["liveDomNodes"],
            "aria_nodes_compiled": snap_s5_2d["liveAriaNodes"],
            "shader_presets_verified": 5,
            "vector_fonts_verified": 4,
        },
        "dom_audit": {
            "dom_ui_element_count": snap_a["domUiElementCount"],
            "dom_inner_text_len": snap_a["domInnerTextLen"],
            "body_child_tags": snap_a["bodyChildTags"],
            "banned_js_hits": banned_hits,
            "depth_bits": snap_a["depthBits"],
            "stencil_bits": snap_a["stencilBits"],
        },
        "checks": checks,
        "passed_count": passed_count,
        "failed_count": failed_count,
        "all_passed": all_passed,
    }

    det_sha256 = sha256_bytes(canonical_json(det_payload).encode("utf-8"))
    wall_ms = round((time.perf_counter() - t0) * 1000.0, 2)

    receipt = {
        **det_payload,
        "status": "ACCEPTED" if all_passed else "FAILED",
        "deterministic_payload_sha256": det_sha256,
        "screenshots": [
            "proofs/renders/studio_01_solid.png",
            "proofs/renders/studio_02_occluded_wire.png",
            "proofs/renders/studio_03_xray_wire.png",
            "proofs/renders/studio_04_occlusion_lab_wire.png",
            "proofs/renders/studio_05_stiefel16d_solid.png",
            "proofs/renders/studio_06_vuxfont_mode2_wire.png",
            "proofs/renders/studio_07_webui_live_html_2d.png",
            "proofs/renders/studio_08_webui_live_html_3d.png",
            "proofs/renders/studio_09_cyber_crt_eurostile.png",
            "proofs/renders/studio_10_lumina_3dgs.png",
        ],
        "run_metadata": {
            "timestamp_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "wasm_120_frame_median_ms": round(leak_audit["medianFrameMs"], 3),
            "wasm_120_frame_p99_ms": round(leak_audit["p99FrameMs"], 3),
            "zbuf_comparison": {
                "certified_depth_bits": snap_a["depthBits"],
                "certified_median_ms": round(leak_audit["medianFrameMs"], 3),
                "certified_p99_ms": round(leak_audit["p99FrameMs"], 3),
                "zbuf_depth_bits": zbuf_audit["depthBits"],
                "zbuf_bench_enabled": zbuf_audit["benchZbuf"],
                "zbuf_median_ms": round(zbuf_audit["medianFrameMs"], 3),
                "zbuf_p99_ms": round(zbuf_audit["p99FrameMs"], 3),
            },
            "wall_clock_ms": wall_ms,
        },
    }

    RECEIPT_PATH.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps(receipt, indent=2))
    if not all_passed:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
