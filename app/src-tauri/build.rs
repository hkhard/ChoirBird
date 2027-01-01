fn main() {
    // PERF-04: Apple Music on the Mac goes through MusicKit, which is
    // Swift-only. The small Swift package swift/MusicBridge gives plain C
    // functions (src/apple_music.rs). Only when the target is a Mac: the
    // iPad uses MediaPlayer from Rust, and other hosts have no Swift.
    #[cfg(target_os = "macos")]
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=swift/MusicBridge/Package.swift");
        println!("cargo:rerun-if-changed=swift/MusicBridge/Sources");
        swift_rs::SwiftLinker::new("12.0")
            .with_package("MusicBridge", "swift/MusicBridge")
            .link();
        // The Swift concurrency runtime is named by @rpath: it lives in the
        // system since macOS 12. Without this the app does not start.
        println!("cargo:rustc-link-arg=-Wl,-rpath,/usr/lib/swift");
    }
    tauri_build::build()
}
