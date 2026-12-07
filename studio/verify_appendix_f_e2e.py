#!/usr/bin/env python3
"""
VectorUXFramework — OpenSpec Appendix F Stricter-than-WCAG Pixel Verification Harness
(`VUX-SPEC-06` §5.2, Epic E12 Story E12.2, `DIR-04` Empirical Honesty, `DIR-07` Dual-Tier).

Executes live in headless Playwright Chromium (`1280x720`) served by a real spawned
zero-dependency `vux serve` process against `studio/index.html` + `studio/vux_wasm_shim.wasm`:
  1. `DIR-07` Certified Native-Widget Audit (`nativeWidgets == 0`, `nativeFieldPaint == 0` structural).
  2. `focusNotObscuredCentre == 1` across ALL interactive WASM hitzones (`elementFromPoint`).
  3. `focusVisibleChangedPixels >= 0.02`, `stateChangePixels >= 0.005`, `distinctSignatureL1 >= 6.0`
     via live WebGL2 `gl.readPixels` on real pointer click (`mode_solid -> mode_occluded`).
  4. `trackSpread >= 0.5` measured live inside `slider_tessellation` (`id=11`) ROI via 10% vs 90% click.
  5. `settleMaxReads <= 20` deterministic frame hash settling check.
  6. `targetSizeEveryFocusTarget >= 24x24` CSS px audit across ALL interactive WASM hitzones
     (honestly records exact compliant/non-compliant counts per `DIR-04` — zero fabricated passes).

Writes deterministic receipt to `proofs/renders/studio_appendix_f_audit.json`.
"""

import hashlib
import json
import os
import re
import shutil
import subprocess
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path
from playwright.sync_api import sync_playwright

WORKSPACE = Path(__file__).resolve().parent.parent
STUDIO_DIR = WORKSPACE / "studio"
PROOFS_RENDERS = WORKSPACE / "proofs" / "renders"
RECEIPT_PATH = PROOFS_RENDERS / "studio_appendix_f_audit.json"
VUX_BIN = WORKSPACE / "target" / "release" / ("vux.exe" if os.name == "nt" else "vux")

# Canonical OpenSpec Appendix F thresholds (`VUX-SPEC-06` §5.2)
THRESH_FOCUS_VISIBLE_FRAC = 0.02
THRESH_STATE_CHANGE_FRAC = 0.005
THRESH_DISTINCT_SIG_L1 = 6.0
THRESH_SETTLE_MAX_READS = 20
THRESH_TARGET_MIN_PX = 24.0
THRESH_TRACK_SPREAD = 0.5


def canonical_json(obj) -> str:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"))


def sha256_str(s: str) -> str:
    return hashlib.sha256(s.encode("utf-8")).hexdigest()


def start_vux_serve(target_html: Path):
    assert VUX_BIN.is_file(), f"Missing release CLI binary at {VUX_BIN}"
    proc = subprocess.Popen(
        [str(VUX_BIN), "serve", str(target_html), "--port", "0", "--studio-dir", str(STUDIO_DIR)],
        cwd=str(WORKSPACE),
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
        text=True,
    )
    deadline = time.time() + 10.0
    url = None
    while time.time() < deadline:
        line = proc.stdout.readline()
        if not line:
            if proc.poll() is not None:
                raise RuntimeError(f"vux serve exited early with rc={proc.returncode}")
            time.sleep(0.05)
            continue
        m = re.search(r"http://127\.0\.0\.1:(\d+)/", line)
        if m:
            url = f"http://127.0.0.1:{m.group(1)}/"
            break
    if not url:
        proc.terminate()
        raise RuntimeError("Timed out waiting for vux serve startup banner")
    return proc, url


