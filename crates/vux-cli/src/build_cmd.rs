#![forbid(unsafe_code)]
//! `vux build --platform <android|ios>` — Native Mobile Packaging & Sanitized Scaffold CLI
//! (`VUX-SPEC-14` §4.1.1, `R-09` & `R-14-04`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use vux_runtime::MobilePlatform;
use vux_studio_core::sanitize::{
    escape_xml_attr, escape_xml_text, sanitize_c_identifier, validate_identifier,
};

use crate::codec_io::{JsonVal, sha256_hex};

/// Generated mobile scaffold receipt returned by [`generate_mobile_scaffold`].
#[derive(Debug, Clone)]
pub struct MobileScaffoldReport {
    pub platform: MobilePlatform,
    pub target_triple: &'static str,
    pub app_name: String,
    pub crate_name: String,
    pub bundle_id: String,
    pub out_dir: PathBuf,
    pub files_written: Vec<(String, usize, String)>,
}

pub fn run_build_cli(args: &[String]) -> Result<u8, String> {
    if args.is_empty() || matches!(args[0].as_str(), "-h" | "--help" | "help") {
        print_build_usage();
        return Ok(0);
    }

    let platform_str = find_flag(args, &["--platform", "-p"])
        .ok_or("usage: vux build --platform <android|ios> --app <app.vuxdsl|dir> --out-dir <dir> [--bundle-id <id>] [--check] [--json]")?;
    let platform = match platform_str.to_ascii_lowercase().as_str() {
        "android" => MobilePlatform::Android,
        "ios" => MobilePlatform::Ios,
        other => {
            return Err(format!(
                "unsupported --platform '{other}' (expected android or ios)"
            ));
        }
    };

    let app_arg = find_flag(args, &["--app", "-a"])
        .ok_or("`vux build` requires --app <app.vuxdsl|dir>")?;
    let out_arg = find_flag(args, &["--out-dir", "-o"])
        .ok_or("`vux build` requires --out-dir <dir>")?;
    let out_dir = validate_safe_out_dir(Path::new(out_arg))?;
    let check_only = args.iter().any(|a| a == "--check");
    let want_json = args.iter().any(|a| a == "--json");

    let app_path = Path::new(app_arg);
    let raw_app_stem = app_path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("vux_mobile_app");
    let app_name = sanitize_c_identifier(raw_app_stem);
    validate_identifier(&app_name).map_err(|e| format!("invalid app identifier: {e}"))?;

    let bundle_id = match find_flag(args, &["--bundle-id"]) {
        Some(raw) => validate_bundle_id(raw)?.to_string(),
        None => format!("io.vectorux.{}", app_name.to_ascii_lowercase().replace('_', "")),
    };
    validate_bundle_id(&bundle_id)?;

    // Optional DSL source validation when --app points to an existing .vuxdsl file
    let mut dsl_entities = 0usize;
    let mut dsl_errors = 0usize;
    if app_path.is_file() && app_path.extension().and_then(|e| e.to_str()) == Some("vuxdsl") {
        let src = fs::read_to_string(app_path)
            .map_err(|e| format!("failed reading '{}': {e}", app_path.display()))?;
        let bundle = vux_dsl::compiler::compile_dsl(&src);
        dsl_entities = bundle.screens.values().map(|s| s.entities.len()).sum();
        dsl_errors = bundle
            .diagnostics
            .iter()
            .filter(|d| matches!(d.severity, vux_dsl::DslSeverity::Error))
            .count();
        if dsl_errors > 0 {
            return Err(format!(
                "VUX-DSL app '{}' failed validation with {} error(s)",
                app_path.display(),
                dsl_errors
            ));
        }
    }

    let report = generate_mobile_scaffold(platform, &app_name, &bundle_id, &out_dir, check_only)?;

    if want_json {
        let mut root = BTreeMap::new();
        root.insert(
            String::from("schema_version"),
            JsonVal::str_val("vux-mobile-build-scaffold/v1"),
        );
        root.insert(
            String::from("platform"),
            JsonVal::str_val(report.platform.as_str()),
        );
        root.insert(
            String::from("target_triple"),
            JsonVal::str_val(report.target_triple),
        );
        root.insert(String::from("app_name"), JsonVal::str_val(&report.app_name));
        root.insert(
            String::from("crate_name"),
            JsonVal::str_val(&report.crate_name),
        );
        root.insert(
            String::from("bundle_id"),
            JsonVal::str_val(&report.bundle_id),
        );
        root.insert(String::from("check_only"), JsonVal::Bool(check_only));
        root.insert(
            String::from("dsl_entities"),
            JsonVal::Uint(dsl_entities as u64),
        );
        root.insert(String::from("dsl_errors"), JsonVal::Uint(dsl_errors as u64));
        let files_arr: Vec<JsonVal> = report
            .files_written
            .iter()
            .map(|(rel, sz, sha)| {
                let mut fobj = BTreeMap::new();
                fobj.insert(String::from("path"), JsonVal::str_val(rel));
                fobj.insert(String::from("bytes"), JsonVal::Uint(*sz as u64));
                fobj.insert(String::from("sha256"), JsonVal::str_val(sha));
                JsonVal::from_obj(fobj)
            })
            .collect();
        root.insert(String::from("files"), JsonVal::Arr(files_arr));
        root.insert(String::from("passed"), JsonVal::Bool(true));
        let json = JsonVal::from_obj(root)
            .to_pretty_json()
            .map_err(|e| format!("json serialize error: {e:?}"))?;
        print!("{json}");
    } else {
        println!(
            "vux build ({} / {}): {} [{}] -> {} ({} files, check_only={})",
            report.platform.as_str(),
            report.target_triple,
            report.app_name,
            report.bundle_id,
            report.out_dir.display(),
            report.files_written.len(),
            check_only,
        );
    }
    Ok(0)
}

