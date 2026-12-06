#!/usr/bin/env python3
"""
Deterministic ArtCraft MaterialCraft PBR Materials & TextureCraft Mesh Map Baker (VUX-SPEC-07 Epic E14).

Generates 8 complete procedural PBR materials via `materialcraft-cli.exe`:
  1. mat_anodized_chassis   — Brushed anodized titanium/aluminum (macOS / iOS / Fluent / Hardware)
  2. mat_frosted_glass      — Translucent frosted acrylic micro-roughness (visionOS / Mica / AR)
  3. mat_lcars_console      — Matte velvet-black console with warm LCARS illuminated panel grid
  4. mat_carbon_tactical    — Woven 2x2 twill carbon fiber polymer (Gaming HUD / VR / Rugged)
  5. mat_oled_pixel_matrix  — 1-bit monochrome & amber LCD micro-pixel lattice (Flipper Zero / OLED)
  6. mat_eink_paper         — Matte electrophoretic e-paper micro-capsule grain (E-Ink / Material You)
  7. mat_hologram_grid      — Spatial cyan/violet hexagonal holographic projection grid (OpenXR / AR)
  8. mat_ceramic_matte      — Clean daylight architectural ceramic surface (Material 3 / Aurora Light)

And runs `texturecraft-cli.exe` to bake mesh maps (AO / Normal / Curvature / Position) for:
  - vux_prim_beveled_panel.glb
  - vux_prim_flipper_chassis.glb
"""

from __future__ import annotations

import hashlib
import json
import math
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

