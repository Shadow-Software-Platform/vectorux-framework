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
CORE_CRATES = [
    "vux-math",
    "vux-font",
    "vux-bsp",
    "vux-html",
    "vux-render",
    "vux-cli",
    "vux-dsl",
    "vux-desktop",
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


def audit_dir02_and_dir05() -> list[str]:
    errors: list[str] = []

    # DIR-02: Cargo.lock strictly 6 workspace packages (zero third-party runtime crates)
    lock_txt = (ROOT / "Cargo.lock").read_text(encoding="utf-8")
    pkgs = re.findall(r'^\[\[package\]\]\s*\nname\s*=\s*"([^"]+)"', lock_txt, re.M)
    if sorted(pkgs) != sorted(CORE_CRATES):
        errors.append(f"DIR-02 violation: Cargo.lock packages {sorted(pkgs)} != {sorted(CORE_CRATES)}")

    # DIR-02: #![forbid(unsafe_code)] in all 6 core crates + 0 unsafe {} blocks everywhere
    for crate in CORE_CRATES:
        root_rs = ROOT / "crates" / crate / "src" / ("main.rs" if crate == "vux-cli" else "lib.rs")
        if "#![forbid(unsafe_code)]" not in root_rs.read_text(encoding="utf-8"):
            errors.append(f"DIR-02 violation: {root_rs.relative_to(ROOT)} missing #![forbid(unsafe_code)]")

    unsafe_block_rx = re.compile(r"\bunsafe\s*\{")
    str_lit_rx = re.compile(r'"(?:\\.|[^"\\])*"')
    for rs in sorted((ROOT / "crates").rglob("*.rs")):
        if "target" in rs.parts:
            continue
        code_lines = [
            str_lit_rx.sub('""', ln)
            for ln in rs.read_text(encoding="utf-8").splitlines()
            if not ln.lstrip().startswith("//")
        ]
        if unsafe_block_rx.search("\n".join(code_lines)):
            errors.append(f"DIR-02 violation: unsafe block detected in {rs.relative_to(ROOT)}")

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
        f"DIR-02 clean ({len(CORE_CRATES)} workspace crates, 0 external deps, 0 unsafe blocks) | "
        f"DIR-05 studio banlist clean."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
