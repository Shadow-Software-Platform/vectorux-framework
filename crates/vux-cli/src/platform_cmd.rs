#![forbid(unsafe_code)]
//! `vux platform` & `vux bundle` CLI subcommands (`VUX-SPEC-12` Phase `P4.1`).

use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::time::Duration;

use vux_platform::{
    DaemonConfig, PROJECT_SCHEMA_VERSION, ProjectStore, diff_bundles, export_bundle, import_bundle,
    run_platform_daemon,
};

fn take_val<'a>(args: &'a [String], i: &mut usize) -> Result<&'a str, String> {
    if *i + 1 >= args.len() {
        return Err(format!("missing value for flag '{}'", args[*i]));
    }
    *i += 1;
    Ok(args[*i].as_str())
}

pub fn run_platform_cli(args: &[String]) -> Result<u8, String> {
    if args.iter().any(|a| matches!(a.as_str(), "-h" | "--help" | "help")) {
        println!(
            "usage:\n  \
             vux platform [--project <dir>] [--host 127.0.0.1] [--port 8787] [--studio-dir studio]\n  \
             vux platform init <dir> [--id <project_id>] [--name <title>]\n  \
             vux platform verify-wal <dir> [--recover]"
        );
        return Ok(0);
    }
    if let Some(sub) = args.first().map(String::as_str) {
        if sub == "init" {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| String::from("usage: vux platform init <dir>"))?;
            let mut id = String::from("vux_project");
            let mut name = String::from("VectorUX Project");
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--id" => id = take_val(args, &mut i)?.to_string(),
                    "--name" => name = take_val(args, &mut i)?.to_string(),
                    other => return Err(format!("unknown flag '{other}'")),
                }
                i += 1;
            }
            let store = ProjectStore::init(&dir, &id, &name).map_err(|e| e.to_string())?;
            let wal = store.verify_wal_chain().map_err(|e| e.to_string())?;
            println!(
                "{{\"status\":\"initialized\",\"project_id\":\"{id}\",\"wal_seq\":{},\"head_sha256\":\"{}\"}}",
                wal.last_seq, wal.head_sha256
            );
            return Ok(0);
        }
        if sub == "verify-wal" {
            let dir = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| String::from("usage: vux platform verify-wal <dir> [--recover]"))?;
            let recover = args.iter().any(|a| a == "--recover");
            let store = ProjectStore::open(&dir).map_err(|e| e.to_string())?;
            if recover {
                let rec = store.recover_from_crash().map_err(|e| e.to_string())?;
                println!(
                    "{{\"status\":\"recovered\",\"recovered_seq\":{},\"truncated_tail_bytes\":{},\"cleaned_tmp_files\":{},\"head_sha256\":\"{}\"}}",
                    rec.recovered_seq, rec.truncated_tail_bytes, rec.cleaned_tmp_files, rec.head_sha256
                );
            } else {
                let wal = store.verify_wal_chain().map_err(|e| e.to_string())?;
                println!(
                    "{{\"status\":\"valid\",\"record_count\":{},\"last_seq\":{},\"head_sha256\":\"{}\"}}",
                    wal.record_count, wal.last_seq, wal.head_sha256
                );
            }
            return Ok(0);
        }
    }

    let mut cfg = DaemonConfig::default();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--project" => cfg.project_dir = PathBuf::from(take_val(args, &mut i)?),
            "--host" => cfg.bind_host = take_val(args, &mut i)?.to_string(),
            "--port" => {
                let p = take_val(args, &mut i)?;
                cfg.port = p.parse::<u16>().map_err(|_| format!("invalid port '{p}'"))?;
            }
            "--studio-dir" => cfg.studio_dir = PathBuf::from(take_val(args, &mut i)?),
            other => return Err(format!("unknown flag '{other}'")),
        }
        i += 1;
    }
    run_platform_daemon(cfg).map_err(|e| e.to_string())?;
    Ok(0)
}

