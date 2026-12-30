// swift-tools-version: 6.0
import PackageDescription

let package = Package(
  name: "ExactApp",
  platforms: [
    .macOS(.v15),
    .iOS(.v18),
  ],
  products: [
    .library(name: "ExactApp", targets: ["ExactApp"])
  ],
  targets: [
    .systemLibrary(name: "CExactLibrary"),
    .target(
      name: "ExactApp",
      dependencies: ["CExactLibrary"],
      swiftSettings: [.swiftLanguageMode(.v6)]
    ),
  ]
)
