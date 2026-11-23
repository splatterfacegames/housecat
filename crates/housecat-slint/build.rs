fn main() {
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
