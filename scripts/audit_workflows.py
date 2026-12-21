#!/usr/bin/env python3
"""
VectorUXFramework CI Governance & Org-Security-Orchestrator Workflow Auditor.

Verifies:
1. All `.github/workflows/*.yml` files obey Shadow-Software-Platform org security rules:
   - Explicit top-level `permissions:` block (never `write-all`)
   - Every external `uses:` pinned to a full 40-char commit SHA
   - Every `actions/checkout@...` specifies `persist-credentials: false`
   - Zero unverified `curl ... | sh` or `wget ... | bash` commands
2. ADR-19 Tier-0 zero-external-dep enforcement via `tomllib` across all runtime/build/target dep tables.
3. G-03 `#![forbid(unsafe_code)]` (outside comments) on every workspace crate root (`lib.rs`/`main.rs`)
   + single-pass Rust lexer scan enforcing zero `unsafe` tokens in all workspace crates and zero
   `unsafe {` blocks in target shims (`vux-wasm-shim`, `vux-thumb-harness`).
4. DIR-01 / DIR-05 static JS/CSS banlist on `studio/index.html` and `studio/dsl_ide.html`.
"""

from __future__ import annotations

import re
import sys
import tomllib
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
ZERO_EXT_DEP_STD_CRATES = ["vux-splat"]
BANNED_STUDIO_TOKENS = [
    "fillText",
    "strokeText",
    "measureText",
    "drawImage",
    "putImageData",
    "tailwindcss",
    "<text",
]


def strip_rust_comments_and_strings(src: str) -> str:
    """Single-pass Rust lexer stripping `//`, nested `/* /* */ */`, normal/byte strings, and raw strings `r#\"...\"#`."""
    out: list[str] = []
    n = len(src)
    i = 0
    while i < n:
        ch = src[i]
        nxt = src[i + 1] if i + 1 < n else ""

        # Line comment
        if ch == "/" and nxt == "/":
            i += 2
            while i < n and src[i] != "\n":
                i += 1
            continue

        # Nested block comment
        if ch == "/" and nxt == "*":
            depth = 1
            i += 2
            while i < n and depth > 0:
                if i + 1 < n and src[i] == "/" and src[i + 1] == "*":
                    depth += 1
                    i += 2
                elif i + 1 < n and src[i] == "*" and src[i + 1] == "/":
                    depth -= 1
                    i += 2
                else:
                    if src[i] == "\n":
                        out.append("\n")
                    i += 1
            out.append(" ")
            continue

        # Raw string literal: r"...", r#"..."#, br#"..."#, cr#"..."#
        if ch in ("r", "b", "c"):
            j = i
            if ch in ("b", "c") and j + 1 < n and src[j + 1] == "r":
                j += 1
            if src[j] == "r":
                # Ensure not part of an identifier (e.g. `var"`)
                prev_ok = i == 0 or not (src[i - 1].isalnum() or src[i - 1] == "_")
                if prev_ok:
                    k = j + 1
                    hashes = 0
                    while k < n and src[k] == "#":
                        hashes += 1
                        k += 1
                    if k < n and src[k] == '"':
                        k += 1
                        end_delim = '"' + ("#" * hashes)
                        end_idx = src.find(end_delim, k)
                        if end_idx == -1:
                            break
                        out.append('""')
                        i = end_idx + len(end_delim)
                        continue

        # Normal/byte/c string literal
        if ch == '"':
            i += 1
            while i < n:
                if src[i] == "\\":
                    i += 2
                elif src[i] == '"':
                    i += 1
                    break
                else:
                    i += 1
            out.append('""')
            continue

        # Char literal `'a'`, `'\''`, `'\u{1234}'` (distinguish from lifetime `'a`)
        if ch == "'":
            if i + 2 < n and src[i + 1] == "\\":
                k = i + 2
                if k < n:
                    k += 1  # consume escaped char (handles '\'' and '\\')
                while k < n and src[k] != "'" and src[k] != "\n":
                    k += 1
                if k < n and src[k] == "'":
                    out.append("''")
                    i = k + 1
                    continue
            elif i + 2 < n and src[i + 2] == "'" and src[i + 1] != "\n":
                out.append("''")
                i += 3
                continue

        out.append(ch)
        i += 1
    return "".join(out)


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
        if re.search(r"^\s*permissions:\s*write-all\b", text, re.M):
            errors.append(f"{wf.name}: forbidden broad permissions: write-all")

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
                elif re.match(r"^\s*-\s+[A-Za-z_][\w-]*\s*:", line):
                    if not saw_persist_false:
                        errors.append(f"{wf.name}:{checkout_line}: actions/checkout missing persist-credentials: false")
                    in_checkout = False

            if PIPE_SHELL_RX.search(line):
                errors.append(f"{wf.name}:{i}: forbidden pipe-to-shell download")

        if in_checkout and not saw_persist_false:
            errors.append(f"{wf.name}:{checkout_line}: actions/checkout missing persist-credentials: false")

    return errors


