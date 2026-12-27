import ExactModules
import UniformTypeIdentifiers

extension ExactClipboardModule {
  func writeUrl(context call: CallContext, args: ExactClipboard_WriteUrlArgs) async throws {
    guard exactClipboardIsAddress(args.url), let url = URL(string: args.url) else {
      throw ModuleCallError.invalidArgument(field: "url", detail: "Not an absolute address")
    }
    let link = url.absoluteString
    if let title = args.title, !title.isEmpty, let name = UTType("public.url-name") {
      try write([.url: link, name: title, .utf8PlainText: args.url], for: call)
    } else {
      try write([.url: link, .utf8PlainText: args.url], for: call)
    }
  }
}
