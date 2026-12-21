#!/usr/bin/env python3
"""
VectorUXFramework — Real ARMv6-M (thumbv6m-none-eabi) Linked ELF32 Auditor.

Parses ELF32 headers, section header tables, .shstrtab, .symtab, and .strtab
directly from linked `rust-lld` Cortex-M0+ binaries (zero external tools) to
empirically prove ADR-01, ADR-03, and ADR-06 across 5 real linked profiles:
  1. `q16_class1a_core` (ADR-01 exact: vux-math + vux-bsp + vux-render::mono_1bit, excl. font ROM)
  2. `q16_class1a_with_font` (ADR-01 + ADR-06: full Class 1A OLED engine + 144-glyph vector font ROM)
  3. `q16_engine` (Dual-backend Class 0 Braille TTY + Class 1A OLED + font ROM + bsp + math)
  4. `q16_math_kernel` (Pure-integer Q16/Q30 math kernel matching softfloat_f64_baseline 1-to-1)
  5. `softfloat_f64_baseline` (Real compiler-builtins __aeabi_d* negative control + ADR-03 baseline)
"""

from __future__ import annotations

import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path

WORKSPACE_ROOT = Path(__file__).resolve().parents[2]
HARNESS_DIR = Path(__file__).resolve().parent
MANIFEST_PATH = HARNESS_DIR / "Cargo.toml"
MAIN_RS_PATH = HARNESS_DIR / "src" / "main.rs"
ELF_OUT_PATH = HARNESS_DIR / "target" / "thumbv6m-none-eabi" / "release" / "vux-thumb-harness"
RECEIPT_PATH = WORKSPACE_ROOT / "proofs" / "cross_isa" / "thumbv6m_elf_audit.json"

# ELF32 constants
ELF_MAGIC = b"\x7fELF"
ELFCLASS32 = 1
ELFDATA2LSB = 1
EM_ARM = 40
SHT_SYMTAB = 2
SHF_ALLOC = 0x2
SHN_UNDEF = 0

# Comprehensive ARM EABI & compiler-builtins soft-float symbol matchers (double & single precision)
AEABI_D_RE = re.compile(
    r"^(__aeabi_d[a-z0-9_]*|__aeabi_cd[a-z0-9_]*|__aeabi_[ui]?l?2d|__aeabi_f2d)$"
)
AEABI_F_RE = re.compile(
    r"^(__aeabi_f[a-z0-9_]*|__aeabi_cf[a-z0-9_]*|__aeabi_[ui]?l?2f|__aeabi_d2f)$"
)
COMPILER_BUILTIN_FLOAT_RE = re.compile(
    r"(compiler_builtins.*float|__(add|sub|mul|div|cmp|eq|ne|lt|le|gt|ge|unord|fix|float|extend|trunc)[ds]f[23]?)"
)
ALLOC_RE = re.compile(
    r"^(__rust_alloc|__rust_dealloc|__rust_realloc|__rust_alloc_zeroed|__rust_alloc_error_handler|malloc|calloc|realloc|free)$"
)
AEABI_INT_RE = re.compile(r"^__aeabi_([ui]?l?div[a-z0-9_]*|lmul|lasr|llsl|llsr|mem[a-z0-9_]*)$")


def read_cstr(blob: bytes, offset: int) -> str:
    if offset < 0 or offset >= len(blob):
        return ""
    end = blob.find(b"\x00", offset)
    if end == -1:
        end = len(blob)
    return blob[offset:end].decode("utf-8", errors="replace")