fn print_build_usage() {
    println!(
        "VectorUX Native Mobile Build & Scaffold CLI (`vux build`)\n\
         \n\
         USAGE:\n\
           vux build --platform <android|ios> --app <app.vuxdsl|dir> --out-dir <dir> [--bundle-id <com.org.app>] [--check] [--json]"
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

/// Validates a reverse-DNS bundle/application identifier (`[A-Za-z][A-Za-z0-9_]*(\.[A-Za-z][A-Za-z0-9_]*)+`)
/// rejecting quotes, angle brackets, path separators, whitespace, and XML/Gradle injection payloads (`R-09`).
pub fn validate_bundle_id(raw: &str) -> Result<&str, String> {
    if raw.is_empty() || raw.len() > 128 {
        return Err(format!("invalid --bundle-id length: {}", raw.len()));
    }
    let segments: Vec<&str> = raw.split('.').collect();
    if segments.len() < 2 {
        return Err(format!(
            "invalid --bundle-id '{raw}': expected reverse-DNS format like com.example.app"
        ));
    }
    for seg in segments {
        let mut chars = seg.chars();
        let Some(first) = chars.next() else {
            return Err(format!("invalid --bundle-id '{raw}': empty segment"));
        };
        if !first.is_ascii_alphabetic() {
            return Err(format!(
                "invalid --bundle-id '{raw}': segment '{seg}' must start with ASCII letter"
            ));
        }
        if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(format!(
                "invalid --bundle-id '{raw}': illegal character in segment '{seg}'"
            ));
        }
    }
    Ok(raw)
}

/// Rejects `..` parent traversal segments in `--out-dir` (`R-09`).
pub fn validate_safe_out_dir(path: &Path) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err(String::from("--out-dir must not be empty"));
    }
    for comp in path.components() {
        if matches!(comp, Component::ParentDir) {
            return Err(format!(
                "refusing --out-dir '{}' containing parent directory traversal ('..')",
                path.display()
            ));
        }
    }
    Ok(path.to_path_buf())
}

