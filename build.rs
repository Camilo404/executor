fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=windows/executor.rc");
    println!("cargo:rerun-if-changed=windows/executor.ico");
    #[cfg(windows)]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        embed_resource::compile("windows/executor.rc", embed_resource::NONE)
            .manifest_optional()
            .expect("no se pudo compilar windows/executor.rc");
    }
}
