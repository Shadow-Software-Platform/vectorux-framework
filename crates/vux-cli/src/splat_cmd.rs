#![forbid(unsafe_code)]
//! `vux splat <convert|inspect|fit2d|bench>` CLI subcommands (`ADR-13` & `ADR-14`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use vux_bsp::{DecodeBudget, VuxsView, encode_vuxs};
use vux_math::{Camera3D, GaussianSplat3D, LinearRgba, OklchColor, SplatRenderMode, Vec3, Viewport};
use vux_render::{CameraRig, SplatRenderInput, encode_rgba8_png, render_splats_rgba8};
use vux_runtime::{
    SplatCamera, SplatGpuCompositor, WgpuSplatRenderInput, render_splats_wgpu_offscreen,
};
use vux_splat::{
    CoordSystem, SplatCloud, SpzCoordinateSystem, VUX_GS2D_MAGIC_VERSION, compute_psnr_rgba8,
    decode_vux_gs2d_rgba8, deserialize_vux_gs2d, encode_vux_gs2d,
    parse_glb_khr_gaussian_splatting, parse_ply, parse_spz, serialize_vux_gs2d,
    write_glb_khr_gaussian_splatting, write_ply_binary, write_spz_v2, write_spz_v4,
};

use crate::codec_io::{JsonVal, sha256_hex};
use crate::datasets::DetRng;

pub fn run_splat_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_splat_usage();
        return Ok(0);
    }
    match args[0].as_str() {
        "convert" => cmd_convert(&args[1..]),
        "inspect" => cmd_inspect(&args[1..]),
        "fit2d" => cmd_fit2d(&args[1..]),
        "bench" => cmd_bench(&args[1..]),
        other => Err(format!(
            "unknown `vux splat` subcommand '{}' (expected convert|inspect|fit2d|bench)",
            other
        )),
    }
}

fn print_splat_usage() {
    println!(
        "VectorUX Gaussian Splat CLI (`vux splat`)\n\
         \n\
         SUBCOMMANDS:\n\
           vux splat convert <in.{{ply|spz|glb|vuxs}}> -o <out.{{ply|spz|glb|vuxs}}> [--coord rub|rdf]\n\
           vux splat inspect <in.{{ply|spz|glb|vuxs|vuxb}}>\n\
           vux splat fit2d [<in.ppm|in.rgba> | --synthetic] -o <out.vuxb> [--width W] [--height H] [--max-splats N] [--iters I] [--preview-png <out.png>]\n\
           vux splat bench [--splats N] [--width W] [--height H] [--warm-frames N] [-o|--out <report.json>] [--json]"
    );
}

fn find_flag<'a>(args: &'a [String], keys: &[&str]) -> Option<&'a str> {
    let mut i = 0;
    while i < args.len() {
        for &k in keys {
            if args[i] == k && i + 1 < args.len() {
                return Some(args[i + 1].as_str());
            }
            if let Some(rest) = args[i].strip_prefix(k)
                && let Some(val) = rest.strip_prefix('=')
            {
                return Some(val);
            }
        }
        i += 1;
    }
    None
}

fn positional_arg(args: &[String]) -> Option<&str> {
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if matches!(
            a,
            "-o" | "--out"
                | "--coord"
                | "--width"
                | "--height"
                | "--max-splats"
                | "--iters"
                | "--splats"
                | "--warm-frames"
                | "--preview-png"
        ) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        return Some(a);
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SplatFmt {
    Ply,
    Spz,
    Glb,
    Vuxs,
    VuxGs2d,
}

fn detect_format(path: &Path, bytes: &[u8]) -> Result<SplatFmt, String> {
    if bytes.starts_with(&VUX_GS2D_MAGIC_VERSION) {
        return Ok(SplatFmt::VuxGs2d);
    }
    if bytes.starts_with(b"VUXS") {
        return Ok(SplatFmt::Vuxs);
    }
    if bytes.starts_with(b"glTF") {
        return Ok(SplatFmt::Glb);
    }
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        return Ok(SplatFmt::Spz);
    }
    if bytes.starts_with(b"NGSP") {
        return Ok(SplatFmt::Spz);
    }
    if bytes.len() >= 4 {
        let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        if magic == 0xFD2F_B528 || (magic & 0xFFFF_FFF0) == 0x184D_2A50 {
            return Ok(SplatFmt::Spz);
        }
    }
    if bytes.starts_with(b"ply") {
        return Ok(SplatFmt::Ply);
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("ply") => Ok(SplatFmt::Ply),
        Some("spz") => Ok(SplatFmt::Spz),
        Some("glb") | Some("gltf") => Ok(SplatFmt::Glb),
        Some("vuxs") => Ok(SplatFmt::Vuxs),
        Some("vuxb") => Ok(SplatFmt::VuxGs2d),
        _ => Err(format!(
            "cannot detect splat format for '{}'",
            path.display()
        )),
    }
}

