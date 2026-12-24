import ExactAppModules
import ExactModules
import Foundation

// Stand in for the device's language assets. There is no interactive initializer.
struct LanguageAvailability {
  enum Status { case installed, supported, unsupported }

  func status(from: Locale.Language, to: Locale.Language) async -> Status {
    precondition(from == .init(identifier: "ja"))
    if to == .init(identifier: "en") { return .installed }
    if to == .init(identifier: "fr") { return .supported }
    return .unsupported
  }
}

struct TranslationSession {
  let installedSource: Locale.Language
  let target: Locale.Language
  struct Response { let targetText: String }

  func translate(_ text: String) async throws -> Response {
    precondition(installedSource == .init(identifier: "ja") && target == .init(identifier: "en"))
    if text == "お茶を飲む" { return Response(targetText: "Drink tea") }
    throw MissingDownload()
  }

  struct MissingDownload: Error {}
}

@main struct Offline {
  @MainActor static func main() async throws {
    guard #available(macOS 26, *) else { return }
    let module = ExactTranslationModule(context: ExactModuleContext())
    let call = CallContext(
      sessionId: 1, generation: 1, owner: 1, requestId: 1, origin: .app,
      userActivation: false, foreground: true)
    for (target, expected) in [("en", "installed"), ("fr", "supported"), ("ja", "unsupported")] {
      let status = try await module.translationStatus(
        context: call, args: .init(source: "ja", target: target))
      precondition(status == expected)
    }
    let result = try await module.translate(
      context: call, args: .init(source: "ja", target: "en", text: "お茶を飲む", id: "tea"))
    precondition(result == TranslatedText(id: "tea", text: "Drink tea"))
    do {
      _ = try await module.translate(
        context: call, args: .init(source: "ja", target: "en", text: "本を読む", id: "book"))
      fatalError("The second translation needs a download")
    } catch is TranslationSession.MissingDownload {}
  }
}
