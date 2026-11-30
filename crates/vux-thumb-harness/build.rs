fn main() {
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let p = std::path::Path::new(&manifest_dir);
        println!("cargo:rustc-link-search={}", p.display());
        if let Some(workspace_root) = p.parent().and_then(|q| q.parent()) {
            println!("cargo:rustc-link-search={}", workspace_root.display());
        }
    }
    println!("cargo:rerun-if-changed=link.x");
}