fn detect_out_format(path: &Path) -> Result<SplatFmt, String> {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .as_deref()
    {
        Some("ply") => Ok(SplatFmt::Ply),
        Some("spz") => Ok(SplatFmt::Spz),
        Some("glb") => Ok(SplatFmt::Glb),
        Some("vuxs") => Ok(SplatFmt::Vuxs),
        other => Err(format!(
            "unsupported output splat extension '{:?}' (expected .ply, .spz, .glb, or .vuxs)",
            other
        )),
    }
}

fn load_cloud(path: &Path, bytes: &[u8], coord: CoordSystem) -> Result<(SplatFmt, SplatCloud), String> {
    let fmt = detect_format(path, bytes)?;
    let budget = DecodeBudget::default();
    let cloud = match fmt {
        SplatFmt::Ply => {
            parse_ply(bytes, budget).map_err(|e| format!("PLY decode error: {e}"))?
        }
        SplatFmt::Spz => parse_spz(bytes, budget).map_err(|e| format!("SPZ decode error: {e}"))?,
        SplatFmt::Glb => parse_glb_khr_gaussian_splatting(bytes, budget)
            .map_err(|e| format!("GLB decode error: {e:?}"))?,
        SplatFmt::Vuxs => {
            let view =
                VuxsView::parse(bytes).map_err(|e| format!("VUXS parse error: {e:?}"))?;
            let splats = view
                .decode_all(&budget)
                .map_err(|e| format!("VUXS decode error: {e:?}"))?;
            SplatCloud::new(splats, Vec::new(), 0, coord)
                .map_err(|e| format!("SplatCloud build error: {e:?}"))?
        }
        SplatFmt::VuxGs2d => {
            return Err("input is a 2D Gaussian image (.vuxb VUX_GS2D); use `vux splat inspect`".into());
        }
    };
    Ok((fmt, cloud))
}

fn cmd_convert(args: &[String]) -> Result<u8, String> {
    let in_path = Path::new(
        positional_arg(args)
            .ok_or("usage: vux splat convert <in.{ply|spz|glb|vuxs}> -o <out.{ply|spz|glb|vuxs}> [--coord rub|rdf]")?,
    );
    let out_str =
        find_flag(args, &["-o", "--out"]).ok_or("`vux splat convert` requires -o <output_path>")?;
    let out_path = Path::new(out_str);
    let coord_flag = find_flag(args, &["--coord"]);
    let coord = match coord_flag {
        Some("rdf") | Some("RDF") => CoordSystem::Rdf,
        _ => CoordSystem::Rub,
    };
    let spz_coord = coord_flag
        .and_then(SpzCoordinateSystem::from_name)
        .unwrap_or(SpzCoordinateSystem::Rub);
    let use_spz_v4 = args.iter().any(|a| a == "--v4");

    let bytes =
        fs::read(in_path).map_err(|e| format!("failed reading '{}': {e}", in_path.display()))?;
    let t0 = Instant::now();
    let (in_fmt, cloud) = load_cloud(in_path, &bytes, coord)?;
    let out_fmt = detect_out_format(out_path)?;
    let out_bytes = match out_fmt {
        SplatFmt::Ply => {
            write_ply_binary(&cloud).map_err(|e| format!("PLY encode error: {e:?}"))?
        }
        SplatFmt::Spz => {
            if use_spz_v4 {
                write_spz_v4(&cloud, spz_coord).map_err(|e| format!("SPZ v4 encode error: {e}"))?
            } else {
                write_spz_v2(&cloud, 12).map_err(|e| format!("SPZ encode error: {e}"))?
            }
        }
        SplatFmt::Glb => write_glb_khr_gaussian_splatting(&cloud)
            .map_err(|e| format!("GLB encode error: {e:?}"))?,
        SplatFmt::Vuxs => {
            encode_vuxs(&cloud.splats).map_err(|e| format!("VUXS encode error: {e:?}"))?
        }
        SplatFmt::VuxGs2d => unreachable!(),
    };
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
    }
    fs::write(out_path, &out_bytes)
        .map_err(|e| format!("failed writing '{}': {e}", out_path.display()))?;
    let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
    let out_sha = sha256_hex(&out_bytes);
    println!(
        "converted {:?} -> {:?}: {} splats (sh_degree={}), {} B -> {} B ({:.2}x ratio) in {:.2} ms [sha256={}..]",
        in_fmt,
        out_fmt,
        cloud.splats.len(),
        cloud.sh_degree,
        bytes.len(),
        out_bytes.len(),
        (bytes.len() as f64) / (out_bytes.len().max(1) as f64),
        elapsed_ms,
        &out_sha[..16]
    );
    Ok(0)
}

