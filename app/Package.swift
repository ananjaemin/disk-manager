// swift-tools-version: 6.0
import PackageDescription

let package = Package(
    name: "DiskManager",
    platforms: [.macOS(.v14)],
    targets: [
        // Shared by both programs. Foundation and AppKit only: the menu bar must stay small.
        .target(name: "Kit"),
        // The window. It ends when it is closed, which gives all of its memory back.
        .executableTarget(name: "DiskManager", dependencies: ["Kit"], path: "Sources/Window"),
        // The menu bar item. It runs all day, so it has no SwiftUI and draws its own panel.
        .executableTarget(name: "DiskManagerMenu", dependencies: ["Kit"], path: "Sources/Menu"),
        .testTarget(name: "KitTests", dependencies: ["Kit", "DiskManager"]),
    ],
    swiftLanguageModes: [.v5]
)
