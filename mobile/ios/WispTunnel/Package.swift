// swift-tools-version: 5.9
// The iPhone app's SSH computers (ADR-0179): Android's Tunnel.java on Apple's swift-nio-ssh, pinned exactly. A
// package of its own so `swift test` runs its tests on a Mac against a real sshd; the app links it from
// App.xcodeproj (CapApp-SPM is rewritten by the Capacitor CLI, so it can't live there).
import PackageDescription

let package = Package(
    name: "WispTunnel",
    platforms: [.iOS(.v15), .macOS(.v13)],
    products: [
        .library(name: "WispTunnel", targets: ["WispTunnel"]),
    ],
    dependencies: [
        .package(url: "https://github.com/apple/swift-nio-ssh.git", exact: "0.15.3"),
    ],
    targets: [
        .target(
            name: "WispTunnel",
            dependencies: [.product(name: "NIOSSH", package: "swift-nio-ssh")]
        ),
        .testTarget(name: "WispTunnelTests", dependencies: ["WispTunnel"]),
    ]
)