/// Generates sanitized, deterministic Android or iOS native mobile project scaffolding (`R-09`).
pub fn generate_mobile_scaffold(
    platform: MobilePlatform,
    app_name: &str,
    bundle_id: &str,
    out_dir: &Path,
    check_only: bool,
) -> Result<MobileScaffoldReport, String> {
    validate_identifier(app_name).map_err(|e| format!("invalid app_name: {e}"))?;
    validate_bundle_id(bundle_id)?;
    let _ = validate_safe_out_dir(out_dir)?;

    let crate_name = format!("vux_{}", app_name.to_ascii_lowercase());
    let xml_attr_app = escape_xml_attr(app_name);
    let xml_text_app = escape_xml_text(app_name);
    let xml_attr_bundle = escape_xml_attr(bundle_id);
    let xml_text_bundle = escape_xml_text(bundle_id);

    let templates: Vec<(&'static str, String)> = match platform {
        MobilePlatform::Android => vec![
            (
                "AndroidManifest.xml",
                format!(
                    "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
                     <manifest xmlns:android=\"http://schemas.android.com/apk/res/android\"\n\
                         package=\"{xml_attr_bundle}\">\n\
                       <uses-feature android:name=\"android.hardware.vulkan.level\" android:version=\"1\" android:required=\"false\" />\n\
                       <application android:label=\"{xml_attr_app}\" android:hasCode=\"false\">\n\
                         <activity android:name=\"android.app.NativeActivity\"\n\
                             android:label=\"{xml_attr_app}\"\n\
                             android:configChanges=\"orientation|screenSize|screenLayout|keyboardHidden\"\n\
                             android:windowSoftInputMode=\"adjustResize\"\n\
                             android:exported=\"true\">\n\
                           <meta-data android:name=\"android.app.lib_name\" android:value=\"{crate_name}\" />\n\
                           <intent-filter>\n\
                             <action android:name=\"android.intent.action.MAIN\" />\n\
                             <category android:name=\"android.intent.category.LAUNCHER\" />\n\
                           </intent-filter>\n\
                         </activity>\n\
                       </application>\n\
                     </manifest>\n"
                ),
            ),
            (
                "build.gradle.kts",
                format!(
                    "plugins {{\n\
                       id(\"com.android.application\") version \"8.7.3\"\n\
                     }}\n\n\
                     android {{\n\
                       namespace = \"{bundle_id}\"\n\
                       compileSdk = 35\n\
                       defaultConfig {{\n\
                         applicationId = \"{bundle_id}\"\n\
                         minSdk = 26\n\
                         targetSdk = 35\n\
                         versionCode = 1\n\
                         versionName = \"0.3.0\"\n\
                         ndk {{ abiFilters += listOf(\"arm64-v8a\") }}\n\
                       }}\n\
                     }}\n"
                ),
            ),
            (
                "Cargo.toml",
                format!(
                    "[package]\n\
                     name = \"{crate_name}\"\n\
                     version = \"0.3.0\"\n\
                     edition = \"2024\"\n\n\
                     [lib]\n\
                     crate-type = [\"cdylib\"]\n\n\
                     [dependencies]\n\
                     vux-runtime = {{ version = \"0.3.0\", default-features = false, features = [\"mobile-runtime\"] }}\n"
                ),
            ),
            (
                "src/lib.rs",
                format!(
                    "#![forbid(unsafe_code)]\n\
                     //! Generated VectorUX Android Mobile Bridge for `{app_name}` (`{bundle_id}`).\n\n\
                     use vux_runtime::{{MobileLifecycleEvent, MobilePlatform, MobileSurfaceRunner, SafeAreaInsets}};\n\
                     use vux_math::MotionProfile;\n\n\
                     pub fn create_mobile_runner(width: f32, height: f32) -> MobileSurfaceRunner {{\n\
                         let mut runner = MobileSurfaceRunner::new(MobilePlatform::Android, width, height, MotionProfile::Full);\n\
                         runner.handle_lifecycle(MobileLifecycleEvent::InsetsChanged(SafeAreaInsets::ANDROID_EDGE_TO_EDGE));\n\
                         runner\n\
                     }}\n"
                ),
            ),
        ],
        MobilePlatform::Ios => vec![
            (
                "Info.plist",
                format!(
                    "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
                     <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
                     <plist version=\"1.0\">\n\
                     <dict>\n\
                       <key>CFBundleDevelopmentRegion</key>\n\
                       <string>en</string>\n\
                       <key>CFBundleDisplayName</key>\n\
                       <string>{xml_text_app}</string>\n\
                       <key>CFBundleExecutable</key>\n\
                       <string>{xml_text_app}</string>\n\
                       <key>CFBundleIdentifier</key>\n\
                       <string>{xml_text_bundle}</string>\n\
                       <key>CFBundleName</key>\n\
                       <string>{xml_text_app}</string>\n\
                       <key>CFBundlePackageType</key>\n\
                       <string>APPL</string>\n\
                       <key>CFBundleShortVersionString</key>\n\
                       <string>0.3.0</string>\n\
                       <key>CFBundleVersion</key>\n\
                       <string>1</string>\n\
                       <key>UIRequiredDeviceCapabilities</key>\n\
                       <array><string>arm64</string><string>metal</string></array>\n\
                     </dict>\n\
                     </plist>\n"
                ),
            ),
            (
                "Project.yml",
                format!(
                    "name: {app_name}\n\
                     options:\n\
                       bundleIdPrefix: {bundle_id}\n\
                     targets:\n\
                       {app_name}:\n\
                         type: application\n\
                         platform: iOS\n\
                         deploymentTarget: \"16.0\"\n\
                         sources:\n\
                           - path: ios/VuxMetalHostView.swift\n\
                         settings:\n\
                           PRODUCT_BUNDLE_IDENTIFIER: {bundle_id}\n"
                ),
            ),
            (
                "ios/VuxMetalHostView.swift",
                format!(
                    "// Generated VectorUX iOS CAMetalLayer Host Bridge for {app_name} ({bundle_id})\n\
                     import UIKit\n\
                     import QuartzCore\n\n\
                     public final class VuxMetalHostView: UIView {{\n\
                         public override class var layerClass: AnyClass {{ CAMetalLayer.self }}\n\
                         public var metalLayer: CAMetalLayer {{ layer as! CAMetalLayer }}\n\
                     }}\n"
                ),
            ),
            (
                "Cargo.toml",
                format!(
                    "[package]\n\
                     name = \"{crate_name}\"\n\
                     version = \"0.3.0\"\n\
                     edition = \"2024\"\n\n\
                     [lib]\n\
                     crate-type = [\"staticlib\"]\n\n\
                     [dependencies]\n\
                     vux-runtime = {{ version = \"0.3.0\", default-features = false, features = [\"mobile-runtime\"] }}\n"
                ),
            ),
            (
                "src/lib.rs",
                format!(
                    "#![forbid(unsafe_code)]\n\
                     //! Generated VectorUX iOS Mobile Bridge for `{app_name}` (`{bundle_id}`).\n\n\
                     use vux_runtime::{{MobileLifecycleEvent, MobilePlatform, MobileSurfaceRunner, SafeAreaInsets}};\n\
                     use vux_math::MotionProfile;\n\n\
                     pub fn create_mobile_runner(width: f32, height: f32) -> MobileSurfaceRunner {{\n\
                         let mut runner = MobileSurfaceRunner::new(MobilePlatform::Ios, width, height, MotionProfile::Full);\n\
                         runner.handle_lifecycle(MobileLifecycleEvent::InsetsChanged(SafeAreaInsets::IPHONE_DYNAMIC_ISLAND));\n\
                         runner\n\
                     }}\n"
                ),
            ),
        ],
    };

    let mut files_written = Vec::with_capacity(templates.len());
    for (rel, content) in templates {
        let bytes = content.as_bytes();
        let digest = sha256_hex(bytes);
        if !check_only {
            let full = out_dir.join(rel);
            if let Some(parent) = full.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed creating '{}': {e}", parent.display()))?;
            }
            fs::write(&full, bytes)
                .map_err(|e| format!("failed writing '{}': {e}", full.display()))?;
        }
        files_written.push((rel.to_string(), bytes.len(), digest));
    }

    Ok(MobileScaffoldReport {
        platform,
        target_triple: platform.target_triple(),
        app_name: app_name.to_string(),
        crate_name,
        bundle_id: bundle_id.to_string(),
        out_dir: out_dir.to_path_buf(),
        files_written,
    })
}
