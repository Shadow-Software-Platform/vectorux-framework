#!/usr/bin/env python3
"""
Deterministic ArtCraft SolidCraft 3D Primitives & Hardware Chassis Builder (VUX-SPEC-07 Epic E14).

Generates 12 verified parametric 3D CAD primitives & hardware device enclosures via `solidcraft-cli.exe`:
  1. vux_prim_beveled_panel      — Filleted UI card/window/slab panel
  2. vux_prim_lcars_elbow        — Iconic Star Trek LCARS 90-deg swept elbow plate
  3. vux_prim_capsule_pill       — Ergonomic 3D capsule button / toggle pill
  4. vux_prim_torus_dial         — Precision rotary gauge / HUD reticle ring
  5. vux_prim_holo_pedestal      — Spatial VR/AR floating stage ring pedestal
  6. vux_prim_tactile_keycap     — Sculpted hardware keycap with chamfered skirt & dish
  7. vux_prim_slider_rail        — Recessed slider rail with raised tactile thumb
  8. vux_prim_knob_encoder       — Knurled rotary encoder dial for instrumentation/LCARS
  9. vux_prim_curved_visor       — Cylindrical curved XR/AR spatial display screen
 10. vux_prim_flipper_chassis    — Parametric Flipper Zero enclosure (128x64 LCD window + D-Pad + OK + Back)
 11. vux_prim_smartphone_chassis — Parametric Android/iOS handheld bezel chassis
 12. vux_prim_monitor_chassis    — Parametric ultrawide desktop monitor chassis (VectorUX Linux / Windows)

Outputs per asset:
  - <name>.sc   (Native parametric SolidCraft CAD source)
  - <name>.glb  (Binary glTF 2.0 for UE 5.8 Interchange / static mesh import)
  - <name>.obj  (Wavefront OBJ fallback / runtime loader)
  - <name>.stl  (Watertight manifold triangle mesh)
  - Verified volume_mm3, bbox, closed manifold check, and SHA-256 in artcraft_3d_manifest.json
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

SOLIDCRAFT_CLI = Path(r"C:\Program Files\SolidCraft\solidcraft-cli.exe")
REPO_ROOT = Path(__file__).resolve().parent.parent
OUT_DIR = REPO_ROOT / "ue_editor" / "ArtCraftAssets" / "Primitives"


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def build_asset_specs() -> list[dict]:
    """Return 12 parametric SolidCraft command scripts (mm, Z-up)."""
    return [
        # 1. Beveled UI Panel (120 x 80 x 8 mm, rounded corners + top bevel)
        {
            "id": "vux_prim_beveled_panel",
            "title": "Beveled UI Panel",
            "category": "ui_primitive",
            "specs": ["web-w3c", "windows-fluent2", "macos-hig", "vux-linux", "android-m3", "ios-hig"],
            "commands": [
                {"command": "parameters.add", "params": {"name": "W", "expression": "120 mm"}},
                {"command": "parameters.add", "params": {"name": "H", "expression": "80 mm"}},
                {"command": "parameters.add", "params": {"name": "T", "expression": "8 mm"}},
                {"command": "solid.box", "params": {"length": "W", "width": "H", "height": "T", "center": [0, 0, 4], "body_name": "Panel"}},
                {"command": "solid.fillet", "params": {"edges": [[60, 40, 4], [-60, 40, 4], [60, -40, 4], [-60, -40, 4]], "radius": 8, "name": "CornerFillets"}},
                {"command": "solid.chamfer", "params": {"edges": [[0, 40, 8]], "distance": 1.5, "name": "TopBevel"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 2. LCARS 90-degree Swept Elbow (140 x 90 x 6 mm iconic Okuda L-frame with inner curve)
        {
            "id": "vux_prim_lcars_elbow",
            "title": "LCARS 90-Degree Elbow",
            "category": "lcars_primitive",
            "specs": ["lcars", "openxr-vr", "visionos-ar"],
            "commands": [
                {"command": "solid.box", "params": {"length": 44, "width": 90, "height": 6, "corner": [-70, -45, 0], "body_name": "LcarsElbow"}},
                {"command": "solid.box", "params": {"length": 140, "width": 26, "height": 6, "corner": [-70, 19, 0], "operation": "join", "name": "TopBar"}},
                {"command": "solid.fillet", "params": {"edges": [[-70, 45, 3]], "radius": 24, "name": "OuterElbowCurve"}},
                {"command": "solid.fillet", "params": {"edges": [[-26, 19, 3]], "radius": 12, "name": "InnerElbowCurve"}},
                {"command": "solid.fillet", "params": {"edges": [[70, 45, 3], [70, 19, 3]], "radius": 4, "name": "RightEndcap"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 3. Capsule Pill Button (100 x 32 x 10 mm ergonomic stadium pill)
        {
            "id": "vux_prim_capsule_pill",
            "title": "Capsule Pill Button",
            "category": "ui_primitive",
            "specs": ["ios-hig", "android-m3", "lcars", "visionos-ar", "wearable-watch"],
            "commands": [
                {"command": "sketch.create", "params": {"plane": "XY", "name": "PillSketch"}},
                {"command": "sketch.slot.overall", "params": {"p0": [-50, 0], "p1": [50, 0], "width": 32}},
                {"command": "sketch.finish", "params": {}},
                {"command": "solid.extrude", "params": {"distance": 10, "name": "PillBody"}},
                {"command": "solid.fillet", "params": {"edges": [[0, 16, 10]], "radius": 3.0, "name": "TopCrown"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 4. Torus Dial / HUD Reticle Ring (R=45 mm, r=6 mm + index pip)
        {
            "id": "vux_prim_torus_dial",
            "title": "Torus Dial & HUD Reticle",
            "category": "spatial_primitive",
            "specs": ["openxr-vr", "visionos-ar", "automotive-hmi", "wearable-watch", "lcars"],
            "commands": [
                {"command": "solid.torus", "params": {"major": 45, "minor": 6, "center": [0, 0, 6], "name": "MainRing"}},
                {"command": "solid.cylinder", "params": {"radius": 4, "height": 14, "base": [0, 45, 0], "operation": "join", "name": "NorthPip"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 5. Holo Spatial Pedestal Ring (R=70 mm stepped spatial stage ring)
        {
            "id": "vux_prim_holo_pedestal",
            "title": "Spatial Holo Pedestal",
            "category": "spatial_primitive",
            "specs": ["openxr-vr", "visionos-ar"],
            "commands": [
                {"command": "sketch.create", "params": {"plane": "XY", "name": "PedSketch"}},
                {"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": 70}},
                {"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": 56}},
                {"command": "sketch.finish", "params": {}},
                {"command": "solid.extrude", "params": {"distance": 12, "name": "OuterRing"}},
                {"command": "solid.chamfer", "params": {"edges": [[70, 0, 12], [56, 0, 12]], "distance": 2.5, "name": "HoloChamfer"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 6. Sculpted Tactile Keycap (24 x 24 x 12 mm tapered keycap with top finger dish)
        {
            "id": "vux_prim_tactile_keycap",
            "title": "Tactile Keycap Button",
            "category": "hardware_control",
            "specs": ["flipper-zero", "windows-fluent2", "macos-hig", "industrial-scada"],
            "commands": [
                {"command": "sketch.create", "params": {"plane": "XY", "name": "KeySketch"}},
                {"command": "sketch.rectangle.center", "params": {"center": [0, 0], "corner": [12, 12]}},
                {"command": "sketch.finish", "params": {}},
                {"command": "solid.extrude", "params": {"distance": 12, "taper": "-10 deg", "name": "KeyBody"}},
                {"command": "solid.fillet", "params": {"edges": [[10, 0, 12]], "radius": 1.8, "name": "KeyTopFillet"}},
                {"command": "solid.sphere", "params": {"radius": 18, "center": [0, 0, 28.5], "operation": "cut", "name": "FingerDish"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 7. Precision Slider Rail + Thumb Detent (110 x 24 x 8 mm)
        {
            "id": "vux_prim_slider_rail",
            "title": "Recessed Slider Rail",
            "category": "ui_primitive",
            "specs": ["web-w3c", "android-m3", "ios-hig", "windows-fluent2", "macos-hig", "vux-linux"],
            "commands": [
                {"command": "sketch.create", "params": {"plane": "XY", "name": "RailSketch"}},
                {"command": "sketch.slot.overall", "params": {"p0": [-55, 0], "p1": [55, 0], "width": 20}},
                {"command": "sketch.finish", "params": {}},
                {"command": "solid.extrude", "params": {"distance": 6, "name": "RailBase"}},
                {"command": "sketch.create", "params": {"plane": "XY", "offset": 6, "name": "GrooveSketch"}},
                {"command": "sketch.slot.overall", "params": {"p0": [-46, 0], "p1": [46, 0], "width": 8}},
                {"command": "sketch.finish", "params": {}},
                {"command": "solid.extrude", "params": {"distance": 3, "direction": "negative", "operation": "cut", "name": "TrackGroove"}},
                {"command": "solid.cylinder", "params": {"radius": 9, "height": 11, "base": [14, 0, 3], "operation": "join", "name": "SliderThumb"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 8. Knurled Rotary Encoder Knob (D=36 mm x 20 mm + pointer notch)
        {
            "id": "vux_prim_knob_encoder",
            "title": "Rotary Encoder Knob",
            "category": "hardware_control",
            "specs": ["automotive-hmi", "industrial-scada", "lcars", "wearable-watch"],
            "commands": [
                {"command": "solid.cylinder", "params": {"radius": 18, "height": 20, "base": [0, 0, 0], "body_name": "Knob"}},
                {"command": "solid.chamfer", "params": {"edges": [[18, 0, 20]], "distance": 2.0, "name": "TopChamfer"}},
                {"command": "solid.box", "params": {"length": 3, "width": 12, "height": 3, "center": [0, 10, 19.5], "operation": "cut", "name": "PointerGroove"}},
                {"command": "solid.cylinder", "params": {"radius": 1.6, "height": 18, "base": [18.4, 0, 0], "operation": "cut", "name": "KnurlFlute"}},
                {"command": "solid.pattern.circular", "params": {"features": ["KnurlFlute"], "axis": "Z", "count": 16, "name": "KnurlPattern"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 9. Curved XR/AR Spatial Visor Screen (cylindrical arc slab, R=180 mm, 60 deg arc, H=75 mm)
        {
            "id": "vux_prim_curved_visor",
            "title": "Curved XR Spatial Visor",
            "category": "spatial_primitive",
            "specs": ["openxr-vr", "visionos-ar", "automotive-hmi"],
            "commands": [
                {"command": "sketch.create", "params": {"plane": "XY", "name": "VisorArc"}},
                {"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": 180}},
                {"command": "sketch.circle.center", "params": {"center": [0, 0], "radius": 174}},
                {"command": "sketch.finish", "params": {}},
                {"command": "solid.extrude", "params": {"distance": 75, "name": "FullRing"}},
                {"command": "solid.box", "params": {"length": 400, "width": 400, "height": 90, "corner": [-200, -400, -5], "operation": "cut", "name": "TrimBack"}},
                {"command": "solid.box", "params": {"length": 200, "width": 220, "height": 90, "corner": [-280, -10, -5], "operation": "cut", "name": "TrimLeft"}},
                {"command": "solid.box", "params": {"length": 200, "width": 220, "height": 90, "corner": [80, -10, -5], "operation": "cut", "name": "TrimRight"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 10. Parametric Flipper Zero Hardware Enclosure (100 x 40 x 25 mm: LCD recess + 5-way D-Pad + OK + Back)
        {
            "id": "vux_prim_flipper_chassis",
            "title": "Flipper Zero Hardware Chassis",
            "category": "hardware_chassis",
            "specs": ["flipper-zero"],
            "commands": [
                {"command": "solid.box", "params": {"length": 100, "width": 40, "height": 22, "center": [0, 0, 11], "body_name": "FlipperChassis"}},
                {"command": "solid.fillet", "params": {"edges": [[50, 20, 11], [-50, 20, 11], [50, -20, 11], [-50, -20, 11]], "radius": 6, "name": "OuterCorners"}},
                {"command": "solid.fillet", "params": {"edges": [[0, 20, 22]], "radius": 2.2, "name": "TopEdge"}},
                # 128x64 1.4" LCD Bezel Recess on left half
                {"command": "solid.box", "params": {"length": 44, "width": 24, "height": 3, "center": [-18, 0, 21.5], "operation": "cut", "name": "LcdRecess"}},
                # 5-Way D-Pad Ring + Center OK Button on right side
                {"command": "solid.cylinder", "params": {"radius": 11.5, "height": 2.5, "base": [24, 2, 21.5], "operation": "join", "name": "DpadRing"}},
                {"command": "solid.cylinder", "params": {"radius": 4.2, "height": 3.5, "base": [24, 2, 21.5], "operation": "join", "name": "OkButton"}},
                # Back Button (bottom-right)
                {"command": "solid.cylinder", "params": {"radius": 3.6, "height": 2.5, "base": [39, -11, 21.5], "operation": "join", "name": "BackButton"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 11. Parametric Smartphone Chassis (76 x 154 x 8.5 mm with display recess & Dynamic Island bezel)
        {
            "id": "vux_prim_smartphone_chassis",
            "title": "Smartphone Handheld Chassis",
            "category": "hardware_chassis",
            "specs": ["android-m3", "ios-hig", "web-w3c"],
            "commands": [
                {"command": "solid.box", "params": {"length": 76, "width": 154, "height": 8.5, "center": [0, 0, 4.25], "body_name": "PhoneChassis"}},
                {"command": "solid.fillet", "params": {"edges": [[38, 77, 4.25], [-38, 77, 4.25], [38, -77, 4.25], [-38, -77, 4.25]], "radius": 11, "name": "PhoneCorners"}},
                {"command": "solid.box", "params": {"length": 68, "width": 144, "height": 1.2, "center": [0, 0, 8.2], "operation": "cut", "name": "DisplayRecess"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
        # 12. Parametric Ultrawide Desktop Monitor Chassis (220 x 135 x 12 mm + stand for VectorUX Linux / Windows)
        {
            "id": "vux_prim_monitor_chassis",
            "title": "Desktop Monitor Chassis",
            "category": "hardware_chassis",
            "specs": ["vux-linux", "windows-fluent2", "macos-hig", "linux-hig", "lcars", "web-w3c"],
            "commands": [
                {"command": "solid.box", "params": {"length": 220, "width": 135, "height": 10, "center": [0, 15, 5], "body_name": "Monitor"}},
                {"command": "solid.fillet", "params": {"edges": [[110, 82.5, 5], [-110, 82.5, 5], [110, -52.5, 5], [-110, -52.5, 5]], "radius": 4, "name": "BezelCorners"}},
                {"command": "solid.box", "params": {"length": 208, "width": 122, "height": 2.2, "center": [0, 15, 9.5], "operation": "cut", "name": "ScreenRecess"}},
                {"command": "solid.box", "params": {"length": 24, "width": 30, "height": 8, "center": [0, -64, 4], "operation": "join", "name": "StandNeck"}},
                {"command": "solid.box", "params": {"length": 96, "width": 16, "height": 6, "center": [0, -82, 3], "operation": "join", "name": "StandBase"}},
                {"command": "inspect.measure", "params": {"summary": True}},
            ],
        },
    ]


def main() -> int:
    if not SOLIDCRAFT_CLI.exists():
        print(f"ERROR: SolidCraft CLI not found at {SOLIDCRAFT_CLI}", file=sys.stderr)
        return 1

    OUT_DIR.mkdir(parents=True, exist_ok=True)
    specs = build_asset_specs()
    manifest_items = []

    with tempfile.TemporaryDirectory(prefix="vux_sc_") as tmpdir:
        tmp = Path(tmpdir)
        for spec in specs:
            aid = spec["id"]
            script_path = tmp / f"{aid}.json"
            tmp_sc = tmp / f"{aid}.sc"
            tmp_glb = tmp / f"{aid}.glb"
            tmp_obj = tmp / f"{aid}.obj"
            tmp_stl = tmp / f"{aid}.stl"
            sc_path = OUT_DIR / f"{aid}.sc"
            glb_path = OUT_DIR / f"{aid}.glb"
            obj_path = OUT_DIR / f"{aid}.obj"
            stl_path = OUT_DIR / f"{aid}.stl"
            json_out = tmp / f"{aid}_res.json"

            script_path.write_text(json.dumps({"commands": spec["commands"]}, indent=2), encoding="utf-8")

            cmd = [
                str(SOLIDCRAFT_CLI),
                "run",
                str(script_path),
                "--save", str(tmp_sc),
                "--out", str(tmp_glb),
                "--out", str(tmp_obj),
                "--out", str(tmp_stl),
                "--quality", "standard",
                "--results",
                "--json-out", str(json_out),
                "--quiet",
            ]
            proc = subprocess.run(cmd, capture_output=True, text=True)
            if proc.returncode != 0:
                print(f"FAILED {aid} (exit {proc.returncode}):", file=sys.stderr)
                print(proc.stdout, file=sys.stderr)
                print(proc.stderr, file=sys.stderr)
                if json_out.exists():
                    print(json_out.read_text(encoding="utf-8"), file=sys.stderr)
                return 1

            shutil.copy2(tmp_sc, sc_path)
            shutil.copy2(tmp_glb, glb_path)
            shutil.copy2(tmp_obj, obj_path)
            shutil.copy2(tmp_stl, stl_path)

            res_data = json.loads(json_out.read_text(encoding="utf-8"))
            measure = {}
            results_list = res_data if isinstance(res_data, list) else res_data.get("results", [])
            if results_list:
                last = results_list[-1]
                if isinstance(last, dict):
                    measure = last.get("result", last) if "bodies" not in last else last

            # Extract total volume & closed manifold count
            bodies = measure.get("bodies", [])
            total_vol = 0.0
            all_closed = True
            total_faces = 0
            bbox = None
            for b in bodies:
                total_vol += float(b.get("volume_mm3", b.get("volume", 0.0)) or 0.0)
                if b.get("closed") is False:
                    all_closed = False
                total_faces += int(b.get("faces", 0) or 0)
                if bbox is None and "bbox" in b:
                    bbox = b["bbox"]

            if total_vol <= 0.0:
                print(f"ERROR: {aid} produced non-positive volume: {measure}", file=sys.stderr)
                return 1

            item = {
                "id": aid,
                "title": spec["title"],
                "category": spec["category"],
                "specs": spec["specs"],
                "sc_path": str(sc_path.relative_to(REPO_ROOT)).replace("\\", "/"),
                "glb_path": str(glb_path.relative_to(REPO_ROOT)).replace("\\", "/"),
                "obj_path": str(obj_path.relative_to(REPO_ROOT)).replace("\\", "/"),
                "stl_path": str(stl_path.relative_to(REPO_ROOT)).replace("\\", "/"),
                "glb_bytes": glb_path.stat().st_size,
                "obj_bytes": obj_path.stat().st_size,
                "glb_sha256": sha256_file(glb_path),
                "obj_sha256": sha256_file(obj_path),
                "volume_mm3": round(total_vol, 3),
                "faces": total_faces,
                "bodies": len(bodies),
                "closed_manifold": all_closed,
                "bbox": bbox,
            }
            manifest_items.append(item)
            print(f"[OK] {aid:30s} vol={item['volume_mm3']:10.2f} mm3  faces={total_faces:3d}  glb={item['glb_bytes']:6d} B  closed={all_closed}")

    manifest_path = OUT_DIR / "artcraft_3d_manifest.json"
    manifest = {
        "schema_version": "vux-artcraft-3d/1.0",
        "generator": "ArtCraft SolidCraft CLI",
        "count": len(manifest_items),
        "primitives": manifest_items,
    }
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    print(f"\nBuilt {len(manifest_items)}/12 ArtCraft SolidCraft 3D primitives -> {manifest_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
