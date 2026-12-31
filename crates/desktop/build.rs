fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=ui/icon.ico");
        winres::WindowsResource::new()
            .set_icon("ui/icon.ico")
            .set("ProductName", "AgentSweep")
            .set("FileDescription", "AgentSweep")
            .set("LegalCopyright", "Lucianum (@lucianumm) · MIT")
            .set("OriginalFilename", "AgentSweep.exe")
            .compile()
            .expect("Windows resources");
    }
}