fn cmd_inspect(args: &[String]) -> Result<u8, String> {
    let in_path = Path::new(
        positional_arg(args)
            .ok_or("usage: vux splat inspect <in.{ply|spz|glb|vuxs|vuxb}>")?,
    );
    let bytes =
        fs::read(in_path).map_err(|e| format!("failed reading '{}': {e}", in_path.display()))?;
    let sha = sha256_hex(&bytes);
    let fmt = detect_format(in_path, &bytes)?;
    if fmt == SplatFmt::VuxGs2d {
        let asset = deserialize_vux_gs2d(&bytes, DecodeBudget::default())
            .map_err(|e| format!("VUX_GS2D decode error: {e:?}"))?;
        println!("Format:     VUX_GS2D (.vuxb 2D Gaussian Image)");
        println!("File:       {} ({} B)", in_path.display(), bytes.len());
        println!("Dimensions: {}x{}", asset.width, asset.height);
        println!("Splats 2D:  {}", asset.splats.len());
        println!("BG Linear:  [{:.4}, {:.4}, {:.4}]", asset.bg_linear[0], asset.bg_linear[1], asset.bg_linear[2]);
        println!("SHA-256:    {sha}");
        return Ok(0);
    }

    if fmt == SplatFmt::Vuxs {
        let view = VuxsView::parse(&bytes).map_err(|e| format!("VUXS parse error: {e:?}"))?;
        println!("Format:     VUXS (VectorUX Spatial BSP Splat Stream)");
        println!("File:       {} ({} B)", in_path.display(), bytes.len());
        println!("Splats 3D:  {}", view.splat_count());
        println!("LOD Tiers:  {}", view.lod_count());
        println!("SHA-256:    {sha}");
        return Ok(0);
    }

    let (_, cloud) = load_cloud(in_path, &bytes, CoordSystem::Rub)?;
    let (mut min_c, mut max_c) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for s in &cloud.splats {
        min_c[0] = min_c[0].min(s.center.x);
        min_c[1] = min_c[1].min(s.center.y);
        min_c[2] = min_c[2].min(s.center.z);
        max_c[0] = max_c[0].max(s.center.x);
        max_c[1] = max_c[1].max(s.center.y);
        max_c[2] = max_c[2].max(s.center.z);
    }
    println!("Format:     {fmt:?}");
    println!("File:       {} ({} B)", in_path.display(), bytes.len());
    println!("Splats 3D:  {}", cloud.splats.len());
    println!("SH Degree:  {} ({} floats)", cloud.sh_degree, cloud.sh_coeffs.len());
    if !cloud.splats.is_empty() {
        println!(
            "AABB Min:   [{:.4}, {:.4}, {:.4}]",
            min_c[0], min_c[1], min_c[2]
        );
        println!(
            "AABB Max:   [{:.4}, {:.4}, {:.4}]",
            max_c[0], max_c[1], max_c[2]
        );
    }
    println!("SHA-256:    {sha}");
    Ok(0)
}

