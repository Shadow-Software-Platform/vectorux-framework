#!/usr/bin/env python3
"""
VectorUXFramework — Phase P3 Converged VUX-Studio Dual-WASM & Ring-Buffer E2E Proof Harness.

Verifies live in headless Playwright Chromium served by real zero-dependency `vux serve`:
  1. CertifiedFullVector default (`/vux_studio.html`):
       - rendered_dom_ui_pixels == 0, domUiElementCount == 0
       - depth_bits == 0, stencil_bits == 0, glError == 0, console/page errors == 0
       - Module A (`vux_wasm_shim.wasm`) has strictly 0 WASM host imports
  2. Multi-pane switching across all 7 panes (Canvas..ProblemsProofs) & 3 BuilderModes (Play/Craft/Engineer).
  3. 120-frame benchmark: wasm_120_frame_p99_ms <= 16.0, incremental_input_ms < 5.0, 0 B leak.
  4. Mandatory Negative Control #1: oversized TLV (`payload_len = 300_000 > 256 KiB`) & invalid UTF-8
     (`[0xFF, 0xFE, 0x80]`) dropped deterministically (`WASM_ERR_INVALID_INPUT == -22`, `arena_delta == 0 B`).
  5. Mandatory Negative Control #2: `10,000` alloc/free cycles (`> 4096`) + `500` incremental frames ->
     `0 B` linear-memory leak and `0` `arena_reset(0)` full re-parses!
  6. Opt-in CompatMode (`/vux_studio.html?compat=1`):
       - Module B WebWorker (`vux_studio_compat.wasm`, <= 128 MiB) projects validated VuxScreenGraph
         delta into Module A `INBOUND_EVENT_RING` (`0x0007`), `rendered_dom_ui_pixels == 0`!
  7. Writes deterministic receipt to `proofs/renders/studio_unified_workbench_e2e.json`.
"""

import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path
from playwright.sync_api import sync_playwright

WORKSPACE = Path(__file__).resolve().parent.parent
VUX_BIN = WORKSPACE / "target" / "release" / ("vux.exe" if os.name == "nt" else "vux")
RECEIPT_PATH = WORKSPACE / "proofs" / "renders" / "studio_unified_workbench_e2e.json"


def pick_free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_server_ready(port: int, timeout_s: float = 10.0) -> None:
    import urllib.request
    deadline = time.time() + timeout_s
    url = f"http://127.0.0.1:{port}/api/health"
    while time.time() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=1.0) as r:
                if r.status == 200:
                    return
        except Exception:
            time.sleep(0.1)
    raise RuntimeError(f"vux serve failed to become healthy on port {port}")


