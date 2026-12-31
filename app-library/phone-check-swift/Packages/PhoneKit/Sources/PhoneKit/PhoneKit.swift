import Foundation
import PhoneCxx

public func phoneKitSummary() -> String {
  let url = Bundle.module.url(forResource: "tag", withExtension: "txt", subdirectory: "Assets")!
  let tag = (try! String(contentsOf: url, encoding: .utf8)).trimmingCharacters(
    in: .whitespacesAndNewlines)
  return "bundle=\(tag) cxx=\(phone_cxx_sum())"
}
