#!/usr/bin/env python3
"""
VectorUXFramework Gaussian Splatting — Independent Peer-Reviewer Verification Suite.

Deterministic, zero-external-dep verification script auditing:
  1. Primary scientific & standards traceability (references.bib, VECTORUX_WHITEPAPER.md, .tex)
  2. Clean-room zero-external-dep & #![forbid(unsafe_code)] compliance (scripts/audit_workflows.py)
  3. Cryptographic proof ledger integrity (proofs/ledger_manifest.json + adr13 + adr14 + fig5)
  4. Non-trivial numerical accuracy & parity thresholds (Q16 <= 2.5 LSB, Stiefel <= 1e-11,
     10k .vuxs 12/12 KNN, 7/7 0B Z-buf, ARMv6-M core <= 25,896 B & splat_q16 <= 16,384 B,
     1024 SH-3 .spz >= 8x, same-image 128x128 2DGS > 18.154 dB BFOS @ <= 66,606 B,
     wgpu >= 48 dB + O(N) 16-dispatch radix sort at 100k/70k scale)
  5. Honest DIR-04 limitation disclosure & anti-theatrics regression guard in Markdown + IEEEtran LaTeX
  6. Dual-verifier whitepaper & IEEEtran PDF sync + GitHub Pages portal verification
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tomllib
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def run_cmd(cmd: list[str], env: dict[str, str] | None = None) -> tuple[int, str, str]:
    resolved = shutil.which(cmd[0], path=(env or {}).get("PATH")) or cmd[0]
    proc = subprocess.run(
        [resolved, *cmd[1:]],
        cwd=str(ROOT),
        env=env,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
    )
    return proc.returncode, proc.stdout, proc.stderr


def make_check(name: str, passed: bool, detail: str) -> dict[str, Any]:
    return {"name": name, "passed": bool(passed), "detail": detail}


def main() -> int:
    ap = argparse.ArgumentParser(description="Peer-reviewer verification suite for VectorUX Gaussian Splatting.")
    ap.add_argument("--skip-portal-e2e", action="store_true", help="Skip Playwright Chromium E2E docs portal check.")
    ap.add_argument("--json-out", type=Path, default=None, help="Optional path to write JSON report.")
    args = ap.parse_args()

    checks: list[dict[str, Any]] = []

    bib_text = (ROOT / "docs" / "whitepaper" / "references.bib").read_text(encoding="utf-8")
    wp_md = (ROOT / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md").read_text(encoding="utf-8")
    wp_tex = (ROOT / "docs" / "whitepaper" / "vectorux_whitepaper.tex").read_text(encoding="utf-8")

    # 1. Primary source traceability
    required_bib_keys = [
        "zwicker2001surface",
        "zwicker2002ewa",
        "kerbl2023gaussiansplatting",
        "radl2024stopthepop",
        "huang2024gs2d",
        "zhang2024gaussianimage",
        "khronos2026khrgaussiansplatting",
        "niantic2024spz",
    ]
    missing_bib = [k for k in required_bib_keys if f"{{{k}," not in bib_text]
    missing_tex_cites = [k for k in required_bib_keys if k not in wp_tex]
    arxiv_ok = ("2403.17888" in bib_text and "2403.17888" in wp_md) and (
        "2403.08551" in bib_text and "2403.08551" in wp_md and "2403.08552" not in bib_text and "2403.08552" not in wp_md
    )
    md_citations_ok = all(
        tok in wp_md
        for tok in ("Zwicker", "Kerbl", "Radl", "Huang", "Zhang", "KHR_gaussian_splatting", ".spz")
    )
    checks.append(make_check(
        "primary_source_traceability",
        not missing_bib and not missing_tex_cites and arxiv_ok and md_citations_ok,
        f"missing_bib={missing_bib}, missing_tex_cites={missing_tex_cites}, arxiv_ok={arxiv_ok}, md_citations_ok={md_citations_ok}",
    ))

    # 2. Clean-room zero-external-dep & #![forbid(unsafe_code)] via audit_workflows.py + Cargo.toml check
    splat_toml = tomllib.loads((ROOT / "crates" / "vux-splat" / "Cargo.toml").read_text(encoding="utf-8"))
    splat_deps = sorted((splat_toml.get("dependencies") or {}).keys())
    rc_aw, out_aw, err_aw = run_cmd([sys.executable, "scripts/audit_workflows.py"])
    checks.append(make_check(
        "clean_room_zero_external_deps_and_forbid_unsafe",
        rc_aw == 0 and splat_deps == ["vux-bsp", "vux-math"],
        f"audit_workflows_rc={rc_aw}, vux-splat deps={splat_deps}" + (f" err={err_aw.strip()}" if rc_aw != 0 else ""),
    ))

    # 3. Cryptographic ledger integrity & adr13/adr14 empirical thresholds
    manifest_path = ROOT / "proofs" / "ledger_manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    hash_lines: list[str] = []
    tampered: list[str] = []
    sealed_paths: set[str] = set()
    for entry in manifest.get("files", []):
        rel = entry["path"]
        sealed_paths.add(rel)
        p = ROOT / rel
        if not p.is_file():
            tampered.append(f"missing:{rel}")
            continue
        raw = p.read_bytes()
        dig = sha256_bytes(raw)
        if len(raw) != entry["bytes"] or dig != entry["sha256"]:
            tampered.append(rel)
        hash_lines.append(f"{rel}:{len(raw)}:{dig}\n")
    recomputed_root = sha256_bytes("".join(hash_lines).encode("utf-8"))
    required_sealed = {
        "proofs/adr/adr13_gaussian_splat_kernel.json",
        "proofs/adr/adr14_gaussian_splat_runtime_codecs.json",
        "docs/whitepaper/figures/fig5_gaussian_splat_benchmarks.svg",
        "docs/whitepaper/figures/fig5_gaussian_splat_benchmarks.pdf",
    }
    missing_sealed = sorted(required_sealed - sealed_paths)
    checks.append(make_check(
        "ledger_manifest_cryptographic_seal",
        not tampered and not missing_sealed and recomputed_root == manifest.get("deterministic_ledger_root_sha256"),
        f"sealed={len(sealed_paths)}, tampered={tampered}, missing_sealed={missing_sealed}, root={recomputed_root[:16]}",
    ))

    adr13 = json.loads((ROOT / "proofs" / "adr" / "adr13_gaussian_splat_kernel.json").read_text(encoding="utf-8"))
    adr14 = json.loads((ROOT / "proofs" / "adr" / "adr14_gaussian_splat_runtime_codecs.json").read_text(encoding="utf-8"))
    m13 = adr13.get("metrics", {})
    m14 = adr14.get("metrics", {})
    adr13_ok = (
        adr13.get("all_passed") is True
        and adr13.get("verdict") == "PASS"
        and adr13.get("passed_count") == 6
        and m13.get("q16_alpha_max_err_lsb", 99.0) <= 2.5
        and m13.get("stiefel_ortho_err", 1.0) <= 1.0e-11
        and m13.get("vuxs_splat_count", 0) >= 10000
        and m13.get("vuxs_knn_matches") == 12
        and m13.get("backends_verified_zero_zbuf") == 7
        and 0 < m13.get("thumbv6m_flash_bytes", 999999) <= 25896
        and 0 < m13.get("thumbv6m_splat_summary_flash_bytes", 999999) <= 16384
    )
    adr14_ok = (
        adr14.get("all_passed") is True
        and adr14.get("verdict") == "PASS"
        and adr14.get("passed_count") == 6
        and m14.get("codec_bench_splat_count", 0) >= 1024
        and m14.get("codec_bench_sh_degree") == 3
        and m14.get("spz_compression_ratio", 0.0) >= 8.0
        and m14.get("vux_gs2d_psnr_db", 0.0) > 18.154
        and 0 < m14.get("vux_gs2d_bytes", 999999) <= 66606
        and m14.get("wgpu_parity_psnr_db", 0.0) >= 48.0
        and m14.get("wgpu_radix_sort_dispatches") == 16
        and m14.get("wgpu_radix_scale_splats", 0) >= 70000
        and m14.get("genui_splat_invariants_verified") == 4
    )
    checks.append(make_check(
        "adr13_adr14_non_trivial_parity_and_thresholds",
        adr13_ok and adr14_ok,
        f"ADR-13({adr13.get('passed_count')}/6, Q16={m13.get('q16_alpha_max_err_lsb', 0):.3f} LSB, "
        f"Core={m13.get('thumbv6m_flash_bytes')} B, SplatELF={m13.get('thumbv6m_splat_summary_flash_bytes')} B) | "
        f"ADR-14({adr14.get('passed_count')}/6, .spz={m14.get('spz_compression_ratio', 0):.2f}x, "
        f"2DGS={m14.get('vux_gs2d_psnr_db', 0):.2f} dB @ {m14.get('vux_gs2d_bytes')} B, "
        f"wgpu={m14.get('wgpu_parity_psnr_db', 0):.2f} dB, radix={m14.get('wgpu_radix_sort_dispatches')} disp/{m14.get('wgpu_radix_scale_splats')} splats)",
    ))

    # 4. Honest DIR-04 limitation disclosure + anti-theatrics guard in both MD & LaTeX
    dir04_tokens_md = [
        "SpzUnsupportedVersion(4)",
        "wireframe_budget = 2_048",
        "StopThePop",
        "OKLCH_CYLINDER_C0 = 0.08",
        "Class 1A",
        "radix sort",
    ]
    dir04_tokens_tex = [
        "SpzUnsupportedVersion(4)",
        "2,048",
        "StopThePop",
        "C_0=0.08",
        "Class 1A",
        "radix sort",
    ]
    banned_theatrics = [
        "with StopThePop per-tile",
        "mitigated by StopThePop",
        "34.152",
        "45.27",
        "46.38",
    ]
    missing_md_lim = [t for t in dir04_tokens_md if t not in wp_md]
    missing_tex_lim = [t for t in dir04_tokens_tex if t not in wp_tex]
    found_theatrics_md = [t for t in banned_theatrics if t in wp_md]
    found_theatrics_tex = [t for t in banned_theatrics if t in wp_tex]
    checks.append(make_check(
        "dir04_honest_limitation_disclosure",
        not missing_md_lim and not missing_tex_lim and not found_theatrics_md and not found_theatrics_tex,
        f"missing_md={missing_md_lim}, missing_tex={missing_tex_lim}, theatrics_md={found_theatrics_md}, theatrics_tex={found_theatrics_tex}",
    ))

    # 5. Whitepaper & PDF verification (vux whitepaper verify + n1 whitepaper verify + build_ieee_whitepaper.py --verify)
    env_wp = os.environ.copy()
    tectonic_dir = Path(os.environ.get("LOCALAPPDATA", "")) / "Programs" / "tectonic"
    if tectonic_dir.is_dir():
        env_wp["PATH"] = f"{tectonic_dir}{os.pathsep}{env_wp.get('PATH', '')}"
    env_wp.setdefault("CARGO_BUILD_JOBS", "8")

    bin_name = "vux.exe" if os.name == "nt" else "vux"
    vux_exe = ROOT / "target" / "release" / bin_name
    if not vux_exe.is_file() and env_wp.get("CARGO_TARGET_DIR"):
        vux_exe = Path(env_wp["CARGO_TARGET_DIR"]) / "release" / bin_name
    vux_cmd = [str(vux_exe), "whitepaper", "verify"] if vux_exe.is_file() else [
        "cargo", "run", "--release", "-p", "vux-cli", "--", "whitepaper", "verify"
    ]
    rc_vux, out_vux, err_vux = run_cmd(vux_cmd, env=env_wp)
    checks.append(make_check(
        "vux_whitepaper_verify",
        rc_vux == 0,
        out_vux.strip() or err_vux.strip(),
    ))

    rc_n1, out_n1, err_n1 = run_cmd(["n1", "whitepaper", "verify", "--json"], env=env_wp)
    n1_valid = False
    if rc_n1 == 0:
        try:
            n1_valid = bool(json.loads(out_n1).get("valid"))
        except Exception:
            n1_valid = False
    checks.append(make_check(
        "n1_whitepaper_verify_json",
        rc_n1 == 0 and n1_valid,
        f"rc={rc_n1}, valid={n1_valid}" + (f" err={err_n1.strip()}" if rc_n1 != 0 else ""),
    ))

    rc_pdf, out_pdf, err_pdf = run_cmd(
        [sys.executable, "docs/whitepaper/build_ieee_whitepaper.py", "--verify"],
        env=env_wp,
    )
    checks.append(make_check(
        "ieeetran_pdf_build_verify",
        rc_pdf == 0,
        (out_pdf.strip().splitlines()[-1] if out_pdf.strip() else err_pdf.strip()),
    ))

    if not args.skip_portal_e2e:
        rc_site, out_site, err_site = run_cmd([sys.executable, "scripts/verify_docs_site.py"], env=env_wp)
        first_line = out_site.strip().splitlines()[0] if out_site.strip() else err_site.strip()
        checks.append(make_check(
            "docs_portal_playwright_e2e",
            rc_site == 0,
            first_line,
        ))

    passed = sum(1 for c in checks if c["passed"])
    all_passed = passed == len(checks)
    report = {
        "schema_version": "vux-peer-review-v1",
        "all_passed": all_passed,
        "passed_count": passed,
        "total_count": len(checks),
        "checks": checks,
    }
    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")

    print(f"PEER-REVIEW AUDIT: {'PASS' if all_passed else 'FAIL'} ({passed}/{len(checks)} gates)")
    for c in checks:
        tag = "PASS" if c["passed"] else "FAIL"
        print(f"  [{tag}] {c['name']}: {c['detail']}")
    print(json.dumps(report, indent=2))
    return 0 if all_passed else 1


if __name__ == "__main__":
    raise SystemExit(main())