def parse_elf32(path: Path) -> dict:
    data = path.read_bytes()
    if len(data) < 52 or data[:4] != ELF_MAGIC:
        raise ValueError(f"{path}: invalid ELF magic")

    ei_class, ei_data, _ = struct.unpack_from("<BBB", data, 4)
    if ei_class != ELFCLASS32 or ei_data != ELFDATA2LSB:
        raise ValueError(f"{path}: expected ELF32 LE, got class={ei_class} data={ei_data}")

    (
        _e_type,
        e_machine,
        _e_version,
        e_entry,
        _e_phoff,
        e_shoff,
        _e_flags,
        _e_ehsize,
        _e_phentsize,
        _e_phnum,
        e_shentsize,
        e_shnum,
        e_shstrndx,
    ) = struct.unpack_from("<HHIIIIIHHHHHH", data, 16)

    if e_machine != EM_ARM:
        raise ValueError(f"{path}: expected EM_ARM (40), got {e_machine}")

    raw_sections = []
    for i in range(e_shnum):
        off = e_shoff + i * e_shentsize
        fields = struct.unpack_from("<IIIIIIIIII", data, off)
        raw_sections.append(
            {
                "index": i,
                "sh_name": fields[0],
                "sh_type": fields[1],
                "sh_flags": fields[2],
                "sh_addr": fields[3],
                "sh_offset": fields[4],
                "sh_size": fields[5],
                "sh_link": fields[6],
                "sh_info": fields[7],
                "sh_addralign": fields[8],
                "sh_entsize": fields[9],
            }
        )

    shstr_sec = raw_sections[e_shstrndx]
    shstr_blob = data[shstr_sec["sh_offset"] : shstr_sec["sh_offset"] + shstr_sec["sh_size"]]

    sections_by_name = {}
    alloc_sections = {}
    for sec in raw_sections:
        name = read_cstr(shstr_blob, sec["sh_name"])
        sec["name"] = name
        if name:
            sections_by_name[name] = sec
        if sec["sh_flags"] & SHF_ALLOC:
            alloc_sections[name] = {
                "addr_hex": f"0x{sec['sh_addr']:08x}",
                "size_bytes": sec["sh_size"],
            }

    defined_symbols = []
    aeabi_d_syms = []
    aeabi_f_syms = []
    builtin_float_syms = []
    alloc_syms = []
    aeabi_int_syms = []
    font_rom_bytes = 0

    for sec in raw_sections:
        if sec["sh_type"] != SHT_SYMTAB:
            continue
        str_sec = raw_sections[sec["sh_link"]]
        str_blob = data[str_sec["sh_offset"] : str_sec["sh_offset"] + str_sec["sh_size"]]
        entsize = sec["sh_entsize"] or 16
        count = sec["sh_size"] // entsize
        for i in range(count):
            off = sec["sh_offset"] + i * entsize
            st_name, st_value, st_size, _st_info, _st_other, st_shndx = struct.unpack_from(
                "<IIIBBH", data, off
            )
            if st_shndx == SHN_UNDEF:
                continue
            sym_name = read_cstr(str_blob, st_name)
            if not sym_name:
                continue
            defined_symbols.append((sym_name, st_size, st_value))
            if "rom_core" in sym_name and st_size > 0:
                font_rom_bytes += st_size
            if AEABI_D_RE.match(sym_name):
                aeabi_d_syms.append({"name": sym_name, "size_bytes": st_size})
            elif AEABI_F_RE.match(sym_name):
                aeabi_f_syms.append({"name": sym_name, "size_bytes": st_size})
            elif ALLOC_RE.match(sym_name):
                alloc_syms.append({"name": sym_name, "size_bytes": st_size})
            elif AEABI_INT_RE.match(sym_name):
                aeabi_int_syms.append({"name": sym_name, "size_bytes": st_size})
            elif COMPILER_BUILTIN_FLOAT_RE.search(sym_name):
                builtin_float_syms.append({"name": sym_name, "size_bytes": st_size})

    aeabi_d_syms.sort(key=lambda s: s["name"])
    aeabi_f_syms.sort(key=lambda s: s["name"])
    builtin_float_syms.sort(key=lambda s: s["name"])
    alloc_syms.sort(key=lambda s: s["name"])
    aeabi_int_syms.sort(key=lambda s: s["name"])

    text_bytes = sections_by_name.get(".text", {}).get("sh_size", 0)
    rodata_bytes = sections_by_name.get(".rodata", {}).get("sh_size", 0)
    data_bytes = sections_by_name.get(".data", {}).get("sh_size", 0)
    bss_bytes = sections_by_name.get(".bss", {}).get("sh_size", 0)
    flash_total = text_bytes + rodata_bytes + data_bytes
    ram_total = data_bytes + bss_bytes
    text_plus_rodata = text_bytes + rodata_bytes

    h_img = hashlib.sha256()
    for sec_name in (".text", ".rodata", ".data"):
        sec = sections_by_name.get(sec_name)
        if sec is not None:
            h_img.update(sec_name.encode("ascii"))
            h_img.update(struct.pack("<II", sec["sh_addr"], sec["sh_size"]))
            h_img.update(data[sec["sh_offset"] : sec["sh_offset"] + sec["sh_size"]])
    h_img.update(b".bss")
    h_img.update(struct.pack("<I", bss_bytes))

    return {
        "elf_file_bytes": len(data),
        "load_image_sha256": h_img.hexdigest(),
        "e_machine": e_machine,
        "e_entry_hex": f"0x{e_entry:08x}",
        "sections": {
            "text_bytes": text_bytes,
            "rodata_bytes": rodata_bytes,
            "data_bytes": data_bytes,
            "bss_bytes": bss_bytes,
            "text_plus_rodata_bytes": text_plus_rodata,
            "text_plus_rodata_excl_font_rom_bytes": text_plus_rodata - font_rom_bytes,
            "flash_total_bytes": flash_total,
            "ram_total_bytes": ram_total,
            "font_core_rom_bytes": font_rom_bytes,
            "all_alloc_sections": alloc_sections,
        },
        "symbols": {
            "defined_symbol_count": len(defined_symbols),
            "aeabi_d_count": len(aeabi_d_syms),
            "aeabi_d_symbols": aeabi_d_syms,
            "aeabi_d_total_bytes": sum(s["size_bytes"] for s in aeabi_d_syms),
            "aeabi_f_count": len(aeabi_f_syms),
            "aeabi_f_symbols": aeabi_f_syms,
            "compiler_builtins_float_count": len(builtin_float_syms),
            "compiler_builtins_float_total_bytes": sum(s["size_bytes"] for s in builtin_float_syms),
            "compiler_builtins_float_symbols": builtin_float_syms,
            "alloc_count": len(alloc_syms),
            "alloc_symbols": alloc_syms,
            "aeabi_int_count": len(aeabi_int_syms),
            "aeabi_int_symbols": aeabi_int_syms,
        },
    }


