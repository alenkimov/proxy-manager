#[cfg(windows)]
#[allow(dead_code)]
#[path = "src/icon.rs"]
mod icon;

fn main() {
    println!("cargo:rerun-if-changed=src/icon.rs");
    #[cfg(windows)]
    {
        let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
        let ico_path = out_dir.join("prism_switch.ico");
        let bytes = icon::build_ico_bytes();
        std::fs::write(&ico_path, bytes).expect("failed to write prism_switch.ico");

        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico_path.to_str().expect("valid UTF-8 ico path"));
        if let Err(e) = res.compile() {
            println!("cargo:warning=winresource skipped icon embedding: {e}");
        }
    }
}
