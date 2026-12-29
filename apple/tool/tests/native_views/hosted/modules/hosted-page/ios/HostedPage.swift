import ExactAppModules
import UIKit
import WebKit

final class HostedPageModule: ExactModule {
  override class var views: [String: ExactNativeFactory] {
    [Page.tag: Page.factory { _, events in Page(events: events) }]
  }
}

private final class Page: LocalHostedPage_HostedPage, ExactNavigationHistory {
  private let webView: WKWebView
  private var url: String?
  override var view: UIView { webView }
  override var contentScrollView: UIScrollView? { webView.scrollView }

  var navigationBack: ExactNavigationBack {
    .init(webView, canGoBack: \.canGoBack) { $0.goBack() }
  }

  override init(events: ExactNativeEvents) {
    let config = WKWebViewConfiguration()
    config.setURLSchemeHandler(Pages(), forURLScheme: "pages")
    webView = WKWebView(frame: .zero, configuration: config)
    super.init(events: events)
  }

  override func update(_ props: Props) {
    guard url != props.url else { return }
    url = props.url
    webView.load(URLRequest(url: URL(string: props.url)!))
  }

  override func destroy() { webView.stopLoading() }
}

private final class Pages: NSObject, WKURLSchemeHandler {
  func webView(_ webView: WKWebView, start task: WKURLSchemeTask) {
    let url = task.request.url!
    let page =
      switch url.lastPathComponent {
      case "A": #"<a href="/B">Open B</a>"#
      case "B": #"<a href="/C">Open C</a>"#
      case "Other": "Second page"
      default: "Page C"
      }
    let data = Data(
      """
      <meta name="viewport" content="width=device-width,initial-scale=1">
      <body style="font:32px sans-serif;padding:50px 16px">\(page)</body>
      """.utf8)
    task.didReceive(
      URLResponse(
        url: url, mimeType: "text/html", expectedContentLength: data.count,
        textEncodingName: "utf-8"))
    task.didReceive(data)
    task.didFinish()
  }

  func webView(_ webView: WKWebView, stop task: WKURLSchemeTask) {}
}