pub(crate) fn generate_synthetic_rgba8(width: u32, height: u32) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
    let wf = width.max(1) as f64;
    let hf = height.max(1) as f64;
    for y in 0..height {
        for x in 0..width {
            let u = (x as f64 + 0.5) / wf;
            let v = (y as f64 + 0.5) / hf;
            let dx = u - 0.5;
            let dy = v - 0.5;
            let r2 = dx * dx + dy * dy;
            let glow = (-r2 * 10.0).exp();
            let ring = (-((r2.sqrt() - 0.30).powi(2)) * 260.0).exp();
            let r = (24.0 + 185.0 * u * (1.0 - 0.3 * v) + 46.0 * ring).clamp(0.0, 255.0) as u8;
            let g = (30.0 + 175.0 * glow + 40.0 * v).clamp(0.0, 255.0) as u8;
            let b = (42.0 + 180.0 * (1.0 - u) * (0.4 + 0.6 * v) + 55.0 * ring)
                .clamp(0.0, 255.0) as u8;
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
    }
    rgba
}

fn parse_ppm_p6(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    let mut i = 0usize;
    let skip_ws_and_comments = |idx: &mut usize| {
        while *idx < bytes.len() {
            if bytes[*idx].is_ascii_whitespace() {
                *idx += 1;
            } else if bytes[*idx] == b'#' {
                while *idx < bytes.len() && bytes[*idx] != b'\n' {
                    *idx += 1;
                }
            } else {
                break;
            }
        }
    };
    let next_tok = |idx: &mut usize| -> Result<String, String> {
        skip_ws_and_comments(idx);
        let start = *idx;
        while *idx < bytes.len() && !bytes[*idx].is_ascii_whitespace() && bytes[*idx] != b'#' {
            *idx += 1;
        }
        if *idx == start {
            return Err("unexpected EOF in PPM header".into());
        }
        String::from_utf8(bytes[start..*idx].to_vec()).map_err(|_| "invalid UTF-8 in PPM header".into())
    };
    let magic = next_tok(&mut i)?;
    if magic != "P6" {
        return Err(format!("expected P6 PPM magic, got '{magic}'"));
    }
    let w: u32 = next_tok(&mut i)?.parse().map_err(|_| "bad PPM width")?;
    let h: u32 = next_tok(&mut i)?.parse().map_err(|_| "bad PPM height")?;
    let maxval: u32 = next_tok(&mut i)?.parse().map_err(|_| "bad PPM maxval")?;
    if maxval != 255 {
        return Err(format!("unsupported PPM maxval {maxval} (expected 255)"));
    }
    if i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let need = (w as usize) * (h as usize) * 3;
    if bytes.len().saturating_sub(i) < need {
        return Err("truncated PPM pixel payload".into());
    }
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for px in bytes[i..i + need].as_chunks::<3>().0 {
        rgba.extend_from_slice(&[px[0], px[1], px[2], 255]);
    }
    Ok((w, h, rgba))
}

