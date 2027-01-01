// swift-tools-version:5.9
// PERF-04: the Mac's way to Apple Music. MusicKit is Swift-only, so this
// small static library gives the Rust side plain C functions
// (src/apple_music.rs, linked by build.rs through swift-rs).
import PackageDescription

let package = Package(
    name: "MusicBridge",
    platforms: [.macOS(.v12)],
    products: [
        .library(name: "MusicBridge", type: .static, targets: ["MusicBridge"])
    ],
    targets: [
        .target(name: "MusicBridge", path: "Sources/MusicBridge")
    ],
    swiftLanguageVersions: [.v5]
)