pub fn run_bundle_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        println!(
            "usage:\n  \
             vux bundle export <project_dir> -o|--out <out.vuxbundle> [--compat-export-v1]\n  \
             vux bundle import <in.vuxbundle> --out-dir <dest_dir> [--target-schema <N>] [--compat-export-v1]\n  \
             vux bundle diff <a.vuxbundle> <b.vuxbundle>\n  \
             vux bundle push <in.vuxbundle> --host 127.0.0.1 --port <P>\n  \
             vux bundle pull --host 127.0.0.1 --port <P> -o|--out <out.vuxbundle>"
        );
        return Ok(0);
    }
    match args[0].as_str() {
        "export" => {
            let proj = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| String::from("usage: vux bundle export <project_dir> -o <out.vuxbundle>"))?;
            let mut out_path: Option<PathBuf> = None;
            let mut compat_v1 = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "-o" | "--out" => out_path = Some(PathBuf::from(take_val(args, &mut i)?)),
                    "--compat-export-v1" => compat_v1 = true,
                    other => return Err(format!("unknown flag '{other}'")),
                }
                i += 1;
            }
            let out = out_path.ok_or_else(|| String::from("missing -o|--out <out.vuxbundle>"))?;
            let (bytes, rep) = export_bundle(&proj, compat_v1).map_err(|e| e.to_string())?;
            if let Some(parent) = out.parent()
                && !parent.as_os_str().is_empty()
            {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::write(&out, &bytes).map_err(|e| e.to_string())?;
            println!(
                "{{\"status\":\"exported\",\"schema_version\":{},\"entries\":{},\"compressed_bytes\":{},\"root_sha256\":\"{}\",\"bundle_sha256\":\"{}\"}}",
                rep.schema_version, rep.entry_count, rep.compressed_bytes, rep.root_sha256, rep.bundle_sha256
            );
            Ok(0)
        }
        "import" => {
            let in_file = args
                .get(1)
                .map(PathBuf::from)
                .ok_or_else(|| String::from("usage: vux bundle import <in.vuxbundle> --out-dir <dest_dir>"))?;
            let mut dest_dir: Option<PathBuf> = None;
            let mut target_schema = PROJECT_SCHEMA_VERSION;
            let mut compat_v1 = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--out-dir" | "-o" => dest_dir = Some(PathBuf::from(take_val(args, &mut i)?)),
                    "--target-schema" => {
                        let s = take_val(args, &mut i)?;
                        target_schema = s.parse::<u16>().map_err(|_| format!("invalid schema '{s}'"))?;
                    }
                    "--compat-export-v1" => compat_v1 = true,
                    other => return Err(format!("unknown flag '{other}'")),
                }
                i += 1;
            }
            let dest = dest_dir.ok_or_else(|| String::from("missing --out-dir <dest_dir>"))?;
            let bytes = fs::read(&in_file).map_err(|e| format!("read '{}': {e}", in_file.display()))?;
            let rep = import_bundle(&bytes, &dest, target_schema, compat_v1)
                .map_err(|e| e.to_string())?;
            println!(
                "{{\"status\":\"imported\",\"schema_version\":{},\"imported_files\":{},\"total_bytes_written\":{},\"root_sha256\":\"{}\"}}",
                rep.schema_version, rep.imported_files, rep.total_bytes_written, rep.root_sha256
            );
            Ok(0)
        }
        "diff" => {
            let a_p = args
                .get(1)
                .ok_or_else(|| String::from("usage: vux bundle diff <a.vuxbundle> <b.vuxbundle>"))?;
            let b_p = args
                .get(2)
                .ok_or_else(|| String::from("usage: vux bundle diff <a.vuxbundle> <b.vuxbundle>"))?;
            let a = fs::read(a_p).map_err(|e| format!("read '{a_p}': {e}"))?;
            let b = fs::read(b_p).map_err(|e| format!("read '{b_p}': {e}"))?;
            let d = diff_bundles(&a, &b).map_err(|e| e.to_string())?;
            println!(
                "{{\"added\":{},\"removed\":{},\"modified\":{},\"unchanged\":{}}}",
                d.added.len(),
                d.removed.len(),
                d.modified.len(),
                d.unchanged.len()
            );
            Ok(0)
        }
        "push" => {
            let in_file = args
                .get(1)
                .ok_or_else(|| String::from("usage: vux bundle push <in.vuxbundle> --host 127.0.0.1 --port <P>"))?;
            let mut host = String::from("127.0.0.1");
            let mut port = 8787u16;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--host" => host = take_val(args, &mut i)?.to_string(),
                    "--port" => {
                        let p = take_val(args, &mut i)?;
                        port = p.parse::<u16>().map_err(|_| format!("invalid port '{p}'"))?;
                    }
                    other => return Err(format!("unknown flag '{other}'")),
                }
                i += 1;
            }
            let payload = fs::read(in_file).map_err(|e| format!("read '{in_file}': {e}"))?;
            let mut s = TcpStream::connect((host.as_str(), port))
                .map_err(|e| format!("connect {host}:{port}: {e}"))?;
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let hdr = format!(
                "POST /api/bundle/import HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                payload.len()
            );
            s.write_all(hdr.as_bytes()).map_err(|e| e.to_string())?;
            s.write_all(&payload).map_err(|e| e.to_string())?;
            let mut resp = Vec::new();
            let _ = s.read_to_end(&mut resp);
            let txt = String::from_utf8_lossy(&resp);
            if !txt.starts_with("HTTP/1.1 200") {
                return Err(format!("bundle push rejected: {}", txt.lines().next().unwrap_or("")));
            }
            if let Some((_, body)) = txt.split_once("\r\n\r\n") {
                println!("{body}");
            }
            Ok(0)
        }
        "pull" => {
            let mut host = String::from("127.0.0.1");
            let mut port = 8787u16;
            let mut out_path: Option<PathBuf> = None;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--host" => host = take_val(args, &mut i)?.to_string(),
                    "--port" => {
                        let p = take_val(args, &mut i)?;
                        port = p.parse::<u16>().map_err(|_| format!("invalid port '{p}'"))?;
                    }
                    "-o" | "--out" => out_path = Some(PathBuf::from(take_val(args, &mut i)?)),
                    other => return Err(format!("unknown flag '{other}'")),
                }
                i += 1;
            }
            let out = out_path.ok_or_else(|| String::from("missing -o|--out <out.vuxbundle>"))?;
            let mut s = TcpStream::connect((host.as_str(), port))
                .map_err(|e| format!("connect {host}:{port}: {e}"))?;
            let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
            let hdr = format!(
                "POST /api/bundle/export HTTP/1.1\r\nHost: {host}:{port}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            s.write_all(hdr.as_bytes()).map_err(|e| e.to_string())?;
            let mut resp = Vec::new();
            let _ = s.read_to_end(&mut resp);
            let Some(pos) = resp.windows(4).position(|w| w == b"\r\n\r\n") else {
                return Err(String::from("malformed HTTP response during bundle pull"));
            };
            let hdr_txt = String::from_utf8_lossy(&resp[..pos]);
            if !hdr_txt.starts_with("HTTP/1.1 200") {
                return Err(format!("bundle pull failed: {}", hdr_txt.lines().next().unwrap_or("")));
            }
            let body = &resp[pos + 4..];
            fs::write(&out, body).map_err(|e| e.to_string())?;
            println!("{{\"status\":\"pulled\",\"bytes\":{},\"out\":\"{}\"}}", body.len(), out.display());
            Ok(0)
        }
        other => Err(format!("unknown bundle subcommand '{other}'")),
    }
}