def audit_source_zero_unsafe_blocks(path: Path) -> dict:
    src = path.read_text(encoding="utf-8")
    # Strip line comments to inspect actual code tokens
    code_lines = [ln for ln in src.splitlines() if not ln.lstrip().startswith("//")]
    code = "\n".join(code_lines)
    unsafe_blocks = re.findall(r"\bunsafe\s*\{", code)
    has_no_std = "#![no_std]" in code
    has_no_main = "#![no_main]" in code
    has_deny_unsafe = "#![deny(unsafe_code)]" in code
    return {
        "has_no_std": has_no_std,
        "has_no_main": has_no_main,
        "has_deny_unsafe_code": has_deny_unsafe,
        "unsafe_block_count": len(unsafe_blocks),
    }


def build_feature_elf(feature: str, out_copy: Path) -> dict:
    env = os.environ.copy()
    env["RUSTFLAGS"] = (
        "-C linker=rust-lld "
        "-C link-arg=-Tcrates/vux-thumb-harness/link.x "
        "-C link-arg=--gc-sections"
    )
    cmd = [
        "cargo",
        "build",
        "--manifest-path",
        str(MANIFEST_PATH),
        "--target",
        "thumbv6m-none-eabi",
        "--release",
        "--features",
        feature,
    ]
    res = subprocess.run(
        cmd,
        cwd=str(WORKSPACE_ROOT),
        env=env,
        capture_output=True,
        text=True,
        check=False,
    )
    if res.returncode != 0:
        raise RuntimeError(
            f"Build failed for feature '{feature}':\nSTDOUT:\n{res.stdout}\nSTDERR:\n{res.stderr}"
        )
    if not ELF_OUT_PATH.exists():
        raise FileNotFoundError(f"Expected linked ELF at {ELF_OUT_PATH}")
    out_copy.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(ELF_OUT_PATH, out_copy)
    return parse_elf32(out_copy)


