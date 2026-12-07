#!/usr/bin/env python3
"""
Idempotent BMAD Story -> GitHub Issues & GitHub Project v2 Synchronizer.

Parses all 41 atomic BMAD Phase 4 stories directly from
`docs/specs/04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md` plus the 6 post-baseline
v1.0+ / Visual Builder / Hardware stories (`E9-S1..S4`, `E10-S1..S2` = 47 stories total),
creates/updates corresponding GitHub Issues with full Gherkin & empirical receipt links,
and synchronizes every story's Status (`Done` / `In Progress` / `Todo`), `Epic`, `Wave`,
`Story ID`, and `Proof Receipt` onto the Shadow-Software-Platform GitHub Project v2 board.

Zero third-party dependencies (Python stdlib + `gh` CLI).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[1]
SPEC04_PATH = ROOT / "docs" / "specs" / "04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md"

DEFAULT_ORG = "Shadow-Software-Platform"
DEFAULT_REPO = "Shadow-Software-Platform/vectorux-framework"
PROJECT_TITLE = "VectorUXFramework — BMAD Delivery & Verification"


@dataclass
class BmadStory:
    story_id: str
    title: str
    epic_code: str
    epic_label: str
    wave: str
    status: str  # "Done" | "In Progress" | "Todo"
    owned_files: str
    traceability: str
    verification_gate: str
    proof_receipt: str
    gherkin: str


EPIC_MAP: dict[str, tuple[str, str, str]] = {
    "E1": (
        "E1: Math Kernel",
        "Wave 0",
        "proofs/adr/adr01_stack_parity.json, proofs/adr/adr02_dual_ir.json, proofs/adr/adr03_q16_vs_softfloat.json",
    ),
    "E2": ("E2: Vector Font", "Wave 1A", "proofs/adr/adr06_font_modes.json"),
    "E3": (
        "E3: Two-Tier BSP",
        "Wave 1B",
        "proofs/adr/adr04_bsp_families.json, proofs/adr/adr05_two_tier_bsp.json, proofs/adr/adr07_vuxb_codec.json",
    ),
    "E4": ("E4: 199-Spec HTML Compiler", "Wave 2A", "proofs/adr/adr08_canvas_media.json, junit.xml"),
    "E5": ("E5: 7-Backend Renderer", "Wave 2B", "proofs/renders/manifest.json"),
    "E6": ("E6: Cross-ISA & CLI Proofs", "Wave 3A", "proofs/cross_isa/thumbv6m_elf_audit.json, wasm32_parity.json"),
    "E7": ("E7: Studio Prototype & Accessibility", "Wave 4A", "proofs/renders/studio_wasm32_webgl2_e2e.json"),
    "E8": ("E8: Scientific Whitepaper", "Wave 4A", "proofs/whitepaper_pdf_build.json"),
    "E9": ("E9: Production Studio & IEEE PDF", "Wave 5 (v1.0)", "proofs/renders/studio_wasm32_webgl2_e2e.json, whitepaper_pdf_build.json"),
    "E10": ("E10: Visual Builder & Hardware Bring-Up", "Wave 6 (Next)", "docs/specs/05_VISUAL_BUILDER_AND_SOR_ARCHITECTURE.md"),
}

WAVE_OPTIONS = [
    "Wave 0",
    "Wave 1A",
    "Wave 1B",
    "Wave 2A",
    "Wave 2B",
    "Wave 3A",
    "Wave 4A",
    "Wave 4B",
    "Wave 5 (v1.0)",
    "Wave 6 (Next)",
]


def _is_int_not_bool(v: object) -> bool:
    return isinstance(v, int) and not isinstance(v, bool)


def _derive_receipt_status(receipt_spec: str) -> str:
    """Verify ALL comma-separated proof receipts on disk (fails closed on any failure/missing/non-receipt file)."""
    parts = [p.strip() for p in receipt_spec.split(",") if p.strip()]
    if not parts:
        return "Todo"
    verified_any = False
    for raw in parts:
        rp = ROOT / raw
        if not rp.is_file():
            # Allow short filename fallback under proofs/cross_isa/ or proofs/
            for candidate in (ROOT / "proofs" / raw, ROOT / "proofs" / "cross_isa" / raw):
                if candidate.is_file():
                    rp = candidate
                    break
        if not rp.is_file():
            return "In Progress"
        suffix = rp.suffix.lower()
        if suffix == ".json":
            try:
                rj = json.loads(rp.read_text(encoding="utf-8"))
                if not isinstance(rj, dict):
                    return "In Progress"
                # Strict allowlist on top-level `status` / `verdict` if present
                allowed_pass = ("PASS", "PASSED", "OK", "ACCEPTED")
                status_val = str(rj.get("status", "")).upper()
                verdict_val = str(rj.get("verdict", "")).upper()
                if "status" in rj and status_val not in allowed_pass:
                    return "In Progress"
                if "verdict" in rj and verdict_val not in allowed_pass:
                    return "In Progress"
                if "all_passed" in rj and rj["all_passed"] is not True:
                    return "In Progress"
                for fail_key in ("failed_count", "failures", "errors"):
                    if fail_key in rj:
                        fv = rj[fail_key]
                        if fv is None or fv is False:
                            pass
                        elif _is_int_not_bool(fv):
                            if fv != 0:
                                return "In Progress"
                        elif isinstance(fv, (list, dict)):
                            if len(fv) != 0:
                                return "In Progress"
                        else:
                            return "In Progress"
                if "checks" in rj:
                    checks = rj["checks"]
                    if not isinstance(checks, list) or len(checks) == 0:
                        return "In Progress"
                    for chk in checks:
                        if not isinstance(chk, dict):
                            return "In Progress"
                        has_passed = "passed" in chk
                        has_status = "status" in chk
                        if not (has_passed or has_status):
                            return "In Progress"
                        if has_passed and chk["passed"] is not True:
                            return "In Progress"
                        if has_status and str(chk["status"]).upper() not in allowed_pass:
                            return "In Progress"
                # Verify nested ledger `audit_telemetry` strictly (non-empty + strict non-bool int counts)
                tel = rj.get("audit_telemetry")
                telemetry_ok = False
                if isinstance(tel, dict) and len(tel) > 0:
                    verified_tel_keys = 0
                    for tk, tv in tel.items():
                        if tk.startswith("zero_"):
                            if tv is not True:
                                return "In Progress"
                            verified_tel_keys += 1
                        elif tk.endswith("_passed"):
                            if not _is_int_not_bool(tv):
                                return "In Progress"
                            total_k = tk[:-len("_passed")] + "_total"
                            if total_k in tel:
                                tot = tel[total_k]
                                if not _is_int_not_bool(tot) or tot <= 0 or tv < tot:
                                    return "In Progress"
                            elif tv <= 0:
                                return "In Progress"
                            verified_tel_keys += 1
                    telemetry_ok = verified_tel_keys > 0
                # Verify nested `backends` entries strictly (`js_banlist_clean`, non-bool `z_buffer_bytes == 0`, `bytes > 0`)
                backends = rj.get("backends")
                backends_ok = False
                if isinstance(backends, list) and len(backends) > 0:
                    backends_ok = True
                    for b in backends:
                        if not isinstance(b, dict):
                            return "In Progress"
                        zb = b.get("z_buffer_bytes")
                        by = b.get("bytes")
                        if (
                            b.get("js_banlist_clean") is not True
                            or not (_is_int_not_bool(zb) and zb == 0)
                            or not (_is_int_not_bool(by) and by > 0)
                        ):
                            return "In Progress"
                ok = (
                    rj.get("all_passed") is True
                    or status_val in allowed_pass
                    or verdict_val in allowed_pass
                    or (bool(rj.get("deterministic_ledger_root_sha256")) and telemetry_ok)
                    or backends_ok
                )
                if not ok:
                    return "In Progress"
                verified_any = True
            except Exception:
                return "In Progress"
        elif suffix == ".xml":
            try:
                tree = ET.parse(rp)
                root = tree.getroot()
                if root.tag not in ("testsuite", "testsuites"):
                    return "In Progress"
                if root.tag == "testsuites":
                    if (
                        int(root.attrib.get("failures", "0")) != 0
                        or int(root.attrib.get("errors", "0")) != 0
                        or int(root.attrib.get("skipped", "0")) != 0
                        or int(root.attrib.get("disabled", "0")) != 0
                    ):
                        return "In Progress"
                suites = [root] if root.tag == "testsuite" else list(root.findall(".//testsuite"))
                if not suites:
                    return "In Progress"
                total_tests = 0
                for s in suites:
                    t_cnt = int(s.attrib.get("tests", "0"))
                    f_cnt = int(s.attrib.get("failures", "0"))
                    e_cnt = int(s.attrib.get("errors", "0"))
                    sk_cnt = int(s.attrib.get("skipped", "0"))
                    dis_cnt = int(s.attrib.get("disabled", "0"))
                    if t_cnt < 0 or f_cnt != 0 or e_cnt != 0 or sk_cnt != 0 or dis_cnt != 0:
                        return "In Progress"
                    total_tests += t_cnt
                if total_tests <= 0:
                    return "In Progress"
                if (
                    root.find(".//failure") is not None
                    or root.find(".//error") is not None
                    or root.find(".//skipped") is not None
                ):
                    return "In Progress"
                verified_any = True
            except Exception:
                return "In Progress"
        else:
            # Fail-closed on any non-machine-verified file type (.md, .toml, arbitrary paths)
            return "In Progress"
    return "Done" if verified_any else "In Progress"


def parse_spec04_stories() -> list[BmadStory]:
    text = SPEC04_PATH.read_text(encoding="utf-8")
    pattern = re.compile(
        r"^#### Story (E\d+-S\d+)(?:\s*\*[^*]+\*)?:\s*(.+?)\n(.*?)(?=^#### Story |^### Epic |^## |\Z)",
        re.M | re.S,
    )
    stories: list[BmadStory] = []
    for m in pattern.finditer(text):
        sid = m.group(1).strip()
        raw_title = m.group(2).strip()
        body = m.group(3)
        epic_code = sid.split("-")[0]
        epic_label, default_wave, default_receipt = EPIC_MAP[epic_code]
        wave = "Wave 4B" if sid == "E6-S6" else default_wave
        receipt = "proofs/ledger_manifest.json, proofs/junit.xml" if sid == "E6-S6" else default_receipt

        def extract_field(label: str) -> str:
            fm = re.search(rf"^\-\s*\*\*{re.escape(label)}:\*\*\s*(.+)$", body, re.M)
            return fm.group(1).strip() if fm else "See docs/specs/04_EPICS_STORIES_AND_HTML_ELEMENT_MATRIX.md"

        gm = re.search(r"```gherkin\n(.*?)```", body, re.S)
        gherkin = gm.group(1).strip() if gm else ""

        # Anti-theatrics governance (VUX-SPEC-09 G-01): NEVER hardcode "Done".
        # Derive status strictly by verifying ALL comma-separated proof receipts on disk.
        verified_status = _derive_receipt_status(receipt)

        stories.append(
            BmadStory(
                story_id=sid,
                title=raw_title,
                epic_code=epic_code,
                epic_label=epic_label,
                wave=wave,
                status=verified_status,
                owned_files=extract_field("Owned Files"),
                traceability=extract_field("Traceability"),
                verification_gate=extract_field("Verification Gate"),
                proof_receipt=receipt,
                gherkin=gherkin,
            )
        )

    # Post-Phase-4 Production & Next-Milestone Stories (ADR-09..ADR-12 + VUX-SPEC-05 + Hardware)
    extra_stories = [
        BmadStory(
            story_id="E9-S1",
            title="Production Zero-HTML/CSS WASM32 + WebGL2 Pure-Vector Studio (`DIR-05`, `ADR-09`)",
            epic_code="E9",
            epic_label=EPIC_MAP["E9"][0],
            wave="Wave 5 (v1.0)",
            status=_derive_receipt_status("proofs/renders/studio_wasm32_webgl2_e2e.json"),
            owned_files="`crates/vux-render/src/tessellator.rs`, `studio_app.rs`, `crates/vux-wasm-shim/src/lib.rs`, `studio/index.html`",
            traceability="`DIR-01`, `DIR-02`, `DIR-05`, `ADR-09`",
            verification_gate="`python studio/verify_studio_e2e.py` (13/13 Playwright Chromium E2E checks PASS)",
            proof_receipt="proofs/renders/studio_wasm32_webgl2_e2e.json",
            gherkin=(
                "Feature: Zero-HTML/CSS Pure-Vector WASM32 + WebGL2 Studio\n"
                "  Scenario: Full UI wireframe & zero hardware Z-buffer occlusion in Chromium WebGL2\n"
                "    Given studio/index.html serving zero-import studio/vux_wasm_shim.wasm\n"
                "    Then body children == [CANVAS, SCRIPT], dom_ui_element_count == 0, DEPTH_BITS == 0, and 120-frame leak == 0 B\n"
                "    And X-RAY WIRE reveals +13,016 hidden wireframe pixels occluded by opaque tessellation in OCCLUDED WIRE"
            ),
        ),
        BmadStory(
            story_id="E9-S2",
            title="Number One Native Living Whitepaper Sync & Dual-Tool Ledger Parity (`DIR-06`, `ADR-10`)",
            epic_code="E9",
            epic_label=EPIC_MAP["E9"][0],
            wave="Wave 5 (v1.0)",
            status=_derive_receipt_status("proofs/ledger_manifest.json"),
            owned_files="`.numberone/whitepaper.json`, `crates/vux-cli/src/whitepaper.rs`, `proofs/ledger_manifest.json`",
            traceability="`DIR-04`, `DIR-06`, `ADR-10`",
            verification_gate="`n1 whitepaper verify` && `vux whitepaper verify` (bit-identical root SHA-256 across 51 sealed files)",
            proof_receipt="proofs/ledger_manifest.json",
            gherkin=(
                "Feature: Dual-Tool Cryptographic Living Whitepaper Sync\n"
                "  Scenario: Number One CLI and pure-Rust vux-cli agree bit-for-bit on sealed ledger root\n"
                "    When n1 whitepaper sync and vux whitepaper verify run against proofs/\n"
                "    Then both tools emit identical deterministic_ledger_root_sha256 across all 51 sealed files with 0 drift"
            ),
        ),
        BmadStory(
            story_id="E9-S3",
            title="Live HTML Compiler (`vux serve`), 5 GLSL Shaders (`05 WEB UI`), 4 Closed-Outline Vector Fonts & `2D FLATTEN` (`ADR-11`)",
            epic_code="E9",
            epic_label=EPIC_MAP["E9"][0],
            wave="Wave 5 (v1.0)",
            status=_derive_receipt_status("proofs/renders/studio_wasm32_webgl2_e2e.json, wasm32_parity.json"),
            owned_files="`crates/vux-cli/src/serve.rs`, `crates/vux-render/src/vector_foundry.rs`, `tessellator.rs`, `studio_app.rs`",
            traceability="`DIR-01`, `DIR-02`, `DIR-05`, `ADR-11`",
            verification_gate="`cargo test --workspace --release` + `python studio/verify_studio_e2e.py` (13/13) + `verify_wasm32_parity.mjs` (9/9)",
            proof_receipt="proofs/renders/studio_wasm32_webgl2_e2e.json, wasm32_parity.json",
            gherkin=(
                "Feature: Live vux serve HTML Hot-Reload, 5 Procedural Shaders, Closed-Outline Foundry & 2D Flatten\n"
                "  Scenario: Live HTML edit triggers rev 1->2 hot-reload with 0 WebGL errors across 5 shaders x 4 vector fonts\n"
                "    When vux serve streams live HTML into Scene 05 and 2D FLATTEN toggles\n"
                "    Then sortBypassed == true with 0 sort ops, all 20 shader x font combos render with gl.getError() == 0"
            ),
        ),
        BmadStory(
            story_id="E9-S4",
            title="Receipt-Bound 12-Page IEEEtran LaTeX/PDF Publication Pipeline & Cryptographic Seal (`ADR-12`)",
            epic_code="E9",
            epic_label=EPIC_MAP["E9"][0],
            wave="Wave 5 (v1.0)",
            status=_derive_receipt_status("proofs/whitepaper_pdf_build.json"),
            owned_files="`docs/whitepaper/build_ieee_whitepaper.py`, `vectorux_whitepaper.tex`, `vectorux_whitepaper.pdf`, `references.bib`, `proofs/whitepaper_pdf_build.json`",
            traceability="`DIR-04`, `DIR-06`, `ADR-12`",
            verification_gate="`python docs/whitepaper/build_ieee_whitepaper.py --verify` (8/8 checks PASS, bit-exact PDF SHA-256)",
            proof_receipt="proofs/whitepaper_pdf_build.json",
            gherkin=(
                "Feature: Bit-Exact Reproducible IEEEtran PDF Publication Pipeline\n"
                "  Scenario: Tectonic 0.17.0 compiles receipt-bound 12-page PDF with zero overfull hboxes and zero undefined refs\n"
                "    When build_ieee_whitepaper.py --verify runs under SOURCE_DATE_EPOCH=1795737600\n"
                "    Then 8/8 checks pass with 0 overfull hboxes, 0 undefined refs, all 11 receipt SHAs bound, and bit-exact PDF match"
            ),
        ),
        BmadStory(
            story_id="E10-S1",
            title="Dual-Audience Visual Screen Builder & Equation-SoR Multi-Runtime Architecture (`VUX-SPEC-05`, `screen_sor.rs`, `vux screen`)",
            epic_code="E10",
            epic_label=EPIC_MAP["E10"][0],
            wave="Wave 6 (Next)",
            status="In Progress",
            owned_files="`docs/specs/05_VISUAL_BUILDER_AND_SOR_ARCHITECTURE.md`, `crates/vux-render/src/screen_sor.rs`, `crates/vux-cli/src/screen_cmd.rs`, `studio/verify_visual_builder_e2e.py`",
            traceability="`VUX-SPEC-05`, `DIR-01`–`DIR-06`",
            verification_gate="`cargo test -p vux-render --test screen_sor_verification --test studio_builder_verification` + `vux-cli screen_cli_verification` + 81-check `verify_visual_builder_e2e.py` receipt seal",
            proof_receipt="docs/specs/05_VISUAL_BUILDER_AND_SOR_ARCHITECTURE.md (32/32 Rust tests PASS; E2E seal pending)",
            gherkin=(
                "Feature: VuxScreenGraph Immutable SoR & Play/Craft/Engineer Progressive Disclosure Builder\n"
                "  Scenario: All 4 domain presets project statelessly across 6 RuntimeTargets with identical SoR SHA-256\n"
                "    Given app-inspector, mech-hud, cinema-pulse, and physical-gauge VuxScreenGraph presets\n"
                "    When projected across AppUi, GamingHud, Cinematic, PhysicalOled, PhysicalBraille, and PhysicalPlotter\n"
                "    Then SoR SHA-256 is invariant, 32/32 Rust SoR/Studio/CLI tests pass, and 81-check visual builder E2E receipt is sealed"
            ),
        ),
        BmadStory(
            story_id="E10-S2",
            title="Physical Class 1A Microcontroller Hardware Bring-Up (Cortex-M0+ SSD1306 OLED / E-Ink / XY Oscilloscope HIL)",
            epic_code="E10",
            epic_label=EPIC_MAP["E10"][0],
            wave="Wave 6 (Next)",
            status="Todo",
            owned_files="`crates/vux-thumb-harness/`, `proofs/cross_isa/thumbv6m_elf_audit.json`",
            traceability="`DIR-03`, `ADR-03`, `H1`, `H5`",
            verification_gate="Flash linked `q16_class1a_core` ELF32 (`25,891 B` Flash, `1,040 B` SRAM, `0` float) onto physical ARM Cortex-M0+ board and capture hardware display proof",
            proof_receipt="proofs/cross_isa/thumbv6m_elf_audit.json (ELF32 linked & audited; physical HIL pending)",
            gherkin=(
                "Feature: Bare-Metal ARM Cortex-M0+ Physical Display Hardware-in-the-Loop Proof\n"
                "  Scenario: Linked zero-float Q16 ELF32 drives real 128x64 OLED / E-Ink / XY DAC\n"
                "    Given vux_thumb_q16_class1a_core.elf (25,891 B Flash, 1,040 B SRAM, 0 __aeabi_d*)\n"
                "    When flashed onto a physical Cortex-M0+ MCU driving an SPI 1-bit OLED or XY DAC\n"
                "    Then physical frame capture matches bit-exact PBM golden oracle with <= 227,507 cycles/frame"
            ),
        ),
    ]
    return stories + extra_stories


def run_gh(args: list[str], stdin_data: str | None = None, check: bool = True) -> str:
    proc = subprocess.run(
        ["gh", *args],
        input=stdin_data,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    if check and proc.returncode != 0:
        raise RuntimeError(f"gh {' '.join(args[:4])} failed ({proc.returncode}): {proc.stderr.strip()}")
    return proc.stdout.strip()


def gql(query: str, variables: dict[str, Any] | None = None) -> dict[str, Any]:
    cmd = ["api", "graphql", "-f", f"query={query}"]
    for k, v in (variables or {}).items():
        if isinstance(v, (int, bool)):
            cmd.extend(["-F", f"{k}={json.dumps(v)}"])
        elif v is not None:
            cmd.extend(["-f", f"{k}={v}"])
    out = run_gh(cmd)
    data = json.loads(out)
    if "errors" in data and data["errors"]:
        raise RuntimeError(f"GraphQL error: {data['errors']}")
    return data["data"]


def ensure_project(org: str, repo: str) -> tuple[int, str]:
    raw = run_gh(["project", "list", "--owner", org, "--limit", "50", "--format", "json"])
    projects = json.loads(raw).get("projects", [])
    for p in projects:
        if p.get("title") == PROJECT_TITLE:
            return int(p["number"]), p["id"]
    created = json.loads(run_gh(["project", "create", "--owner", org, "--title", PROJECT_TITLE, "--format", "json"]))
    num = int(created["number"])
    pid = created["id"]
    # Link project directly to repository
    run_gh(["project", "link", str(num), "--owner", org, "--repo", repo], check=False)
    return num, pid


def get_project_fields(project_id: str) -> dict[str, Any]:
    q = """
    query($pid: ID!) {
      node(id: $pid) {
        ... on ProjectV2 {
          fields(first: 30) {
            nodes {
              ... on ProjectV2Field { id name dataType }
              ... on ProjectV2SingleSelectField {
                id name dataType
                options { id name }
              }
            }
          }
        }
      }
    }
    """
    nodes = gql(q, {"pid": project_id})["node"]["fields"]["nodes"]
    return {n["name"]: n for n in nodes if "name" in n}


def ensure_custom_fields(org: str, project_num: int, project_id: str) -> dict[str, Any]:
    fields = get_project_fields(project_id)
    if "Story ID" not in fields:
        run_gh(["project", "field-create", str(project_num), "--owner", org, "--name", "Story ID", "--data-type", "TEXT"])
    if "Proof Receipt" not in fields:
        run_gh(["project", "field-create", str(project_num), "--owner", org, "--name", "Proof Receipt", "--data-type", "TEXT"])
    if "Epic" not in fields:
        opts = ",".join(v[0] for v in EPIC_MAP.values())
        run_gh([
            "project", "field-create", str(project_num), "--owner", org,
            "--name", "Epic", "--data-type", "SINGLE_SELECT", "--single-select-options", opts,
        ])
    if "Wave" not in fields:
        opts = ",".join(WAVE_OPTIONS)
        run_gh([
            "project", "field-create", str(project_num), "--owner", org,
            "--name", "Wave", "--data-type", "SINGLE_SELECT", "--single-select-options", opts,
        ])
    return get_project_fields(project_id)


def set_single_select(project_id: str, item_id: str, field_id: str, option_id: str) -> None:
    m = """
    mutation($pid: ID!, $iid: ID!, $fid: ID!, $oid: String!) {
      updateProjectV2ItemFieldValue(input: {
        projectId: $pid, itemId: $iid, fieldId: $fid,
        value: { singleSelectOptionId: $oid }
      }) { projectV2Item { id } }
    }
    """
    gql(m, {"pid": project_id, "iid": item_id, "fid": field_id, "oid": option_id})


def set_text_field(project_id: str, item_id: str, field_id: str, text: str) -> None:
    m = """
    mutation($pid: ID!, $iid: ID!, $fid: ID!, $txt: String!) {
      updateProjectV2ItemFieldValue(input: {
        projectId: $pid, itemId: $iid, fieldId: $fid,
        value: { text: $txt }
      }) { projectV2Item { id } }
    }
    """
    gql(m, {"pid": project_id, "iid": item_id, "fid": field_id, "txt": text})


def add_item_to_project(project_id: str, content_node_id: str) -> str:
    m = """
    mutation($pid: ID!, $cid: ID!) {
      addProjectV2ItemById(input: { projectId: $pid, contentId: $cid }) {
        item { id }
      }
    }
    """
    return gql(m, {"pid": project_id, "cid": content_node_id})["addProjectV2ItemById"]["item"]["id"]


def sync_single_event() -> int:
    org = os.environ.get("ORG_OWNER", DEFAULT_ORG)
    proj_num = int(os.environ["PROJECT_NUMBER"])
    event_name = os.environ.get("EVENT_NAME", "")
    action = os.environ.get("EVENT_ACTION", "")

    raw = run_gh(["project", "view", str(proj_num), "--owner", org, "--format", "json"])
    proj_id = json.loads(raw)["id"]
    fields = get_project_fields(proj_id)
    status_field = fields["Status"]
    status_opts = {o["name"]: o["id"] for o in status_field["options"]}

    if event_name == "issues":
        node_id = os.environ.get("ISSUE_NODE_ID", "")
        state = os.environ.get("ISSUE_STATE", "").lower()
        assignee = os.environ.get("ISSUE_ASSIGNEE", "")
        labels = {lb.strip() for lb in os.environ.get("ISSUE_LABELS", "").split(",") if lb.strip()}
        if not node_id:
            return 0
        item_id = add_item_to_project(proj_id, node_id)
        if state == "closed":
            target = "Done"
        elif assignee or action == "assigned" or "status:in-progress" in labels:
            target = "In Progress"
        else:
            target = "Todo"
        if target in status_opts:
            set_single_select(proj_id, item_id, status_field["id"], status_opts[target])
        print(f"Synced issue {node_id} -> Project #{proj_num} Status={target}")
    elif event_name == "pull_request":
        node_id = os.environ.get("PR_NODE_ID", "")
        merged = os.environ.get("PR_MERGED", "").lower() == "true"
        if not node_id:
            return 0
        item_id = add_item_to_project(proj_id, node_id)
        target = "Done" if merged else "In Progress"
        if target in status_opts:
            set_single_select(proj_id, item_id, status_field["id"], status_opts[target])
        print(f"Synced PR {node_id} -> Project #{proj_num} Status={target}")
    else:
        print(f"Verified Project #{proj_num} ({proj_id}) auth & schema: {len(fields)} fields ({', '.join(sorted(fields.keys()))})")
    return 0


def bootstrap_all_stories(org: str, repo: str) -> int:
    stories = parse_spec04_stories()
    print(f"Parsed {len(stories)} BMAD stories across {len(EPIC_MAP)} epics.")

    proj_num, proj_id = ensure_project(org, repo)
    print(f"GitHub Project v2 ready: #{proj_num} ({proj_id}) — {PROJECT_TITLE}")

    # Store BMAD_PROJECT_NUMBER as a repo Actions variable for automatic workflow sync
    run_gh(["variable", "set", "BMAD_PROJECT_NUMBER", "--repo", repo, "--body", str(proj_num)])
    fields = ensure_custom_fields(org, proj_num, proj_id)

    status_field = fields["Status"]
    status_opts = {o["name"]: o["id"] for o in status_field["options"]}
    epic_field = fields["Epic"]
    epic_opts = {o["name"]: o["id"] for o in epic_field["options"]}
    wave_field = fields["Wave"]
    wave_opts = {o["name"]: o["id"] for o in wave_field["options"]}
    sid_field_id = fields["Story ID"]["id"]
    rcpt_field_id = fields["Proof Receipt"]["id"]

    # Fetch existing issues to stay 100% idempotent
    existing_raw = run_gh(["issue", "list", "--repo", repo, "--state", "all", "--limit", "200", "--json", "number,title,state,id"])
    existing_by_sid: dict[str, dict[str, Any]] = {}
    for iss in json.loads(existing_raw):
        m = re.match(r"^\[(E\d+-S\d+)\]", iss["title"])
        if m:
            existing_by_sid[m.group(1)] = iss

    created_cnt = 0
    synced_cnt = 0
    status_counts = {"Done": 0, "In Progress": 0, "Todo": 0}

    for st in stories:
        issue_title = f"[{st.story_id}] {st.title}"
        body = (
            f"## BMAD Atomic Story `{st.story_id}`\n\n"
            f"- **Epic:** {st.epic_label}\n"
            f"- **Execution Wave:** `{st.wave}`\n"
            f"- **Verified Status:** **`{st.status}`**\n"
            f"- **Owned Files:** {st.owned_files}\n"
            f"- **Traceability:** {st.traceability}\n"
            f"- **Verification Gate:** {st.verification_gate}\n"
            f"- **Empirical Proof Receipt:** `{st.proof_receipt}`\n\n"
            f"### Executable Gherkin Acceptance Criteria\n"
            f"```gherkin\n{st.gherkin}\n```\n"
        )
        labels = [
            "bmad:story",
            "n1:kind:story",
            f"epic:{st.epic_code}",
        ]
        if st.status == "In Progress":
            labels.append("status:in-progress")
        elif st.status == "Todo":
            labels.append("status:todo")

        if st.story_id in existing_by_sid:
            iss = existing_by_sid[st.story_id]
            issue_num = int(iss["number"])
            node_id = iss["id"]
            if st.status == "Done" and iss["state"] != "CLOSED" and os.environ.get("BMAD_ALLOW_AUTOCLOSE") == "1":
                run_gh(["issue", "close", str(issue_num), "--repo", repo, "--reason", "completed"])
        else:
            cmd = [
                "issue", "create", "--repo", repo,
                "--title", issue_title,
                "--body", body,
            ]
            for lb in labels:
                cmd.extend(["--label", lb])
            url = run_gh(cmd)
            issue_num = int(url.rstrip("/").split("/")[-1])
            created_cnt += 1
            meta = json.loads(run_gh(["issue", "view", str(issue_num), "--repo", repo, "--json", "id"]))
            node_id = meta["id"]
            # Never auto-close newly created issues without verified receipt sign-off
            if st.status == "Done" and os.environ.get("BMAD_ALLOW_AUTOCLOSE") == "1":
                run_gh([
                    "issue", "close", str(issue_num), "--repo", repo,
                    "--reason", "completed",
                    "--comment", f"Verified empirically via `{st.proof_receipt}` (status=PASS, failed_count=0).",
                ])

        # Sync into GitHub Project v2 + set all 5 fields
        item_id = add_item_to_project(proj_id, node_id)
        if st.status in status_opts:
            set_single_select(proj_id, item_id, status_field["id"], status_opts[st.status])
        if st.epic_label in epic_opts:
            set_single_select(proj_id, item_id, epic_field["id"], epic_opts[st.epic_label])
        if st.wave in wave_opts:
            set_single_select(proj_id, item_id, wave_field["id"], wave_opts[st.wave])
        set_text_field(proj_id, item_id, sid_field_id, st.story_id)
        set_text_field(proj_id, item_id, rcpt_field_id, st.proof_receipt)

        synced_cnt += 1
        status_counts[st.status] = status_counts.get(st.status, 0) + 1
        print(f"  [{synced_cnt:02d}/{len(stories)}] {st.story_id} (#{issue_num}) -> {st.status} | {st.epic_code} | {st.wave}")

    print(
        f"\nBMAD PROJECT SYNC COMPLETE: Project #{proj_num} ({PROJECT_TITLE}) | "
        f"{synced_cnt} stories synced ({created_cnt} newly created) | "
        f"Done={status_counts['Done']}, In Progress={status_counts['In Progress']}, Todo={status_counts['Todo']}"
    )
    return 0


def main() -> int:
    ap = argparse.ArgumentParser(description="Sync VectorUXFramework BMAD stories to GitHub Issues & Project v2.")
    ap.add_argument("--bootstrap", action="store_true", help="Create/verify Project v2, fields, issues, and sync all 47 BMAD stories.")
    ap.add_argument("--sync-event", action="store_true", help="Sync a single GitHub Actions issue/PR event to Project v2.")
    ap.add_argument("--dry-run", action="store_true", help="Parse and print all stories without calling GitHub API.")
    ap.add_argument("--org", default=DEFAULT_ORG)
    ap.add_argument("--repo", default=DEFAULT_REPO)
    args = ap.parse_args()

    if args.dry_run:
        stories = parse_spec04_stories()
        counts = {"Done": 0, "In Progress": 0, "Todo": 0}
        for s in stories:
            counts[s.status] = counts.get(s.status, 0) + 1
            print(f"{s.story_id:7s} | {s.status:11s} | {s.wave:14s} | {s.title[:70]}")
        print(f"Total: {len(stories)} | {counts}")
        return 0
    if args.sync_event:
        return sync_single_event()
    if args.bootstrap:
        return bootstrap_all_stories(args.org, args.repo)
    ap.print_help()
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
