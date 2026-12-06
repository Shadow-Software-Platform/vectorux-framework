#!/usr/bin/env python3
"""
VectorUXFramework CI Governance & Org-Security-Orchestrator Workflow Auditor.

Verifies:
1. All `.github/workflows/*.yml` files obey Shadow-Software-Platform org security rules:
   - Explicit top-level `permissions:` block
   - Every external `uses:` pinned to a full 40-char commit SHA
   - Every `actions/checkout@...` specifies `persist-credentials: false`
   - Zero unverified `curl ... | sh` or `wget ... | bash` commands
2. DIR-02 (Zero third-party Rust crates, `#![forbid(unsafe_code)]` on all 6 core crates,
   `0` `unsafe {}` blocks across all crates & shims).
3. DIR-01 / DIR-05 static JS/CSS banlist on `studio/index.html`.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
WORKFLOWS_DIR = ROOT / ".github" / "workflows"
PINNED_USES_RX = re.compile(r"^[\w.-]+/[\w.-]+(?:/[\w.-]+)?@[0-9a-f]{40}$")
PIPE_SHELL_RX = re.compile(r"\b(curl|wget)\b[^|]*\|\s*(sh|bash|zsh)\b")
TIER0_KERNEL_CRATES = [
    "vux-math",
    "vux-font",
    "vux-bsp",
    "vux-html",
    "vux-render",
    "vux-dsl",
]
FIRST_PARTY_CRATES = [
    "vux-math",
    "vux-font",
    "vux-bsp",
    "vux-html",
    "vux-render",
    "vux-dsl",
    "vux-cli",
    "vux-desktop",
    "vux-runtime",
    "vux-genui",
]
BANNED_STUDIO_TOKENS = [
    "fillText",
    "strokeText",
    "measureText",
    "drawImage",
    "putImageData",
    "tailwindcss",
    "<text",
]


def audit_workflows() -> list[str]:
    errors: list[str] = []
    files = sorted(WORKFLOWS_DIR.glob("*.yml")) + sorted(WORKFLOWS_DIR.glob("*.yaml"))
    if not files:
        return ["No workflow YAML files found in .github/workflows/"]

    for wf in files:
        text = wf.read_text(encoding="utf-8")
        lines = text.splitlines()
        if not re.search(r"^permissions:", text, re.M):
            errors.append(f"{wf.name}: missing top-level permissions: block")

        in_checkout = False
        checkout_line = 0
        saw_persist_false = False

        for i, line in enumerate(lines, 1):
            m = re.match(r"^\s*-?\s*uses:\s*([^\s#]+)", line)
            if m:
                if in_checkout and not saw_persist_false:
                    errors.append(f"{wf.name}:{checkout_line}: actions/checkout missing persist-credentials: false")
                ref = m.group(1).strip("'\"")
                if not ref.startswith("./") and not PINNED_USES_RX.match(ref):
                    errors.append(f"{wf.name}:{i}: unpinned GitHub Action '{ref}' (must use 40-char SHA)")
                in_checkout = ref.startswith("actions/checkout@")
                checkout_line = i
                saw_persist_false = False
            elif in_checkout:
                if re.match(r"^\s*persist-credentials:\s*false\b", line):
                    saw_persist_false = True
                elif re.match(r"^\s*-\s+(name|run|uses):", line):
                    if not saw_persist_false:
                        errors.append(f"{wf.name}:{checkout_line}: actions/checkout missing persist-credentials: false")
                    in_checkout = False

            if PIPE_SHELL_RX.search(line):
                errors.append(f"{wf.name}:{i}: forbidden pipe-to-shell download")

        if in_checkout and not saw_persist_false:
            errors.append(f"{wf.name}:{checkout_line}: actions/checkout missing persist-credentials: false")

    return errors


def _strip_comments_and_strings(src: str) -> str:
    # Strip block comments /* ... */, line comments //..., and string literals cleanly
    no_block = re.sub(r"/\*.*?\*/", " ", src, flags=re.S)
    str_lit_rx = re.compile(r'"(?:\\.|[^"\\])*"')
    return "\n".join(
        str_lit_rx.sub('""', re.sub(r"//.*", "", ln))
        for ln in no_block.splitlines()
    )


def audit_dir02_and_dir05() -> list[str]:
    errors: list[str] = []

    # ADR-19 Tier 0 Kernel Guarantee: every Tier 0 crate must have ZERO non-path runtime dependencies
    for crate in TIER0_KERNEL_CRATES:
        manifest = (ROOT / "crates" / crate / "Cargo.toml").read_text(encoding="utf-8")
        in_deps = False
        for line in manifest.splitlines():
            s = line.strip()
            if s.startswith("["):
                in_deps = s == "[dependencies]"
                continue
            if in_deps and s and not s.startswith("#"):
                if "path" not in s:
                    errors.append(f"ADR-19 Tier-0 violation: non-path runtime dep in crates/{crate}/Cargo.toml: {s}")

    # G-03: #![forbid(unsafe_code)] in BOTH lib.rs AND main.rs for every existing first-party crate
    present_crates = [c for c in FIRST_PARTY_CRATES if (ROOT / "crates" / c / "Cargo.toml").exists()]
    for crate in present_crates:
        for entry in ("lib.rs", "main.rs"):
            root_rs = ROOT / "crates" / crate / "src" / entry
            if root_rs.exists() and "#![forbid(unsafe_code)]" not in root_rs.read_text(encoding="utf-8"):
                errors.append(f"G-03 violation: {root_rs.relative_to(ROOT)} missing #![forbid(unsafe_code)]")

    # Scan for unsafe blocks, unsafe fn, unsafe impl, unsafe trait across all first-party crates
    unsafe_rx = re.compile(r"\bunsafe\s*(\{|fn\b|impl\b|trait\b)")
    for rs in sorted((ROOT / "crates").rglob("*.rs")):
        if "target" in rs.parts:
            continue
        cleaned = _strip_comments_and_strings(rs.read_text(encoding="utf-8"))
        # Allow attribute-only trait signature in vux-wasm-shim (0 unsafe {} blocks enforced strictly)
        if "vux-wasm-shim" in rs.parts:
            if re.search(r"\bunsafe\s*\{", cleaned):
                errors.append(f"G-03 violation: unsafe block detected in {rs.relative_to(ROOT)}")
        elif unsafe_rx.search(cleaned):
            errors.append(f"G-03 violation: unsafe construct detected in {rs.relative_to(ROOT)}")

    # DIR-01 / DIR-05: studio/index.html & studio/dsl_ide.html banlist clean
    for html_name in ("index.html", "dsl_ide.html"):
        studio_html = (ROOT / "studio" / html_name).read_text(encoding="utf-8")
        for tok in BANNED_STUDIO_TOKENS:
            if tok in studio_html:
                errors.append(f"DIR-01/05 violation: banned token '{tok}' found in studio/{html_name}")

    return errors


def main() -> int:
    errors = audit_workflows() + audit_dir02_and_dir05()
    if errors:
        for e in errors:
            print(f"ERROR: {e}", file=sys.stderr)
        return 1
    wf_count = len(list(WORKFLOWS_DIR.glob("*.yml"))) + len(list(WORKFLOWS_DIR.glob("*.yaml")))
    print(
        f"GOVERNANCE & WORKFLOW AUDIT PASSED: {wf_count} SHA-pinned workflow(s) | "
        f"ADR-19 Tier-0 zero-dep clean ({len(TIER0_KERNEL_CRATES)} kernel crates) | "
        f"G-03 zero unsafe constructs | DIR-05 studio banlist clean."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