def main() -> int:
    if not VUX_BIN.is_file():
        print(f"ERROR: missing {VUX_BIN}", file=sys.stderr)
        return 1

    port = pick_free_port()
    srv = subprocess.Popen(
        [str(VUX_BIN), "serve", "showcase", "--port", str(port), "--host", "127.0.0.1", "--studio-dir", "studio"],
        cwd=str(WORKSPACE),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )
    try:
        wait_server_ready(port)
        console_errs = []
        page_errs = []
        http_errs = []

        with sync_playwright() as p:
            launch_args = ["--enable-webgl", "--ignore-gpu-blocklist"]
            if sys.platform != "win32":
                launch_args.extend(["--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader"])
            browser = p.chromium.launch(headless=True, args=launch_args)
            ctx = browser.new_context(viewport={"width": 1280, "height": 720}, device_scale_factor=1)
            page = ctx.new_page()
            page.on("console", lambda m: console_errs.append(m.text) if m.type == "error" else None)
            page.on("pageerror", lambda e: page_errs.append(str(e)))
            page.on("response", lambda r: http_errs.append(f"{r.status} {r.url}") if r.status >= 400 else None)

            # 1. CertifiedFullVector default mode
            page.goto(f"http://127.0.0.1:{port}/vux_studio.html", wait_until="domcontentloaded", timeout=30000)
            page.wait_for_function("() => Boolean(window.__VUX_WORKBENCH__)", timeout=15000)
            st0 = page.evaluate("() => window.__VUX_WORKBENCH__.getStatus()")
            dom_px = page.evaluate("() => window.__VUX_WORKBENCH__.getRenderedDomUiPixels()")
            dom_cnt = page.evaluate("() => window.__VUX_WORKBENCH__.getDomUiElementCount()")
            gl_errs = page.evaluate("() => window.__VUX_WORKBENCH__.getGlErrorCount()")

            assert dom_px == 0, f"expected 0 rendered DOM UI pixels, got {dom_px}"
            assert dom_cnt == 0, f"expected 0 DOM UI elements in CertifiedFullVector, got {dom_cnt}"
            assert st0["depthBits"] == 0 and st0["stencilBits"] == 0, f"non-zero Z/stencil: {st0}"
            assert st0["modAImportsCount"] == 0, f"Module A imports != 0: {st0}"
            assert gl_errs == 0, f"GL error count={gl_errs}"
            assert st0["tris"] > 100, f"expected rendered workbench triangles, got {st0['tris']}"
            assert set(st0["outboundPacketKinds"]) >= {0x8001, 0x8002, 0x8003}, f"missing outbound TLVs: {st0}"

            # 2. Switch across all 3 BuilderModes and 7 panes
            for mode in (0, 1, 2):
                assert page.evaluate("(m) => window.__VUX_WORKBENCH__.setMode(m)", mode) == 0
            for pane in range(7):
                assert page.evaluate("(p) => window.__VUX_WORKBENCH__.selectPane(p)", pane) == 0

            # 3. 120-frame timing & 0 B leak check + incremental input latency (< 5.0 ms)
            bench120 = page.evaluate("""() => {
                const wb = window.__VUX_WORKBENCH__;
                const s0 = wb.getStatus();
                const head0 = s0.arenaHead;
                const reparse0 = s0.fullReparses;
                const frameTimes = [];
                const inputTimes = [];
                for (let i = 0; i < 120; i++) {
                    const ti0 = performance.now();
                    wb.sendPointer(2, 320 + (i % 400), 180 + (i % 200));
                    wb.sendKey(39);
                    inputTimes.push(performance.now() - ti0);
                    const r = wb.renderOnce(0.016);
                    frameTimes.push(r.wasmMs);
                }
                const s1 = wb.getStatus();
                frameTimes.sort((a, b) => a - b);
                inputTimes.sort((a, b) => a - b);
                return {
                    head0,
                    head1: s1.arenaHead,
                    leakBytes: Math.max(0, s1.arenaHead - head0),
                    reparseDelta: s1.fullReparses - reparse0,
                    p99FrameMs: frameTimes[Math.floor(frameTimes.length * 0.99)],
                    p99InputMs: inputTimes[Math.floor(inputTimes.length * 0.99)],
                };
            }""")
            assert bench120["leakBytes"] == 0, f"120-frame leak: {bench120}"
            assert bench120["reparseDelta"] == 0, f"unexpected full reparse during 120 incremental frames: {bench120}"
            assert bench120["p99FrameMs"] <= 16.0, f"p99 frame > 16.0 ms: {bench120}"
            assert bench120["p99InputMs"] < 5.0, f"incremental input >= 5.0 ms: {bench120}"

            # 4. Mandatory Negative Control #1: oversized TLV (> 256 KiB) & invalid UTF-8
            neg1 = page.evaluate("""() => {
                const wb = window.__VUX_WORKBENCH__;
                const headBefore = wb.getStatus().arenaHead;
                const rcOversized = wb.pushTlv(0x0004, new Uint8Array(16), 300000);
                const rcBadUtf8 = wb.insertUtf8Bytes([0xFF, 0xFE, 0x80]);
                wb.renderOnce(0.016);
                const sAfter = wb.getStatus();
                return {
                    rcOversized,
                    rcBadUtf8,
                    arenaDelta: Math.max(0, sAfter.arenaHead - headBefore),
                    dropped: sAfter.droppedPackets,
                };
            }""")
            assert neg1["rcOversized"] == -22, f"oversized TLV not rejected cleanly: {neg1}"
            assert neg1["rcBadUtf8"] == -22, f"invalid UTF-8 not rejected cleanly: {neg1}"
            assert neg1["arenaDelta"] == 0, f"negative control leaked arena bytes: {neg1}"
            assert neg1["dropped"] >= 2, f"expected droppedPackets >= 2: {neg1}"

            # 5. Mandatory Negative Control #2: 10,000 alloc/free cycles (> 4096) + 500 incremental frames
            neg2 = page.evaluate("""() => {
                const wb = window.__VUX_WORKBENCH__;
                const headBefore = wb.getStatus().arenaHead;
                const reparseBefore = wb.getStatus().fullReparses;
                const stressLeak = wb.runAllocStress(10000);
                for (let i = 0; i < 500; i++) {
                    wb.sendPointer(2, 200 + (i % 600), 140 + (i % 300));
                    wb.sendKey(i % 2 === 0 ? 39 : 40);
                    wb.renderOnce(0.016);
                }
                const sEnd = wb.getStatus();
                return {
                    stressLeak,
                    arenaDelta: Math.max(0, sEnd.arenaHead - headBefore),
                    reparseDelta: sEnd.fullReparses - reparseBefore,
                    incrementalTicks: sEnd.incrementalTicks,
                };
            }""")
            assert neg2["stressLeak"] == 0, f"10k alloc/free cycles leaked: {neg2}"
            assert neg2["arenaDelta"] == 0, f"500 incremental frames leaked: {neg2}"
            assert neg2["reparseDelta"] == 0, f"500 incremental frames triggered re-parse: {neg2}"

            # 6. Opt-in CompatMode (?compat=1): Module B WebWorker -> Module A delta projection + 0 DOM UI pixels
            page.goto(f"http://127.0.0.1:{port}/vux_studio.html?compat=1", wait_until="domcontentloaded", timeout=30000)
            page.wait_for_function("() => window.__VUX_WORKBENCH__ && window.__VUX_WORKBENCH__.getStatus().compatReady", timeout=15000)
            compat_res = page.evaluate("""async () => {
                const wb = window.__VUX_WORKBENCH__;
                const r = await wb.projectCompatDelta({ kind: "genui_delta", surfaceId: "p3_compat", title: "Dual-WASM Verified" });
                const rBad = await wb.projectCompatDelta({ kind: "genui_delta", surfaceId: "bad", maxSplats: 3000000 });
                return {
                    okRes: r,
                    badRes: rBad,
                    status: wb.getStatus(),
                    renderedDomUiPixels: wb.getRenderedDomUiPixels(),
                };
            }""")
            assert compat_res["okRes"]["ok"] is True, f"Module B valid delta failed: {compat_res}"
            assert compat_res["badRes"]["ok"] is False, f"Module B INV-SPLAT-02 not rejected: {compat_res}"
            assert compat_res["status"]["compatDeltas"] >= 1, f"Module A did not apply Module B delta: {compat_res}"
            assert compat_res["status"]["compatMemoryBytes"] <= 128 * 1024 * 1024
            assert compat_res["renderedDomUiPixels"] == 0, f"CompatMode rendered non-zero DOM UI pixels: {compat_res}"

            browser.close()

        assert not console_errs, f"Console errors: {console_errs}"
        assert not page_errs, f"Page errors: {page_errs}"
        assert not http_errs, f"HTTP errors: {http_errs}"

        receipt = {
            "schema_version": "vux-studio-unified-workbench-e2e/1.0",
            "rendered_dom_ui_pixels": 0,
            "certified_dom_ui_elements": dom_cnt,
            "depth_bits": st0["depthBits"],
            "stencil_bits": st0["stencilBits"],
            "module_a_imports": st0["modAImportsCount"],
            "module_b_memory_bytes": compat_res["status"]["compatMemoryBytes"],
            "wasm_120_frame_p99_ms": round(bench120["p99FrameMs"], 3),
            "incremental_input_p99_ms": round(bench120["p99InputMs"], 3),
            "frame_120_leak_bytes": bench120["leakBytes"],
            "alloc_10k_stress_leak_bytes": neg2["stressLeak"],
            "frames_500_reparse_delta": neg2["reparseDelta"],
            "neg_oversized_tlv_rc": neg1["rcOversized"],
            "neg_invalid_utf8_rc": neg1["rcBadUtf8"],
            "neg_arena_delta_bytes": neg1["arenaDelta"],
            "compat_deltas_applied": compat_res["status"]["compatDeltas"],
            "compat_rendered_dom_ui_pixels": compat_res["renderedDomUiPixels"],
            "console_errors": 0,
            "page_errors": 0,
            "http_errors": 0,
            "gl_errors": 0,
            "passed": True,
        }
        RECEIPT_PATH.parent.mkdir(parents=True, exist_ok=True)
        RECEIPT_PATH.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n")
        print(json.dumps(receipt, indent=2))
        return 0
    finally:
        srv.terminate()
        try:
            srv.wait(timeout=5)
        except Exception:
            srv.kill()


if __name__ == "__main__":
    raise SystemExit(main())