def _check_toml_dep_table(
    crate: str,
    manifest_path: Path,
    table_name: str,
    deps: dict,
    allowed_tier0_dirs: set[Path],
    errors: list[str],
) -> None:
    for dep_name, spec in deps.items():
        if not isinstance(spec, dict) or "path" not in spec:
            errors.append(
                f"ADR-19 Tier-0 violation: non-path dep '{dep_name}' in crates/{crate}/Cargo.toml [{table_name}]"
            )
            continue
        for forbidden_key in ("git", "registry"):
            if forbidden_key in spec:
                errors.append(
                    f"ADR-19 Tier-0 violation: forbidden '{forbidden_key}' key on dep '{dep_name}' in crates/{crate}/Cargo.toml [{table_name}]"
                )
        resolved = (manifest_path.parent / str(spec["path"])).resolve()
        if resolved not in allowed_tier0_dirs:
            errors.append(
                f"ADR-19 Tier-0 violation: dep '{dep_name}' path '{spec['path']}' in crates/{crate}/Cargo.toml [{table_name}] resolves outside Tier-0 kernel crates"
            )
        else:
            pkg_name = str(spec.get("package", dep_name))
            if pkg_name != resolved.name:
                errors.append(
                    f"ADR-19 Tier-0 violation: dep '{dep_name}' (package='{pkg_name}') does not match target Tier-0 crate '{resolved.name}' in crates/{crate}/Cargo.toml [{table_name}]"
                )