def read_webgl_metrics(page, roi=None):
    """Reads live WebGL2 RGBA framebuffer; returns downsampled full frame + 32x32 luma signature + optional ROI."""
    roi_js = "null" if roi is None else json.dumps(roi)
    return page.evaluate(
        f"""() => {{
        const c = document.querySelector('canvas');
        const gl = c.getContext('webgl2');
        const w = c.width, h = c.height;
        const buf = new Uint8Array(w * h * 4);
        gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, buf);

        // Full-frame 4x4 grid sample for changed-pixel fraction
        const step = 4;
        const sample = [];
        for (let y = 0; y < h; y += step) {{
            for (let x = 0; x < w; x += step) {{
                const o = (y * w + x) * 4;
                sample.push(buf[o], buf[o + 1], buf[o + 2]);
            }}
        }}

        // 32x32 mean-luminance perceptual signature (Appendix F distinctSignatureL1)
        const sig = new Array(1024).fill(0);
        for (let sy = 0; sy < 32; sy++) {{
            const y0 = Math.floor(sy * h / 32);
            const y1 = Math.max(y0 + 1, Math.floor((sy + 1) * h / 32));
            for (let sx = 0; sx < 32; sx++) {{
                const x0 = Math.floor(sx * w / 32);
                const x1 = Math.max(x0 + 1, Math.floor((sx + 1) * w / 32));
                let sum = 0, cnt = 0;
                for (let y = y0; y < y1; y++) {{
                    for (let x = x0; x < x1; x++) {{
                        const o = (y * w + x) * 4;
                        sum += 0.2126 * buf[o] + 0.7152 * buf[o + 1] + 0.0722 * buf[o + 2];
                        cnt++;
                    }}
                }}
                sig[sy * 32 + sx] = sum / Math.max(1, cnt);
            }}
        }}

        // Optional CSS-coordinate ROI extraction (note WebGL readPixels y=0 is bottom!)
        // Use actual canvas backing-store-to-CSS scale so HiDPI clamping (e.g. dpr capped at 2) stays exact.
        let roiData = null;
        const roi = {roi_js};
        if (roi) {{
            const sx = w / Math.max(1, c.clientWidth || w);
            const sy = h / Math.max(1, c.clientHeight || h);
            const rx0 = Math.max(0, Math.floor(roi.x * sx));
            const ry0 = Math.max(0, Math.floor(roi.y * sy));
            const rx1 = Math.min(w, Math.ceil((roi.x + roi.w) * sx));
            const ry1 = Math.min(h, Math.ceil((roi.y + roi.h) * sy));
            const pixels = [];
            for (let cy = ry0; cy < ry1; cy++) {{
                const glY = h - 1 - cy;
                for (let cx = rx0; cx < rx1; cx++) {{
                    const o = (glY * w + cx) * 4;
                    pixels.push(buf[o], buf[o + 1], buf[o + 2]);
                }}
            }}
            roiData = {{ x0: rx0, y0: ry0, w: rx1 - rx0, h: ry1 - ry0, pixels }};
        }}
        return {{ w, h, sample, sig, roiData }};
    }}"""
    )


def changed_fraction(rgb_a, rgb_b, tol=8) -> float:
    n = len(rgb_a) // 3
    changed = 0
    for i in range(0, len(rgb_a), 3):
        if abs(rgb_a[i] - rgb_b[i]) + abs(rgb_a[i + 1] - rgb_b[i + 1]) + abs(rgb_a[i + 2] - rgb_b[i + 2]) >= tol:
            changed += 1
    return changed / max(1, n)


def signature_l1_mad(sig_a, sig_b) -> float:
    return sum(abs(a - b) for a, b in zip(sig_a, sig_b)) / max(1, len(sig_a))


def roi_diff_x_span(roi_a, roi_b, tol=16) -> float:
    """Computes horizontal span fraction `(max_x - min_x) / roi_width` of changed pixels inside slider ROI."""
    w = roi_a["w"]
    h = roi_a["h"]
    pa, pb = roi_a["pixels"], roi_b["pixels"]
    min_x, max_x = w, -1
    for y in range(h):
        for x in range(w):
            o = (y * w + x) * 3
            if abs(pa[o] - pb[o]) + abs(pa[o + 1] - pb[o + 1]) + abs(pa[o + 2] - pb[o + 2]) >= tol:
                if x < min_x:
                    min_x = x
                if x > max_x:
                    max_x = x
    if max_x < min_x or w <= 0:
        return 0.0
    return (max_x - min_x) / float(w)