def main() -> int:
    t0 = time.perf_counter()
    rustc_ver = subprocess.check_output(["rustc", "--version"], text=True).strip()
    src_audit = audit_source_zero_unsafe_blocks(MAIN_RS_PATH)

    cache_dir = HARNESS_DIR / "target" / "thumbv6m-none-eabi" / "release" / "audit_elves"
    profile_names = (
        "q16_class1a_core",
        "q16_class1a_with_font",
        "q16_engine",
        "q16_math_kernel",
        "softfloat_f64_baseline",
    )
    profiles = {}
    for feat in profile_names:
        profiles[feat] = build_feature_elf(feat, cache_dir / f"vux_thumb_{feat}.elf")

    # Reproducibility check: rebuild q16_class1a_core and verify bit-identical load image hash
    repro = build_feature_elf("q16_class1a_core", cache_dir / "vux_thumb_q16_class1a_core_repro.elf")
    repro_match = repro["load_image_sha256"] == profiles["q16_class1a_core"]["load_image_sha256"]

    p_c1a_core = profiles["q16_class1a_core"]
    p_c1a_font = profiles["q16_class1a_with_font"]
    p_dual = profiles["q16_engine"]
    p_math = profiles["q16_math_kernel"]
    p_sf = profiles["softfloat_f64_baseline"]

    c1a_core_flash = p_c1a_core["sections"]["text_plus_rodata_bytes"]
    c1a_font_flash = p_c1a_font["sections"]["text_plus_rodata_bytes"]
    c1a_font_excl_rom = p_c1a_font["sections"]["text_plus_rodata_excl_font_rom_bytes"]
    dual_flash = p_dual["sections"]["text_plus_rodata_bytes"]
    math_flash = p_math["sections"]["text_plus_rodata_bytes"]
    sf_flash = p_sf["sections"]["text_plus_rodata_bytes"]
    font_rom_b = p_c1a_font["sections"]["font_core_rom_bytes"]

    ratio_math_vs_sf = round(sf_flash / math_flash, 4) if math_flash > 0 else 0.0
    total_sf_float_syms = (
        p_sf["symbols"]["aeabi_d_count"] + p_sf["symbols"]["compiler_builtins_float_count"]
    )
    total_sf_float_bytes = (
        p_sf["symbols"]["aeabi_d_total_bytes"]
        + p_sf["symbols"]["compiler_builtins_float_total_bytes"]
    )

    def q16_forbidden_count(prof: dict) -> int:
        s = prof["symbols"]
        return (
            s["aeabi_d_count"]
            + s["aeabi_f_count"]
            + s["compiler_builtins_float_count"]
            + s["alloc_count"]
        )

    for name in profile_names:
        prof = profiles[name]
        s = prof["sections"]
        sym = prof["symbols"]
        print(
            f"[{name:22s}] .text={s['text_bytes']:6d} B, .rodata={s['rodata_bytes']:5d} B, "
            f".text+.rodata={s['text_plus_rodata_bytes']:6d} B, .data={s['data_bytes']:2d} B, "
            f".bss={s['bss_bytes']:4d} B (font_rom={s['font_core_rom_bytes']:4d} B) | "
            f"aeabi_d={sym['aeabi_d_count']:2d}, cb_float={sym['compiler_builtins_float_count']:2d} "
            f"({sym['aeabi_d_total_bytes'] + sym['compiler_builtins_float_total_bytes']:4d} B), "
            f"aeabi_f={sym['aeabi_f_count']}, alloc={sym['alloc_count']}"
        )

    checks = [
        {
            "name": "source_zero_unsafe_blocks_and_no_std_guards",
            "measured": src_audit["unsafe_block_count"],
            "threshold": "== 0 (with #![no_std], #![no_main], #![deny(unsafe_code)])",
            "unit": "blocks",
            "passed": (
                src_audit["unsafe_block_count"] == 0
                and src_audit["has_no_std"]
                and src_audit["has_no_main"]
                and src_audit["has_deny_unsafe_code"]
            ),
        },
        {
            "name": "q16_class1a_core_zero_softfloat_and_alloc",
            "measured": q16_forbidden_count(p_c1a_core),
            "threshold": "== 0",
            "unit": "symbols",
            "passed": q16_forbidden_count(p_c1a_core) == 0,
        },
        {
            "name": "adr01_q16_class1a_core_flash_le_32kb",
            "measured": c1a_core_flash,
            "threshold": "<= 32768",
            "unit": "bytes",
            "passed": c1a_core_flash <= 32_768,
        },
        {
            "name": "q16_class1a_core_sram_le_16kb",
            "measured": p_c1a_core["sections"]["ram_total_bytes"],
            "threshold": "<= 16384",
            "unit": "bytes",
            "passed": 1_024 <= p_c1a_core["sections"]["ram_total_bytes"] <= 16_384,
        },
        {
            "name": "q16_class1a_with_font_zero_softfloat_and_alloc",
            "measured": q16_forbidden_count(p_c1a_font),
            "threshold": "== 0",
            "unit": "symbols",
            "passed": q16_forbidden_count(p_c1a_font) == 0,
        },
        {
            "name": "adr06_font_core_ascii_ui_rom_le_10kb",
            "measured": font_rom_b,
            "threshold": "<= 10240",
            "unit": "bytes",
            "passed": 0 < font_rom_b <= 10_240,
        },
        {
            "name": "adr01_q16_class1a_with_font_excl_rom_le_32kb",
            "measured": c1a_font_excl_rom,
            "threshold": "<= 32768",
            "unit": "bytes",
            "passed": c1a_font_excl_rom <= 32_768,
        },
        {
            "name": "spec51_q16_class1a_with_font_total_flash_le_64kb",
            "measured": c1a_font_flash,
            "threshold": "<= 65536",
            "unit": "bytes",
            "passed": c1a_font_flash <= 65_536,
        },
        {
            "name": "q16_engine_dual_backend_zero_softfloat_and_alloc",
            "measured": q16_forbidden_count(p_dual),
            "threshold": "== 0",
            "unit": "symbols",
            "passed": q16_forbidden_count(p_dual) == 0,
        },
        {
            "name": "q16_engine_dual_backend_flash_le_64kb_mcu",
            "measured": dual_flash,
            "threshold": "<= 65536",
            "unit": "bytes",
            "passed": dual_flash <= 65_536,
        },
        {
            "name": "q16_engine_dual_backend_sram_le_16kb",
            "measured": p_dual["sections"]["ram_total_bytes"],
            "threshold": "<= 16384",
            "unit": "bytes",
            "passed": 1_024 <= p_dual["sections"]["ram_total_bytes"] <= 16_384,
        },
        {
            "name": "q16_math_kernel_zero_softfloat_and_alloc",
            "measured": q16_forbidden_count(p_math),
            "threshold": "== 0",
            "unit": "symbols",
            "passed": q16_forbidden_count(p_math) == 0,
        },
        {
            "name": "softfloat_f64_baseline_negative_control_aeabi_d_gt_0",
            "measured": p_sf["symbols"]["aeabi_d_count"],
            "threshold": "> 0",
            "unit": "symbols",
            "passed": p_sf["symbols"]["aeabi_d_count"] > 0,
        },
        {
            "name": "adr03_softfloat_f64_vs_q16_math_kernel_flash_ratio_ge_2x",
            "measured": ratio_math_vs_sf,
            "threshold": ">= 2.0",
            "unit": "ratio",
            "passed": ratio_math_vs_sf >= 2.0,
        },
        {
            "name": "elf32_reproducible_load_image_sha256",
            "measured": 1 if repro_match else 0,
            "threshold": "== 1",
            "unit": "bool",
            "passed": repro_match,
        },
    ]

    passed_count = sum(1 for c in checks if c["passed"])
    failed_count = len(checks) - passed_count
    all_passed = failed_count == 0

    deterministic_payload = {
        "schema_version": "vux-proof-v1",
        "gate_id": "CROSS-ISA-THUMBV6M-ELF32",
        "adrs_verified": ["ADR-01", "ADR-03", "ADR-06"],
        "target_triple": "thumbv6m-none-eabi",
        "linker": "rust-lld --gc-sections -Tcrates/vux-thumb-harness/link.x",
        "source_audit": src_audit,
        "profiles": {
            name: {
                "e_machine": prof["e_machine"],
                "e_entry_hex": prof["e_entry_hex"],
                "load_image_sha256": prof["load_image_sha256"],
                "sections": prof["sections"],
                "symbols": prof["symbols"],
            }
            for name, prof in profiles.items()
        },
        "comparisons": {
            "softfloat_f64_over_q16_math_kernel_flash_ratio": ratio_math_vs_sf,
            "softfloat_f64_aeabi_d_symbol_count": p_sf["symbols"]["aeabi_d_count"],
            "softfloat_f64_total_float_runtime_symbols": total_sf_float_syms,
            "softfloat_f64_total_float_runtime_bytes": total_sf_float_bytes,
            "q16_class1a_core_headroom_to_32kb_bytes": 32_768 - c1a_core_flash,
            "q16_class1a_with_font_excl_rom_headroom_to_32kb_bytes": 32_768 - c1a_font_excl_rom,
            "q16_dual_backend_headroom_to_64kb_bytes": 65_536 - dual_flash,
        },
        "checks": checks,
        "passed_count": passed_count,
        "failed_count": failed_count,
        "all_passed": all_passed,
    }

    canonical_json = json.dumps(deterministic_payload, sort_keys=True, separators=(",", ":")).encode(
        "utf-8"
    )
    det_sha256 = hashlib.sha256(canonical_json).hexdigest()
    wall_ms = round((time.perf_counter() - t0) * 1000.0, 2)

    receipt = {
        **deterministic_payload,
        "status": "ACCEPTED" if all_passed else "FAILED",
        "toolchain": {
            "rustc": rustc_ver,
            "host_triple": "x86_64-pc-windows-msvc",
            "target_audited": "thumbv6m-none-eabi",
        },
        "deterministic_payload_sha256": det_sha256,
        "run_metadata": {
            "timestamp_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "wall_clock_ms": wall_ms,
        },
    }

    RECEIPT_PATH.parent.mkdir(parents=True, exist_ok=True)
    RECEIPT_PATH.write_text(json.dumps(receipt, indent=2) + "\n", encoding="utf-8", newline="\n")

    print(f"Flash ratio (softfloat_f64 / q16_math_kernel): {ratio_math_vs_sf}x")
    print(f"Soft-float runtime in baseline: {total_sf_float_syms} symbols ({total_sf_float_bytes} B)")
    print(f"Reproducibility check (load_image_sha256 identical): {repro_match}")
    print(f"Checks: {passed_count}/{len(checks)} passed | Receipt: {RECEIPT_PATH}")
    print(f"deterministic_payload_sha256: {det_sha256}")
    return 0 if all_passed else 1


if __name__ == "__main__":
    sys.exit(main())