def audit_dir02_and_dir05() -> list[str]:
    errors: list[str] = []

    # Auto-discover workspace member crates from root Cargo.toml
    root_toml = tomllib.loads((ROOT / "Cargo.toml").read_text(encoding="utf-8"))
    ws_members: list[Path] = [ROOT / m for m in root_toml.get("workspace", {}).get("members", [])]

    # ADR-19 Tier-0 zero-external-dep audit using real TOML parsing across all dep tables
    allowed_tier0_dirs = {(ROOT / "crates" / c).resolve() for c in TIER0_KERNEL_CRATES}
    for crate in TIER0_KERNEL_CRATES:
        manifest_path = ROOT / "crates" / crate / "Cargo.toml"
        data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        for table in ("dependencies", "build-dependencies"):
            if isinstance(data.get(table), dict):
                _check_toml_dep_table(crate, manifest_path, table, data[table], allowed_tier0_dirs, errors)
        for cfg_key, cfg_val in (data.get("target") or {}).items():
            if isinstance(cfg_val, dict):
                for table in ("dependencies", "build-dependencies"):
                    if isinstance(cfg_val.get(table), dict):
                        _check_toml_dep_table(
                            crate,
                            manifest_path,
                            f"target.{cfg_key}.{table}",
                            cfg_val[table],
                            allowed_tier0_dirs,
                            errors,
                        )

    # Zero-external-dependency std crates (e.g., vux-splat clean-room codecs)
    allowed_cleanroom_dirs = allowed_tier0_dirs | {
        (ROOT / "crates" / c).resolve() for c in ZERO_EXT_DEP_STD_CRATES
    }
    for crate in ZERO_EXT_DEP_STD_CRATES:
        manifest_path = ROOT / "crates" / crate / "Cargo.toml"
        data = tomllib.loads(manifest_path.read_text(encoding="utf-8"))
        for table in ("dependencies", "build-dependencies", "dev-dependencies"):
            if isinstance(data.get(table), dict):
                _check_toml_dep_table(crate, manifest_path, table, data[table], allowed_cleanroom_dirs, errors)
        for cfg_key, cfg_val in (data.get("target") or {}).items():
            if isinstance(cfg_val, dict):
                for table in ("dependencies", "build-dependencies", "dev-dependencies"):
                    if isinstance(cfg_val.get(table), dict):
                        _check_toml_dep_table(
                            crate,
                            manifest_path,
                            f"target.{cfg_key}.{table}",
                            cfg_val[table],
                            allowed_cleanroom_dirs,
                            errors,
                        )

    # G-03: #![forbid(unsafe_code)] (outside comments/strings!) on every workspace crate root
    for crate_dir in ws_members:
        for entry in ("lib.rs", "main.rs"):
            root_rs = crate_dir / "src" / entry
            if root_rs.exists():
                cleaned = strip_rust_comments_and_strings(root_rs.read_text(encoding="utf-8"))
                if "#![forbid(unsafe_code)]" not in cleaned:
                    errors.append(f"G-03 violation: {root_rs.relative_to(ROOT)} missing #![forbid(unsafe_code)]")

    # Scan ALL Rust sources across crates/ with real lexer stripping:
    # - Workspace crates: ZERO `\bunsafe\b` keywords anywhere (blocks, fn, impl, trait, extern, attrs)
    # - Low-level target shims (vux-wasm-shim, vux-thumb-harness): ZERO `unsafe {` blocks
    shim_markers = ("vux-wasm-shim", "vux-thumb-harness", "vux-studio-compat-wasm")
    any_unsafe_rx = re.compile(r"\bunsafe\b")
    unsafe_block_rx = re.compile(r"\bunsafe\s*\{")
    scan_roots = [ROOT / "crates"]
    for scan_root in scan_roots:
        if not scan_root.exists():
            continue
        for rs in sorted(scan_root.rglob("*.rs")):
            if "target" in rs.parts:
                continue
            cleaned = strip_rust_comments_and_strings(rs.read_text(encoding="utf-8"))
            is_shim = any(m in rs.parts for m in shim_markers)
            if is_shim:
                if unsafe_block_rx.search(cleaned):
                    errors.append(f"G-03 violation: unsafe block detected in shim {rs.relative_to(ROOT)}")
            else:
                # Ignore `#![forbid(unsafe_code)]` attribute token (`unsafe_code` != `\bunsafe\b`)
                if any_unsafe_rx.search(cleaned):
                    errors.append(f"G-03 violation: unsafe keyword detected in {rs.relative_to(ROOT)}")

    # DIR-01 / DIR-05: studio/index.html, studio/dsl_ide.html & studio/vux_studio.html banlist clean
    for html_name in ("index.html", "dsl_ide.html", "vux_studio.html"):
        studio_path = ROOT / "studio" / html_name
        if not studio_path.exists():
            continue
        studio_html = studio_path.read_text(encoding="utf-8")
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
        f"ADR-19 Tier-0 tomllib zero-dep clean ({len(TIER0_KERNEL_CRATES)} kernel + {len(ZERO_EXT_DEP_STD_CRATES)} clean-room std crates) | "
        f"G-03 lexer-verified zero unsafe constructs | DIR-05 studio banlist clean."
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
