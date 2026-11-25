fn main() {
    // The generated window is built on the main thread, and in a debug
    // build its construction takes more than Windows' default 1 MiB main
    // stack once the window has the Kits view as well as the Characters view
    // ("thread 'main' has overflowed its stack" at start). Give the binary an
    // 8 MiB main stack, as Linux has by default.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
            Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:8388608"),
            Ok("gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"),
            _ => {}
        }
    }
    // Exported by tools-frontend-slint's build script (`links`).
    let ui = std::path::PathBuf::from(
        std::env::var_os("DEP_TOOLS_FRONTEND_SLINT_UI")
            .expect("tools-frontend-slint exports its Slint library"),
    );
    let config = slint_build::CompilerConfiguration::new()
        .with_library_paths(std::collections::HashMap::from([(
            "jethaforge".to_string(),
            ui,
        )]))
        .with_style("fluent".into());
    slint_build::compile_with_config("ui/app.slint", config).expect("compile the HouseCat UI");
}
