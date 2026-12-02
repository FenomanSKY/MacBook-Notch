// [Diubah oleh Gemini - 2026-11-28] Build script Tauri 2 untuk app crate Glass Island.
// [Diubah oleh Gemini - 2026-11-29] Satukan semua berkas izin ke permissions/ (hapus v6-permissions/).
fn main() {
    let manifest = std::env::var_os("CARGO_MANIFEST_DIR").expect("missing Cargo manifest directory");
    let preset_path = std::path::PathBuf::from(manifest).join("../edition.json");
    println!("cargo:rerun-if-changed={}", preset_path.display());
    println!("cargo:rerun-if-env-changed=GI_DEFAULT_LAYOUT");
    // Both snapshots may reuse a compiled build script from the same Cargo target directory.
    let preset = std::fs::read_to_string(preset_path).expect("missing edition.json");
    let preset: serde_json::Value =
        serde_json::from_str(&preset).expect("invalid edition.json");
    let preset_layout = match preset["edition"].as_str() {
        Some("drop-panels") => "bowl",
        Some("macbook-notch") => "macbook-notch",
        _ => panic!("edition.json must select drop-panels or macbook-notch"),
    };
    let layout = std::env::var("GI_DEFAULT_LAYOUT").unwrap_or_else(|_| preset_layout.into());
    assert!(matches!(layout.as_str(), "bowl" | "macbook-notch"),
        "GI_DEFAULT_LAYOUT must be bowl or macbook-notch");
    println!("cargo:rustc-env=GI_DEFAULT_LAYOUT={layout}");
    println!("cargo:rerun-if-changed=permissions");
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().permissions_path_pattern("./permissions/**/*.toml"),
    ))
    .expect("gagal membangun manifest aplikasi")
}