fn cmd_fit2d(args: &[String]) -> Result<u8, String> {
    let synthetic = args.iter().any(|a| a == "--synthetic");
    let out_str =
        find_flag(args, &["-o", "--out"]).ok_or("`vux splat fit2d` requires -o <out.vuxb>")?;
    let max_splats: usize = find_flag(args, &["--max-splats"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(256);
    let iters: usize = find_flag(args, &["--iters"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(50);

    let (w, h, rgba) = if synthetic {
        let w = find_flag(args, &["--width"])
            .and_then(|s| s.parse().ok())
            .unwrap_or(64u32);
        let h = find_flag(args, &["--height"])
            .and_then(|s| s.parse().ok())
            .unwrap_or(64u32);
        (w, h, generate_synthetic_rgba8(w, h))
    } else {
        let in_path = Path::new(
            positional_arg(args)
                .ok_or("usage: vux splat fit2d [<in.ppm|in.rgba> | --synthetic] -o <out.vuxb>")?,
        );
        let raw = fs::read(in_path)
            .map_err(|e| format!("failed reading '{}': {e}", in_path.display()))?;
        if raw.starts_with(b"P6") {
            parse_ppm_p6(&raw)?
        } else {
            let w: u32 = find_flag(args, &["--width"])
                .and_then(|s| s.parse().ok())
                .ok_or("raw .rgba input requires --width <W> and --height <H>")?;
            let h: u32 = find_flag(args, &["--height"])
                .and_then(|s| s.parse().ok())
                .ok_or("raw .rgba input requires --width <W> and --height <H>")?;
            if raw.len() != (w as usize) * (h as usize) * 4 {
                return Err(format!(
                    "raw .rgba byte length {} != {}*{}*4",
                    raw.len(),
                    w,
                    h
                ));
            }
            (w, h, raw)
        }
    };

    let t0 = Instant::now();
    let asset =
        encode_vux_gs2d(&rgba, w, h, max_splats, iters).map_err(|e| format!("fit2d error: {e:?}"))?;
    let recon = decode_vux_gs2d_rgba8(&asset).map_err(|e| format!("decode2d error: {e:?}"))?;
    let psnr_db =
        compute_psnr_rgba8(&rgba, &recon).map_err(|e| format!("psnr error: {e:?}"))?;
    let encoded = serialize_vux_gs2d(&asset).map_err(|e| format!("serialize error: {e:?}"))?;
    let _roundtrip = deserialize_vux_gs2d(&encoded, DecodeBudget::default())
        .map_err(|e| format!("roundtrip verify error: {e:?}"))?;
    let out_path = Path::new(out_str);
    if let Some(parent) = out_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
    }
    fs::write(out_path, &encoded)
        .map_err(|e| format!("failed writing '{}': {e}", out_path.display()))?;

    if let Some(png_str) = find_flag(args, &["--preview-png"]) {
        let png = encode_rgba8_png(&recon, w, h).map_err(|e| format!("png encode error: {e:?}"))?;
        fs::write(png_str, &png).map_err(|e| format!("failed writing '{png_str}': {e}"))?;
    }

    println!(
        "fit2d {}x{}: {} splats ({} iters) -> {} B, PSNR={:.3} dB in {:.2} ms [sha256={}..]",
        w,
        h,
        asset.splats.len(),
        iters,
        encoded.len(),
        psnr_db,
        t0.elapsed().as_secs_f64() * 1000.0,
        &sha256_hex(&encoded)[..16]
    );
    Ok(0)
}

pub(crate) fn make_deterministic_splats(count: usize, seed: u64) -> Vec<GaussianSplat3D> {
    let mut rng = DetRng::new(seed);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let px = (rng.next_f64_01() - 0.5) * 2.4;
        let py = (rng.next_f64_01() - 0.5) * 1.8;
        let pz = (rng.next_f64_01() - 0.5) * 2.0;
        let sx = 0.06 + rng.next_f64_01() * 0.14;
        let sy = 0.06 + rng.next_f64_01() * 0.14;
        let sz = 0.06 + rng.next_f64_01() * 0.14;
        let qw = 0.5 + rng.next_f64_01();
        let qx = rng.next_f64_01() - 0.5;
        let qy = rng.next_f64_01() - 0.5;
        let qz = rng.next_f64_01() - 0.5;
        let l = 0.35 + rng.next_f64_01() * 0.55;
        let c = 0.06 + rng.next_f64_01() * 0.12;
        let h = rng.next_f64_01() * core::f64::consts::TAU;
        let op = 0.45 + rng.next_f64_01() * 0.5;
        if let Ok(sp) = GaussianSplat3D::new_normalized(
            Vec3::new(px, py, pz),
            Vec3::new(sx, sy, sz),
            [qw, qx, qy, qz],
            op,
            OklchColor::new(l, c, h, 1.0),
            0,
            0,
            (i % 4) as u32,
        ) {
            out.push(sp);
        }
    }
    out
}

fn cmd_bench(args: &[String]) -> Result<u8, String> {
    let count: usize = find_flag(args, &["--splats"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(256);
    let w: u32 = find_flag(args, &["--width"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(160);
    let h: u32 = find_flag(args, &["--height"])
        .and_then(|s| s.parse().ok())
        .unwrap_or(120);
    let warm_frames: Option<u32> = find_flag(args, &["--warm-frames"])
        .and_then(|s| s.parse().ok());
    let want_json = args.iter().any(|a| a == "--json");

    let splats = make_deterministic_splats(count, 0x5655_5853_504c_4154);

    if let Some(wf) = warm_frames
        && wf > 0
    {
        let receipt = SplatGpuCompositor::bench_warm_throughput(&splats, w, h, 5, wf)?;
        let mut obj = BTreeMap::new();
        obj.insert(
            String::from("schema_version"),
            JsonVal::str_val(&receipt.schema_version),
        );
        obj.insert(
            String::from("gate_id"),
            JsonVal::str_val("VUX-SPEC-13-P3-SPLAT-100K-WARM-THROUGHPUT"),
        );
        obj.insert(
            String::from("adapter_name"),
            JsonVal::str_val(&receipt.adapter_name),
        );
        obj.insert(
            String::from("backend"),
            JsonVal::str_val(&receipt.backend),
        );
        obj.insert(
            String::from("splat_count"),
            JsonVal::Uint(receipt.splat_count as u64),
        );
        obj.insert(String::from("width"), JsonVal::Uint(receipt.width as u64));
        obj.insert(String::from("height"), JsonVal::Uint(receipt.height as u64));
        obj.insert(
            String::from("warmup_frames"),
            JsonVal::Uint(receipt.warmup_frames as u64),
        );
        obj.insert(
            String::from("measure_frames"),
            JsonVal::Uint(receipt.measure_frames as u64),
        );
        obj.insert(
            String::from("cold_init_ms"),
            JsonVal::Float((receipt.cold_init_ms * 1000.0).round() / 1000.0),
        );
        obj.insert(
            String::from("upload_ms"),
            JsonVal::Float((receipt.upload_ms * 1000.0).round() / 1000.0),
        );
        obj.insert(
            String::from("warm_p50_ms"),
            JsonVal::Float((receipt.warm_p50_ms * 1000.0).round() / 1000.0),
        );
        obj.insert(
            String::from("warm_p95_ms"),
            JsonVal::Float((receipt.warm_p95_ms * 1000.0).round() / 1000.0),
        );
        obj.insert(
            String::from("warm_p99_ms"),
            JsonVal::Float((receipt.warm_p99_ms * 1000.0).round() / 1000.0),
        );
        obj.insert(
            String::from("warm_mean_ms"),
            JsonVal::Float((receipt.warm_mean_ms * 1000.0).round() / 1000.0),
        );
        obj.insert(
            String::from("effective_fps_p50"),
            JsonVal::Float((receipt.effective_fps_p50 * 100.0).round() / 100.0),
        );
        obj.insert(
            String::from("effective_fps_p95"),
            JsonVal::Float((receipt.effective_fps_p95 * 100.0).round() / 100.0),
        );
        obj.insert(
            String::from("radix_dispatches"),
            JsonVal::Uint(receipt.radix_dispatches as u64),
        );
        obj.insert(
            String::from("z_buffer_bytes"),
            JsonVal::Uint(receipt.z_buffer_bytes as u64),
        );
        obj.insert(
            String::from("final_non_bg_pixels"),
            JsonVal::Uint(receipt.final_non_bg_pixels),
        );
        obj.insert(
            String::from("final_frame_sha256"),
            JsonVal::str_val(&receipt.final_frame_sha256),
        );
        obj.insert(String::from("passed"), JsonVal::Bool(receipt.passed));
        let json_str = JsonVal::from_obj(obj)
            .to_pretty_json()
            .map_err(|e| format!("json serialize error: {e:?}"))?;

        if let Some(out_json) = find_flag(args, &["-o", "--out"]) {
            let p = Path::new(out_json);
            if let Some(parent) = p.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| format!("mkdir failed: {e}"))?;
            }
            fs::write(p, json_str.as_bytes())
                .map_err(|e| format!("failed writing '{out_json}': {e}"))?;
        }
        if want_json {
            print!("{json_str}");
        } else {
            println!(
                "vux splat bench (warm): {} splats @ {}x{} | adapter={} ({}) | cold_init={:.2} ms upload={:.2} ms | warm p50={:.3} ms ({:.1} FPS) p95={:.3} ms ({:.1} FPS) p99={:.3} ms | radix={} z_buf=0 B non_bg_px={}",
                receipt.splat_count,
                receipt.width,
                receipt.height,
                receipt.adapter_name,
                receipt.backend,
                receipt.cold_init_ms,
                receipt.upload_ms,
                receipt.warm_p50_ms,
                receipt.effective_fps_p50,
                receipt.warm_p95_ms,
                receipt.effective_fps_p95,
                receipt.warm_p99_ms,
                receipt.radix_dispatches,
                receipt.final_non_bg_pixels,
            );
        }
        return Ok(if receipt.passed { 0 } else { 1 });
    }
    let cam = Camera3D {
        eye: Vec3::new(0.0, 0.4, 4.2),
        target: Vec3::ZERO,
        up: Vec3::Y,
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 100.0,
        zoom: 1.0,
        orthographic: false,
    };
    let vp = Viewport::new(w, h, 1.0, 24);
    let rig = CameraRig::from_camera(cam, vp).map_err(|e| format!("camera rig error: {e:?}"))?;
    let bg = LinearRgba::new(0.02, 0.03, 0.05, 1.0);

    let t_vuxs = Instant::now();
    let vuxs_bytes = encode_vuxs(&splats).map_err(|e| format!("encode_vuxs error: {e:?}"))?;
    let vuxs_ms = t_vuxs.elapsed().as_secs_f64() * 1000.0;

    let cloud = SplatCloud::new(splats.clone(), Vec::new(), 0, CoordSystem::Rub)
        .map_err(|e| format!("SplatCloud error: {e:?}"))?;
    let ply_bytes = write_ply_binary(&cloud).map_err(|e| format!("PLY error: {e:?}"))?;
    let spz_bytes = write_spz_v2(&cloud, 12).map_err(|e| format!("SPZ error: {e}"))?;
    let glb_bytes = write_glb_khr_gaussian_splatting(&cloud).map_err(|e| format!("GLB error: {e:?}"))?;

    let cpu_inp = SplatRenderInput::new(
        &splats,
        &[],
        SplatRenderMode::Radiance3D,
        rig,
        vp,
        bg,
    );
    let t_cpu = Instant::now();
    let (cpu_rgba, cpu_drawn) =
        render_splats_rgba8(&cpu_inp).map_err(|e| format!("CPU splat render error: {e:?}"))?;
    let cpu_ms = t_cpu.elapsed().as_secs_f64() * 1000.0;

    let cam_spec = SplatCamera {
        eye: [0.0, 0.4, 4.2],
        target: [0.0, 0.0, 0.0],
        up: [0.0, 1.0, 0.0],
        fov_y_rad: core::f64::consts::FRAC_PI_3,
        z_near: 0.1,
        z_far: 100.0,
        orthographic: false,
    };
    let gpu_inp =
        WgpuSplatRenderInput::new(&splats, &[], SplatRenderMode::Radiance3D, cam_spec, w, h, bg);
    let t_gpu = Instant::now();
    let gpu_res = render_splats_wgpu_offscreen(&gpu_inp);
    let gpu_ms = t_gpu.elapsed().as_secs_f64() * 1000.0;

    let (gpu_adapter, gpu_psnr) = match gpu_res {
        Ok(out) => {
            let psnr = compute_psnr_rgba8(&cpu_rgba, &out.rgba8).unwrap_or(0.0);
            (format!("{} ({})", out.adapter.name, out.adapter.backend), Some(psnr))
        }
        Err(e) => (format!("unavailable ({e})"), None),
    };

    println!(
        "vux splat bench: {} splats @ {}x{} | PLY={} B, SPZ={} B ({:.2}x), GLB={} B, VUXS={} B ({:.2} ms)",
        splats.len(),
        w,
        h,
        ply_bytes.len(),
        spz_bytes.len(),
        (ply_bytes.len() as f64) / (spz_bytes.len().max(1) as f64),
        glb_bytes.len(),
        vuxs_bytes.len(),
        vuxs_ms,
    );
    println!(
        "  CPU det_f64: drawn={} in {:.2} ms | wgpu 30: {} | parity PSNR={}",
        cpu_drawn,
        cpu_ms,
        gpu_adapter,
        gpu_psnr
            .map(|p| format!("{p:.2} dB"))
            .unwrap_or_else(|| String::from("N/A")),
    );

    if let Some(out_json) = find_flag(args, &["-o", "--out"]) {
        let mut obj = BTreeMap::new();
        obj.insert(String::from("splat_count"), JsonVal::Uint(splats.len() as u64));
        obj.insert(String::from("viewport"), JsonVal::str_val(format!("{w}x{h}")));
        obj.insert(String::from("ply_bytes"), JsonVal::Uint(ply_bytes.len() as u64));
        obj.insert(String::from("spz_bytes"), JsonVal::Uint(spz_bytes.len() as u64));
        obj.insert(String::from("glb_bytes"), JsonVal::Uint(glb_bytes.len() as u64));
        obj.insert(String::from("vuxs_bytes"), JsonVal::Uint(vuxs_bytes.len() as u64));
        obj.insert(String::from("cpu_drawn"), JsonVal::Uint(cpu_drawn as u64));
        obj.insert(String::from("cpu_ms"), JsonVal::Float(cpu_ms));
        obj.insert(String::from("wgpu_adapter"), JsonVal::str_val(gpu_adapter));
        if let Some(p) = gpu_psnr {
            obj.insert(String::from("wgpu_psnr_db"), JsonVal::Float(p));
            obj.insert(String::from("wgpu_ms"), JsonVal::Float(gpu_ms));
        }
        let json_str = JsonVal::from_obj(obj)
            .to_pretty_json()
            .map_err(|e| format!("json serialize error: {e:?}"))?;
        fs::write(out_json, json_str.as_bytes())
            .map_err(|e| format!("failed writing '{out_json}': {e}"))?;
    }

    Ok(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splat_cli_convert_inspect_fit2d_roundtrip() {
        let dir = std::env::temp_dir().join("vux_cli_splat_cmd_test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let splats = make_deterministic_splats(16, 42);
        let cloud = SplatCloud::new(splats, Vec::new(), 0, CoordSystem::Rub).unwrap();
        let ply_path = dir.join("in.ply");
        let spz_path = dir.join("mid.spz");
        let glb_path = dir.join("mid.glb");
        let vuxs_path = dir.join("out.vuxs");
        let vuxb_path = dir.join("fit2d.vuxb");
        fs::write(&ply_path, write_ply_binary(&cloud).unwrap()).unwrap();

        for (src, dst) in [
            (&ply_path, &spz_path),
            (&spz_path, &glb_path),
            (&glb_path, &vuxs_path),
        ] {
            let args = vec![
                String::from("convert"),
                src.to_string_lossy().into_owned(),
                String::from("-o"),
                dst.to_string_lossy().into_owned(),
            ];
            assert_eq!(run_splat_cli(&args).unwrap(), 0);
            let inspect_args = vec![
                String::from("inspect"),
                dst.to_string_lossy().into_owned(),
            ];
            assert_eq!(run_splat_cli(&inspect_args).unwrap(), 0);
        }

        let fit_args = vec![
            String::from("fit2d"),
            String::from("--synthetic"),
            String::from("--width"),
            String::from("32"),
            String::from("--height"),
            String::from("32"),
            String::from("--max-splats"),
            String::from("64"),
            String::from("--iters"),
            String::from("30"),
            String::from("-o"),
            vuxb_path.to_string_lossy().into_owned(),
        ];
        assert_eq!(run_splat_cli(&fit_args).unwrap(), 0);
        assert_eq!(
            run_splat_cli(&[
                String::from("inspect"),
                vuxb_path.to_string_lossy().into_owned()
            ])
            .unwrap(),
            0
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
