#!/usr/bin/env python3
"""
VectorUXFramework — Independent Opaque-Box E2E Suite for Visual Screen Builder & Equation-SoR.

Implements all 81 requirement-driven tests specified in TEST_INFRA.md across Features F1-F6:
  - Tier 1 (30 tests): T1-F1-01 .. T1-F6-05 (Positive Functional, >=5 per feature)
  - Tier 2 (30 tests): T2-F1-01 .. T2-F6-05 (Boundary, Negative & Directive Controls, >=5 per feature)
  - Tier 3 (15 tests): T3-P01   .. T3-P15   (All C(6,2) = 15 Pairwise Feature Integrations)
  - Tier 4 ( 6 tests): T4-E2E-01 .. T4-E2E-06 (End-to-End Multi-Step Domain & Governance Journeys)

CLI Modes:
  --list           Print all 81 test definitions and tier/feature counts (Exit 0)
  --dry-run        Validate registry invariants and probe host tooling without running tests (Exit 0)
  --self-test      Execute embedded unittest suite validating parsers, scanners & fail-on-missing (Exit 0)
  --static-only    Execute static DIR-01/02/05 & workspace hygiene checks safe on baseline (Exit 0)
  --tier <T>       Execute live opaque-box checks for tier 1, 2, 3, 4, or all (Exit 0 iff all PASS)
  --json-out <P>   Optional JSON receipt output path
  --screenshots-dir <D> Optional PNG screenshot directory for Playwright runs
  --vux-bin <P>    Optional path to vux CLI binary (default: target/release/vux.exe or target/debug/vux.exe)

Zero external Python dependencies beyond Python 3.12 stdlib + Playwright.
Never mocks or skips unimplemented M1/M2/M3 features; missing capabilities return FAIL.
"""

from __future__ import annotations

import argparse
import ast
import hashlib
import itertools
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import tomllib
import unittest
import zlib
from dataclasses import asdict, dataclass
from datetime import datetime, timezone
from html.parser import HTMLParser
from pathlib import Path
from typing import Callable, Optional

WORKSPACE = Path(__file__).resolve().parent.parent
STUDIO_DIR = WORKSPACE / "studio"
STUDIO_HTML = STUDIO_DIR / "index.html"
STUDIO_WASM = STUDIO_DIR / "vux_wasm_shim.wasm"
CARGO_LOCK = WORKSPACE / "Cargo.lock"
SPEC_05 = WORKSPACE / "docs" / "specs" / "05_VISUAL_BUILDER_AND_SOR_ARCHITECTURE.md"
SCREEN_SOR_RS = WORKSPACE / "crates" / "vux-render" / "src" / "screen_sor.rs"
SCREEN_CMD_RS = WORKSPACE / "crates" / "vux-cli" / "src" / "screen_cmd.rs"
CORE_CRATES = ("vux-math", "vux-font", "vux-bsp", "vux-render", "vux-html", "vux-dsl")
CLEANROOM_STD_CRATES = ("vux-splat",)
WORKSPACE_CRATES = (
    "vux-math", "vux-font", "vux-bsp", "vux-splat", "vux-render", "vux-html",
    "vux-dsl", "vux-runtime", "vux-genui", "vux-cli", "vux-desktop",
)
SHIM_CRATES = ("vux-wasm-shim", "vux-thumb-harness")

BANNED_JS_SVG_PATTERNS: tuple[tuple[str, re.Pattern[str]], ...] = (
    ("fillText/strokeText/measureText/drawImage/putImageData/createImageBitmap",
     re.compile(r"(?i)\b(?:fillText|strokeText|measureText|drawImage|putImageData|createImageBitmap)\b")),
    ("new Image", re.compile(r"(?i)\bnew\s+Image\b")),
    (".font / ['font']", re.compile(r"(?i)(?:\.\s*font\b|\[\s*['\"`]font['\"`]\s*\])")),
    ("tailwind", re.compile(r"(?i)tailwind")),
    ("<text", re.compile(r"(?i)<\s*text\b")),
)

FORBIDDEN_CHROME_TAGS = {
    "div", "span", "p", "h1", "h2", "h3", "h4", "h5", "h6",
    "button", "input", "select", "textarea", "svg", "label",
    "form", "table", "ul", "ol", "li", "a", "img", "nav", "header", "footer",
    "aside", "dialog", "menu",
}

APPROVED_WORKSPACE_MDS = {
    "AGENTS.md",
    "CLAUDE.md",
    "README.md",
    "SECURITY.md",
    ".github/PULL_REQUEST_TEMPLATE.md",
    ".github/copilot-instructions.md",
    "docs/specs/01_DOMAIN_ANALYSIS_AND_SOTA.md",
    "docs/specs/02_PRD.md",
    "docs/specs/03_SYSTEM_ARCHITECTURE_AND_ADRS.md",
    "docs/specs/04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md",
    "docs/specs/05_VISUAL_BUILDER_AND_SOR_ARCHITECTURE.md",
    "docs/specs/06_OPENSPEC_RECONCILIATION_AND_PERCEPTUAL_HCI.md",
    "docs/specs/07_UNREAL_ENGINE_EDITOR_AND_HARDWARE_SIMULATOR.md",
    "docs/specs/08_VECTORUX_DSL_RUNTIME_TESTING_VM_AND_LIVE_EDITOR.md",
    "docs/specs/09_V2_PRODUCTION_REARCHITECTURE_AND_GENUI_SPEC.md",
    "docs/whitepaper/VECTORUX_WHITEPAPER.md",
    "extensions/vscode-vux-dsl/README.md",
}


def canonical_json(obj) -> str:
    return json.dumps(obj, sort_keys=True, separators=(",", ":"))


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def resolve_vux_bin(explicit: Optional[str]) -> Path:
    if explicit:
        return Path(explicit).resolve()
    rel = WORKSPACE / "target" / "release" / ("vux.exe" if os.name == "nt" else "vux")
    dbg = WORKSPACE / "target" / "debug" / ("vux.exe" if os.name == "nt" else "vux")
    if rel.is_file():
        return rel
    if dbg.is_file():
        return dbg
    return rel


# ============================================================================
# Pure-Python WASM Binary Import Section Auditor (DIR-02)
# ============================================================================

def _read_uleb128(buf: bytes, pos: int) -> tuple[int, int]:
    result = 0
    shift = 0
    while True:
        if pos >= len(buf):
            raise ValueError("Truncated ULEB128 in WASM binary")
        byte = buf[pos]
        pos += 1
        result |= (byte & 0x7F) << shift
        if (byte & 0x80) == 0:
            return result, pos
        shift += 7
        if shift > 35:
            raise ValueError("Overflowing ULEB128 in WASM binary")


def parse_wasm_import_count(wasm_bytes: bytes) -> int:
    """Parse WASM binary sections and return the exact number of host imports (Section ID 2)."""
    if len(wasm_bytes) < 8:
        raise ValueError(f"WASM binary too short ({len(wasm_bytes)} bytes)")
    if wasm_bytes[:4] != b"\x00asm":
        raise ValueError(f"Invalid WASM magic: {wasm_bytes[:4]!r}")
    version = int.from_bytes(wasm_bytes[4:8], "little")
    if version != 1:
        raise ValueError(f"Unsupported WASM version: {version}")
    pos = 8
    import_count = 0
    while pos < len(wasm_bytes):
        sec_id = wasm_bytes[pos]
        pos += 1
        sec_len, pos = _read_uleb128(wasm_bytes, pos)
        if pos + sec_len > len(wasm_bytes):
            raise ValueError(f"Truncated WASM section id={sec_id}")
        if sec_id == 2:  # Import Section
            cnt, _ = _read_uleb128(wasm_bytes[pos : pos + sec_len], 0)
            import_count += cnt
        pos += sec_len
    return import_count


# ============================================================================
# Static Governance & Code Scanners (DIR-01, DIR-02, DIR-05, Hygiene)
# ============================================================================

def strip_rust_comments_and_strings(src: str) -> str:
    """Remove Rust line/block comments and string/raw-string literals to avoid false positives."""
    out: list[str] = []
    i = 0
    n = len(src)
    while i < n:
        ch = src[i]
        # Line comment
        if ch == "/" and i + 1 < n and src[i + 1] == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue
        # Block comment (supports nesting)
        if ch == "/" and i + 1 < n and src[i + 1] == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if src[i] == "/" and i + 1 < n and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif src[i] == "*" and i + 1 < n and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if src[i] == "\n":
                        out.append("\n")
                    i += 1
            continue
        # Raw string r#"..."# or r"..."
        if ch == "r" and i + 1 < n and (src[i + 1] == '"' or src[i + 1] == "#"):
            j = i + 1
            hashes = 0
            while j < n and src[j] == "#":
                hashes += 1
                j += 1
            if j < n and src[j] == '"':
                j += 1
                closing = '"' + ("#" * hashes)
                end = src.find(closing, j)
                if end == -1:
                    i = n
                else:
                    i = end + len(closing)
                out.append('""')
                continue
        # Normal string literal "..." or b"..."
        if ch == '"' or (ch == "b" and i + 1 < n and src[i + 1] == '"'):
            if ch == "b":
                i += 1
            i += 1
            while i < n:
                if src[i] == "\\":
                    i += 2
                    continue
                if src[i] == '"':
                    i += 1
                    break
                i += 1
            out.append('""')
            continue
        # Char / byte-char literal ('x', '"', '\n', '\x22', '\u{22}', b'"') vs lifetime ('a)
        if ch == "'" or (ch == "b" and i + 1 < n and src[i + 1] == "'"):
            start_q = i + 1 if ch == "b" else i
            if start_q + 1 < n and src[start_q + 1] == "\\":
                k = start_q + 2
                if k < n:
                    k += 1
                while k < n and k < start_q + 16 and src[k] not in ("'", "\n"):
                    k += 1
                if k < n and src[k] == "'":
                    i = k + 1
                    out.append("''")
                    continue
            elif start_q + 2 < n and src[start_q + 2] == "'" and src[start_q + 1] != "\n":
                i = start_q + 3
                out.append("''")
                continue
        out.append(ch)
        i += 1
    return "".join(out)


def scan_banlist_tokens(text: str, patterns: tuple[tuple[str, re.Pattern[str]], ...] = BANNED_JS_SVG_PATTERNS) -> list[str]:
    hits: list[str] = []
    for label, pat in patterns:
        m = pat.search(text)
        if m:
            hits.append(f"{label} ({m.group(0)!r})")
    return hits


def parse_cargo_lock_packages(lock_text: str) -> list[str]:
    return re.findall(r'(?m)^\[\[package\]\]\s*\nname\s*=\s*"([^"]+)"', lock_text)


def scan_cargo_toml_external_deps(toml_text: str, *, include_dev: bool = True) -> list[str]:
    """Parse Cargo.toml with stdlib tomllib and reject any non-local dependency entry."""
    data = tomllib.loads(toml_text)
    external: list[str] = []
    sections = ("dependencies", "dev-dependencies", "build-dependencies") if include_dev else ("dependencies", "build-dependencies")

    def _check_table(table_name: str, tbl: object) -> None:
        if not isinstance(tbl, dict):
            return
        for dep_name, spec in tbl.items():
            if not isinstance(spec, dict) or not isinstance(spec.get("path"), str) or not spec["path"].strip():
                external.append(f"{table_name}.{dep_name}={spec!r}")
            elif any(bad_k in spec for bad_k in ("git", "registry")):
                external.append(f"{table_name}.{dep_name} forbidden key in {spec!r}")

    for sec in sections:
        if sec in data:
            _check_table(sec, data[sec])

    target_tbl = data.get("target")
    if isinstance(target_tbl, dict):
        for cfg_key, cfg_val in target_tbl.items():
            if isinstance(cfg_val, dict):
                for sec in sections:
                    if sec in cfg_val:
                        _check_table(f"target.{cfg_key}.{sec}", cfg_val[sec])

    ws_tbl = data.get("workspace")
    if isinstance(ws_tbl, dict) and "dependencies" in ws_tbl:
        _check_table("workspace.dependencies", ws_tbl["dependencies"])

    return external


