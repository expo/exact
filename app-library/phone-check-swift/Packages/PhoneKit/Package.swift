// swift-tools-version: 6.0
import PackageDescription

let package = Package(
  name: "PhoneKit",
  platforms: [.iOS(.v16)],
  products: [.library(name: "PhoneKit", targets: ["PhoneKit"])],
  targets: [
    .target(name: "PhoneCxx", publicHeadersPath: "include"),
    .target(
      name: "PhoneKit",
      dependencies: ["PhoneCxx"],
      resources: [.copy("Assets")]
    ),
  ]
)
