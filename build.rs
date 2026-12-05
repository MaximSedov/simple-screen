use base64::{engine::general_purpose::STANDARD, Engine};

fn main() {
    println!("cargo:rerun-if-changed=assets/logo.png");
    let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    let logo = STANDARD.encode(include_bytes!("assets/logo.png"));
    std::fs::write(
        output.join("logo-uri.txt"),
        format!("data:image/png;base64,{logo}"),
    )
    .unwrap();
    println!("cargo:rerun-if-changed=app-icon.rc");
    println!("cargo:rerun-if-changed=assets/simple-screen.ico");
    embed_resource::compile("app-icon.rc", embed_resource::NONE)
        .manifest_required()
        .expect("could not embed the Windows application icon");
    println!("cargo:rerun-if-changed=app.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("app.manifest");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
}