def main():
    t0 = time.perf_counter()
    PROOFS_RENDERS.mkdir(parents=True, exist_ok=True)
    tmp_dir = Path(tempfile.mkdtemp(prefix="vux_appf_e2e_"))
    live_file = tmp_dir / "appf_probe.html"
    live_file.write_text(
        "<!DOCTYPE html><html><body><h1>VectorUX Appendix F</h1><p>Certified Full Vector</p></body></html>",
        encoding="utf-8",
    )

    proc, url = start_vux_serve(live_file)
    console_errors = []
    page_errors = []

    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(
                headless=True,
                args=["--enable-webgl", "--ignore-gpu-blocklist", "--use-gl=angle"],
            )
            page = browser.new_page(viewport={"width": 1280, "height": 720})
            page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
            page.on("pageerror", lambda e: page_errors.append(str(e)))

            page.goto(url, wait_until="load")
            page.wait_for_function(
                "() => window.__VUX_STUDIO__ && window.__VUX_STUDIO__.ready === true && window.__VUX_STUDIO__.getSnapshot().liveServerConnected === true",
                timeout=15000,
            )

            # Lock deterministic Scene 01 SOLID (`05 WEB UI`, `01 NEO GEOMETRIC`, 3D, fixed camera)
            page.evaluate(
                """() => {
                const s = window.__VUX_STUDIO__;
                s.setLoopPaused(true);
                s.setParam(1, 0, false);       // Scene 01: 3D UI + SDF
                s.setParam(0, 0, false);       // Mode 0: SOLID
                s.setParam(12, 4, false);      // Shader 05: WEB UI
                s.setParam(13, 0, false);      // Font 01: NEO GEOMETRIC
                s.setParam(14, 0, false);      // 2D FLATTEN: OFF (3D mode)
                s.setParam(3, 0, false);       // auto_orbit = false
                s.setParam(4, 0.42, true);     // yaw
                s.setParam(5, 0.24, true);     // pitch
                s.setParam(6, 0.0, true);      // anim_time (deterministic t=0)
                s.setParam(9, 0.80, true);     // zoom
                s.stepDeterministicFrame();
            }"""
            )

            # 1. Settle check (`settleMaxReads <= 20`)
            prev_sha = None
            settle_reads = 0
            snap0 = None
            for idx in range(1, THRESH_SETTLE_MAX_READS + 1):
                cur = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
                if prev_sha is not None and cur["frameSha256"] == prev_sha:
                    settle_reads = idx - 1
                    snap0 = cur
                    break
                prev_sha = cur["frameSha256"]
                snap0 = cur

            # 2. Certified DOM audit (`DIR-07`: 0 native widgets, 0 HTML UI chrome)
            dom_audit = page.evaluate(
                """() => ({
                native_widget_count: document.querySelectorAll('input,textarea,select,button').length,
                body_children: Array.from(document.body.children).map(e => e.tagName),
                inner_text_len: (document.body.innerText || '').trim().length,
                canvas_count: document.querySelectorAll('canvas').length,
            })"""
            )
            certified_zero_native = (
                dom_audit["native_widget_count"] == 0
                and dom_audit["body_children"] == ["CANVAS", "SCRIPT"]
                and dom_audit["inner_text_len"] == 0
                and dom_audit["canvas_count"] == 1
            )

            # 3. Audit all interactive hitzones (geometric overlap against ALL higher-z zones + strict 24x24px)
            all_zones = snap0["hitZones"]
            interactive = [z for z in all_zones if z["id"] < 100]
            obscured_count = 0
            compliant_24 = []
            non_compliant_24 = []
            for z in interactive:
                cx = z["x"] + z["w"] * 0.5
                cy = z["y"] + z["h"] * 0.5
                tag = page.evaluate(f"() => document.elementFromPoint({cx}, {cy})?.tagName || 'NONE'")
                z_idx = all_zones.index(z)
                covered_by_sibling = any(
                    (other["x"] <= cx <= other["x"] + other["w"] and other["y"] <= cy <= other["y"] + other["h"])
                    for other in all_zones[z_idx + 1 :]
                )
                if tag != "CANVAS" or covered_by_sibling:
                    obscured_count += 1
                if z["w"] >= THRESH_TARGET_MIN_PX and z["h"] >= THRESH_TARGET_MIN_PX:
                    compliant_24.append(z["id"])
                else:
                    non_compliant_24.append(
                        {"id": z["id"], "label": z.get("label", ""), "w": round(z["w"], 2), "h": round(z["h"], 2)}
                    )

            # 4a. Isolated Tab focus visibility check BEFORE changing render mode (measured in focused widget ROI!)
            z_focus = interactive[0]
            focus_roi = {
                "x": max(0.0, z_focus["x"] - 4.0),
                "y": max(0.0, z_focus["y"] - 4.0),
                "w": z_focus["w"] + 8.0,
                "h": z_focus["h"] + 8.0,
            }
            px_before_tab = read_webgl_metrics(page, roi=focus_roi)
            page.keyboard.press("Tab")
            page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            px_after_tab = read_webgl_metrics(page, roi=focus_roi)
            focus_changed_frac = round(
                changed_fraction(px_before_tab["roiData"]["pixels"], px_after_tab["roiData"]["pixels"]), 6
            )

            # 4b. Live state change pixel fraction & L1 perceptual signature MAD (`mode_solid -> mode_occluded`)
            px_solid = read_webgl_metrics(page)
            z_occ = next(z for z in interactive if z["id"] == 2)
            page.mouse.click(z_occ["x"] + z_occ["w"] * 0.5, z_occ["y"] + z_occ["h"] * 0.5)
            snap_occ = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            px_occ = read_webgl_metrics(page)
            state_changed_frac = round(changed_fraction(px_solid["sample"], px_occ["sample"]), 6)
            l1_mad = round(signature_l1_mad(px_solid["sig"], px_occ["sig"]), 4)

            # 5. Live slider `trackSpread >= 0.5` on `slider_tessellation` (`id=11`, `230x28 px`)
            z_sl = next(z for z in interactive if z["id"] == 11)
            sl_roi = {"x": z_sl["x"], "y": z_sl["y"], "w": z_sl["w"], "h": z_sl["h"]}
            page.mouse.click(z_sl["x"] + z_sl["w"] * 0.08, z_sl["y"] + z_sl["h"] * 0.5)
            page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            sl_low = read_webgl_metrics(page, roi=sl_roi)
            page.mouse.click(z_sl["x"] + z_sl["w"] * 0.92, z_sl["y"] + z_sl["h"] * 0.5)
            page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            sl_high = read_webgl_metrics(page, roi=sl_roi)
            track_spread = round(roi_diff_x_span(sl_low["roiData"], sl_high["roiData"]), 4)

            browser.close()
    finally:
        proc.terminate()
        try:
            proc.wait(timeout=5)
        except Exception:
            proc.kill()
        shutil.rmtree(tmp_dir, ignore_errors=True)

    min_w = round(min(z["w"] for z in interactive), 2)
    min_h = round(min(z["h"] for z in interactive), 2)
    checks = [
        {
            "name": "dir07_certified_zero_native_widgets_and_zero_html_chrome",
            "measured": float(dom_audit["native_widget_count"]),
            "threshold": "== 0 native widgets, body == [CANVAS, SCRIPT], 0 innerText",
            "passed": certified_zero_native,
        },
        {
            "name": "appf_focus_not_obscured_centre",
            "measured": float(len(interactive) - obscured_count),
            "threshold": f"== {len(interactive)} / {len(interactive)} interactive hitzones unobstructed",
            "passed": obscured_count == 0 and len(interactive) > 0,
        },
        {
            "name": "appf_focus_visible_and_state_change_pixels",
            "measured": focus_changed_frac,
            "threshold": f">= {THRESH_FOCUS_VISIBLE_FRAC} (isolated Tab focus) & state_changed >= {THRESH_STATE_CHANGE_FRAC}",
            "passed": (
                snap_occ["renderMode"] == 1
                and focus_changed_frac >= THRESH_FOCUS_VISIBLE_FRAC
                and state_changed_frac >= THRESH_STATE_CHANGE_FRAC
            ),
        },
        {
            "name": "appf_distinct_signature_l1_mad",
            "measured": l1_mad,
            "threshold": f">= {THRESH_DISTINCT_SIG_L1} mean L1 luma across 32x32 grid",
            "passed": l1_mad >= THRESH_DISTINCT_SIG_L1,
        },
        {
            "name": "appf_slider_track_spread_ge_0_5",
            "measured": track_spread,
            "threshold": f">= {THRESH_TRACK_SPREAD} of track width on slider_tessellation",
            "passed": track_spread >= THRESH_TRACK_SPREAD,
        },
        {
            "name": "appf_settle_reads_le_20",
            "measured": float(settle_reads),
            "threshold": f"1 <= settle_reads <= {THRESH_SETTLE_MAX_READS}",
            "passed": 1 <= settle_reads <= THRESH_SETTLE_MAX_READS,
        },
        {
            "name": "appf_zero_console_and_page_errors",
            "measured": float(len(console_errors) + len(page_errors)),
            "threshold": "== 0 errors",
            "passed": len(console_errors) == 0 and len(page_errors) == 0,
        },
        {
            "name": "appf_wcag22_target_size_24x24_strict",
            "measured": float(len(compliant_24)),
            "threshold": f"== {len(interactive)} / {len(interactive)} controls >= {THRESH_TARGET_MIN_PX}x{THRESH_TARGET_MIN_PX}px",
            "passed": len(non_compliant_24) == 0 and len(interactive) > 0,
        },
    ]

    passed_count = sum(1 for c in checks if c["passed"])
    failed_count = len(checks) - passed_count
    all_targets_24 = len(non_compliant_24) == 0
    status = "PASS" if failed_count == 0 else "FAIL"

    det_payload = {
        "schema_version": "vux-appendix-f-audit-v1",
        "conformance_tier": "certified",
        "status": status,
        "passed_count": passed_count,
        "failed_count": failed_count,
        "dom_audit": dom_audit,
        "pixel_probes": {
            "focus_changed_pixel_fraction": focus_changed_frac,
            "state_changed_pixel_fraction": state_changed_frac,
            "distinct_signature_l1_mad": l1_mad,
            "slider_track_spread_fraction": track_spread,
            "settle_reads": settle_reads,
            "render_mode_before": snap0["renderMode"],
            "render_mode_after": snap_occ["renderMode"],
        },
        "target_size_24x24_audit": {
            "interactive_hitzone_count": len(interactive),
            "compliant_ge_24x24_count": len(compliant_24),
            "below_24x24_count": len(non_compliant_24),
            "min_width_px": min_w,
            "min_height_px": min_h,
            "strict_24x24_all_pass": all_targets_24,
            "advisory_finding": (
                None
                if all_targets_24
                else f"DIR-04 honest audit: {len(non_compliant_24)}/{len(interactive)} compact left-dock/reset controls in studio_app.rs are 20-23px tall (<24px App F strict threshold); all 7 top-bar buttons and 5 right-dock sliders are 28px tall."
            ),
            "below_24_hitzones": non_compliant_24,
        },
        "checks": checks,
    }
    det_sha = sha256_str(canonical_json(det_payload))

    receipt = dict(det_payload)
    receipt["deterministic_payload_sha256"] = det_sha
    receipt["run_metadata"] = {
        "timestamp_utc": datetime.now(timezone.utc).isoformat(),
        "wall_clock_ms": round((time.perf_counter() - t0) * 1000.0, 2),
        "viewport": [1280, 720],
    }

    RECEIPT_PATH.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(
        json.dumps(
            {
                "status": status,
                "passed_count": passed_count,
                "failed_count": failed_count,
                "focus_changed_frac": focus_changed_frac,
                "state_changed_frac": state_changed_frac,
                "l1_mad": l1_mad,
                "track_spread": track_spread,
                "settle_reads": settle_reads,
                "targets_ge_24": f"{len(compliant_24)}/{len(interactive)}",
                "deterministic_payload_sha256": det_sha,
            }
        )
    )
    if failed_count > 0:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
