// swift-tools-version:5.9
// Only for the tests of what needs no phone, on a Mac:
// `swift test --package-path modules/push/ios`. The app is built by the podspec.
import PackageDescription

let package = Package(
  name: "FlotiPush",
  platforms: [.macOS(.v13)],
  targets: [
    .target(name: "Push", path: ".", sources: ["Shared/Note.swift", "Shared/Content.swift", "Shared/Store.swift", "Ledger.swift", "Failed.swift"]),
    .testTarget(name: "PushTests", dependencies: ["Push"], path: "Tests")
  ]
)
