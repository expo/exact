import Foundation

func appleCommandURL(_ text: String, in info: [String: Any], query: Bool) -> URL? {
  guard let url = URL(string: text), let scheme = url.scheme?.lowercased() else { return nil }
  switch scheme {
  case "file", "filesystem", "javascript", "vbscript", "data", "blob", "about", "view-source",
    "jar", "intent", "content", "app-settings":
    return nil
  default: break
  }
  let schemes = info["LSApplicationQueriesSchemes"] as? [String] ?? []
  if schemes.contains(where: { $0.lowercased() == scheme }) { return url }
  guard !query else { return nil }
  if ["http", "https", "mailto", "tel"].contains(scheme) { return url }
  let types = info["CFBundleURLTypes"] as? [[String: Any]] ?? []
  let own = types.flatMap { $0["CFBundleURLSchemes"] as? [String] ?? [] }
  return own.contains { $0.lowercased() == scheme } ? url : nil
}
