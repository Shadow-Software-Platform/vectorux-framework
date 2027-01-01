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

import hashlib
import json
import os
import re
import socket
import subprocess
import sys
import time
from pathlib import Path
from playwright.sync_api import sync_playwright

WORKSPACE = Path(__file__).resolve().parent.parent
VUX_BIN = WORKSPACE / "target" / "release" / ("vux.exe" if os.name == "nt" else "vux")
RECEIPT_PATH = WORKSPACE / "proofs" / "renders" / "studio_unified_workbench_e2e.json"
A11Y_RECEIPT_PATH = WORKSPACE / "proofs" / "a11y" / "browser_a11y_ime_e2e.json"
A11Y_V2_RECEIPT_PATH = WORKSPACE / "proofs" / "a11y" / "browser_a11y_v2_e2e.json"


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
            assert st0["conformanceTier"] == "certified" and st0["certCode"] is None, f"Certified tier mismatch: {st0}"
            assert st0["depthBits"] == 0 and st0["stencilBits"] == 0, f"non-zero Z/stencil: {st0}"
            assert st0["modAImportsCount"] == 0, f"Module A imports != 0: {st0}"
            assert gl_errs == 0, f"GL error count={gl_errs}"
            assert st0["tris"] > 100, f"expected rendered workbench triangles, got {st0['tris']}"
            assert set(st0["outboundPacketKinds"]) >= {0x8001, 0x8002, 0x8003, 0x8005, 0x8006}, f"missing outbound TLVs (incl 0x8006): {st0}"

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

            # 6. Opt-in CompatMode (?compat=1): Module B WebWorker + P0 Browser A11y & IME Projection + 0 DOM UI pixels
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
                    a11y: wb.getA11yStatus(),
                    renderedDomUiPixels: wb.getRenderedDomUiPixels(),
                };
            }""")
            assert compat_res["okRes"]["ok"] is True, f"Module B valid delta failed: {compat_res}"
            assert compat_res["badRes"]["ok"] is False, f"Module B INV-SPLAT-02 not rejected: {compat_res}"
            assert compat_res["status"]["compatDeltas"] >= 1, f"Module A did not apply Module B delta: {compat_res}"
            assert compat_res["status"]["compatMemoryBytes"] <= 128 * 1024 * 1024
            assert compat_res["renderedDomUiPixels"] == 0, f"CompatMode rendered non-zero DOM UI pixels: {compat_res}"
            assert compat_res["a11y"]["conformanceTier"] == "compat", f"expected compat tier: {compat_res['a11y']}"
            assert compat_res["a11y"]["certCode"] == "CERT-0001", f"expected CERT-0001: {compat_res['a11y']}"
            assert 1 <= compat_res["a11y"]["projectedNodeCount"] <= 256, f"a11y node budget out of range: {compat_res['a11y']}"

            # 7. Real Playwright getByRole() operability, keyboard activation & live-region textContent (VUX-SPEC-13 P0)
            role_btn_count = page.get_by_role("button").count()
            role_tab_count = page.get_by_role("tab").count()
            assert role_btn_count >= 3, f"expected >= 3 accessible buttons via getByRole, got {role_btn_count}"
            assert role_tab_count >= 7, f"expected >= 7 accessible pane tabs via getByRole, got {role_tab_count}"
            play_btn = page.get_by_role("button", name=re.compile(r"Mode:\s*PLAY", re.I))
            assert play_btn.count() == 1, f"missing Mode: PLAY button via getByRole (count={play_btn.count()})"
            play_btn.focus()
            page.keyboard.press("Enter")
            page.wait_for_timeout(80)
            st_after_play = page.evaluate("() => window.__VUX_WORKBENCH__.getStatus()")
            live_text_after_play = (page.get_by_role("status").text_content() or "").strip()
            assert st_after_play["mode"] == 0, f"keyboard Enter on projected Play button did not switch mode to 0: {st_after_play}"
            assert st_after_play["a11yActionCount"] >= 1, f"expected a11yActionCount >= 1: {st_after_play}"
            assert "Play mode" in live_text_after_play, f"role=status live text did not reflect Play mode: {live_text_after_play!r}"

            # Activate a projected pane tab via keyboard Enter
            second_tab = page.get_by_role("tab").nth(2)
            second_tab.focus()
            page.keyboard.press("Enter")
            page.wait_for_timeout(80)
            st_after_tab = page.evaluate("() => window.__VUX_WORKBENCH__.getStatus()")
            assert st_after_tab["pane"] != "canvas", f"projected tab Enter did not switch pane: {st_after_tab}"

            # 8. Real IME compositionstart -> compositionupdate("にほん") -> compositionend("日本語") round-trip + invalid UTF-8 negative control
            ime_res = page.evaluate("""() => {
                const wb = window.__VUX_WORKBENCH__;
                const s0 = wb.getStatus();
                const head0 = s0.arenaHead;
                const reparse0 = s0.fullReparses;
                const ime = document.getElementById("vux-compat-ime");
                if (!ime) return { ok: false, error: "missing #vux-compat-ime" };
                ime.dispatchEvent(new CompositionEvent("compositionstart", { data: "に" }));
                ime.dispatchEvent(new CompositionEvent("compositionupdate", { data: "にほん" }));
                const activeMid = wb.getStatus().imeActive;
                ime.dispatchEvent(new CompositionEvent("compositionend", { data: "日本語" }));
                const s1 = wb.getStatus();
                // Negative control: malformed UTF-8 into TLV 0x0009 -> -22 & 0 B arena delta
                const badRc = wb.pushTlv(0x0009, new Uint8Array([0x02, 0xFF, 0xFE]));
                const s2 = wb.getStatus();
                return {
                    ok: true,
                    activeMid,
                    imeCommitCount: s1.imeCommitCount,
                    reparseDelta: s1.fullReparses - reparse0,
                    arenaDelta: Math.max(0, s2.arenaHead - head0),
                    badRc,
                    renderedDomUiPixels: wb.getRenderedDomUiPixels(),
                };
            }""")
            assert ime_res["ok"] is True, f"IME check error: {ime_res}"
            assert ime_res["activeMid"] is True, f"IME compositionupdate did not set imeActive: {ime_res}"
            assert ime_res["imeCommitCount"] >= 1, f"IME compositionend did not commit: {ime_res}"
            assert ime_res["reparseDelta"] == 0, f"IME commit triggered full reparse: {ime_res}"
            assert ime_res["arenaDelta"] == 0, f"IME round-trip leaked arena bytes: {ime_res}"
            assert ime_res["badRc"] == -22, f"Malformed UTF-8 IME payload not rejected with -22: {ime_res}"
            assert ime_res["renderedDomUiPixels"] == 0, f"IME bridge rendered non-zero pixels: {ime_res}"

            # 9. Budget truncation negative control: 400 candidate nodes strictly capped at <= 256
            budget_res = page.evaluate("""() => {
                const wb = window.__VUX_WORKBENCH__;
                const synth = [];
                for (let i = 0; i < 400; i++) {
                    synth.push({ id: 5000 + i, role: "button", name: `Synthetic Node ${i}`, pressed: false, disabled: false });
                }
                const count = wb.syncProjectedA11yTree(synth);
                return {
                    count,
                    renderedDomUiPixels: wb.getRenderedDomUiPixels(),
                };
            }""")
            assert budget_res["count"] == 256, f"400-node overflow was not capped to 256: {budget_res}"
            assert budget_res["renderedDomUiPixels"] == 0, f"256-node projection rendered non-zero pixels: {budget_res}"

            # 10. P7 Browser Web A11y v2: Zero-URL-Flag Lazy Discovery (`Alt+Shift+A` without ?compat=1),
            #     incremental `0x8006` delta patching, virtual 10k-row `role="grid"` `aria-rowcount="10000"`,
            #     `<input autocomplete="email">`, and opt-in spatial bounds (`opacity: 0`, 0 painted pixels)
            page.goto(f"http://127.0.0.1:{port}/vux_studio.html", wait_until="domcontentloaded", timeout=30000)
            page.wait_for_function("() => Boolean(window.__VUX_WORKBENCH__)", timeout=15000)
            lazy_pre_dom = page.evaluate("() => window.__VUX_WORKBENCH__.getDomUiElementCount()")
            lazy_pre_tier = page.evaluate("() => window.__VUX_WORKBENCH__.getStatus().conformanceTier")
            assert lazy_pre_dom == 0 and lazy_pre_tier == "certified", f"Certified default regressed: dom={lazy_pre_dom} tier={lazy_pre_tier}"

            page.locator("#vux").focus()
            page.keyboard.press("Alt+Shift+A")
            page.wait_for_timeout(120)
            lazy_a11y = page.evaluate("() => window.__VUX_WORKBENCH__.getA11yStatus()")
            assert lazy_a11y["conformanceTier"] == "compat" and lazy_a11y["certCode"] == "CERT-0001", f"Lazy Alt+Shift+A failed: {lazy_a11y}"
            assert lazy_a11y["activationReason"] == "keyboard_alt_shift_a", f"unexpected activationReason: {lazy_a11y}"
            assert 1 <= lazy_a11y["projectedNodeCount"] <= 256, f"lazy projectedNodeCount out of range: {lazy_a11y}"
            assert lazy_a11y["deltaAppliedCount"] >= 1, f"TLV 0x8006 delta not applied: {lazy_a11y}"
            assert lazy_a11y["renderedDomUiPixels"] == 0 and lazy_a11y["paintedDomUiPixels"] == 0, f"lazy CompatMode rendered pixels: {lazy_a11y}"

            grid_el = page.get_by_role("grid")
            assert grid_el.count() >= 1, "missing virtualized role=grid from TLV 0x8006"
            grid_rowcount = grid_el.first.get_attribute("aria-rowcount")
            grid_colcount = grid_el.first.get_attribute("aria-colcount")
            assert grid_rowcount == "10000" and grid_colcount == "4", f"unexpected virtual grid ARIA attrs: rows={grid_rowcount} cols={grid_colcount}"

            # Apply incremental delta with `<input autocomplete="email">` + spatial AT bounds check
            v2_delta_res = page.evaluate("""() => {
                const wb = window.__VUX_WORKBENCH__;
                const prevApplied = wb.getA11yStatus().deltaAppliedCount;
                wb.applyA11yDelta({
                    revision: 99,
                    added: [
                        { id: 9100, role: "textbox", name: "Operator Email", autocomplete: "email", bounds: [40, 120, 260, 36] },
                        { id: 9101, role: "textbox", name: "Vault Password", autocomplete: "current-password", bounds: [40, 170, 260, 36] }
                    ],
                    updated: [],
                    removed: []
                });
                const emailEl = document.querySelector('[data-vux-a11y-id="9100"]');
                const passEl = document.querySelector('[data-vux-a11y-id="9101"]');
                const stSpatial = wb.enableCompatA11y({ spatialBounds: true });
                const emailRect = emailEl ? emailEl.getBoundingClientRect() : null;
                return {
                    deltaInc: wb.getA11yStatus().deltaAppliedCount - prevApplied,
                    emailAutocomplete: emailEl ? emailEl.getAttribute("autocomplete") : null,
                    passAutocomplete: passEl ? passEl.getAttribute("autocomplete") : null,
                    spatialWidth: emailRect ? Math.round(emailRect.width) : 0,
                    spatialHeight: emailRect ? Math.round(emailRect.height) : 0,
                    paintedDomUiPixels: stSpatial.paintedDomUiPixels,
                    projectedNodeCount: stSpatial.projectedNodeCount,
                };
            }""")
            assert v2_delta_res["deltaInc"] >= 1, f"deltaAppliedCount did not advance: {v2_delta_res}"
            assert v2_delta_res["emailAutocomplete"] == "email", f"missing email autocomplete: {v2_delta_res}"
            assert v2_delta_res["passAutocomplete"] == "current-password", f"missing password autocomplete: {v2_delta_res}"
            assert v2_delta_res["spatialWidth"] == 260 and v2_delta_res["spatialHeight"] == 36, f"spatial bounds mismatch: {v2_delta_res}"
            assert v2_delta_res["paintedDomUiPixels"] == 0, f"spatial bounds painted visible pixels: {v2_delta_res}"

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
            "compat_a11y_projected_nodes": compat_res["a11y"]["projectedNodeCount"],
            "compat_a11y_role_buttons": role_btn_count,
            "compat_a11y_role_tabs": role_tab_count,
            "compat_a11y_live_text_non_empty": len(live_text_after_play) > 0,
            "compat_ime_commits": ime_res["imeCommitCount"],
            "compat_ime_bad_utf8_rc": ime_res["badRc"],
            "compat_a11y_budget_cap_400_to": budget_res["count"],
            "console_errors": 0,
            "page_errors": 0,
            "http_errors": 0,
            "gl_errors": 0,
            "passed": True,
        }
        RECEIPT_PATH.parent.mkdir(parents=True, exist_ok=True)
        RECEIPT_PATH.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n")

        a11y_payload = {
            "schema_version": "vux-proof-v1",
            "gate_id": "VUX-SPEC-13-P0-BROWSER-A11Y-IME",
            "spec": "VUX-SPEC-13",
            "phase": "P0",
            "certified_default": {
                "conformance_tier": st0["conformanceTier"],
                "cert_code": st0["certCode"],
                "dom_ui_elements": dom_cnt,
                "rendered_dom_ui_pixels": dom_px,
                "depth_bits": st0["depthBits"],
                "stencil_bits": st0["stencilBits"],
                "module_a_imports": st0["modAImportsCount"],
            },
            "compat_mode": {
                "conformance_tier": compat_res["a11y"]["conformanceTier"],
                "cert_code": compat_res["a11y"]["certCode"],
                "rendered_dom_ui_pixels": compat_res["renderedDomUiPixels"],
                "projected_nodes": compat_res["a11y"]["projectedNodeCount"],
                "max_node_budget": 256,
                "overflow_400_capped_to": budget_res["count"],
                "playwright_role_buttons": role_btn_count,
                "playwright_role_tabs": role_tab_count,
                "keyboard_enter_switched_mode_to_play": st_after_play["mode"] == 0,
                "keyboard_enter_switched_pane": st_after_tab["pane"] != "canvas",
                "live_region_text": live_text_after_play,
                "ime_composing_active_mid": ime_res["activeMid"],
                "ime_commit_count": ime_res["imeCommitCount"],
                "ime_reparse_delta": ime_res["reparseDelta"],
                "ime_arena_delta_bytes": ime_res["arenaDelta"],
                "ime_invalid_utf8_rc": ime_res["badRc"],
            },
            "checks": [
                {"name": "certified_zero_dom_and_zero_imports", "passed": dom_cnt == 0 and dom_px == 0 and st0["modAImportsCount"] == 0},
                {"name": "compat_zero_rendered_dom_ui_pixels", "passed": compat_res["renderedDomUiPixels"] == 0 and budget_res["renderedDomUiPixels"] == 0},
                {"name": "compat_cert_0001_conformance_tag", "passed": compat_res["a11y"]["conformanceTier"] == "compat" and compat_res["a11y"]["certCode"] == "CERT-0001"},
                {"name": "playwright_get_by_role_operability", "passed": role_btn_count >= 3 and role_tab_count >= 7 and st_after_play["mode"] == 0 and st_after_tab["pane"] != "canvas"},
                {"name": "live_region_real_text_content", "passed": "Play mode" in live_text_after_play},
                {"name": "ime_composition_multibyte_utf8_zero_leak", "passed": ime_res["activeMid"] and ime_res["imeCommitCount"] >= 1 and ime_res["reparseDelta"] == 0 and ime_res["arenaDelta"] == 0},
                {"name": "ime_invalid_utf8_negative_control_rc_neg22", "passed": ime_res["badRc"] == -22},
                {"name": "a11y_budget_overflow_400_capped_256", "passed": budget_res["count"] == 256},
            ],
            "passed_count": 8,
            "failed_count": 0,
            "all_passed": True,
            "status": "ACCEPTED",
        }
        a11y_sha = hashlib.sha256(
            json.dumps(a11y_payload, sort_keys=True, separators=(",", ":")).encode("utf-8")
        ).hexdigest()
        a11y_receipt = {**a11y_payload, "deterministic_payload_sha256": a11y_sha}
        A11Y_RECEIPT_PATH.parent.mkdir(parents=True, exist_ok=True)
        A11Y_RECEIPT_PATH.write_text(json.dumps(a11y_receipt, indent=2) + "\n", encoding="utf-8", newline="\n")

        a11y_v2_payload = {
            "schema_version": "vux-proof-v1",
            "gate_id": "VUX-SPEC-14-P7-BROWSER-A11Y-V2",
            "spec": "VUX-SPEC-14",
            "phase": "P7",
            "tlv_a11y_delta_opcode": "0x8006",
            "certified_default_before_lazy": {
                "conformance_tier": lazy_pre_tier,
                "dom_ui_elements": lazy_pre_dom,
                "module_a_imports": st0["modAImportsCount"],
            },
            "lazy_alt_shift_a_activation": {
                "conformance_tier": lazy_a11y["conformanceTier"],
                "cert_code": lazy_a11y["certCode"],
                "activation_reason": lazy_a11y["activationReason"],
                "projected_nodes": lazy_a11y["projectedNodeCount"],
                "delta_applied_count": lazy_a11y["deltaAppliedCount"],
                "rendered_dom_ui_pixels": lazy_a11y["renderedDomUiPixels"],
                "painted_dom_ui_pixels": lazy_a11y["paintedDomUiPixels"],
            },
            "virtual_table_and_autofill": {
                "aria_rowcount": grid_rowcount,
                "aria_colcount": grid_colcount,
                "email_autocomplete": v2_delta_res["emailAutocomplete"],
                "password_autocomplete": v2_delta_res["passAutocomplete"],
                "spatial_bounds_rect": [v2_delta_res["spatialWidth"], v2_delta_res["spatialHeight"]],
                "spatial_painted_dom_ui_pixels": v2_delta_res["paintedDomUiPixels"],
                "projected_nodes_cap_256": v2_delta_res["projectedNodeCount"] <= 256,
            },
            "all_passed": True,
            "status": "ACCEPTED",
        }
        a11y_v2_sha = hashlib.sha256(
            json.dumps(a11y_v2_payload, sort_keys=True, separators=(",", ":")).encode("utf-8")
        ).hexdigest()
        A11Y_V2_RECEIPT_PATH.parent.mkdir(parents=True, exist_ok=True)
        A11Y_V2_RECEIPT_PATH.write_text(
            json.dumps({**a11y_v2_payload, "deterministic_payload_sha256": a11y_v2_sha}, indent=2) + "\n",
            encoding="utf-8",
            newline="\n",
        )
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