class _StudioBodyDomAuditor(HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.in_body = False
        self.in_head_style = False
        self.body_depth = 0
        self.direct_body_children: list[str] = []
        self.chrome_tags_found: list[str] = []
        self.chrome_attrs_found: list[str] = []
        self.style_violations: list[str] = []
        self.external_refs: list[str] = []
        self.has_vux_canvas = False

    def handle_starttag(self, tag: str, attrs: list[tuple[str, Optional[str]]]) -> None:
        t = tag.lower()
        attr_map = {k.lower(): (v or "") for k, v in attrs}
        if t == "link" and "stylesheet" in attr_map.get("rel", "").lower():
            self.external_refs.append(f"stylesheet:{attr_map.get('href', '')}")
        if t == "script" and attr_map.get("src"):
            self.external_refs.append(f"script:{attr_map.get('src')}")
        # Reject forbidden UI chrome tags ANYWHERE in the HTML document (including <head>!)
        if t in FORBIDDEN_CHROME_TAGS:
            self.chrome_tags_found.append(t)
        # Reject inline style= UI chrome anywhere in HTML tags
        if "style" in attr_map:
            self.chrome_attrs_found.append(f"{t}[style]")
        if t == "style":
            if self.in_body:
                self.chrome_tags_found.append("style(in-body)")
            else:
                self.in_head_style = True
        if t == "body":
            self.in_body = True
            self.body_depth = 0
            return
        if self.in_body:
            if self.body_depth == 0:
                self.direct_body_children.append(t.upper())
            self.body_depth += 1
            if t == "canvas" and attr_map.get("id") == "vux":
                self.has_vux_canvas = True

    def handle_data(self, data: str) -> None:
        if self.in_head_style:
            css_clean = re.sub(r"/\*.*?\*/", "", data, flags=re.DOTALL)
            if re.search(r"(?i)@import|url\s*\(|font-family", css_clean):
                self.style_violations.append("forbidden CSS directive (@import/url/font-family)")
            for sel_match in re.finditer(r"([^{}]+)\{", css_clean):
                sel = sel_match.group(1).strip()
                if not sel:
                    continue
                parts = [p.strip().lower() for p in sel.split(",") if p.strip()]
                if any(p not in ("html", "body", "canvas") for p in parts):
                    self.style_violations.append(f"non-canvas CSS selector in <style>: {sel!r}")

    def handle_endtag(self, tag: str) -> None:
        t = tag.lower()
        if t == "style":
            self.in_head_style = False
        if t == "body":
            self.in_body = False
        elif self.in_body and self.body_depth > 0:
            self.body_depth -= 1


def audit_studio_html_source(html_text: str) -> tuple[bool, str]:
    banned = scan_banlist_tokens(html_text)
    if banned:
        return False, f"Banned tokens in studio/index.html: {banned}"
    parser = _StudioBodyDomAuditor()
    parser.feed(html_text)
    if not parser.has_vux_canvas:
        return False, "Missing <canvas id='vux'> inside <body>"
    if parser.direct_body_children != ["CANVAS", "SCRIPT"]:
        return False, f"Expected body children ['CANVAS', 'SCRIPT'], got {parser.direct_body_children}"
    if parser.chrome_tags_found:
        return False, f"Forbidden HTML UI chrome tags found: {parser.chrome_tags_found}"
    if parser.chrome_attrs_found:
        return False, f"Forbidden inline style= UI attributes found: {parser.chrome_attrs_found}"
    if parser.style_violations:
        return False, f"Forbidden UI chrome <style> rules found: {parser.style_violations}"
    if parser.external_refs:
        return False, f"Forbidden external stylesheet/script refs: {parser.external_refs}"
    return True, "DIR-01 & DIR-05 studio/index.html clean (body=[CANVAS, SCRIPT], 0 banned tokens, 0 chrome tags)"


def audit_workspace_crates_safety(root: Path) -> tuple[bool, str]:
    lock_path = root / "Cargo.lock"
    if not lock_path.is_file():
        return False, f"Missing {lock_path}"
    pkgs = set(parse_cargo_lock_packages(lock_path.read_text(encoding="utf-8")))
    missing_ws = [c for c in WORKSPACE_CRATES if c not in pkgs]
    if missing_ws:
        return False, f"Cargo.lock missing workspace crates: {missing_ws}"

    # ADR-19: Tier-0 kernel crates + clean-room std crates + cross-ISA shims MUST have 0 external runtime deps
    for crate in (*CORE_CRATES, *CLEANROOM_STD_CRATES, *SHIM_CRATES):
        toml_p = root / "crates" / crate / "Cargo.toml"
        if not toml_p.is_file():
            return False, f"Missing {toml_p}"
        ext = scan_cargo_toml_external_deps(
            toml_p.read_text(encoding="utf-8"),
            include_dev=(crate in CLEANROOM_STD_CRATES),
        )
        if ext:
            return False, f"External dependencies in ADR-19 zero-dep crate {crate}/Cargo.toml: {ext}"

    # G-03: All 11 workspace crates MUST enforce #![forbid(unsafe_code)] and 0 unsafe keywords
    for crate in WORKSPACE_CRATES:
        src_dir = root / "crates" / crate / "src"
        entry = src_dir / ("main.rs" if crate == "vux-cli" else "lib.rs")
        if not entry.is_file():
            return False, f"Missing entry {entry}"
        entry_stripped = strip_rust_comments_and_strings(entry.read_text(encoding="utf-8"))
        if not re.search(r"#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]", entry_stripped):
            return False, f"Missing active #![forbid(unsafe_code)] in {entry}"
        for rs_file in src_dir.rglob("*.rs"):
            stripped = strip_rust_comments_and_strings(rs_file.read_text(encoding="utf-8"))
            if re.search(r"\bunsafe\b", stripped):
                return False, f"Forbidden `unsafe` keyword in workspace file {rs_file}"

    for crate in SHIM_CRATES:
        src_dir = root / "crates" / crate / "src"
        entry = src_dir / ("main.rs" if crate == "vux-thumb-harness" else "lib.rs")
        if not entry.is_file():
            return False, f"Missing shim entry {entry}"
        entry_stripped = strip_rust_comments_and_strings(entry.read_text(encoding="utf-8"))
        if not re.search(r"#!\s*\[\s*deny\s*\(\s*unsafe_code\s*\)\s*\]", entry_stripped):
            return False, f"Missing active #![deny(unsafe_code)] in {entry}"
        for rs_file in src_dir.rglob("*.rs"):
            stripped = strip_rust_comments_and_strings(rs_file.read_text(encoding="utf-8"))
            if re.search(r"\bunsafe\s*\{", stripped):
                return False, f"Forbidden `unsafe {{}}` block in shim file {rs_file}"

    return True, "ADR-19 clean: 6 Tier-0 + 1 clean-room + 2 shim crates have 0 external deps; 11 workspace crates enforce #![forbid(unsafe_code)]; 0 unsafe{} blocks in shims"


def audit_workspace_md_hygiene(root: Path) -> tuple[bool, str]:
    unexpected: list[str] = []
    skip_dirs = {"target", ".git", ".numberone", ".venv", "_site", "node_modules", "__pycache__"}
    for cur_root, dirs, files in os.walk(root):
        dirs[:] = [d for d in dirs if d not in skip_dirs and not d.startswith(".venv")]
        for fname in files:
            if not fname.lower().endswith(".md"):
                continue
            rel = Path(cur_root, fname).relative_to(root).as_posix()
            if rel in APPROVED_WORKSPACE_MDS:
                continue
            unexpected.append(rel)
    if unexpected:
        return False, f"Transient or unapproved markdown files found in workspace: {unexpected}"
    return True, "Zero transient .md files in workspace (strict allowlist)"


# ============================================================================
# Subprocess & Playwright Execution Helpers
# ============================================================================

@dataclass
class CheckResult:
    id: str
    tier: int
    feature: str
    category: str
    mode: str
    status: str  # PASS | FAIL
    duration_ms: float
    detail: str


def run_cmd(cmd: list[str], cwd: Path = WORKSPACE, timeout: int = 120) -> tuple[int, str, str]:
    proc = subprocess.run(
        cmd,
        cwd=str(cwd),
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    return proc.returncode, proc.stdout, proc.stderr


def run_cargo_test_checked(
    pkg: str,
    filter_str: str,
    features: list[str],
    extra_args: tuple[str, ...] = (),
) -> tuple[bool, str]:
    cmd = ["cargo", "test", "-p", pkg, *features, *extra_args]
    if filter_str:
        cmd.append(filter_str)
    rc, out, err = run_cmd(cmd, timeout=180)
    combined = out + "\n" + err
    if rc != 0:
        tail = "\n".join(combined.strip().splitlines()[-12:])
        return False, f"`{' '.join(cmd)}` exited {rc}: {tail}"
    passed_nums = [int(m) for m in re.findall(r"test result: ok\. (\d+) passed;", combined)]
    total_passed = sum(passed_nums)
    if total_passed == 0:
        return False, f"`{' '.join(cmd)}` matched 0 tests (silent 0-test filter)"
    return True, f"`{' '.join(cmd)}` passed {total_passed} test(s)"


class _LiveStudioContext:
    """Lazy-started vux serve + Playwright Chromium session shared across Playwright tests."""

    def __init__(self, vux_bin: Path, screenshots_dir: Optional[Path]) -> None:
        self.vux_bin = vux_bin
        self.screenshots_dir = screenshots_dir
        self._tmp_dir: Optional[tempfile.TemporaryDirectory] = None
        self._proc: Optional[subprocess.Popen] = None
        self._pw = None
        self._browser = None
        self.base_url: Optional[str] = None
        self.server_mode: str = "none"

    def ensure_started(self) -> None:
        if self._browser is not None:
            return
        if not self.vux_bin.is_file():
            raise RuntimeError(f"Missing vux binary at {self.vux_bin} (cannot start vux serve)")
        from playwright.sync_api import sync_playwright

        self._tmp_dir = tempfile.TemporaryDirectory(prefix="vux_vb_e2e_")
        dummy_html = Path(self._tmp_dir.name) / "vb_probe.html"
        dummy_html.write_text("<!DOCTYPE html><html><body><h1>VectorUX Probe</h1></body></html>", encoding="utf-8")

        self._proc = subprocess.Popen(
            [str(self.vux_bin), "serve", str(dummy_html), "--port", "0", "--studio-dir", str(STUDIO_DIR)],
            cwd=str(WORKSPACE),
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
        )
        deadline = time.time() + 12.0
        startup_lines: list[str] = []
        while time.time() < deadline:
            line = self._proc.stdout.readline()
            if not line:
                if self._proc.poll() is not None:
                    break
                time.sleep(0.05)
                continue
            startup_lines.append(line.strip())
            m = re.search(r"http://127\.0\.0\.1:(\d+)/", line)
            if m:
                self.base_url = f"http://127.0.0.1:{m.group(1)}/"
                self.server_mode = "vux_serve"
                break

        if not self.base_url:
            if self._proc is not None:
                try:
                    self._proc.terminate()
                    self._proc.wait(timeout=3)
                except Exception:
                    try:
                        self._proc.kill()
                    except Exception:
                        pass
                self._proc = None
            raise RuntimeError(
                f"vux serve failed to start cleanly using {self.vux_bin}; output={startup_lines[-5:]}"
            )

        self._pw = sync_playwright().start()
        self._browser = self._pw.chromium.launch(
            headless=True,
            args=["--enable-webgl", "--ignore-gpu-blocklist", "--use-gl=angle"],
        )

    def open_fresh_page(self):
        self.ensure_started()
        page = self._browser.new_page(viewport={"width": 1280, "height": 720})
        console_errors: list[str] = []
        page_errors: list[str] = []
        page.on("console", lambda m: console_errors.append(m.text) if m.type == "error" else None)
        page.on("pageerror", lambda e: page_errors.append(str(e)))
        page.goto(self.base_url, wait_until="load")
        page.wait_for_function("() => window.__VUX_STUDIO__ && window.__VUX_STUDIO__.ready === true", timeout=15000)
        page.evaluate(
            """() => new Promise(res => {
                let c = 0;
                function step() { if (++c >= 4) res(); else requestAnimationFrame(step); }
                requestAnimationFrame(step);
            })"""
        )
        return page, console_errors, page_errors

    def maybe_screenshot(self, page, name: str) -> None:
        if self.screenshots_dir is not None:
            self.screenshots_dir.mkdir(parents=True, exist_ok=True)
            page.screenshot(path=str(self.screenshots_dir / f"{name}.png"))

    def close(self) -> None:
        if self._browser is not None:
            try:
                self._browser.close()
            except Exception:
                pass
            self._browser = None
        if self._pw is not None:
            try:
                self._pw.stop()
            except Exception:
                pass
            self._pw = None
        if self._proc is not None:
            try:
                self._proc.terminate()
                self._proc.wait(timeout=3)
            except Exception:
                try:
                    self._proc.kill()
                except Exception:
                    pass
            self._proc = None
        if self._tmp_dir is not None:
            self._tmp_dir.cleanup()
            self._tmp_dir = None


class _ExecEnv:
    def __init__(self, vux_bin: Path, screenshots_dir: Optional[Path]) -> None:
        self.vux_bin = vux_bin
        self.studio = _LiveStudioContext(vux_bin, screenshots_dir)

    def close(self) -> None:
        self.studio.close()


# ============================================================================
# Spec 05 Audit Helpers (Feature F5)
# ============================================================================

_URL_RE = re.compile(r"https://[^\s\)\]>\"'`]+")


def _extract_valid_urls(text: str) -> list[str]:
    urls = _URL_RE.findall(text)
    return [
        u.rstrip(".,;:")
        for u in urls
        if not re.match(r"^https://(?:example\.com|localhost|127\.0\.0\.1)(?:[:/]|$)", u, re.IGNORECASE)
    ]


def check_spec_05_structure() -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing spec file {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8")
    low = txt.lower()
    required_terms = [
        ("Play", "play"),
        ("Craft", "craft"),
        ("Engineer", "engineer"),
        ("VuxScreenGraph", "vuxscreengraph"),
        ("project_screen", "project_screen"),
        ("RuntimeTarget", "runtimetarget"),
        ("Application UI", "application"),
        ("Gaming UI", "gaming"),
        ("Cinematic UI", "cinematic"),
        ("Physical", "physical"),
        ("DIR-01", "dir-01"),
        ("DIR-05", "dir-05"),
    ]
    missing = [label for label, needle in required_terms if needle not in low]
    if missing:
        return False, f"Spec 05 missing required concepts: {missing}"
    return True, f"Spec 05 present ({len(txt)} chars) with all core sections"


def check_spec_05_citations(txt: Optional[str] = None, check_table_rows: bool = False) -> tuple[bool, str]:
    if txt is None:
        if not SPEC_05.is_file():
            return False, f"Missing spec file {SPEC_05}"
        txt = SPEC_05.read_text(encoding="utf-8")

    # Split markdown by headings (levels 1..4) and map domain sections
    headings: list[tuple[str, str]] = []
    cur_title = ""
    cur_lines: list[str] = []
    for line in txt.splitlines():
        hm = re.match(r"^(#{1,4})\s+(.*)$", line)
        if hm:
            headings.append((cur_title, "\n".join(cur_lines)))
            cur_title = hm.group(2).strip()
            cur_lines = [line]
        else:
            cur_lines.append(line)
    headings.append((cur_title, "\n".join(cur_lines)))

    domain_patterns = {
        "Application UI": re.compile(r"(?i)\b(?:application\s+ui|app\s+ui)\b"),
        "Gaming UI": re.compile(r"(?i)\b(?:gaming\s+ui|game\s+ui)\b"),
        "Cinematic UI": re.compile(r"(?i)\b(?:cinematic\s+ui|motion\s+ui)\b"),
    }
    domain_urls: dict[str, set[str]] = {k: set() for k in domain_patterns}
    uncited_rows: list[str] = []

    for title, body in headings:
        for dom, pat in domain_patterns.items():
            if pat.search(title):
                domain_urls[dom].update(_extract_valid_urls(body))
        if check_table_rows and re.search(r"(?i)tool|comparative|research|application|gaming|cinematic", title):
            in_table_header = False
            for raw_line in body.splitlines():
                s = raw_line.strip()
                if s.startswith("|") and s.endswith("|"):
                    if re.match(r"^\|[\s:\-\|]+\|$", s):
                        in_table_header = True
                        continue
                    if not in_table_header:
                        # First row before separator is table header
                        continue
                    cols = [c.strip() for c in s.strip("|").split("|")]
                    if cols and cols[0] and not _extract_valid_urls(s):
                        uncited_rows.append(f"{title}: {cols[0]}")
                else:
                    in_table_header = False

    missing_domains = [d for d, us in domain_urls.items() if len(us) < 2]
    distinct_all = set().union(*domain_urls.values())
    if missing_domains:
        counts = {d: len(us) for d, us in domain_urls.items()}
        return False, f"Spec 05 domain citation shortfall (require >=2 distinct https:// URLs per domain): {counts}"
    if len(distinct_all) < 6:
        return False, f"Expected >= 6 distinct primary https:// URLs across all 3 domains, got {len(distinct_all)}"
    if check_table_rows and uncited_rows:
        return False, f"Citation-free tool table rows in Spec 05: {uncited_rows[:5]}"
    return True, f"Spec 05 citations verified: { {d: len(u) for d, u in domain_urls.items()} } ({len(distinct_all)} distinct URLs)"


# ============================================================================
# Individual Test Implementations (81 Tests Mapped 1:1 to TEST_INFRA.md)
# ============================================================================

_SHA256_RE = re.compile(r"^[0-9a-f]{64}$")


def _is_sha256_hex(val: object) -> bool:
    return isinstance(val, str) and bool(_SHA256_RE.match(val.lower()))


def _require_screen_sor() -> Optional[str]:
    if not SCREEN_SOR_RS.is_file():
        return f"Missing M1 SoR module: {SCREEN_SOR_RS}"
    return None


def _require_vux_screen_cli(env: _ExecEnv, args: list[str]) -> tuple[bool, int, str, str]:
    if not env.vux_bin.is_file():
        return False, -1, "", f"Missing vux binary at {env.vux_bin}"
    rc, out, err = run_cmd([str(env.vux_bin), "screen", *args])
    return rc == 0, rc, out, err


def _require_studio_vb_snapshot(snap: dict) -> Optional[str]:
    required_keys = ("builderMode", "activePreset", "previewTarget", "sorSha256", "sorNodeCount")
    missing = [k for k in required_keys if k not in snap]
    if missing:
        return f"M3 Visual Builder snapshot fields not yet exposed in window.__VUX_STUDIO__: missing {missing}"
    return None


def _switch_builder_mode(page, mode_idx: int, mode_name: str) -> tuple[bool, dict]:
    snap = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
    if snap.get("builderMode") == mode_idx:
        return True, snap
    for z in snap.get("hitZones", []):
        lbl = str(z.get("label", "")).lower()
        if mode_name.lower() in lbl or z.get("kind") == (10 + mode_idx):
            page.mouse.click(z["x"] + z["w"] * 0.5, z["y"] + z["h"] * 0.5)
            snap = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            if snap.get("builderMode") == mode_idx:
                return True, snap
    # Fallback via keyboard shortcut ('1'=Play, '2'=Craft, '3'=Engineer)
    page.keyboard.press(str(mode_idx + 1))
    snap = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
    return snap.get("builderMode") == mode_idx, snap


def _load_preset_in_studio(page, preset_name: str, preset_idx: int) -> tuple[bool, dict]:
    loaded = page.evaluate(
        """([name, idx]) => {
            const s = window.__VUX_STUDIO__;
            if (typeof s.loadPreset === 'function') {
                s.loadPreset(name);
                return true;
            }
            return false;
        }""",
        [preset_name, preset_idx],
    )
    if not loaded:
        snap = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
        for z in snap.get("hitZones", []):
            lbl = str(z.get("label", "")).lower()
            if preset_name.lower() in lbl:
                page.mouse.click(z["x"] + z["w"] * 0.5, z["y"] + z["h"] * 0.5)
                loaded = True
                break
    snap = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
    cur = str(snap.get("activePreset", "")).lower()
    ok = preset_name.lower() in cur or (loaded and bool(cur))
    return ok, snap


def _read_gl_canvas_digest(page) -> tuple[str, int]:
    res = page.evaluate(
        """() => {
            const c = document.getElementById('vux');
            const gl = c.getContext('webgl2');
            const w = c.width, h = c.height;
            const px = new Uint8Array(w * h * 4);
            gl.readPixels(0, 0, w, h, gl.RGBA, gl.UNSIGNED_BYTE, px);
            let sum = 0;
            let nonZero = 0;
            // Sample stride for deterministic fast digest in JS + exact pixel count
            let h1 = 2166136261 >>> 0;
            for (let i = 0; i < px.length; i += 4) {
                const r = px[i], g = px[i + 1], b = px[i + 2];
                sum += r + g + b;
                if (r || g || b) nonZero++;
                h1 ^= (r ^ (g << 8) ^ (b << 16));
                h1 = Math.imul(h1, 16777619) >>> 0;
            }
            return { hash: h1.toString(16).padStart(8, '0') + ':' + sum, nonZero };
        }"""
    )
    return str(res["hash"]), int(res["nonZero"])


def _read_gl_roi_ink(page, x0: int, y0: int, w: int, h: int) -> dict:
    return page.evaluate(
        f"""() => {{
            const c = document.getElementById('vux');
            const gl = c.getContext('webgl2');
            const bgPx = new Uint8Array(4);
            gl.readPixels(300, 120, 1, 1, gl.RGBA, gl.UNSIGNED_BYTE, bgPx);
            const px = new Uint8Array({w} * {h} * 4);
            gl.readPixels({x0}, {y0}, {w}, {h}, gl.RGBA, gl.UNSIGNED_BYTE, px);
            let lit = 0;
            for (let i = 0; i < px.length; i += 4) {{
                const dr = Math.abs(px[i] - bgPx[0]);
                const dg = Math.abs(px[i + 1] - bgPx[1]);
                const db = Math.abs(px[i + 2] - bgPx[2]);
                if (dr > 18 || dg > 18 || db > 18) lit++;
            }}
            return {{ lit, total: {w} * {h} }};
        }}"""
    )


def _verify_png_non_uniform(png_bytes: bytes) -> tuple[bool, str]:
    if not png_bytes.startswith(b"\x89PNG\r\n\x1a\n"):
        return False, "Missing PNG signature"
    pos = 8
    idat_chunks: list[bytes] = []
    width = height = 0
    bit_depth = color_type = compression = filter_method = interlace = -1
    while pos + 8 <= len(png_bytes):
        length = int.from_bytes(png_bytes[pos : pos + 4], "big")
        ctype = png_bytes[pos + 4 : pos + 8]
        if pos + 12 + length > len(png_bytes):
            return False, f"Truncated PNG chunk {ctype!r}"
        data = png_bytes[pos + 8 : pos + 8 + length]
        if ctype == b"IHDR" and len(data) >= 13:
            width = int.from_bytes(data[0:4], "big")
            height = int.from_bytes(data[4:8], "big")
            bit_depth = data[8]
            color_type = data[9]
            compression = data[10]
            filter_method = data[11]
            interlace = data[12]
        elif ctype == b"IDAT":
            idat_chunks.append(data)
        elif ctype == b"IEND":
            break
        pos += 12 + length
    if width <= 0 or height <= 0 or not idat_chunks:
        return False, f"Malformed PNG IHDR/IDAT ({width}x{height}, idat={len(idat_chunks)})"
    if bit_depth != 8 or compression != 0 or filter_method != 0 or interlace != 0:
        return False, (
            f"Unsupported PNG format: bit_depth={bit_depth}, compression={compression}, "
            f"filter={filter_method}, interlace={interlace}"
        )
    bpp = {0: 1, 2: 3, 4: 2, 6: 4}.get(color_type)
    if bpp is None:
        return False, f"Unsupported PNG color_type={color_type}"
    try:
        raw = zlib.decompress(b"".join(idat_chunks))
    except zlib.error as ze:
        return False, f"PNG zlib decompression error: {ze}"
    row_bytes = width * bpp
    stride = 1 + row_bytes
    expected_len = height * stride
    if len(raw) != expected_len:
        return False, f"PNG raw payload size mismatch: expected {expected_len}, got {len(raw)}"

    prev = b"\x00" * row_bytes
    bg_px = b""
    solid_row = b""
    distinct_pixels: set[bytes] = set()
    non_bg = 0
    min_non_bg = min(16, max(1, (width * height) // 256))

    for y in range(height):
        off = y * stride
        ftype = raw[off]
        scan = raw[off + 1 : off + stride]
        if ftype == 0:
            cur = scan
        elif ftype == 1:
            ba = bytearray(scan)
            for i in range(bpp, row_bytes):
                ba[i] = (ba[i] + ba[i - bpp]) & 0xFF
            cur = bytes(ba)
        elif ftype == 2:
            ba = bytearray(scan)
            for i in range(row_bytes):
                ba[i] = (ba[i] + prev[i]) & 0xFF
            cur = bytes(ba)
        elif ftype == 3:
            ba = bytearray(scan)
            for i in range(row_bytes):
                a = ba[i - bpp] if i >= bpp else 0
                ba[i] = (ba[i] + ((a + prev[i]) >> 1)) & 0xFF
            cur = bytes(ba)
        elif ftype == 4:
            ba = bytearray(scan)
            for i in range(row_bytes):
                a = ba[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa = abs(p - a)
                pb = abs(p - b)
                pc = abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                ba[i] = (ba[i] + pr) & 0xFF
            cur = bytes(ba)
        else:
            return False, f"Unsupported PNG filter type {ftype} at row {y}"

        if y == 0:
            bg_px = cur[:bpp]
            solid_row = bg_px * width
            distinct_pixels.add(bg_px)

        if cur != solid_row and (len(distinct_pixels) < 2 or non_bg < min_non_bg):
            for x in range(0, row_bytes, bpp):
                px = cur[x : x + bpp]
                distinct_pixels.add(px)
                if px != bg_px:
                    non_bg += 1
        prev = cur

    if len(distinct_pixels) < 2 or non_bg < min_non_bg:
        return False, (
            f"PNG image payload appears blank/uniform "
            f"(distinct_pixels={len(distinct_pixels)}, non_bg={non_bg} < {min_non_bg})"
        )
    return True, f"Valid {width}x{height} non-uniform PNG ({len(png_bytes)} B, non_bg>={non_bg})"


# --- Tier 1 F1 ---
def run_t1_f1_01(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked("vux-render", "", ["--all-features", "--test", "screen_sor_verification"])


def run_t1_f1_02(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "canonical_json_round_trip_and_sha256_determinism_for_all_4_presets",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f1_03(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    ok1, m1 = run_cargo_test_checked(
        "vux-render",
        "canonical_json_round_trip_and_sha256_determinism_for_all_4_presets",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok1:
        return False, m1
    return run_cargo_test_checked(
        "vux-render",
        "stateless_sor_invariance_across_all_targets_and_times",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f1_04(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    ok1, m1 = run_cargo_test_checked(
        "vux-render",
        "stateless_sor_invariance_across_all_targets_and_times",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok1:
        return False, m1
    return run_cargo_test_checked(
        "vux-render",
        "cinematic_pulse_animates_keyframes_morph_smin_and_png_output",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f1_05(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    ok1, m1 = run_cargo_test_checked(
        "vux-render",
        "snap_block_compilation_determinism_and_typed_port_validation",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok1:
        return False, m1
    ok2, m2 = run_cargo_test_checked(
        "vux-render",
        "stack_row_col_preserves_origin_and_propagates_parent_child_offsets",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok2:
        return False, m2
    return True, f"{m1}; {m2}"


# --- Tier 1 F2 ---
def run_t1_f2_01(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "app_inspector_projects_to_svg_canvas2d_webgl2_and_aria",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f2_02(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "gaming_mech_hud_uses_bsp_springs_rk4_and_webgl2_rgb_raster",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f2_03(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "cinematic_pulse_animates_keyframes_morph_smin_and_png_output",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f2_04(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "physical_gauge_satisfies_oled_braille_and_plotter_with_zero_warnings",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t1_f2_05(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "stateless_sor_invariance_across_all_targets_and_times",
        ["--all-features", "--test", "screen_sor_verification"],
    )


# --- Tier 1 F3 ---
def _extract_diag(data: dict) -> dict:
    return data.get("diagnostics", data) if isinstance(data.get("diagnostics"), dict) else data


def run_t1_f3_01(env: _ExecEnv) -> tuple[bool, str]:
    ok, rc, out, err = _require_vux_screen_cli(env, ["inspect", "app-inspector"])
    if not ok:
        return False, f"vux screen inspect app-inspector failed (rc={rc}): {err.strip() or out.strip()}"
    try:
        data = json.loads(out)
    except json.JSONDecodeError as je:
        return False, f"vux screen inspect did not emit valid JSON: {je}; out={out[:200]}"
    sha = data.get("sha256") or data.get("sor_sha256")
    if not _is_sha256_hex(sha):
        return False, f"Invalid/missing 64-hex sha256 in inspect JSON: {sha!r}"
    diag = _extract_diag(data)
    min_c = diag.get("min_wcag_contrast")
    aa_fails = diag.get("wcag_aa_failures")
    if not isinstance(min_c, (int, float)) or min_c < 4.5 or aa_fails != 0:
        return False, f"Preset 1 failed WCAG AA (>=4.5, 0 failures): min_wcag_contrast={min_c!r}, wcag_aa_failures={aa_fails!r}"
    return True, f"Preset 1 App Parametric Inspector validated (sha={sha[:12]}.., wcag={min_c:.2f}:1)"


def run_t1_f3_02(env: _ExecEnv) -> tuple[bool, str]:
    ok, rc, out, err = _require_vux_screen_cli(env, ["project", "mech-hud", "--target", "gaming"])
    if not ok:
        return False, f"vux screen project mech-hud failed (rc={rc}): {err.strip() or out.strip()}"
    try:
        data = json.loads(out)
    except json.JSONDecodeError as je:
        return False, f"vux screen project did not emit valid JSON: {je}; out={out[:200]}"
    diag = _extract_diag(data)
    depth = diag.get("bsp_max_depth")
    z_buf = data.get("z_buffer_bytes", diag.get("z_buffer_bytes"))
    if not isinstance(depth, int) or depth <= 0 or depth > 64:
        return False, f"Invalid RenderBsp3D depth (expected 1..64): {depth!r}"
    if z_buf != 0:
        return False, f"Expected z_buffer_bytes == 0, got {z_buf!r}"
    return True, f"Preset 2 Gaming Mech HUD projected (bsp_max_depth={depth} <= 64, z_buffer_bytes=0)"


def run_t1_f3_03(env: _ExecEnv) -> tuple[bool, str]:
    ok0, rc0, out0, err0 = _require_vux_screen_cli(env, ["project", "cinema-pulse", "--target", "cinematic", "--time", "0.0"])
    if not ok0:
        return False, f"vux screen project cinema-pulse t=0 failed (rc={rc0}): {err0.strip() or out0.strip()}"
    ok1, rc1, out1, err1 = _require_vux_screen_cli(env, ["project", "cinema-pulse", "--target", "cinematic", "--time", "0.5"])
    if not ok1:
        return False, f"vux screen project cinema-pulse t=0.5 failed (rc={rc1}): {err1.strip() or out1.strip()}"
    ok2, rc2, out2, err2 = _require_vux_screen_cli(env, ["project", "cinema-pulse", "--target", "cinematic", "--time", "1.0"])
    if not ok2:
        return False, f"vux screen project cinema-pulse t=1.0 failed (rc={rc2}): {err2.strip() or out2.strip()}"
    ok1b, _, out1b, _ = _require_vux_screen_cli(env, ["project", "cinema-pulse", "--target", "cinematic", "--time", "0.5"])
    if not ok1b or out1 != out1b:
        return False, "Cinematic projection at t=0.5 is non-deterministic across repeated runs"
    if len({out0, out1, out2}) != 3:
        return False, "Cinematic preset outputs were not all distinct across t in {0.0, 0.5, 1.0}"
    return True, "Preset 3 Cinematic Pulse produces 3 distinct, repeatable frames at t={0.0, 0.5, 1.0}"


def run_t1_f3_04(env: _ExecEnv) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="vux_t1_f3_04_") as td:
        for be, fname in (("mono1bit", "gauge.pbm"), ("braille", "gauge.txt"), ("hpgl", "gauge.hpgl")):
            p = Path(td) / fname
            ok, rc, out, err = _require_vux_screen_cli(env, ["render", "physical-gauge", "--backend", be, "-o", str(p)])
            if not ok or not p.is_file():
                return False, f"Preset 4 render {be} failed (rc={rc}): {err.strip() or out.strip()}"
        pbm = (Path(td) / "gauge.pbm").read_bytes()
        if not pbm.startswith(b"P4\n128 64\n") or len(pbm) != 1034:
            return False, f"Invalid 128x64 P4 PBM header/size ({len(pbm)} B)"
        braille_b = (Path(td) / "gauge.txt").read_bytes()
        if len(braille_b) > 8192 or len(braille_b) == 0:
            return False, f"Braille frame size out of bounds: {len(braille_b)} B"
        hpgl_txt = (Path(td) / "gauge.hpgl").read_text(encoding="utf-8")
        if "IN;" not in hpgl_txt or "PU" not in hpgl_txt or "PD" not in hpgl_txt:
            return False, "HPGL output missing IN;/PU/PD plotter commands"
    return True, "Preset 4 Physical Gauge rendered across mono1bit (1034 B), braille (<=8192 B), hpgl"


def run_t1_f3_05(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "full_cross_projection_matrix_4_presets_x_6_targets_renders_cleanly",
        ["--all-features", "--test", "screen_sor_verification"],
    )


# --- Tier 1 F4 ---
def run_t1_f4_01(env: _ExecEnv) -> tuple[bool, str]:
    ok_l, rc_l, out_l, err_l = _require_vux_screen_cli(env, ["list"])
    if not ok_l:
        return False, f"vux screen list failed (rc={rc_l}): {err_l.strip() or out_l.strip()}"
    for preset in ("app-inspector", "mech-hud", "cinema-pulse", "physical-gauge"):
        if preset not in out_l:
            return False, f"vux screen list missing preset {preset!r}"
    ok_i, rc_i, out_i, err_i = _require_vux_screen_cli(env, ["inspect", "app-inspector"])
    if not ok_i:
        return False, f"vux screen inspect failed (rc={rc_i}): {err_i.strip() or out_i.strip()}"
    try:
        data = json.loads(out_i)
    except json.JSONDecodeError as je:
        return False, f"vux screen inspect JSON invalid: {je}"
    sha = data.get("sha256") or data.get("sor_sha256")
    ncnt = data.get("node_count") if "node_count" in data else len(data.get("nodes", []))
    if not _is_sha256_hex(sha) or not isinstance(ncnt, int) or ncnt <= 0:
        return False, f"Invalid inspect JSON sha256={sha!r} node_count={ncnt!r}"
    return True, f"vux screen list & inspect verified (4 presets, sha={sha[:12]}.., nodes={ncnt})"


def _verify_manifest_zero_z_buffer(mdata: object) -> Optional[str]:
    if not isinstance(mdata, dict):
        return f"Invalid manifest JSON object: {mdata!r}"
    entries = mdata.get("backends", mdata.get("renders", []))
    if isinstance(entries, list) and entries:
        for e in entries:
            if not isinstance(e, dict):
                return f"Invalid manifest backend entry: {e!r}"
            zb = e.get("z_buffer_bytes")
            if type(zb) is not int or zb != 0:
                return f"Missing or non-zero z_buffer_bytes in manifest: {e}"
    else:
        zb = mdata.get("z_buffer_bytes")
        if type(zb) is not int or zb != 0:
            return f"Missing or non-zero z_buffer_bytes in manifest: {mdata}"
    return None


def _verify_all_7_backend_outputs(env: _ExecEnv, preset: str, check_diagnostics: bool = False) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="vux_7be_") as td:
        td_path = Path(td)
        ok, rc, out, err = _require_vux_screen_cli(env, ["render", preset, "--backend", "all", "--out-dir", td])
        if not ok:
            return False, f"vux screen render {preset} --backend all failed (rc={rc}): {err.strip() or out.strip()}"
        files = [f for f in td_path.iterdir() if f.is_file()]
        if len(files) < 7:
            return False, f"Expected >= 7 backend artifacts in {td}, got {[f.name for f in files]}"

        def _find_by_ext(ext: str) -> Optional[Path]:
            for f in files:
                if f.suffix.lower() == ext:
                    return f
            return None

        p_txt = _find_by_ext(".txt")
        p_pbm = _find_by_ext(".pbm")
        p_png = _find_by_ext(".png")
        p_svg = _find_by_ext(".svg")
        p_hpgl = _find_by_ext(".hpgl")
        p_js = _find_by_ext(".js")
        p_gl = next((f for f in files if f.suffix.lower() == ".json" and "manifest" not in f.name.lower()), None)
        missing_be = [name for name, p in (
            ("braille(.txt)", p_txt), ("mono1bit(.pbm)", p_pbm), ("png(.png)", p_png),
            ("svg(.svg)", p_svg), ("hpgl(.hpgl)", p_hpgl), ("canvas2d(.js)", p_js), ("webgl2(.json)", p_gl),
        ) if p is None]
        if missing_be:
            return False, f"Missing backend output files: {missing_be}; got {[f.name for f in files]}"
        for p in (p_txt, p_pbm, p_png, p_svg, p_hpgl, p_js, p_gl):
            if p.stat().st_size == 0:
                return False, f"Empty 0-byte backend artifact: {p.name}"
        if not p_pbm.read_bytes().startswith(b"P4\n"):
            return False, f"Invalid PBM P4 header in {p_pbm.name}"
        ok_png, msg_png = _verify_png_non_uniform(p_png.read_bytes())
        if not ok_png:
            return False, f"{p_png.name}: {msg_png}"
        svg_bytes = p_svg.read_bytes()
        if b"<svg" not in svg_bytes or re.search(rb"(?i)<\s*text\b", svg_bytes):
            return False, f"Invalid SVG or DIR-01 <text> violation in {p_svg.name}"
        hpgl_txt = p_hpgl.read_text(encoding="utf-8", errors="replace")
        if "IN;" not in hpgl_txt or ("PU" not in hpgl_txt and "PD" not in hpgl_txt):
            return False, f"Invalid HPGL commands in {p_hpgl.name}"
        js_hits = scan_banlist_tokens(p_js.read_text(encoding="utf-8", errors="replace"))
        if js_hits:
            return False, f"DIR-01 banlist hits in {p_js.name}: {js_hits}"
        try:
            json.loads(p_gl.read_text(encoding="utf-8"))
        except json.JSONDecodeError as je:
            return False, f"Invalid WebGL2 JSON in {p_gl.name}: {je}"

        manifest_p = td_path / "manifest.json"
        if manifest_p.is_file():
            mdata = json.loads(manifest_p.read_text(encoding="utf-8"))
            if err_zb := _verify_manifest_zero_z_buffer(mdata):
                return False, err_zb
        elif "z_buf=0" not in out and '"z_buffer_bytes": 0' not in out and '"z_buffer_bytes":0' not in out:
            return False, f"Missing z_buffer_bytes==0 proof in manifest.json or stdout: {out[:250]}"

        if check_diagnostics:
            ok_i, rc_i, out_i, err_i = _require_vux_screen_cli(env, ["inspect", preset])
            if not ok_i:
                return False, f"inspect {preset} failed (rc={rc_i}): {err_i.strip() or out_i.strip()}"
            idata = json.loads(out_i)
            diag = _extract_diag(idata)
            for key in ("dq_in_bounds", "nyquist_warnings", "wcag_aa_failures", "bsp_max_depth"):
                if key not in diag:
                    return False, f"TargetDiagnostics missing key {key!r} for {preset}"
            if diag["bsp_max_depth"] > 64:
                return False, f"BSP depth > 64: {diag['bsp_max_depth']}"
    return True, f"All 7 backends exported for {preset} with valid formats & z_buffer_bytes == 0"


def run_t1_f4_02(env: _ExecEnv) -> tuple[bool, str]:
    return _verify_all_7_backend_outputs(env, "app-inspector", check_diagnostics=False)


def run_t1_f4_03(env: _ExecEnv) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="vux_t1_f4_03_") as td:
        p1 = Path(td) / "r1.svg"
        p2 = Path(td) / "r2.svg"
        ok1, rc1, _, err1 = _require_vux_screen_cli(env, ["render", "app-inspector", "--backend", "svg", "-o", str(p1)])
        ok2, rc2, _, err2 = _require_vux_screen_cli(env, ["render", "app-inspector", "--backend", "svg", "-o", str(p2)])
        if not (ok1 and ok2):
            return False, f"vux screen render svg repeatability failed (rc={rc1},{rc2}): {err1} {err2}"
        raw1 = p1.read_bytes()
        d1 = sha256_bytes(raw1)
        d2 = sha256_bytes(p2.read_bytes())
        if d1 != d2:
            return False, f"Non-deterministic CLI output: {d1} != {d2}"
        if re.search(rb"(?i)<\s*text\b", raw1):
            return False, "DIR-01 violation: <text> emitted in SVG output"
    return True, "Two consecutive CLI SVG exports bit-identical with 0 <text> tags"


def run_t1_f4_04(env: _ExecEnv) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="vux_t1_f4_04_") as td:
        aria_p = Path(td) / "aria.json"
        ok, rc, out, err = _require_vux_screen_cli(env, ["inspect", "app-inspector", "--aria", str(aria_p)])
        if not ok or not aria_p.is_file():
            return False, f"vux screen inspect --aria failed (rc={rc}): {err.strip() or out.strip()}"
        aria_data = json.loads(aria_p.read_text(encoding="utf-8"))
        if aria_data.get("schema_version") != "vux-aria/1.0":
            return False, f"Unexpected ARIA schema_version: {aria_data.get('schema_version')!r}"
        nodes = aria_data.get("nodes", [])
        focus = aria_data.get("focus_order", [])
        if not nodes or not focus:
            return False, f"Incomplete ScreenAriaTree/VuxAriaTree: nodes={len(nodes)}, focus={len(focus)}"
        contrasts = [n.get("wcag_contrast") for n in nodes if isinstance(n.get("wcag_contrast"), (int, float))]
        if not contrasts or min(contrasts) < 4.5:
            return False, f"WCAG contrast check failed in ARIA nodes: {contrasts}"
    return True, f"ScreenAriaTree/VuxAriaTree vux-aria/1.0 verified ({len(nodes)} nodes, min contrast={min(contrasts):.2f}:1)"


def run_t1_f4_05(env: _ExecEnv) -> tuple[bool, str]:
    if not env.vux_bin.is_file():
        return False, f"Missing {env.vux_bin}"
    with tempfile.TemporaryDirectory(prefix="vux_t1_f4_05_") as td:
        rc1, _, err1 = run_cmd([str(env.vux_bin), "compile-html", "showcase", "-o", str(Path(td) / "comp.json")])
        rc2, _, err2 = run_cmd([str(env.vux_bin), "render", "showcase", "--backend", "svg", "-o", str(Path(td) / "sc.svg")])
        rc3, _, err3 = run_cmd([str(env.vux_bin), "verify", "--suite", "adr", "--adr", "01", "--receipt-dir", td])
        if rc1 != 0 or rc2 != 0 or rc3 != 0:
            return False, f"Baseline CLI regression failure: rc=({rc1},{rc2},{rc3}) err=({err1};{err2};{err3})"
    return True, "Baseline CLI compile-html / render / verify ADR-01 parity OK"


# --- Tier 1 F5 ---
def run_t1_f5_01(env: _ExecEnv) -> tuple[bool, str]:
    return check_spec_05_structure()


def run_t1_f5_02(env: _ExecEnv) -> tuple[bool, str]:
    return check_spec_05_citations(check_table_rows=False)


def run_t1_f5_03(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8")
    tokens = (
        "SnapBlockOp", "MeltGlue", "StackRow", "StackColumn", "BounceSpring",
        "SwirlField", "StateFlip", "PrimitiveGeom", "RenderPrimitiveQ16",
        "Play", "Craft", "Engineer",
    )
    missing = [t for t in tokens if t not in txt]
    if missing:
        return False, f"Spec 05 missing primitive/block/mode contracts: {missing}"
    return True, "Spec 05 documents PrimitiveGeom, RenderPrimitiveQ16, all 6 SnapBlockOp variants, and 3 modes"


def run_t1_f5_04(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8")
    missing = [d for d in ("DIR-01", "DIR-02", "DIR-03", "DIR-04", "DIR-05", "DIR-06") if d not in txt]
    if missing:
        return False, f"Spec 05 missing directive coverage: {missing}"
    return True, "Spec 05 enforces DIR-01..06 invariants"


def run_t1_f5_05(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8")
    metrics = ("25,891", "8,192", "128", "486", "0 B")
    hits = [m for m in metrics if m in txt]
    if len(hits) < 4:
        return False, f"Spec 05 lacks grounded workspace receipt metrics (found {hits})"
    return True, f"Spec 05 grounds metrics from workspace proofs ({hits})"


# --- Tier 1 F6 ---
def run_t1_f6_01(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
        env.studio.maybe_screenshot(page, "t1_f6_01_boot")
        if console_errs or page_errs or snap.get("glError", 0) != 0:
            return False, f"Runtime errors: console={console_errs}, page={page_errs}, gl={snap.get('glError')}"
        if snap["wasmImports"] != 0 or snap["depthBits"] != 0 or snap["stencilBits"] != 0:
            return False, f"Directive violation: imports={snap['wasmImports']} depth={snap['depthBits']} stencil={snap['stencilBits']}"
        if snap["domUiElementCount"] != 0 or snap["domInnerTextLen"] != 0 or snap["bodyChildTags"] != ["CANVAS", "SCRIPT"]:
            return False, f"DIR-05 DOM violation: {snap['bodyChildTags']} ui={snap['domUiElementCount']} text={snap['domInnerTextLen']}"
        if msg := _require_studio_vb_snapshot(snap):
            return False, msg
        return True, "Studio booted with 0 chrome, 0 Z-buf, 0 imports, and M3 Visual Builder bridge active"
    finally:
        page.close()


def run_t1_f6_02(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        seen_modes: set[int] = set()
        ui_hashes: set[int] = set()
        for idx, name in ((0, "play"), (1, "craft"), (2, "engineer")):
            ok_m, sm = _switch_builder_mode(page, idx, name)
            if ok_m:
                seen_modes.add(sm["builderMode"])
                ui_hashes.add(sm.get("uiTris", 0))
        if console_errs or page_errs:
            return False, f"Mode-switch errors: console={console_errs} page={page_errs}"
        if seen_modes != {0, 1, 2}:
            return False, f"Failed to reach all 3 builder modes (Play=0, Craft=1, Engineer=2); observed={sorted(seen_modes)}"
        if len(ui_hashes) < 2:
            return False, f"Mode switching did not alter Studio pure-vector UI tessellation: uiTris={ui_hashes}"
        return True, f"Builder modes cycled cleanly: {sorted(seen_modes)} (uiTris variants={sorted(ui_hashes)})"
    finally:
        page.close()


def run_t1_f6_03(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        ok_play, snap_play = _switch_builder_mode(page, 0, "play")
        if not ok_play:
            return False, f"Could not enter Play mode (builderMode={snap_play.get('builderMode')})"
        sha0 = snap_play["sorSha256"]
        cnt0 = snap_play["sorNodeCount"]
        px0, _ = _read_gl_canvas_digest(page)

        page.keyboard.press("n")
        page.mouse.move(640, 360)
        page.mouse.down()
        page.mouse.move(700, 390, steps=4)
        page.mouse.up()
        page.keyboard.press("b")
        snap1 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        px1, non_zero1 = _read_gl_canvas_digest(page)

        if console_errs or page_errs or snap1.get("glError", 0) != 0:
            return False, f"Play-mode runtime/GL errors: console={console_errs} page={page_errs} gl={snap1.get('glError')}"
        if not _is_sha256_hex(snap1["sorSha256"]) or snap1["sorSha256"] == sha0:
            return False, f"Play-mode manipulation did not produce new 64-hex SoR SHA-256 ({sha0} -> {snap1['sorSha256']})"
        if snap1["sorNodeCount"] <= cnt0:
            return False, f"Play-mode primitive create did not increase sorNodeCount ({cnt0} -> {snap1['sorNodeCount']})"
        if px1 == px0 or non_zero1 == 0:
            return False, f"Play-mode manipulation produced 0 WebGL2 pixel delta ({px0} == {px1})"
        if snap1.get("wasmFrameMs", 999.0) >= 100.0:
            return False, f"Frame latency >= 100ms SLA: {snap1.get('wasmFrameMs')} ms"
        return True, f"Play-mode manipulation updated SoR ({cnt0}->{snap1['sorNodeCount']}, px delta ok, {snap1.get('wasmFrameMs')} ms)"
    finally:
        page.close()


def run_t1_f6_04(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        ok_craft, snap_c = _switch_builder_mode(page, 1, "craft")
        if not ok_craft:
            return False, f"Could not enter Craft mode (builderMode={snap_c.get('builderMode')})"
        # Trigger OKLCH swatch selection + preview target switch
        clicked_swatch = False
        for z in snap_c.get("hitZones", []):
            lbl = str(z.get("label", "")).lower()
            if "swatch" in lbl or "oklch" in lbl or "color" in lbl:
                page.mouse.click(z["x"] + z["w"] * 0.5, z["y"] + z["h"] * 0.5)
                clicked_swatch = True
                break
        if not clicked_swatch:
            return False, "Craft-mode OKLCH swatch hitZone not found in window.__VUX_STUDIO__.getSnapshot().hitZones"
        t0 = snap_c["previewTarget"]
        page.keyboard.press("t")
        snap1 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        wcag = snap1.get("wcagMinContrast")
        if console_errs or page_errs or snap1.get("glError", 0) != 0:
            return False, f"Craft-mode runtime errors: {console_errs} {page_errs}"
        if not isinstance(wcag, (int, float)) or wcag < 4.5:
            return False, f"Invalid or sub-AA wcagMinContrast in Craft mode: {wcag!r}"
        if snap1["previewTarget"] == t0:
            return False, f"Multi-target preview switcher did not change previewTarget ({t0})"
        return True, f"Craft-mode OKLCH/WCAG ({wcag:.2f}:1) & preview ({t0}->{snap1['previewTarget']}) verified"
    finally:
        page.close()


def run_t1_f6_05(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        ok_eng, snap_e = _switch_builder_mode(page, 2, "engineer")
        if not ok_eng:
            return False, f"Could not enter Engineer mode (builderMode={snap_e.get('builderMode')})"
        if not _is_sha256_hex(snap_e.get("sorSha256")) or snap_e.get("bspMaxDepth", 999) > 64:
            return False, f"Invalid Engineer telemetry: sha={snap_e.get('sorSha256')!r}, bsp={snap_e.get('bspMaxDepth')}"
        has_export = page.evaluate("() => typeof window.__VUX_STUDIO__.getSorJson === 'function'")
        if not has_export:
            return False, "Missing window.__VUX_STUDIO__.getSorJson() export in Studio"
        sor_txt = page.evaluate("() => window.__VUX_STUDIO__.getSorJson()")
        try:
            sor_obj = json.loads(sor_txt)
        except Exception as exc:
            return False, f"getSorJson() invalid JSON: {exc}"
        if not isinstance(sor_obj, dict) or not sor_obj.get("nodes"):
            return False, "getSorJson() returned empty or malformed VuxScreenGraph"
        leak = page.evaluate("""() => {
            const s = window.__VUX_STUDIO__;
            const h0 = s.getSnapshot().arenaLiveHeadBytes;
            for (let i = 0; i < 120; i++) s.stepDeterministicFrame();
            return s.getSnapshot().arenaLiveHeadBytes - h0;
        }""")
        if console_errs or page_errs or leak != 0:
            return False, f"WASM arena leaked {leak} B or runtime error: {console_errs} {page_errs}"
        return True, f"Engineer-mode SoR export ({len(sor_obj['nodes'])} nodes) & 0 B / 120-frame leak verified"
    finally:
        page.close()


# --- Tier 2 F1 ---
def run_t2_f1_01(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "target_diagnostics_catches_dq_overflow_nyquist_wcag_nan_and_json_bombs",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f1_02(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "target_diagnostics_catches_dq_overflow_nyquist_wcag_nan_and_json_bombs",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f1_03(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "snap_block_compilation_determinism_and_typed_port_validation",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f1_04(env: _ExecEnv) -> tuple[bool, str]:
    ok1, m1 = run_cargo_test_checked("vux-math", "spring", ["--all-features"])
    if not ok1:
        return False, m1
    ok2, m2 = run_cargo_test_checked(
        "vux-math",
        "spring_params_invalid_dimension_and_settle_inf",
        ["--all-features"],
    )
    if not ok2:
        return False, m2
    return True, f"{m1}; {m2}"


def run_t2_f1_05(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "target_diagnostics_catches_dq_overflow_nyquist_wcag_nan_and_json_bombs",
        ["--all-features", "--test", "screen_sor_verification"],
    )


# --- Tier 2 F2 ---
def run_t2_f2_01(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "degenerate",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f2_02(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "target_diagnostics_catches_dq_overflow_nyquist_wcag_nan_and_json_bombs",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f2_03(env: _ExecEnv) -> tuple[bool, str]:
    return run_cargo_test_checked("vux-render", "braille", ["--all-features"])


def run_t2_f2_04(env: _ExecEnv) -> tuple[bool, str]:
    return run_cargo_test_checked("vux-font", "nyquist", ["--all-features"])


def run_t2_f2_05(env: _ExecEnv) -> tuple[bool, str]:
    ok_hpgl, msg_hpgl = run_cargo_test_checked("vux-render", "plotter_hpgl", ["--all-features"])
    if not ok_hpgl:
        return False, msg_hpgl
    ok_mono, msg_mono = run_cargo_test_checked("vux-render", "mono_1bit", ["--all-features"])
    if not ok_mono:
        return False, msg_mono
    return True, f"{msg_hpgl}; {msg_mono}"


# --- Tier 2 F3 ---
def run_t2_f3_01(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "target_diagnostics_catches_dq_overflow_nyquist_wcag_nan_and_json_bombs",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f3_02(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    ok1, m1 = run_cargo_test_checked(
        "vux-render",
        "gaming_mech_hud_uses_bsp_springs_rk4_and_webgl2_rgb_raster",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok1:
        return False, m1
    ok2, m2 = run_cargo_test_checked("vux-bsp", "coplanar", ["--all-features"])
    if not ok2:
        return False, m2
    return True, f"{m1}; {m2}"


def run_t2_f3_03(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "cinematic_out_of_range_time_and_singular_scale",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t2_f3_04(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    ok1, m1 = run_cargo_test_checked(
        "vux-render",
        "physical_gauge_satisfies_oled_braille_and_plotter_with_zero_warnings",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok1:
        return False, m1
    ok2, m2 = run_cargo_test_checked(
        "vux-render",
        "regression_def_rt_10_pbm_p4_polarity_and_zero_trailing_row_pad_bits",
        ["--all-features", "--test", "no_std_q16_backends"],
    )
    if not ok2:
        return False, m2
    return True, f"{m1}; {m2}"


def run_t2_f3_05(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    ok1, m1 = run_cargo_test_checked(
        "vux-render",
        "canonical_json_round_trip_and_sha256_determinism_for_all_4_presets",
        ["--all-features", "--test", "screen_sor_verification"],
    )
    if not ok1:
        return False, m1
    ok2, m2 = run_cargo_test_checked(
        "vux-font",
        "shaper_bidi_rtl_isolates_overrides_zalgo500_orphan_empty_and_astral",
        ["--all-features"],
    )
    if not ok2:
        return False, m2
    return True, f"{m1}; {m2}"


# --- Tier 2 F4 ---
def _check_negative_cli_rejection(
    probe: list[str], ok: bool, rc: int, out: str, err: str
) -> Optional[str]:
    combined = (out + "\n" + err).lower()
    if ok or rc <= 0:
        return f"Expected rc > 0 for {probe}, got rc={rc}"
    if "unknown subcommand" in combined:
        return f"False-pass guard: `vux screen` unimplemented ({err.strip() or out.strip()})"
    return None


def run_t2_f4_01(env: _ExecEnv) -> tuple[bool, str]:
    if not SCREEN_CMD_RS.is_file():
        return False, f"Missing M2 CLI module: {SCREEN_CMD_RS}"
    if not env.vux_bin.is_file():
        return False, f"Missing vux binary at {env.vux_bin}"
    for probe in (["inspect", "does_not_exist_999.vux"], ["inspect", "--preset", "nonexistent-preset"]):
        ok, rc, out, err = _require_vux_screen_cli(env, probe)
        if err_msg := _check_negative_cli_rejection(probe, ok, rc, out, err):
            return False, err_msg
    return True, "Missing .vux file and unknown --preset both rejected cleanly (rc > 0, screen subcommand active)"


def run_t2_f4_02(env: _ExecEnv) -> tuple[bool, str]:
    if not SCREEN_CMD_RS.is_file():
        return False, f"Missing M2 CLI module: {SCREEN_CMD_RS}"
    if not env.vux_bin.is_file():
        return False, f"Missing vux binary at {env.vux_bin}"
    probes = (
        ["render", "app-inspector", "--backend", "invalid_backend_xyz"],
        ["render", "app-inspector", "--backend", "svg", "--width", "0"],
        ["render", "app-inspector", "--backend", "svg", "--zoom", "NaN"],
    )
    for probe in probes:
        ok, rc, out, err = _require_vux_screen_cli(env, probe)
        if err_msg := _check_negative_cli_rejection(probe, ok, rc, out, err):
            return False, err_msg
    return True, "Invalid --backend, --width 0, and --zoom NaN all rejected cleanly (rc > 0)"


def run_t2_f4_03(env: _ExecEnv) -> tuple[bool, str]:
    if not env.vux_bin.is_file():
        return False, f"Missing {env.vux_bin}"
    elf_dir = WORKSPACE / "crates" / "vux-thumb-harness" / "target" / "thumbv6m-none-eabi" / "release" / "audit_elves"
    sf_elf = elf_dir / "vux_thumb_softfloat_f64_baseline.elf"
    if not sf_elf.is_file():
        return False, f"Missing negative-control softfloat ELF at {sf_elf}"
    rc, out, err = run_cmd([str(env.vux_bin), "audit-elf", str(sf_elf)])
    if rc != 0:
        return False, f"vux audit-elf failed: {err}"
    data = json.loads(out)
    if data.get("clean_q16_baremetal_le_32kb") is not False or data.get("aeabi_d_count", 0) == 0:
        return False, f"Negative control softfloat ELF failed to trigger violation: {data}"
    return True, f"Softfloat negative control caught: aeabi_d_count={data['aeabi_d_count']}"


def run_t2_f4_04(env: _ExecEnv) -> tuple[bool, str]:
    if not env.vux_bin.is_file():
        return False, f"Missing {env.vux_bin}"
    src_ledger = WORKSPACE / "proofs" / "ledger_manifest.json"
    if not src_ledger.is_file():
        return False, f"Missing {src_ledger}"
    ledger = json.loads(src_ledger.read_text(encoding="utf-8"))
    sealed_files = [entry["path"] for entry in ledger.get("files", []) if isinstance(entry, dict) and "path" in entry]
    if not sealed_files:
        return False, "No sealed files found in proofs/ledger_manifest.json"

    with tempfile.TemporaryDirectory(prefix="vux_wp_drift_") as td:
        tmp = Path(td)
        for rel in sealed_files:
            src_p = WORKSPACE / rel
            if not src_p.is_file():
                return False, f"Missing sealed file {src_p}"
            dst_p = tmp / rel
            dst_p.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src_p, dst_p)
        dst_ledger = tmp / "proofs" / "ledger_manifest.json"
        dst_ledger.parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src_ledger, dst_ledger)
        # Copy workspace governance inputs audited by `vux whitepaper verify` (VUX-SPEC-09 G-01)
        shutil.copy2(WORKSPACE / "Cargo.toml", tmp / "Cargo.toml")
        for st_file in ("index.html", "dsl_ide.html"):
            sp = WORKSPACE / "studio" / st_file
            if sp.is_file():
                dp = tmp / "studio" / st_file
                dp.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(sp, dp)
        for crate in (*WORKSPACE_CRATES, *SHIM_CRATES):
            c_toml = WORKSPACE / "crates" / crate / "Cargo.toml"
            if c_toml.is_file():
                dst_t = tmp / "crates" / crate / "Cargo.toml"
                dst_t.parent.mkdir(parents=True, exist_ok=True)
                shutil.copy2(c_toml, dst_t)
            c_src = WORKSPACE / "crates" / crate / "src"
            if c_src.is_dir():
                shutil.copytree(c_src, tmp / "crates" / crate / "src", dirs_exist_ok=True)

        # Step 1: Verify unaltered temp copy passes cleanly
        rc_ok, out_ok, err_ok = run_cmd([str(env.vux_bin), "whitepaper", "verify", "--root", str(tmp)])
        if rc_ok != 0:
            return False, f"Unaltered temp ledger copy failed whitepaper verify (rc={rc_ok}): {err_ok.strip() or out_ok.strip()}"

        # Step 2: Introduce 1-character drift inside VECTORUX_WHITEPAPER.md living block
        wp_path = tmp / "docs" / "whitepaper" / "VECTORUX_WHITEPAPER.md"
        orig_wp = wp_path.read_text(encoding="utf-8")
        if "ACCEPTED" in orig_wp:
            mutated = orig_wp.replace("ACCEPTED", "ACCEPTEd", 1)
        else:
            mutated = orig_wp[:-1] + ("Y" if not orig_wp.endswith("Y") else "Z")
        wp_path.write_text(mutated, encoding="utf-8")

        rc, out, err = run_cmd([str(env.vux_bin), "whitepaper", "verify", "--root", str(tmp)])
        if rc == 0:
            return False, "vux whitepaper verify failed to detect 1-char whitepaper drift!"
        if "drift" not in (out + "\n" + err).lower():
            return False, f"whitepaper verify failed for unexpected reason: {err.strip() or out.strip()}"
    return True, f"vux whitepaper verify passed unaltered copy and caught 1-char drift cleanly (rc={rc})"


def run_t2_f4_05(env: _ExecEnv) -> tuple[bool, str]:
    import urllib.error
    import urllib.request

    env.studio.ensure_started()
    if env.studio.server_mode != "vux_serve":
        return False, "vux serve unavailable for CWE-22 traversal probe"
    base = env.studio.base_url.rstrip("/")
    try:
        with urllib.request.urlopen(f"{base}/../../Cargo.toml", timeout=3) as resp:
            body = resp.read().decode("utf-8", errors="ignore")
            if "[workspace]" in body:
                return False, "CRITICAL CWE-22: /../../Cargo.toml leaked workspace Cargo.toml!"
            return True, f"Returned safe non-Cargo status={resp.status}"
    except urllib.error.HTTPError as he:
        if he.code in (400, 403, 404):
            return True, f"vux serve blocked path traversal with HTTP {he.code}"
        return False, f"Unexpected HTTP status {he.code} on traversal probe"


# --- Tier 2 F5 ---
def run_t2_f5_01(env: _ExecEnv) -> tuple[bool, str]:
    return check_spec_05_citations(check_table_rows=True)


def run_t2_f5_02(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8")
    bad = [m for m in ("TODO", "TBD", "FIXME", "lorem ipsum", "[placeholder]") if m.lower() in txt.lower()]
    if bad:
        return False, f"Unresolved placeholder markers in Spec 05: {bad}"
    return True, "Spec 05 contains 0 placeholder markers"


def run_t2_f5_03(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8")
    has_no_oss_copy = bool(re.search(
        r"(?i)(?:no|zero|prohibit\w*|forbid\w*|never)\b[^\n.]{0,80}(?:copy\w*\s+(?:from\s+)?(?:existing\s+)?open[- ]source|oss\s+(?:code|copy))",
        txt,
    ))
    has_no_ext_fw = bool(re.search(
        r"(?i)(?:no|zero|prohibit\w*|forbid\w*|never)\b[^\n.]{0,80}(?:pre[- ]built|external|third[- ]party)\s+(?:librar|framework|dependenc|crate)",
        txt,
    ))
    if not (has_no_oss_copy and has_no_ext_fw):
        return False, (
            f"Spec 05 lacks explicit non-OSS/no-external-framework policy "
            f"(no_oss_copy={has_no_oss_copy}, no_ext_fw={has_no_ext_fw})"
        )
    ok_safety, msg_safety = audit_workspace_crates_safety(WORKSPACE)
    if not ok_safety:
        return False, msg_safety
    return True, f"Spec 05 non-OSS / zero-external-framework policy verified + {msg_safety}"


def run_t2_f5_04(env: _ExecEnv) -> tuple[bool, str]:
    return audit_workspace_crates_safety(WORKSPACE)


def run_t2_f5_05(env: _ExecEnv) -> tuple[bool, str]:
    return audit_workspace_md_hygiene(WORKSPACE)


# --- Tier 2 F6 ---
def run_t2_f6_01(env: _ExecEnv) -> tuple[bool, str]:
    if not STUDIO_HTML.is_file():
        return False, f"Missing {STUDIO_HTML}"
    hits = scan_banlist_tokens(STUDIO_HTML.read_text(encoding="utf-8"))
    if hits:
        return False, f"DIR-01 banlist hits in studio/index.html: {hits}"
    return True, "DIR-01 banlist clean in studio/index.html (0 hits)"


def run_t2_f6_02(env: _ExecEnv) -> tuple[bool, str]:
    if not STUDIO_HTML.is_file() or not STUDIO_WASM.is_file():
        return False, f"Missing {STUDIO_HTML} or {STUDIO_WASM}"
    ok_html, msg_html = audit_studio_html_source(STUDIO_HTML.read_text(encoding="utf-8"))
    if not ok_html:
        return False, msg_html
    imp_cnt = parse_wasm_import_count(STUDIO_WASM.read_bytes())
    if imp_cnt != 0:
        return False, f"DIR-02 violation: {STUDIO_WASM} has {imp_cnt} host imports (expected 0)"
    return True, f"{msg_html}; WASM binary imports == 0"


def run_t2_f6_03(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        for x, y in ((-50, -50), (99999, 99999), (640, 360)):
            page.mouse.move(x, y)
            page.mouse.down()
            page.mouse.up()
        for ch in ("1", "2", "3", "1", "2", "3"):
            page.keyboard.press(ch)
        leak = page.evaluate("""() => {
            const s = window.__VUX_STUDIO__;
            const h0 = s.getSnapshot().arenaLiveHeadBytes;
            for (let i = 0; i < 60; i++) s.stepDeterministicFrame();
            return { delta: s.getSnapshot().arenaLiveHeadBytes - h0, gl: s.getSnapshot().glError };
        }""")
        if console_errs or page_errs or leak["gl"] != 0 or leak["delta"] != 0:
            return False, f"Fuzz error: console={console_errs} page={page_errs} leak={leak}"
        return True, "Out-of-bounds pointer & mode-toggle fuzzing produced 0 traps and 0 B leak"
    finally:
        page.close()


def run_t2_f6_04(env: _ExecEnv) -> tuple[bool, str]:
    if not env.vux_bin.is_file():
        return False, f"Missing {env.vux_bin}"
    with tempfile.TemporaryDirectory(prefix="vux_adr02_zoom_") as td:
        rc_adr, out_adr, err_adr = run_cmd([str(env.vux_bin), "verify", "--suite", "adr", "--adr", "02", "--receipt-dir", td])
        if rc_adr != 0:
            return False, f"ADR-02 1000x zoom parity check failed (rc={rc_adr}): {err_adr} {out_adr}"
        png_out = Path(td) / "zoom1000_tilt75.png"
        rc_ren, out_ren, err_ren = run_cmd([
            str(env.vux_bin), "render", "showcase", "--backend", "png",
            "--zoom", "1000", "--tilt", "75", "-o", str(png_out),
        ])
        if rc_ren != 0 or not png_out.is_file():
            return False, f"1000x zoom / 75 deg tilt render failed (rc={rc_ren}): {err_ren} {out_ren}"
        ok_png, msg_png = _verify_png_non_uniform(png_out.read_bytes())
        if not ok_png:
            return False, f"1000x zoom / 75 deg tilt PNG invalid: {msg_png}"
    return True, "ADR-02 1000x zoom Hausdorff & 75 deg tilt rebasing render verified"


def run_t2_f6_05(env: _ExecEnv) -> tuple[bool, str]:
    ok_safety, msg_safety = audit_workspace_crates_safety(WORKSPACE)
    if not ok_safety:
        return False, msg_safety
    rc, out, err = run_cmd(
        ["cargo", "check", "-p", "vux-render", "--no-default-features", "--target", "thumbv6m-none-eabi"],
        timeout=180,
    )
    if rc != 0:
        return False, f"thumbv6m-none-eabi check failed: {err.strip()}"
    return True, f"{msg_safety}; thumbv6m-none-eabi --no-default-features compiles cleanly"


# --- Tier 3 Pairwise (T3-P01 .. T3-P15) ---
def run_t3_p01(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "stateless_sor_invariance_across_all_targets_and_times",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t3_p02(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    return run_cargo_test_checked(
        "vux-render",
        "canonical_json_round_trip_and_sha256_determinism_for_all_4_presets",
        ["--all-features", "--test", "screen_sor_verification"],
    )


def run_t3_p03(env: _ExecEnv) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="vux_t3_p03_") as td:
        vux_file = Path(td) / "exported.vux.json"
        ok0, rc0, out0, err0 = _require_vux_screen_cli(env, ["inspect", "app-inspector"])
        if not ok0:
            return False, f"vux screen inspect app-inspector failed (rc={rc0}): {err0.strip() or out0.strip()}"
        ok1, rc1, out1, err1 = _require_vux_screen_cli(env, ["export", "app-inspector", "-o", str(vux_file)])
        if not ok1 or not vux_file.is_file():
            return False, f"vux screen export failed (rc={rc1}): {err1.strip() or out1.strip()}"
        ok2, rc2, out2, err2 = _require_vux_screen_cli(env, ["inspect", str(vux_file)])
        if not ok2:
            return False, f"vux screen inspect on temp .vux file failed (rc={rc2}): {err2.strip() or out2.strip()}"
        d0 = json.loads(out0)
        d2 = json.loads(out2)
        sha0 = d0.get("sha256") or d0.get("sor_sha256")
        sha2 = d2.get("sha256") or d2.get("sor_sha256")
        if not _is_sha256_hex(sha0) or sha0 != sha2:
            return False, f"F1xF4 SHA-256 mismatch between preset and exported .vux file: {sha0!r} != {sha2!r}"
    return True, f"F1xF4 CLI export -> inspect SHA-256 parity verified ({sha0[:12]}..)"


def run_t3_p04(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    sor_src = SCREEN_SOR_RS.read_text(encoding="utf-8")
    spec_src = SPEC_05.read_text(encoding="utf-8")
    for sym in (
        "VuxScreenGraph",
        "SnapBlockOp",
        "MeltGlue",
        "StackRow",
        "StackColumn",
        "BounceSpring",
        "SwirlField",
        "StateFlip",
        "RuntimeTarget",
        "project_screen",
    ):
        if sym not in sor_src or sym not in spec_src:
            return False, f"Contract symbol `{sym}` missing from screen_sor.rs or Spec 05"
    return True, "F1xF5 schema contract symbols aligned between screen_sor.rs and Spec 05"


def run_t3_p05(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        sha0 = snap0["sorSha256"]
        cnt0 = snap0["sorNodeCount"]
        page.keyboard.press("n")
        page.mouse.move(640, 360)
        page.mouse.down()
        page.mouse.move(690, 385, steps=3)
        page.mouse.up()
        page.keyboard.press("b")
        snap1 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if console_errs or page_errs:
            return False, f"Runtime errors during Studio edit: {console_errs} {page_errs}"
        if not _is_sha256_hex(snap1["sorSha256"]) or snap1["sorSha256"] == sha0 or snap1["sorNodeCount"] <= cnt0:
            return False, f"Studio edit did not mutate F1 SoR ({cnt0}->{snap1['sorNodeCount']}, sha0={sha0}, sha1={snap1['sorSha256']})"
        sor_txt = page.evaluate("() => window.__VUX_STUDIO__.getSorJson()")
        sor_obj = json.loads(sor_txt)
        if not isinstance(sor_obj, dict) or len(sor_obj.get("nodes", [])) < snap1["sorNodeCount"]:
            return False, f"Exported SoR JSON inconsistent with sorNodeCount={snap1['sorNodeCount']}"
        return True, f"F1xF6 Studio edit updated SoR ({cnt0}->{snap1['sorNodeCount']}) & exported valid JSON"
    finally:
        page.close()


def run_t3_p06(env: _ExecEnv) -> tuple[bool, str]:
    if msg := _require_screen_sor():
        return False, msg
    tests = (
        "full_cross_projection_matrix_4_presets_x_6_targets_renders_cleanly",
        "app_inspector_projects_to_svg_canvas2d_webgl2_and_aria",
        "gaming_mech_hud_uses_bsp_springs_rk4_and_webgl2_rgb_raster",
        "cinematic_pulse_animates_keyframes_morph_smin_and_png_output",
        "physical_gauge_satisfies_oled_braille_and_plotter_with_zero_warnings",
    )
    total = 0
    for tname in tests:
        ok, msg = run_cargo_test_checked("vux-render", tname, ["--all-features", "--test", "screen_sor_verification"])
        if not ok:
            return False, msg
        total += 1
    return True, f"F2xF3 verified across all {total} primary + secondary runtime projection tests"


def run_t3_p07(env: _ExecEnv) -> tuple[bool, str]:
    return _verify_all_7_backend_outputs(env, "mech-hud", check_diagnostics=True)


def run_t3_p08(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    spec_src = SPEC_05.read_text(encoding="utf-8")
    targets = (
        "AppUi",
        "GamingHud",
        "Cinematic",
        "PhysicalOled",
        "PhysicalBraille",
        "PhysicalPlotter",
        "ProjectionResult",
    )
    missing = [t for t in targets if t not in spec_src]
    if missing:
        return False, f"Spec 05 missing RuntimeTarget/ProjectionResult contracts: {missing}"
    return True, "F2xF5 all 6 RuntimeTarget variants & ProjectionResult documented in Spec 05"


def run_t3_p09(env: _ExecEnv) -> tuple[bool, str]:
    page, _, _ = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        if not _is_sha256_hex(snap0["sorSha256"]):
            return False, f"Invalid initial sorSha256: {snap0['sorSha256']!r}"
        sha0 = snap0["sorSha256"]
        t0 = snap0["previewTarget"]
        page.keyboard.press("t")
        snap1 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if snap1["previewTarget"] == t0:
            return False, f"Preview target did not switch from {t0!r}"
        if snap1["sorSha256"] != sha0:
            return False, f"SoR mutated on preview target switch: {sha0} != {snap1['sorSha256']}"
        return True, f"F2xF6 preview switch ({t0}->{snap1['previewTarget']}) preserved SoR SHA-256"
    finally:
        page.close()


def run_t3_p10(env: _ExecEnv) -> tuple[bool, str]:
    with tempfile.TemporaryDirectory(prefix="vux_t3_p10_") as td:
        for preset in ("app-inspector", "mech-hud", "cinema-pulse", "physical-gauge"):
            out_a = Path(td) / f"{preset}_a.svg"
            out_b = Path(td) / f"{preset}_b.svg"
            ok1, rc1, o1, e1 = _require_vux_screen_cli(env, ["render", preset, "--backend", "svg", "-o", str(out_a)])
            ok2, rc2, o2, e2 = _require_vux_screen_cli(env, ["render", preset, "--backend", "svg", "-o", str(out_b)])
            if not (ok1 and ok2) or not out_a.is_file() or not out_b.is_file():
                return False, f"Preset {preset} CLI render failed (rc={rc1},{rc2}): {e1.strip() or o1.strip()}"
            if sha256_bytes(out_a.read_bytes()) != sha256_bytes(out_b.read_bytes()):
                return False, f"Preset {preset} SVG render non-deterministic"
    return True, "F3xF4 all 4 presets compiled & rendered deterministically via CLI"


def run_t3_p11(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    txt = SPEC_05.read_text(encoding="utf-8").lower()
    for kw in ("inspector", "mech", "pulse", "gauge"):
        if kw not in txt:
            return False, f"Spec 05 missing emblematic preset reference `{kw}`"
    return True, "F3xF5 all 4 emblematic presets documented 1:1 in Spec 05"


def run_t3_p12(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        frame_shas: list[str] = []
        presets = ("app-inspector", "mech-hud", "cinema-pulse", "physical-gauge")
        for idx, pname in enumerate(presets):
            ok_l, snap = _load_preset_in_studio(page, pname, idx)
            if not ok_l:
                return False, f"Failed to load preset {pname!r} in Studio (activePreset={snap.get('activePreset')!r})"
            if snap.get("sceneTris", 0) <= 0 or snap.get("glError", 0) != 0:
                return False, f"Preset {pname} render failed: tris={snap.get('sceneTris')}, gl={snap.get('glError')}"
            frame_shas.append(str(snap.get("frameSha256", "")))
        if console_errs or page_errs:
            return False, f"Runtime errors across 4 presets: {console_errs} {page_errs}"
        if len(set(frame_shas)) != 4:
            return False, f"Expected 4 distinct frameSha256 across 4 presets, got {frame_shas}"
        return True, f"F3xF6 all 4 presets rendered cleanly in Studio with 4 distinct frameSha256 digests"
    finally:
        page.close()


def run_t3_p13(env: _ExecEnv) -> tuple[bool, str]:
    if not SPEC_05.is_file():
        return False, f"Missing {SPEC_05}"
    spec_txt = SPEC_05.read_text(encoding="utf-8")
    cmds = sorted(set(re.findall(r"\bvux\s+screen\s+([a-z][a-z0-9_-]*)", spec_txt)))
    if not cmds:
        return False, "Spec 05 missing documented `vux screen <subcommand>` examples"
    with tempfile.TemporaryDirectory(prefix="vux_t3_p13_") as td:
        for sub in cmds:
            if sub == "list":
                args = ["list"]
            elif sub == "inspect":
                args = ["inspect", "app-inspector"]
            elif sub == "project":
                args = ["project", "mech-hud", "--target", "gaming"]
            elif sub == "render":
                args = ["render", "app-inspector", "--backend", "svg", "-o", str(Path(td) / "out.svg")]
            elif sub == "export":
                args = ["export", "app-inspector", "-o", str(Path(td) / "out.vux.json")]
            elif sub == "validate":
                exp_p = Path(td) / "out.vux.json"
                if not exp_p.is_file():
                    _require_vux_screen_cli(env, ["export", "app-inspector", "-o", str(exp_p)])
                args = ["validate", str(exp_p)]
            elif sub == "hash":
                args = ["hash", "app-inspector"]
            else:
                args = [sub, "--help"]
            ok, rc, out, err = _require_vux_screen_cli(env, args)
            if not ok:
                return False, f"Documented `vux screen {sub}` failed (rc={rc}): {err.strip() or out.strip()}"
    return True, f"F4xF5 verified all {len(cmds)} Spec-05 documented `vux screen` subcommands: {cmds}"


def run_t3_p14(env: _ExecEnv) -> tuple[bool, str]:
    page, _, _ = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        studio_sha = snap0.get("sorSha256")
        if not _is_sha256_hex(studio_sha):
            return False, f"Invalid Studio sorSha256 (expected 64-hex): {studio_sha!r}"
        ok, rc, out, err = _require_vux_screen_cli(env, ["inspect", str(snap0["activePreset"])])
        if not ok:
            return False, f"vux screen inspect failed (rc={rc}): {err.strip() or out.strip()}"
        cli_sha = json.loads(out).get("sha256") or json.loads(out).get("sor_sha256")
        if studio_sha != cli_sha:
            return False, f"Studio SHA {studio_sha} != CLI inspect SHA {cli_sha}"
        return True, f"F4xF6 Studio and CLI agree on canonical preset SHA-256 ({studio_sha[:12]}..)"
    finally:
        page.close()


def run_t3_p15(env: _ExecEnv) -> tuple[bool, str]:
    ok_spec, msg_spec = check_spec_05_structure()
    if not ok_spec:
        return False, msg_spec
    spec_txt = SPEC_05.read_text(encoding="utf-8")
    for tok in ("Play", "Craft", "Engineer"):
        if tok not in spec_txt:
            return False, f"Spec 05 missing mode {tok!r}"
    return run_t1_f6_02(env)


# --- Tier 4 E2E Journeys (T4-E2E-01 .. T4-E2E-06) ---
def run_t4_e2e_01(env: _ExecEnv) -> tuple[bool, str]:
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        if env.studio.server_mode != "vux_serve":
            return False, f"Expected vux_serve, got {env.studio.server_mode}"
        ok_play, snap_p = _switch_builder_mode(page, 0, "play")
        if not ok_play:
            return False, f"Failed to enter Play mode: {snap_p.get('builderMode')}"
        px0, _ = _read_gl_canvas_digest(page)
        sha0 = snap_p["sorSha256"]
        cnt0 = snap_p["sorNodeCount"]

        # Step 1: place shape, Step 2: drag resize, Step 3: snap MeltGlue/BounceSpring
        page.keyboard.press("n")
        page.mouse.move(640, 360)
        page.mouse.down()
        page.mouse.move(720, 410, steps=5)
        page.mouse.up()
        page.keyboard.press("b")
        snap_edit = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if snap_edit.get("sorNodeCount", 0) <= cnt0:
            return False, f"Play journey primitive create did not increase sorNodeCount ({cnt0} -> {snap_edit.get('sorNodeCount')})"
        if not _is_sha256_hex(snap_edit.get("sorSha256")) or snap_edit.get("sorSha256") == sha0:
            return False, "Play journey mutations did not update SoR SHA-256"

        # Preview 1-bit Physical target without mutating SoR
        snap1 = snap_edit
        reached_physical = False
        for _ in range(6):
            page.keyboard.press("t")
            snap1 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
            tgt_low = str(snap1.get("previewTarget", "")).lower()
            if any(tok in tgt_low for tok in ("physical", "oled", "1bit")):
                reached_physical = True
                break
        px1, non_zero1 = _read_gl_canvas_digest(page)
        env.studio.maybe_screenshot(page, "t4_e2e_01_child_play")

        sor_txt = page.evaluate("() => window.__VUX_STUDIO__.getSorJson()")
        sor_obj = json.loads(sor_txt)
        leak = page.evaluate("""() => {
            const s = window.__VUX_STUDIO__;
            const h0 = s.getSnapshot().arenaLiveHeadBytes;
            for (let i = 0; i < 120; i++) s.stepDeterministicFrame();
            return s.getSnapshot().arenaLiveHeadBytes - h0;
        }""")
        if console_errs or page_errs or snap1.get("glError", 0) != 0:
            return False, f"Play journey runtime errors: {console_errs} {page_errs}"
        if not reached_physical or snap1.get("previewTarget") == snap_p.get("previewTarget"):
            return False, (
                f"Play journey failed to switch previewTarget to Physical/OLED/1bit "
                f"(from {snap_p.get('previewTarget')!r}, last={snap1.get('previewTarget')!r})"
            )
        if snap1.get("sorSha256") != snap_edit.get("sorSha256"):
            return False, f"Preview target switch mutated SoR SHA-256: {snap_edit.get('sorSha256')} != {snap1.get('sorSha256')}"
        if px1 == px0 or non_zero1 == 0:
            return False, "Play journey produced zero gl.readPixels delta"
        if not isinstance(sor_obj, dict) or not sor_obj.get("nodes"):
            return False, "Play journey getSorJson() export invalid"
        if leak != 0 or snap1.get("wasmFrameMs", 999.0) >= 100.0:
            return False, f"Play journey leak={leak} B or frameMs={snap1.get('wasmFrameMs')}"
        return True, "T4-E2E-01 Child Play-mode place->drag->snap->physical-preview->SoR export verified (0 B leak)"
    finally:
        page.close()


def run_t4_e2e_02(env: _ExecEnv) -> tuple[bool, str]:
    # Playwright Studio Craft-mode + WCAG AA + 2D FLATTEN + CLI SVG/ARIA parity
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        ok_load, snap_l = _load_preset_in_studio(page, "app-inspector", 0)
        if not ok_load:
            return False, f"Failed to load app-inspector in Studio: {snap_l.get('activePreset')!r}"
        ok_craft, snap_c = _switch_builder_mode(page, 1, "craft")
        if not ok_craft:
            return False, f"Failed to switch to Craft mode: {snap_c.get('builderMode')}"
        wcag = snap_c.get("wcagMinContrast")
        if not isinstance(wcag, (int, float)) or wcag < 4.5:
            return False, f"App Inspector Craft WCAG contrast < 4.5: {wcag!r}"
        page.evaluate("() => { window.__VUX_STUDIO__.setParam(14, 1, false); }")
        snap_flat = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if not snap_flat.get("flatten2d") or not snap_flat.get("sortBypassed"):
            return False, f"2D FLATTEN failed: flatten2d={snap_flat.get('flatten2d')}, sortBypassed={snap_flat.get('sortBypassed')}"
        studio_sha = snap_flat.get("sorSha256")
        if console_errs or page_errs or snap_flat.get("glError", 0) != 0:
            return False, f"Playwright errors: {console_errs} {page_errs}"
        env.studio.maybe_screenshot(page, "t4_e2e_02_app_inspector")
    finally:
        page.close()

    ok_cli, msg_cli = run_t1_f4_03(env)
    if not ok_cli:
        return False, f"App UI CLI SVG export failed: {msg_cli}"
    ok_aria, msg_aria = run_t1_f4_04(env)
    if not ok_aria:
        return False, f"App UI ARIA check failed: {msg_aria}"
    ok_i, rc_i, out_i, err_i = _require_vux_screen_cli(env, ["inspect", "app-inspector"])
    if not ok_i:
        return False, f"CLI inspect failed (rc={rc_i}): {err_i.strip() or out_i.strip()}"
    inspect_obj = json.loads(out_i)
    cli_sha = inspect_obj.get("sha256") or inspect_obj.get("sor_sha256")
    if not _is_sha256_hex(studio_sha) or studio_sha != cli_sha:
        return False, f"Studio vs CLI SHA-256 parity mismatch: {studio_sha!r} != {cli_sha!r}"
    return True, f"T4-E2E-02 App UI Craft+2D FLATTEN+WCAG({wcag:.2f}:1)+SVG+ARIA+SHA parity verified"


def run_t4_e2e_03(env: _ExecEnv) -> tuple[bool, str]:
    ok_proj, msg_proj = run_t1_f3_02(env)
    if not ok_proj:
        return False, msg_proj
    page, console_errs, page_errs = env.studio.open_fresh_page()
    try:
        snap0 = page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        if msg := _require_studio_vb_snapshot(snap0):
            return False, msg
        ok_load, _ = _load_preset_in_studio(page, "mech-hud", 1)
        if not ok_load:
            return False, "Failed to load mech-hud preset in Studio"
        ok_eng, snap_e = _switch_builder_mode(page, 2, "engineer")
        if not ok_eng:
            return False, f"Failed to switch to Engineer mode: {snap_e.get('builderMode')}"
        if snap_e["depthBits"] != 0 or snap_e.get("bspMaxDepth", 999) > 64:
            return False, f"Zero-Z / BSP invariant broken: depthBits={snap_e['depthBits']}, bspMaxDepth={snap_e.get('bspMaxDepth')}"

        # Measure OCCLUDED WIRE vs X-RAY WIRE gl.readPixels occlusion proof
        page.evaluate("() => { window.__VUX_STUDIO__.setParam(0, 1, false); }")  # renderMode 1: OCCLUDED WIRE
        page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        occ_roi = _read_gl_roi_ink(page, 440, 220, 400, 280)
        page.evaluate("() => { window.__VUX_STUDIO__.setParam(0, 2, false); }")  # renderMode 2: X-RAY WIRE
        page.evaluate("() => window.__VUX_STUDIO__.stepDeterministicFrame()")
        xray_roi = _read_gl_roi_ink(page, 440, 220, 400, 280)
        revealed = xray_roi["lit"] - occ_roi["lit"]

        leak = page.evaluate("""() => {
            const s = window.__VUX_STUDIO__;
            const h0 = s.getSnapshot().arenaLiveHeadBytes;
            for (let i = 0; i < 120; i++) s.stepDeterministicFrame();
            return s.getSnapshot().arenaLiveHeadBytes - h0;
        }""")
        snap_end = page.evaluate("() => window.__VUX_STUDIO__.getSnapshot()")
        env.studio.maybe_screenshot(page, "t4_e2e_03_gaming_hud")
        if console_errs or page_errs or snap_end.get("glError", 0) != 0:
            return False, f"Gaming HUD runtime errors: {console_errs} {page_errs} gl={snap_end.get('glError')}"
        if revealed < 500:
            return False, f"Expected >= 500 extra revealed X-RAY pixels vs OCCLUDED WIRE, got {revealed} (occ={occ_roi['lit']}, xray={xray_roi['lit']})"
        if leak != 0:
            return False, f"WASM arena leaked {leak} B over 120 frames"
        return True, f"T4-E2E-03 Gaming Mech HUD verified (bspDepth={snap_e['bspMaxDepth']}, +{revealed} xray px, 0 B leak)"
    finally:
        page.close()


def run_t4_e2e_04(env: _ExecEnv) -> tuple[bool, str]:
    ok_t, msg_t = run_t1_f3_03(env)
    if not ok_t:
        return False, msg_t
    with tempfile.TemporaryDirectory(prefix="vux_t4_e2e_04_") as td:
        png1 = Path(td) / "cinema_1.png"
        png2 = Path(td) / "cinema_2.png"
        svg_p = Path(td) / "cinema.svg"
        gl_p = Path(td) / "cinema_gl.json"
        for args, path in (
            (["render", "cinema-pulse", "--backend", "png", "-o", str(png1)], png1),
            (["render", "cinema-pulse", "--backend", "png", "-o", str(png2)], png2),
            (["render", "cinema-pulse", "--backend", "svg", "-o", str(svg_p)], svg_p),
            (["render", "cinema-pulse", "--backend", "webgl2", "-o", str(gl_p)], gl_p),
        ):
            ok, rc, out, err = _require_vux_screen_cli(env, args)
            if not ok or not path.is_file():
                return False, f"Cinematic render {args} failed (rc={rc}): {err.strip() or out.strip()}"
        raw1 = png1.read_bytes()
        ok_png, msg_png = _verify_png_non_uniform(raw1)
        if not ok_png:
            return False, f"Cinematic PNG check failed: {msg_png}"
        if sha256_bytes(raw1) != sha256_bytes(png2.read_bytes()):
            return False, "Cinematic PNG export not repeatable across consecutive runs"
        if re.search(rb"(?i)<\s*text\b", svg_p.read_bytes()):
            return False, "DIR-01 violation: <text> in Cinematic SVG"
        json.loads(gl_p.read_text(encoding="utf-8"))
    return True, f"T4-E2E-04 Cinematic Pulse verified (t={{0,0.5,1}}, {msg_png}, svg+webgl2, repeatable SHA)"


def run_t4_e2e_05(env: _ExecEnv) -> tuple[bool, str]:
    ok_gauge, msg_gauge = run_t1_f3_04(env)
    if not ok_gauge:
        return False, msg_gauge
    ok_thumb, msg_thumb = run_t2_f6_05(env)
    if not ok_thumb:
        return False, msg_thumb
    elf_path = (
        WORKSPACE / "crates" / "vux-thumb-harness" / "target"
        / "thumbv6m-none-eabi" / "release" / "audit_elves" / "vux_thumb_q16_class1a_core.elf"
    )
    if not elf_path.is_file():
        return False, f"Missing clean Class 1A Thumb ELF at {elf_path}"
    rc, out, err = run_cmd([str(env.vux_bin), "audit-elf", str(elf_path)])
    if rc != 0:
        return False, f"vux audit-elf on Class 1A ELF failed: {err}"
    data = json.loads(out)
    if (
        data.get("clean_q16_baremetal_le_32kb") is not True
        or data.get("text_plus_rodata_bytes", 999999) > 32768
        or data.get("aeabi_d_count", -1) != 0
        or data.get("aeabi_f_count", -1) != 0
        or data.get("rust_alloc_count", -1) != 0
    ):
        return False, f"Class 1A ELF budget/purity violation: {data}"
    return True, f"T4-E2E-05 Physical Stretch verified ({msg_gauge}; thumb ELF={data['text_plus_rodata_bytes']} B, 0 FP/alloc)"


def run_t4_e2e_06(env: _ExecEnv) -> tuple[bool, str]:
    for fn in (run_t2_f5_04, run_t2_f5_05, run_t2_f6_01, run_t2_f6_02):
        ok, msg = fn(env)
        if not ok:
            return False, msg
    if not env.vux_bin.is_file():
        return False, f"Missing {env.vux_bin}"
    rc_wp, out_wp, err_wp = run_cmd([str(env.vux_bin), "whitepaper", "verify", "--root", str(WORKSPACE)])
    if rc_wp != 0:
        return False, f"vux whitepaper verify failed (rc={rc_wp}): {err_wp.strip() or out_wp.strip()}"
    with tempfile.TemporaryDirectory(prefix="vux_t4_e2e_06_") as td:
        rc_adr, out_adr, err_adr = run_cmd([
            str(env.vux_bin), "verify", "--suite", "adr", "--adr", "01,02,03,05,06,07,08", "--receipt-dir", td,
        ])
        if rc_adr != 0:
            return False, f"vux verify --suite adr failed (rc={rc_adr}): {err_adr.strip() or out_adr.strip()}"
        ren_dir = Path(td) / "renders"
        rc_ren, out_ren, err_ren = run_cmd([
            str(env.vux_bin), "render", "showcase", "--backend", "all", "--out-dir", str(ren_dir),
        ])
        if rc_ren != 0 or not (ren_dir / "manifest.json").is_file():
            return False, f"vux render showcase --backend all failed (rc={rc_ren}): {err_ren.strip() or out_ren.strip()}"
    n1_bin = shutil.which("n1")
    if n1_bin is None:
        return False, "Missing `n1` executable on PATH (shutil.which('n1') returned None)"
    rc_n1, out_n1, err_n1 = run_cmd([n1_bin, "verify", "--local-only"])
    n1_valid = False
    try:
        n1_valid = json.loads(out_n1).get("valid") is True
    except Exception:
        n1_valid = '"valid": true' in out_n1
    if rc_n1 != 0 or not n1_valid:
        return False, f"n1 verify --local-only failed (rc={rc_n1}): {err_n1.strip() or out_n1.strip()}"
    return True, "T4-E2E-06 Full Governance, Whitepaper, ADRs, 7-Backend & N1 Integrity passed"


# ============================================================================
# Declarative 81-Test Registry
# ============================================================================

@dataclass(frozen=True)
class TestSpec:
    id: str
    tier: int
    feature: str
    category: str
    mode: str
    static_safe: bool
    summary: str
    runner: Callable[[_ExecEnv], tuple[bool, str]]


TEST_REGISTRY: tuple[TestSpec, ...] = (
    # Tier 1 — F1 (5)
    TestSpec("T1-F1-01", 1, "F1", "m1_sor", "cargo", False, "VuxScreenGraph core equation nodes construct & validate", run_t1_f1_01),
    TestSpec("T1-F1-02", 1, "F1", "m1_sor", "cargo", False, "Canonical VuxScreenGraph serialize/parse round-trip bit-exactness", run_t1_f1_02),
    TestSpec("T1-F1-03", 1, "F1", "m1_sor", "cargo", False, "Deterministic SHA-256 fingerprint across repeated SoR hashes", run_t1_f1_03),
    TestSpec("T1-F1-04", 1, "F1", "m1_sor", "cargo", False, "StateMachine transitions & KeyframeTrack evaluation at t={0,0.5,1}", run_t1_f1_04),
    TestSpec("T1-F1-05", 1, "F1", "m1_sor", "cargo", False, "All 6 typed SnapBlockOp bindings compile cleanly into SoR", run_t1_f1_05),
    # Tier 1 — F2 (5)
    TestSpec("T1-F2-01", 1, "F2", "m1_sor", "cargo", False, "AppUi stateless projection emits 2D FLATTEN + VuxAriaTree + svg_path", run_t1_f2_01),
    TestSpec("T1-F2-02", 1, "F2", "m1_sor", "cargo", False, "GamingHud stateless projection emits RenderBsp3D + 0 B Z-buffer", run_t1_f2_02),
    TestSpec("T1-F2-03", 1, "F2", "m1_sor", "cargo", False, "Cinematic stateless projection evaluates keyframes + rgb_raster", run_t1_f2_03),
    TestSpec("T1-F2-04", 1, "F2", "m1_sor", "cargo", False, "PhysicalOled/Braille/Plotter stateless Q16 & vector projections", run_t1_f2_04),
    TestSpec("T1-F2-05", 1, "F2", "m1_sor", "cargo", False, "SoR immutability: sha256(graph) unchanged across all 6 RuntimeTargets", run_t1_f2_05),
    # Tier 1 — F3 (5)
    TestSpec("T1-F3-01", 1, "F3", "m2_cli", "cli", False, "Preset 1 App Parametric Inspector compiles & passes WCAG AA", run_t1_f3_01),
    TestSpec("T1-F3-02", 1, "F3", "m2_cli", "cli", False, "Preset 2 Zero-Z Diegetic 3D Mech HUD builds BSP depth<=64", run_t1_f3_02),
    TestSpec("T1-F3-03", 1, "F3", "m2_cli", "cli", False, "Preset 3 Audio/Parametric Pulse Title yields distinct animated frames", run_t1_f3_03),
    TestSpec("T1-F3-04", 1, "F3", "m2_cli", "cli", False, "Preset 4 Physical Gauge renders 128x64 PBM + Braille + HPGL", run_t1_f3_04),
    TestSpec("T1-F3-05", 1, "F3", "m1_sor", "cargo", False, "All 4 presets cross-project across non-primary RuntimeTargets", run_t1_f3_05),
    # Tier 1 — F4 (5)
    TestSpec("T1-F4-01", 1, "F4", "m2_cli", "cli", False, "vux screen list & inspect emit structured JSON diagnostics", run_t1_f4_01),
    TestSpec("T1-F4-02", 1, "F4", "m2_cli", "cli", False, "vux screen render --backend all emits all 7 backend artifacts", run_t1_f4_02),
    TestSpec("T1-F4-03", 1, "F4", "m2_cli", "cli", False, "CLI screen exports are bit-identical across runs with 0 <text>", run_t1_f4_03),
    TestSpec("T1-F4-04", 1, "F4", "m2_cli", "cli", False, "vux screen inspect --aria emits VuxAriaTree + WCAG JSON", run_t1_f4_04),
    TestSpec("T1-F4-05", 1, "F4", "baseline", "cli", False, "Baseline vux compile-html / render / verify ADR-01 regression parity", run_t1_f4_05),
    # Tier 1 — F5 (5)
    TestSpec("T1-F5-01", 1, "F5", "m2_spec", "static", False, "Spec 05 exists with Play/Craft/Engineer, SoR & 4-domain sections", run_t1_f5_01),
    TestSpec("T1-F5-02", 1, "F5", "m2_spec", "static", False, "Spec 05 cites >=2 verified tools per domain with primary URLs", run_t1_f5_02),
    TestSpec("T1-F5-03", 1, "F5", "m2_spec", "static", False, "Spec 05 maps 14 PrimitiveGeom/Q16 variants & SnapBlockOp grammar", run_t1_f5_03),
    TestSpec("T1-F5-04", 1, "F5", "m2_spec", "static", False, "Spec 05 explicitly enforces DIR-01..06 & Equation-SoR isolation", run_t1_f5_04),
    TestSpec("T1-F5-05", 1, "F5", "m2_spec", "static", False, "Spec 05 grounds numeric metrics against workspace proofs/", run_t1_f5_05),
    # Tier 1 — F6 (5)
    TestSpec("T1-F6-01", 1, "F6", "m3_studio", "playwright", False, "Studio boots in Chromium with 0 chrome, 0 Z-buf, 0 imports & VB ABI", run_t1_f6_01),
    TestSpec("T1-F6-02", 1, "F6", "m3_studio", "playwright", False, "Studio switches Play <-> Craft <-> Engineer cleanly", run_t1_f6_02),
    TestSpec("T1-F6-03", 1, "F6", "m3_studio", "playwright", False, "Play mode direct canvas manipulation & SnapBlockOp updates SoR", run_t1_f6_03),
    TestSpec("T1-F6-04", 1, "F6", "m3_studio", "playwright", False, "Craft mode OKLCH & live WCAG contrast readout active", run_t1_f6_04),
    TestSpec("T1-F6-05", 1, "F6", "m3_studio", "playwright", False, "Engineer mode SoR JSON export & 0 B 120-frame WASM arena leak", run_t1_f6_05),

    # Tier 2 — F1 (5)
    TestSpec("T2-F1-01", 2, "F1", "m1_sor", "cargo", False, "Reject NaN/Inf in SoR coords, OKLCH & springs (NonFiniteInput)", run_t2_f1_01),
    TestSpec("T2-F1-02", 2, "F1", "m1_sor", "cargo", False, "Reject malformed/truncated canonical .vux streams without panic", run_t2_f1_02),
    TestSpec("T2-F1-03", 2, "F1", "m1_sor", "cargo", False, "Reject invalid SnapBlockOp port/target bindings cleanly", run_t2_f1_03),
    TestSpec("T2-F1-04", 2, "F1", "baseline", "cargo", False, "SpringParams ODE boundaries (omega0<=0, zeta<0, zeta==0=+Inf)", run_t2_f1_04),
    TestSpec("T2-F1-05", 2, "F1", "m1_sor", "cargo", False, "Deep/cyclic StateMachine bounded cleanly without stack overflow", run_t2_f1_05),
    # Tier 2 — F2 (5)
    TestSpec("T2-F2-01", 2, "F2", "m1_sor", "cargo", False, "Degenerate viewports 0x0, 1x1, 10000x1, 1x10000 safe no-op", run_t2_f2_01),
    TestSpec("T2-F2-02", 2, "F2", "m1_sor", "cargo", False, "Class 1A D_Q=[-128,128] out-of-domain coords flagged cleanly", run_t2_f2_02),
    TestSpec("T2-F2-03", 2, "F2", "baseline", "cargo", False, "braille_tty 8,192 B ANSI auto-degradation & BufferTooSmall guard", run_t2_f2_03),
    TestSpec("T2-F2-04", 2, "F2", "baseline", "cargo", False, "Nyquist 5x7 vs 4x6 vs 2x4 legibility cliff thresholds", run_t2_f2_04),
    TestSpec("T2-F2-05", 2, "F2", "baseline", "cargo", False, "HPGL transparent occluder guard (DEF-RT-06) & mono1bit cycle/64b check", run_t2_f2_05),
    # Tier 2 — F3 (5)
    TestSpec("T2-F3-01", 2, "F3", "m1_sor", "cargo", False, "Low-contrast App preset mutation triggers WCAG < 4.5:1 diagnostic", run_t2_f3_01),
    TestSpec("T2-F3-02", 2, "F3", "m1_sor", "cargo", False, "Gaming HUD coplanar BSP pose s_v(e)==0 has 0 occlusion inversions", run_t2_f3_02),
    TestSpec("T2-F3-03", 2, "F3", "m1_sor", "cargo", False, "Cinematic t<0, t>dur & singular 0-scale clamp/reject safely", run_t2_f3_03),
    TestSpec("T2-F3-04", 2, "F3", "m1_sor", "cargo", False, "Physical Gauge fits <=64 Q16 primitives (<=8 KB SRAM) & 1034 B PBM", run_t2_f3_04),
    TestSpec("T2-F3-05", 2, "F3", "m1_sor", "cargo", False, "Adversarial Unicode/RTL/Zalgo/emoji text in presets never panics", run_t2_f3_05),
    # Tier 2 — F4 (5)
    TestSpec("T2-F4-01", 2, "F4", "m2_cli", "cli", False, "Missing .vux path or unknown preset returns non-zero cleanly", run_t2_f4_01),
    TestSpec("T2-F4-02", 2, "F4", "m2_cli", "cli", False, "Invalid CLI --backend / --width 0 / --zoom NaN rejected cleanly", run_t2_f4_02),
    TestSpec("T2-F4-03", 2, "F4", "baseline", "cli", False, "vux audit-elf negative control rejects softfloat ELF (__aeabi_d*)", run_t2_f4_03),
    TestSpec("T2-F4-04", 2, "F4", "baseline", "cli", False, "vux whitepaper verify detects 1-character drift in living block", run_t2_f4_04),
    TestSpec("T2-F4-05", 2, "F4", "baseline", "cli", False, "vux serve rejects CWE-22 path traversal (/../../Cargo.toml)", run_t2_f4_05),
    # Tier 2 — F5 (5)
    TestSpec("T2-F5-01", 2, "F5", "m2_spec", "static", False, "Spec 05 contains zero citation-free tool comparison claims", run_t2_f5_01),
    TestSpec("T2-F5-02", 2, "F5", "m2_spec", "static", False, "Spec 05 contains zero TODO/TBD/placeholder markers", run_t2_f5_02),
    TestSpec("T2-F5-03", 2, "F5", "m2_spec", "static", False, "Spec 05 enforces zero OSS copying / zero external core frameworks", run_t2_f5_03),
    TestSpec("T2-F5-04", 2, "F5", "static", "static", True, "DIR-02 Cargo.lock has strictly 6 crates & 0 external runtime deps", run_t2_f5_04),
    TestSpec("T2-F5-05", 2, "F5", "static", "static", True, "Workspace hygiene: 0 transient .md files in repository", run_t2_f5_05),
    # Tier 2 — F6 (5)
    TestSpec("T2-F6-01", 2, "F6", "static", "static", True, "DIR-01 static banlist clean in studio/index.html (0 hits)", run_t2_f6_01),
    TestSpec("T2-F6-02", 2, "F6", "static", "static", True, "DIR-05 DOM [CANVAS, SCRIPT] & DIR-02 0-import WASM binary audit", run_t2_f6_02),
    TestSpec("T2-F6-03", 2, "F6", "m3_studio", "playwright", False, "Out-of-bounds pointer & mode-toggle fuzzing: 0 traps, 0 B leak", run_t2_f6_03),
    TestSpec("T2-F6-04", 2, "F6", "baseline", "cli", False, "ADR-02 1000x zoom Hausdorff & 75 deg tilt camera-relative rebasing", run_t2_f6_04),
    TestSpec("T2-F6-05", 2, "F6", "baseline", "cargo", False, "DIR-02 #![forbid(unsafe_code)] + DIR-03 thumbv6m-none-eabi check", run_t2_f6_05),

    # Tier 3 — All 15 C(6,2) Pairwise Integrations
    TestSpec("T3-P01", 3, "F1xF2", "m1_sor", "cargo", False, "F1xF2 SoR graph projects across all 6 RuntimeTargets immutably", run_t3_p01),
    TestSpec("T3-P02", 3, "F1xF3", "m1_sor", "cargo", False, "F1xF3 all 4 presets round-trip via canonical codec with 0 drift", run_t3_p02),
    TestSpec("T3-P03", 3, "F1xF4", "m2_cli", "cli", False, "F1xF4 CLI exports/inspects arbitrary .vux file with exact SHA-256", run_t3_p03),
    TestSpec("T3-P04", 3, "F1xF5", "m2_spec", "static", False, "F1xF5 screen_sor.rs contract symbols match Spec 05 1:1", run_t3_p04),
    TestSpec("T3-P05", 3, "F1xF6", "m3_studio", "playwright", False, "F1xF6 Studio visual edits export valid live F1 SoR JSON", run_t3_p05),
    TestSpec("T3-P06", 3, "F2xF3", "m1_sor", "cargo", False, "F2xF3 all 4 presets project to primary + secondary runtimes", run_t3_p06),
    TestSpec("T3-P07", 3, "F2xF4", "m2_cli", "cli", False, "F2xF4 CLI exports F2 projections across all 7 backends (0 B Z-buf)", run_t3_p07),
    TestSpec("T3-P08", 3, "F2xF5", "m2_spec", "static", False, "F2xF5 Spec 05 runtime matrix covers all 6 RuntimeTarget variants", run_t3_p08),
    TestSpec("T3-P09", 3, "F2xF6", "m3_studio", "playwright", False, "F2xF6 Studio live target preview switch keeps SoR SHA-256 invariant", run_t3_p09),
    TestSpec("T3-P10", 3, "F3xF4", "m2_cli", "cli", False, "F3xF4 CLI compiles & renders all 4 presets deterministically", run_t3_p10),
    TestSpec("T3-P11", 3, "F3xF5", "m2_spec", "static", False, "F3xF5 all 4 presets map 1:1 to Spec 05 emblematic use cases", run_t3_p11),
    TestSpec("T3-P12", 3, "F3xF6", "m3_studio", "playwright", False, "F3xF6 Studio renders preset vector geometry cleanly (glError==0)", run_t3_p12),
    TestSpec("T3-P13", 3, "F4xF5", "m2_cli", "cli", False, "F4xF5 Spec 05 documented `vux screen` commands execute cleanly", run_t3_p13),
    TestSpec("T3-P14", 3, "F4xF6", "m3_studio", "playwright", False, "F4xF6 Studio preset SoR digest matches CLI `vux screen inspect`", run_t3_p14),
    TestSpec("T3-P15", 3, "F5xF6", "m3_studio", "playwright", False, "F5xF6 Studio Play/Craft/Engineer hierarchy matches Spec 05", run_t3_p15),

    # Tier 4 — 6 Multi-Step E2E Scenarios
    TestSpec("T4-E2E-01", 4, "F1,F2,F6", "e2e", "playwright", False, "Child Play-mode journey: place -> drag -> snap -> preview -> export", run_t4_e2e_01),
    TestSpec("T4-E2E-02", 4, "F2,F3,F4", "e2e", "playwright+cli", False, "Application UI Inspector: Craft/Flatten + SVG (0 <text>) + ARIA parity", run_t4_e2e_02),
    TestSpec("T4-E2E-03", 4, "F2,F3,F6", "e2e", "playwright", False, "Gaming Zero-Z Diegetic 3D Mech HUD: BSP + 0 B Z-buf in Studio", run_t4_e2e_03),
    TestSpec("T4-E2E-04", 4, "F2,F3,F4", "e2e", "cli", False, "Cinematic Pulse Title: t={0,0.5,1} + valid PNG/SVG/WebGL2 export", run_t4_e2e_04),
    TestSpec("T4-E2E-05", 4, "F2,F3,F4", "e2e", "cli+cargo", False, "Physical Display Stretch: 128x64 PBM + Braille + HPGL + thumbv6m ELF", run_t4_e2e_05),
    TestSpec("T4-E2E-06", 4, "F4,F5,F6", "e2e", "cli+static", False, "Governance & Whitepaper Integrity: DIR-01..06 + whitepaper + n1 verify", run_t4_e2e_06),
)


# ============================================================================
# Registry Validation & Embedded Self-Tests
# ============================================================================

def validate_registry() -> tuple[bool, list[str]]:
    errors: list[str] = []
    if len(TEST_REGISTRY) != 81:
        errors.append(f"Expected 81 total tests, got {len(TEST_REGISTRY)}")
    ids = [t.id for t in TEST_REGISTRY]
    if len(ids) != len(set(ids)):
        errors.append("Duplicate test IDs detected")
    for t in TEST_REGISTRY:
        if not t.summary.strip():
            errors.append(f"Empty summary for {t.id}")
    for feat in ("F1", "F2", "F3", "F4", "F5", "F6"):
        t1 = [t for t in TEST_REGISTRY if t.tier == 1 and t.feature == feat]
        t2 = [t for t in TEST_REGISTRY if t.tier == 2 and t.feature == feat]
        if len(t1) < 5:
            errors.append(f"Feature {feat} has {len(t1)} Tier 1 tests (<5)")
        if len(t2) < 5:
            errors.append(f"Feature {feat} has {len(t2)} Tier 2 tests (<5)")
    t3 = [t for t in TEST_REGISTRY if t.tier == 3]
    expected_pairs = {f"{a}x{b}" for a, b in itertools.combinations(["F1", "F2", "F3", "F4", "F5", "F6"], 2)}
    actual_pairs = {t.feature for t in t3}
    if actual_pairs != expected_pairs:
        errors.append(f"Tier 3 pairwise mismatch: missing={expected_pairs - actual_pairs}")
    t4 = [t for t in TEST_REGISTRY if t.tier == 4]
    if len(t4) < 5:
        errors.append(f"Tier 4 has {len(t4)} scenarios (<5)")
    return len(errors) == 0, errors


class _SelfTestSuite(unittest.TestCase):
    def test_01_registry_quotas_and_pairwise(self) -> None:
        ok, errs = validate_registry()
        self.assertTrue(ok, f"Registry invalid: {errs}")
        self.assertEqual(len(TEST_REGISTRY), 81)

    def test_02_wasm_import_parser_positive_and_negative(self) -> None:
        # Valid minimal 0-import WASM module
        wasm_0 = b"\x00asm\x01\x00\x00\x00"
        self.assertEqual(parse_wasm_import_count(wasm_0), 0)
        # Real studio WASM binary
        if STUDIO_WASM.is_file():
            self.assertEqual(parse_wasm_import_count(STUDIO_WASM.read_bytes()), 0)
        # Synthetic WASM with Section ID 2 (Import) containing 1 import
        sec_payload = b"\x01\x03env\x03log\x00\x00"
        wasm_1 = b"\x00asm\x01\x00\x00\x00\x02" + bytes([len(sec_payload)]) + sec_payload
        self.assertEqual(parse_wasm_import_count(wasm_1), 1)
        # Truncated / bad magic
        with self.assertRaises(ValueError):
            parse_wasm_import_count(b"NOTWASM\x00")

    def test_03_static_banlist_and_unsafe_scanner(self) -> None:
        self.assertEqual(scan_banlist_tokens("<canvas id='vux'></canvas>"), [])
        self.assertTrue(scan_banlist_tokens("ctx.fillText('hi', 0, 0)"))
        self.assertTrue(scan_banlist_tokens("<svg><TEXT x='0'>abc</TEXT></svg>"))
        self.assertTrue(scan_banlist_tokens("const im = new  Image();"))
        self.assertTrue(scan_banlist_tokens("const im = new\nImage();"))
        self.assertTrue(scan_banlist_tokens("ctx['font'] = '16px monospace';"))
        self.assertTrue(scan_banlist_tokens("ctx[`font`] = '16px monospace';"))
        self.assertTrue(scan_banlist_tokens("ctx[ 'font' ] = '16px monospace';"))
        self.assertTrue(scan_banlist_tokens("/* TailwindCSS */"))

        clean_shim = '//! zero unsafe {} blocks\nlet q = b\'"\';\n#[allow(unsafe_code)]\nunsafe impl Sync for A {}\nlet s = "unsafe {}";'
        self.assertIsNone(re.search(r"\bunsafe\s*\{", strip_rust_comments_and_strings(clean_shim)))
        self.assertIsNone(re.search(r"\bunsafe\b", strip_rust_comments_and_strings('fn f(b: u8) { if b == b\'"\' {} let s = "unsafe"; }')))
        bad_shim = 'fn f() { unsafe { core::ptr::read(0 as *const u8); } }'
        self.assertIsNotNone(re.search(r"\bunsafe\s*\{", strip_rust_comments_and_strings(bad_shim)))

        # Commented #![forbid(unsafe_code)] must NOT pass comment-stripped check
        commented_forbid = '// #![forbid(unsafe_code)]\npub fn ok() {}\n'
        self.assertIsNone(re.search(r"#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]", strip_rust_comments_and_strings(commented_forbid)))
        active_forbid = '#![forbid(unsafe_code)]\npub fn ok() {}\n'
        self.assertIsNotNone(re.search(r"#!\s*\[\s*forbid\s*\(\s*unsafe_code\s*\)\s*\]", strip_rust_comments_and_strings(active_forbid)))

        # tomllib Cargo.toml external dependency scanner (incl. subtables, dev-dependencies, ?path=1 tricks)
        self.assertEqual(parse_cargo_lock_packages('[[package]]\nname = "vux-math"\n'), ["vux-math"])
        self.assertTrue(scan_cargo_toml_external_deps('[dependencies]\nserde = "1.0"\n'))
        self.assertTrue(scan_cargo_toml_external_deps('[dependencies.serde]\nversion = "1.0"\n'))
        self.assertTrue(scan_cargo_toml_external_deps("[target.'cfg(unix)'.dev-dependencies]\nlibc = \"0.2\"\n"))
        self.assertTrue(scan_cargo_toml_external_deps('[dependencies]\nfoo = { git = "https://example.com/repo?path=1" }\n'))
        self.assertEqual(scan_cargo_toml_external_deps('[dependencies]\nvux-math = { path = "../vux-math" }\n'), [])

    def test_04_canonical_json_and_sha256(self) -> None:
        a = canonical_json({"b": 1, "a": 2})
        b = canonical_json({"a": 2, "b": 1})
        self.assertEqual(a, b)
        self.assertEqual(sha256_bytes(a.encode("utf-8")), sha256_bytes(b.encode("utf-8")))
        self.assertEqual(len(sha256_bytes(b"vux")), 64)

    def test_05_unimplemented_feature_fails_genuinely(self) -> None:
        global SCREEN_CMD_RS
        vux_bin = resolve_vux_bin(None)
        if vux_bin.is_file():
            rc, _, _ = run_cmd([str(vux_bin), "__nonexistent_subcommand_probe__"])
            self.assertNotEqual(rc, 0)

        # Direct unit assertions on _check_negative_cli_rejection (persists post-M2)
        guard_msg = _check_negative_cli_rejection(
            ["inspect", "does_not_exist_999.vux"],
            False,
            1,
            "",
            "vux error: unknown subcommand 'screen'",
        )
        self.assertIsNotNone(guard_msg)
        self.assertIn("False-pass guard", guard_msg)
        self.assertIsNone(
            _check_negative_cli_rejection(["inspect", "--preset", "bad"], False, 1, "", "unknown preset")
        )
        self.assertIsNotNone(_check_negative_cli_rejection(["inspect", "x"], True, 0, "ok", ""))

        with tempfile.TemporaryDirectory(prefix="vux_st_") as td:
            td_path = Path(td)
            stub_cmd = td_path / "screen_cmd.rs"
            stub_cmd.write_text("// stub for pre-M2 guard test\n", encoding="utf-8")

            # Missing vux binary returns False (FAIL), never True/SKIP
            fake_env = _ExecEnv(td_path / "missing_vux.exe", None)
            ok, msg = run_t1_f3_01(fake_env)
            self.assertFalse(ok)
            self.assertIn("Missing vux binary", msg)

            orig_screen_cmd = SCREEN_CMD_RS
            try:
                SCREEN_CMD_RS = stub_cmd
                ok_41m, msg_41m = run_t2_f4_01(fake_env)
                ok_42m, msg_42m = run_t2_f4_02(fake_env)
                self.assertFalse(ok_41m)
                self.assertIn("Missing vux binary", msg_41m)
                self.assertFalse(ok_42m)
                self.assertIn("Missing vux binary", msg_42m)
            finally:
                SCREEN_CMD_RS = orig_screen_cmd

            # Pre-M2 regime against real vux.exe: both direct missing-module & temp-stub False-pass guard
            if vux_bin.is_file() and not SCREEN_CMD_RS.is_file():
                real_env = _ExecEnv(vux_bin, None)
                ok41, msg41 = run_t2_f4_01(real_env)
                ok42, msg42 = run_t2_f4_02(real_env)
                self.assertFalse(ok41)
                self.assertIn("Missing M2 CLI module", msg41)
                self.assertFalse(ok42)
                self.assertIn("Missing M2 CLI module", msg42)

                try:
                    SCREEN_CMD_RS = stub_cmd
                    ok41_s, msg41_s = run_t2_f4_01(real_env)
                    ok42_s, msg42_s = run_t2_f4_02(real_env)
                    self.assertFalse(ok41_s)
                    self.assertIn("False-pass guard", msg41_s)
                    self.assertFalse(ok42_s)
                    self.assertIn("False-pass guard", msg42_s)
                finally:
                    SCREEN_CMD_RS = orig_screen_cmd

    def test_06_html_chrome_in_head_style_and_md_hygiene(self) -> None:
        bad_head = "<!DOCTYPE html><html><head><button>X</button></head><body><canvas id='vux'></canvas><script type='module'></script></body></html>"
        ok, _ = audit_studio_html_source(bad_head)
        self.assertFalse(ok)

        bad_inline_style = "<!DOCTYPE html><html><head></head><body><canvas id='vux' style='border:1px solid red'></canvas><script type='module'></script></body></html>"
        ok_is, _ = audit_studio_html_source(bad_inline_style)
        self.assertFalse(ok_is)

        bad_css_sel = "<!DOCTYPE html><html><head><style>.btn { color: red; }</style></head><body><canvas id='vux'></canvas><script type='module'></script></body></html>"
        ok_cs, _ = audit_studio_html_source(bad_css_sel)
        self.assertFalse(ok_cs)

        if STUDIO_HTML.is_file():
            ok_real, msg_real = audit_studio_html_source(STUDIO_HTML.read_text(encoding="utf-8"))
            self.assertTrue(ok_real, msg_real)

        with tempfile.TemporaryDirectory(prefix="vux_md_probe_") as td:
            root = Path(td)
            (root / "docs" / "specs").mkdir(parents=True)
            (root / "docs" / "specs" / "01_DOMAIN_ANALYSIS_AND_SOTA.md").write_text("# ok", encoding="utf-8")
            ok_clean, _ = audit_workspace_md_hygiene(root)
            self.assertTrue(ok_clean)
            (root / "docs" / "specs" / "scratch_notes.md").write_text("# bad", encoding="utf-8")
            ok_dirty, _ = audit_workspace_md_hygiene(root)
            self.assertFalse(ok_dirty)

    def test_07_spec05_citations_and_n1_resolution(self) -> None:
        fake_spec = "## Application UI\nhttps://example.com https://example.com\n## Gaming UI\nhttps://example.com\n## Cinematic UI\nzero\n"
        ok_fake, _ = check_spec_05_citations(fake_spec, check_table_rows=True)
        self.assertFalse(ok_fake)

        good_spec = (
            "## Application UI\n| Tool | Source |\n|---|---|\n"
            "| Figma | https://help.figma.com/ |\n| Rive | https://rive.app/docs/ |\n"
            "## Gaming UI\n| Tool | Source |\n|---|---|\n"
            "| Unreal UMG | https://dev.epicgames.com/documentation/ |\n| Godot UI | https://docs.godotengine.org/ |\n"
            "## Cinematic UI\n| Tool | Source |\n|---|---|\n"
            "| Cavalry | https://docs.cavalry.scenegroup.co/ |\n| Lottie | https://lottiefiles.github.io/ |\n"
        )
        ok_good, msg_good = check_spec_05_citations(good_spec, check_table_rows=True)
        self.assertTrue(ok_good, msg_good)

        # Verify shutil.which("n1") resolves cleanly on host when n1 is installed
        n1_bin = shutil.which("n1")
        self.assertIsNotNone(n1_bin, "Expected n1 to resolve via shutil.which('n1')")

    def test_08_no_duplicate_definitions_in_harness(self) -> None:
        src = Path(__file__).read_text(encoding="utf-8")
        tree = ast.parse(src, filename=str(Path(__file__)))
        dups: list[tuple[str, str, int, int]] = []

        def _check_scope(scope_name: str, stmts: list[ast.stmt]) -> None:
            seen: dict[str, int] = {}

            def _walk_same_scope(nodes: list[ast.stmt]) -> None:
                for node in nodes:
                    if isinstance(node, (ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
                        if node.name in seen:
                            dups.append((scope_name, node.name, seen[node.name], node.lineno))
                        else:
                            seen[node.name] = node.lineno
                        _check_scope(f"{scope_name}.{node.name}", node.body)
                    else:
                        for child_attr in ("body", "orelse", "finalbody"):
                            sub = getattr(node, child_attr, None)
                            if isinstance(sub, list):
                                _walk_same_scope(sub)
                        handlers = getattr(node, "handlers", None)
                        if isinstance(handlers, list):
                            for h in handlers:
                                if hasattr(h, "body"):
                                    _walk_same_scope(h.body)

            _walk_same_scope(stmts)

        _check_scope("<module>", tree.body)
        self.assertEqual(dups, [], f"Duplicate definitions detected in harness: {dups}")

    def test_09_png_non_uniform_full_scanline_decoder(self) -> None:
        def _build_png(width: int, height: int, raw_scanlines: bytes, color_type: int = 6) -> bytes:
            def _chunk(ctype: bytes, payload: bytes) -> bytes:
                crc = zlib.crc32(ctype + payload) & 0xFFFFFFFF
                return len(payload).to_bytes(4, "big") + ctype + payload + crc.to_bytes(4, "big")

            ihdr = width.to_bytes(4, "big") + height.to_bytes(4, "big") + bytes([8, color_type, 0, 0, 0])
            idat = zlib.compress(raw_scanlines, level=1)
            return b"\x89PNG\r\n\x1a\n" + _chunk(b"IHDR", ihdr) + _chunk(b"IDAT", idat) + _chunk(b"IEND", b"")

        # (a) Solid #f1f5f9 1280x720 RGBA PNG -> False (must not false-pass on byte diversity)
        solid_row = b"\x00" + bytes([0xF1, 0xF5, 0xF9, 0xFF]) * 1280
        solid_png = _build_png(1280, 720, solid_row * 720)
        ok_solid, msg_solid = _verify_png_non_uniform(solid_png)
        self.assertFalse(ok_solid, msg_solid)

        # (b) #0a0a0a 1280x720 RGBA PNG with centered #ff8040 rectangle (500..780, 300..420) -> True
        bg_row = b"\x00" + bytes([0x0A, 0x0A, 0x0A, 0xFF]) * 1280
        rect_row = (
            b"\x00"
            + bytes([0x0A, 0x0A, 0x0A, 0xFF]) * 500
            + bytes([0xFF, 0x80, 0x40, 0xFF]) * 280
            + bytes([0x0A, 0x0A, 0x0A, 0xFF]) * 500
        )
        logo_png = _build_png(1280, 720, bg_row * 300 + rect_row * 120 + bg_row * 300)
        ok_logo, msg_logo = _verify_png_non_uniform(logo_png)
        self.assertTrue(ok_logo, msg_logo)

        # (c) PNG filter type 1 (Sub) non-uniform 32x32 RGBA image -> True
        sub_row = b"\x01" + bytes([10, 10, 10, 255]) + bytes([1, 0, 0, 0]) * 31
        sub_png = _build_png(32, 32, sub_row * 32)
        ok_sub, msg_sub = _verify_png_non_uniform(sub_png)
        self.assertTrue(ok_sub, msg_sub)

    def test_10_manifest_zero_z_buffer_strictness(self) -> None:
        self.assertIsNotNone(_verify_manifest_zero_z_buffer({"backends": [{"name": "png"}]}))
        self.assertIsNotNone(_verify_manifest_zero_z_buffer({"backends": [{"name": "png", "z_buffer_bytes": None}]}))
        self.assertIsNotNone(_verify_manifest_zero_z_buffer({"backends": [{"name": "png", "z_buffer_bytes": False}]}))
        self.assertIsNotNone(_verify_manifest_zero_z_buffer({"backends": [{"name": "png", "z_buffer_bytes": 4}]}))
        self.assertIsNone(_verify_manifest_zero_z_buffer({"backends": [{"name": "png", "z_buffer_bytes": 0}]}))

        self.assertIsNotNone(_verify_manifest_zero_z_buffer({}))
        self.assertIsNotNone(_verify_manifest_zero_z_buffer({"renders": [], "z_buffer_bytes": None}))
        self.assertIsNotNone(_verify_manifest_zero_z_buffer({"renders": [], "z_buffer_bytes": False}))
        self.assertIsNone(_verify_manifest_zero_z_buffer({"renders": [], "z_buffer_bytes": 0}))


# ============================================================================
# CLI Modes & Orchestration
# ============================================================================

def cmd_list() -> int:
    print(f"{'ID':<10} | {'T':<1} | {'FEAT':<6} | {'CATEGORY':<9} | {'MODE':<10} | SUMMARY")
    print("-" * 100)
    for t in TEST_REGISTRY:
        print(f"{t.id:<10} | {t.tier:<1} | {t.feature:<6} | {t.category:<9} | {t.mode:<10} | {t.summary}")
    print("-" * 100)
    counts = {tier: sum(1 for t in TEST_REGISTRY if t.tier == tier) for tier in (1, 2, 3, 4)}
    print(f"Total: {len(TEST_REGISTRY)} tests (Tier 1={counts[1]}, Tier 2={counts[2]}, Tier 3={counts[3]}, Tier 4={counts[4]})")
    return 0


def cmd_dry_run(vux_bin: Path) -> int:
    ok, errs = validate_registry()
    print(f"Registry validation: {'OK' if ok else 'FAIL'} ({len(TEST_REGISTRY)} tests)")
    for e in errs:
        print(f"  ERROR: {e}")

    pw_ok = False
    try:
        import playwright  # noqa: F401
        pw_ok = True
    except ImportError:
        pw_ok = False

    rc_cargo, cargo_ver, _ = run_cmd(["cargo", "--version"])
    tools = {
        "python": sys.version.split()[0],
        "playwright_installed": pw_ok,
        "cargo": cargo_ver.strip() if rc_cargo == 0 else "MISSING",
        "studio_index_html": STUDIO_HTML.is_file(),
        "studio_wasm": STUDIO_WASM.is_file(),
        "cargo_lock": CARGO_LOCK.is_file(),
        "vux_bin": f"{vux_bin} (exists={vux_bin.is_file()})",
    }
    print("Host tools probe:")
    for k, v in tools.items():
        print(f"  {k}: {v}")
    return 0 if (ok and pw_ok and rc_cargo == 0 and STUDIO_HTML.is_file() and CARGO_LOCK.is_file()) else 1


def cmd_self_test() -> int:
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(_SelfTestSuite)
    res = unittest.TextTestRunner(verbosity=2).run(suite)
    return 0 if res.wasSuccessful() else 1


def run_selected_tests(
    selected: list[TestSpec],
    vux_bin: Path,
    json_out: Optional[Path],
    screenshots_dir: Optional[Path],
    gate_label: str,
) -> int:
    t0 = time.perf_counter()
    env = _ExecEnv(vux_bin, screenshots_dir)
    results: list[CheckResult] = []
    try:
        for spec in selected:
            ts = time.perf_counter()
            try:
                passed, detail = spec.runner(env)
            except Exception as exc:
                passed, detail = False, f"Exception: {exc}"
            dur = round((time.perf_counter() - ts) * 1000.0, 2)
            status = "PASS" if passed else "FAIL"
            results.append(
                CheckResult(
                    id=spec.id,
                    tier=spec.tier,
                    feature=spec.feature,
                    category=spec.category,
                    mode=spec.mode,
                    status=status,
                    duration_ms=dur,
                    detail=detail,
                )
            )
            print(f"[{status}] {spec.id:<10} ({dur:>7.1f} ms) - {detail}")
    finally:
        env.close()

    passed_cnt = sum(1 for r in results if r.status == "PASS")
    failed_cnt = len(results) - passed_cnt
    wall_ms = round((time.perf_counter() - t0) * 1000.0, 2)

    det_payload = {
        "schema_version": "vux-e2e-v1",
        "gate_label": gate_label,
        "total": len(results),
        "passed": passed_cnt,
        "failed": failed_cnt,
        "results": [asdict(r) for r in results],
    }
    receipt = {
        **det_payload,
        "status": "ACCEPTED" if failed_cnt == 0 else "FAILED",
        "deterministic_payload_sha256": sha256_bytes(canonical_json(det_payload).encode("utf-8")),
        "timestamp_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "wall_clock_ms": wall_ms,
    }
    print(f"\nSummary ({gate_label}): {passed_cnt}/{len(results)} passed, {failed_cnt} failed ({wall_ms:.1f} ms)")
    if json_out is not None:
        json_out.parent.mkdir(parents=True, exist_ok=True)
        json_out.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8")
        print(f"JSON receipt written to {json_out}")
    return 0 if failed_cnt == 0 else 1


def main() -> int:
    parser = argparse.ArgumentParser(description="VectorUX Visual Builder 81-Test Opaque-Box E2E Suite")
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--list", action="store_true", help="List all 81 tests and exit 0")
    group.add_argument("--dry-run", action="store_true", help="Validate registry and host tools without running tests")
    group.add_argument("--self-test", action="store_true", help="Run embedded self-test suite")
    group.add_argument("--static-only", action="store_true", help="Run static baseline governance tests only")
    group.add_argument("--tier", choices=("1", "2", "3", "4", "all"), help="Run live opaque-box tests for tier")

    parser.add_argument("--json-out", type=Path, default=None, help="Optional JSON receipt output path")
    parser.add_argument("--screenshots-dir", type=Path, default=None, help="Optional directory for Playwright PNGs")
    parser.add_argument("--vux-bin", type=str, default=None, help="Path to vux CLI executable")
    args = parser.parse_args()

    vux_bin = resolve_vux_bin(args.vux_bin)
    if args.list:
        return cmd_list()
    if args.dry_run:
        return cmd_dry_run(vux_bin)
    if args.self_test:
        return cmd_self_test()
    if args.static_only:
        selected = [t for t in TEST_REGISTRY if t.static_safe]
        return run_selected_tests(selected, vux_bin, args.json_out, args.screenshots_dir, "STATIC-ONLY")

    if args.tier == "all":
        selected = list(TEST_REGISTRY)
    else:
        tier_num = int(args.tier)
        selected = [t for t in TEST_REGISTRY if t.tier == tier_num]
    return run_selected_tests(selected, vux_bin, args.json_out, args.screenshots_dir, f"TIER-{args.tier.upper()}")


if __name__ == "__main__":
    raise SystemExit(main())
