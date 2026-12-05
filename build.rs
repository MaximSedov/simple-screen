fn main() {
    println!("cargo:rerun-if-changed=assets/windows/app-icon.rc");
    println!("cargo:rerun-if-changed=assets/windows/simple-screen.ico");
    embed_resource::compile("assets/windows/app-icon.rc", embed_resource::NONE)
        .manifest_required()
        .expect("could not embed the Windows application icon");
    println!("cargo:rerun-if-changed=assets/windows/app.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/windows/app.manifest");
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
    }
}
