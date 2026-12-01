fn main() {
    // Watch the frontend directory: without this, Cargo does not notice
    // frontend-only changes and reuses the binary with STALE embedded assets.
    println!("cargo:rerun-if-changed=../src");
    tauri_build::build()
}
