// swift-tools-version:5.9
// Only for the tests of what needs no phone, on a Mac:
// `swift test --package-path modules/pictures/ios`. The app is built by the podspec.
import PackageDescription

let package = Package(
  name: "FlotiPictures",
  platforms: [.macOS(.v13)],
  targets: [
    .target(name: "Decode", path: ".", sources: ["Decode.swift"]),
    .testTarget(name: "DecodeTests", dependencies: ["Decode"], path: "Tests")
  ]
)