MATERIALCRAFT_CLI = Path(r"C:\Program Files\MaterialCraft\materialcraft-cli.exe")
TEXTURECRAFT_CLI = Path(r"C:\Program Files\TextureCraft\texturecraft-cli.exe")
REPO_ROOT = Path(__file__).resolve().parent.parent
MAT_DIR = REPO_ROOT / "ue_editor" / "ArtCraftAssets" / "Materials"
TEX_DIR = REPO_ROOT / "ue_editor" / "ArtCraftAssets" / "Textures"
PRIM_DIR = REPO_ROOT / "ue_editor" / "ArtCraftAssets" / "Primitives"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def svg_brushed_metal() -> str:
    lines = []
    for i in range(0, 512, 4):
        v = 110 + ((i * 37) % 55)
        lines.append(f'<rect x="0" y="{i}" width="512" height="2" fill="rgb({v},{v},{v})"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512"><rect width="512" height="512" fill="#808080"/>{"".join(lines)}</svg>'


def svg_frosted_glass() -> str:
    cells = []
    for y in range(0, 512, 16):
        for x in range(0, 512, 16):
            v = 120 + (((x * 13 + y * 29) ^ (x * y)) % 36)
            cells.append(f'<rect x="{x}" y="{y}" width="16" height="16" fill="rgb({v},{v},{v})"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(cells)}</svg>'


def svg_lcars_console() -> str:
    elems = ['<rect width="512" height="512" fill="#181818"/>']
    for y in range(0, 512, 64):
        elems.append(f'<rect x="0" y="{y}" width="512" height="4" fill="#3a3a3a"/>')
    for x in range(0, 512, 128):
        elems.append(f'<rect x="{x}" y="0" width="4" height="512" fill="#3a3a3a"/>')
    elems.append('<rect x="20" y="20" width="96" height="24" rx="12" fill="#d8d8d8"/>')
    elems.append('<rect x="132" y="20" width="220" height="24" rx="12" fill="#b4b4b4"/>')
    elems.append('<rect x="368" y="20" width="124" height="24" rx="12" fill="#929292"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(elems)}</svg>'


def svg_carbon_twill() -> str:
    tiles = ['<rect width="512" height="512" fill="#222222"/>']
    step = 16
    for row in range(32):
        for col in range(32):
            phase = (row + col) % 4
            x = col * step
            y = row * step
            if phase < 2:
                tiles.append(f'<rect x="{x+1}" y="{y+1}" width="{step-2}" height="{step-2}" rx="2" fill="#707070"/>')
            else:
                tiles.append(f'<rect x="{x+2}" y="{y+2}" width="{step-4}" height="{step-4}" rx="1" fill="#383838"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(tiles)}</svg>'


def svg_oled_matrix() -> str:
    tiles = ['<rect width="512" height="512" fill="#181818"/>']
    step = 8
    for y in range(0, 512, step):
        for x in range(0, 512, step):
            tiles.append(f'<rect x="{x+1}" y="{y+1}" width="{step-2}" height="{step-2}" fill="#dcdcdc"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(tiles)}</svg>'


def svg_eink_paper() -> str:
    dots = ['<rect width="512" height="512" fill="#dcdad2"/>']
    for y in range(0, 512, 16):
        for x in range(0, 512, 16):
            v = 198 + ((x * 19 + y * 31) % 34)
            dots.append(f'<circle cx="{x+8}" cy="{y+8}" r="5" fill="rgb({v},{v},{v-4})"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(dots)}</svg>'


def svg_hologram_grid() -> str:
    lines = ['<rect width="512" height="512" fill="#0d121c"/>']
    # Hexagonal lattice + scanlines
    r = 32.0
    dx = r * 1.5
    dy = r * math.sqrt(3.0)
    for row in range(-1, 12):
        for col in range(-1, 13):
            cx = col * dx
            cy = row * dy + (dy * 0.5 if col % 2 else 0.0)
            pts = " ".join(
                f"{cx + r*0.92*math.cos(math.radians(60*k)):.1f},{cy + r*0.92*math.sin(math.radians(60*k)):.1f}"
                for k in range(6)
            )
            lines.append(f'<polygon points="{pts}" fill="none" stroke="#90d8ff" stroke-width="2"/>')
    for y in range(0, 512, 16):
        lines.append(f'<line x1="0" y1="{y}" x2="512" y2="{y}" stroke="#306080" stroke-width="1"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(lines)}</svg>'


def svg_ceramic_matte() -> str:
    tiles = ['<rect width="512" height="512" fill="#e2e6ee"/>']
    for y in range(0, 512, 32):
        for x in range(0, 512, 32):
            v = 216 + ((x * 7 + y * 11) % 16)
            tiles.append(f'<rect x="{x}" y="{y}" width="32" height="32" fill="rgb({v},{v+2},{v+6})"/>')
    return f'<svg xmlns="http://www.w3.org/2000/svg" width="512" height="512" viewBox="0 0 512 512">{"".join(tiles)}</svg>'


MATERIALS = [
    {
        "id": "mat_anodized_chassis",
        "title": "Anodized Brushed Titanium",
        "ue_shader": "M_VuxMaster_PBR",
        "svg": svg_brushed_metal,
        "basecolor": [0.46, 0.50, 0.56, 1.0],
        "roughness": [0.28, 0.28, 0.28, 1.0],
        "metallic": [0.92, 0.92, 0.92, 1.0],
        "normal_intensity": 1.4,
        "blur_intensity": 1.2,
    },
    {
        "id": "mat_frosted_glass",
        "title": "Frosted Liquid Glass",
        "ue_shader": "M_VuxMaster_Glass",
        "svg": svg_frosted_glass,
        "basecolor": [0.76, 0.86, 0.96, 1.0],
        "roughness": [0.16, 0.16, 0.16, 1.0],
        "metallic": [0.04, 0.04, 0.04, 1.0],
        "normal_intensity": 0.9,
        "blur_intensity": 2.4,
    },
    {
        "id": "mat_lcars_console",
        "title": "LCARS Satin Console",
        "ue_shader": "M_VuxMaster_LCARS",
        "svg": svg_lcars_console,
        "basecolor": [0.06, 0.07, 0.10, 1.0],
        "roughness": [0.34, 0.34, 0.34, 1.0],
        "metallic": [0.15, 0.15, 0.15, 1.0],
        "normal_intensity": 2.2,
        "blur_intensity": 0.6,
    },
    {
        "id": "mat_carbon_tactical",
        "title": "Tactical Carbon Twill",
        "ue_shader": "M_VuxMaster_PBR",
        "svg": svg_carbon_twill,
        "basecolor": [0.14, 0.16, 0.20, 1.0],
        "roughness": [0.36, 0.36, 0.36, 1.0],
        "metallic": [0.35, 0.35, 0.35, 1.0],
        "normal_intensity": 2.8,
        "blur_intensity": 0.5,
    },
    {
        "id": "mat_oled_pixel_matrix",
        "title": "Flipper 1-Bit & OLED Matrix",
        "ue_shader": "M_VuxMaster_FlipperLCD",
        "svg": svg_oled_matrix,
        "basecolor": [0.98, 0.55, 0.02, 1.0],
        "roughness": [0.22, 0.22, 0.22, 1.0],
        "metallic": [0.05, 0.05, 0.05, 1.0],
        "normal_intensity": 1.6,
        "blur_intensity": 0.3,
    },
    {
        "id": "mat_eink_paper",
        "title": "E-Ink Matte Electrophoretic Paper",
        "ue_shader": "M_VuxMaster_PBR",
        "svg": svg_eink_paper,
        "basecolor": [0.85, 0.84, 0.80, 1.0],
        "roughness": [0.88, 0.88, 0.88, 1.0],
        "metallic": [0.0, 0.0, 0.0, 1.0],
        "normal_intensity": 1.2,
        "blur_intensity": 1.0,
    },
    {
        "id": "mat_hologram_grid",
        "title": "Spatial Hologram Hex Grid",
        "ue_shader": "M_VuxMaster_Hologram",
        "svg": svg_hologram_grid,
        "basecolor": [0.16, 0.72, 0.98, 1.0],
        "roughness": [0.18, 0.18, 0.18, 1.0],
        "metallic": [0.20, 0.20, 0.20, 1.0],
        "normal_intensity": 2.0,
        "blur_intensity": 0.5,
    },
    {
        "id": "mat_ceramic_matte",
        "title": "Daylight Ceramic Matte",
        "ue_shader": "M_VuxMaster_PBR",
        "svg": svg_ceramic_matte,
        "basecolor": [0.91, 0.93, 0.96, 1.0],
        "roughness": [0.58, 0.58, 0.58, 1.0],
        "metallic": [0.0, 0.0, 0.0, 1.0],
        "normal_intensity": 0.7,
        "blur_intensity": 1.8,
    },
]


def build_materials() -> list[dict]:
    MAT_DIR.mkdir(parents=True, exist_ok=True)
    records = []

    with tempfile.TemporaryDirectory(prefix="vux_mc_") as tmpdir:
        tmp = Path(tmpdir)
        for m in MATERIALS:
            mid = m["id"]
            out_folder = MAT_DIR / mid
            out_folder.mkdir(parents=True, exist_ok=True)

            svg_file = tmp / f"{mid}_pattern.svg"
            svg_file.write_text(m["svg"](), encoding="utf-8")

            sbs_tmp = tmp / f"{mid}.sbs"
            subprocess.check_call(
                [str(MATERIALCRAFT_CLI), "new", "pbr", str(sbs_tmp), "--size", "512", "--name", mid],
                stdout=subprocess.DEVNULL,
            )

            # Build procedural graph wiring in a batch script:
            # Default PBR template nodes:
            #   1 uniform -> 2 basecolor
            #   3 uniform -> 4 normal
            #   5 uniform -> 6 roughness
            #   7 uniform -> 8 metallic
            #   9 uniform -> 10 height
            #  11 uniform -> 12 ambientocclusion
            batch_steps = {
                "open": str(sbs_tmp),
                "save": str(sbs_tmp),
                "steps": [
                    {"id": "graph.node.param", "params": {"id": 1, "param": "color", "value": m["basecolor"]}},
                    {"id": "graph.node.param", "params": {"id": 5, "param": "color", "value": m["roughness"]}},
                    {"id": "graph.node.param", "params": {"id": 7, "param": "color", "value": m["metallic"]}},
                    {"id": "file.importVector", "params": {"path": str(svg_file), "name": f"{mid}_pat"}},
                    {"id": "graph.node.add", "params": {"def": "svg", "at": [-320, 0], "params": {"resource": f"{mid}_pat"}}},
                    {"id": "graph.node.add", "params": {"def": "grayscale_conversion", "at": [-160, 0]}},
                    {"id": "graph.node.add", "params": {"def": "blur", "at": [0, 0], "params": {"intensity": m["blur_intensity"]}}},
                    {"id": "graph.node.add", "params": {"def": "normal", "at": [160, 0], "params": {"intensity": m["normal_intensity"], "opengl": False}}},
                    {"id": "graph.node.add", "params": {"def": "blend", "at": [160, -180], "params": {"mode": 3, "opacity": 0.45}}},
                ],
            }
            batch_path = tmp / f"{mid}_step1.json"
            batch_path.write_text(json.dumps(batch_steps, indent=2), encoding="utf-8")
            p1 = subprocess.run([str(MATERIALCRAFT_CLI), "batch", str(batch_path)], capture_output=True, text=True)
            if p1.returncode != 0:
                print(f"MaterialCraft step1 failed for {mid}:\n{p1.stdout}\n{p1.stderr}", file=sys.stderr)
                raise RuntimeError(f"MaterialCraft batch1 failed for {mid}")

            # Inspect exact created node IDs so connections are 100% exact
            info = json.loads(subprocess.check_output([str(MATERIALCRAFT_CLI), "info", str(sbs_tmp)]).decode("utf-8", "replace"))
            by_def = {}
            for node in info["graph"]["nodes"]:
                by_def.setdefault(node.get("def"), []).append(node["id"])
            svg_id = by_def["svg"][-1]
            gray_id = by_def["grayscale_conversion"][-1]
            blur_id = by_def["blur"][-1]
            norm_id = by_def["normal"][-1]
            blend_id = by_def["blend"][-1]

            wire_steps = {
                "open": str(sbs_tmp),
                "save": str(sbs_tmp),
                "steps": [
                    {"id": "graph.connect", "params": {"from": svg_id, "fromPort": "output", "to": gray_id, "toPort": "input"}},
                    {"id": "graph.connect", "params": {"from": gray_id, "fromPort": "output", "to": blur_id, "toPort": "input"}},
                    {"id": "graph.connect", "params": {"from": blur_id, "fromPort": "output", "to": norm_id, "toPort": "input"}},
                    # Height -> node 10
                    {"id": "graph.connect", "params": {"from": blur_id, "fromPort": "output", "to": 10, "toPort": "input"}},
                    # Normal -> node 4
                    {"id": "graph.connect", "params": {"from": norm_id, "fromPort": "output", "to": 4, "toPort": "input"}},
                    # Basecolor = uniform color blended with procedural svg pattern
                    {"id": "graph.connect", "params": {"from": svg_id, "fromPort": "output", "to": blend_id, "toPort": "foreground"}},
                    {"id": "graph.connect", "params": {"from": 1, "fromPort": "output", "to": blend_id, "toPort": "background"}},
                    {"id": "graph.connect", "params": {"from": blend_id, "fromPort": "output", "to": 2, "toPort": "input"}},
                ],
            }
            wire_path = tmp / f"{mid}_step2.json"
            wire_path.write_text(json.dumps(wire_steps, indent=2), encoding="utf-8")
            p2 = subprocess.run([str(MATERIALCRAFT_CLI), "batch", str(wire_path)], capture_output=True, text=True)
            if p2.returncode != 0:
                print(f"MaterialCraft step2 failed for {mid}:\n{p2.stdout}\n{p2.stderr}", file=sys.stderr)
                raise RuntimeError(f"MaterialCraft batch2 failed for {mid}")

            # Cook & export PNG maps + 3D preview render
            exp_tmp = tmp / f"{mid}_maps"
            exp_tmp.mkdir(parents=True, exist_ok=True)
            subprocess.check_call(
                [str(MATERIALCRAFT_CLI), "export", str(sbs_tmp), str(exp_tmp), "--format", "png", "--size", "512"],
                stdout=subprocess.DEVNULL,
            )
            prev_tmp = tmp / f"{mid}_preview.png"
            subprocess.run(
                [str(MATERIALCRAFT_CLI), "render", str(sbs_tmp), str(prev_tmp), "--size", "512x512", "--view", "3d", "--scene", "rounded_cube"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )

            # Copy .sbs, maps, and preview into workspace
            sbs_dst = out_folder / f"{mid}.sbs"
            shutil.copy2(sbs_tmp, sbs_dst)
            maps = {}
            for png in sorted(exp_tmp.glob("*.png")):
                dst = out_folder / png.name
                shutil.copy2(png, dst)
                chan = png.stem.replace(f"{mid}_", "")
                maps[chan] = {
                    "path": str(dst.relative_to(REPO_ROOT)).replace("\\", "/"),
                    "bytes": dst.stat().st_size,
                    "sha256": sha256_file(dst),
                }
            prev_rel = None
            if prev_tmp.exists():
                prev_dst = out_folder / f"{mid}_preview.png"
                shutil.copy2(prev_tmp, prev_dst)
                prev_rel = str(prev_dst.relative_to(REPO_ROOT)).replace("\\", "/")

            records.append({
                "id": mid,
                "title": m["title"],
                "ue_shader": m["ue_shader"],
                "sbs_path": str(sbs_dst.relative_to(REPO_ROOT)).replace("\\", "/"),
                "preview_path": prev_rel,
                "maps": maps,
            })
            print(f"[OK] MaterialCraft {mid:24s} maps={list(maps.keys())} preview={'yes' if prev_rel else 'no'}")

    return records


def build_texturecraft_bakes() -> list[dict]:
    TEX_DIR.mkdir(parents=True, exist_ok=True)
    bake_targets = ["vux_prim_beveled_panel", "vux_prim_flipper_chassis"]
    records = []

    with tempfile.TemporaryDirectory(prefix="vux_tc_") as tmpdir:
        tmp = Path(tmpdir)
        for tid in bake_targets:
            mesh_src = PRIM_DIR / f"{tid}.glb"
            if not mesh_src.exists():
                raise FileNotFoundError(f"Missing SolidCraft mesh: {mesh_src}")

            out_folder = TEX_DIR / tid
            out_folder.mkdir(parents=True, exist_ok=True)

            mesh_tmp = tmp / f"{tid}.glb"
            shutil.copy2(mesh_src, mesh_tmp)
            tcraft_tmp = tmp / f"{tid}.tcraft"

            subprocess.check_call(
                [str(TEXTURECRAFT_CLI), "new", str(mesh_tmp), str(tcraft_tmp), "--resolution", "512"],
                stdout=subprocess.DEVNULL,
            )
            subprocess.check_call(
                [str(TEXTURECRAFT_CLI), "bake", str(tcraft_tmp), "--resolution", "512"],
                stdout=subprocess.DEVNULL,
            )
            exp_tmp = tmp / f"{tid}_baked"
            exp_tmp.mkdir(parents=True, exist_ok=True)
            subprocess.check_call(
                [str(TEXTURECRAFT_CLI), "export", str(tcraft_tmp), str(exp_tmp), "--format", "png", "--size", "512"],
                stdout=subprocess.DEVNULL,
            )
            prev_tmp = tmp / f"{tid}_render.png"
            subprocess.run(
                [str(TEXTURECRAFT_CLI), "render", str(tcraft_tmp), str(prev_tmp), "--size", "512x512", "--view", "3d"],
                stdout=subprocess.DEVNULL,
                stderr=subprocess.DEVNULL,
            )

            tcraft_dst = out_folder / f"{tid}.tcraft"
            shutil.copy2(tcraft_tmp, tcraft_dst)
            baked_maps = {}
            for png in sorted(exp_tmp.glob("*.png")):
                dst = out_folder / png.name
                shutil.copy2(png, dst)
                baked_maps[png.stem] = {
                    "path": str(dst.relative_to(REPO_ROOT)).replace("\\", "/"),
                    "bytes": dst.stat().st_size,
                    "sha256": sha256_file(dst),
                }
            prev_rel = None
            if prev_tmp.exists():
                prev_dst = out_folder / f"{tid}_render.png"
                shutil.copy2(prev_tmp, prev_dst)
                prev_rel = str(prev_dst.relative_to(REPO_ROOT)).replace("\\", "/")

            records.append({
                "id": tid,
                "tcraft_path": str(tcraft_dst.relative_to(REPO_ROOT)).replace("\\", "/"),
                "preview_path": prev_rel,
                "baked_maps": baked_maps,
            })
            print(f"[OK] TextureCraft bake {tid:26s} files={len(baked_maps)} preview={'yes' if prev_rel else 'no'}")

    return records


def main() -> int:
    if not MATERIALCRAFT_CLI.exists() or not TEXTURECRAFT_CLI.exists():
        print("ERROR: MaterialCraft or TextureCraft CLI missing", file=sys.stderr)
        return 1

    mats = build_materials()
    bakes = build_texturecraft_bakes()

    manifest = {
        "schema_version": "vux-artcraft-materials/1.0",
        "materials_count": len(mats),
        "bakes_count": len(bakes),
        "materials": mats,
        "bakes": bakes,
    }
    manifest_path = REPO_ROOT / "ue_editor" / "ArtCraftAssets" / "artcraft_materials_manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"\nGenerated {len(mats)} MaterialCraft PBR materials + {len(bakes)} TextureCraft mesh bakes -> {manifest_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
