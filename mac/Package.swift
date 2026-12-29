// swift-tools-version:5.9
import PackageDescription

let package = Package(
    name: "Squiggle",
    platforms: [.macOS(.v14)],
    targets: [
        .target(name: "CMultitouch"),
        .target(name: "SquiggleCore"),
        .target(name: "SquiggleActions", dependencies: ["SquiggleCore"]),
        .target(name: "SquiggleUI", dependencies: ["SquiggleCore"]),
        .executableTarget(name: "Squiggle", dependencies: ["SquiggleCore", "SquiggleActions", "SquiggleUI", "CMultitouch"]),
        // Plain executables rather than XCTest, so they run with only the Command Line Tools installed.
        .executableTarget(name: "CoreChecks", dependencies: ["SquiggleCore"]),
        .executableTarget(name: "ActionChecks", dependencies: ["SquiggleActions"]),
    ]
)
