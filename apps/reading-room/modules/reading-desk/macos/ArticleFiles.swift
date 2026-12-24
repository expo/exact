import AppKit
import WebKit

@MainActor final class ArticleFiles: NSObject, WKUIDelegate, WKDownloadDelegate {
  weak var page: WKWebView?
  var status: ((String) -> Void)?
  private var picker: NSSavePanel?
  private var transfers = Set<WKDownload>()

  func webView(
    _ webView: WKWebView, decideMediaCapturePermissionsFor origin: WKSecurityOrigin,
    initiatedBy frame: WKFrameInfo, type: WKMediaCaptureType
  ) async -> WKPermissionDecision {
    .deny
  }

  @available(macOS 27, *)
  func webView(
    _ webView: WKWebView, requestGeolocationPermissionFor origin: WKSecurityOrigin,
    initiatedBy frame: WKFrameInfo
  ) async -> WKPermissionDecision {
    .deny
  }

  private var activeWindow: NSWindow? {
    guard let page, !page.isHiddenOrHasHiddenAncestor, let window = page.window,
      window.isKeyWindow, window.attachedSheet == nil, picker == nil
    else { return nil }
    return window
  }

  func webView(
    _ webView: WKWebView, runOpenPanelWith parameters: WKOpenPanelParameters,
    initiatedByFrame frame: WKFrameInfo
  ) async -> [URL]? {
    guard webView === page, frame.isMainFrame, let window = activeWindow else { return nil }
    let panel = NSOpenPanel()
    picker = panel
    defer { picker = nil }
    panel.allowsMultipleSelection = parameters.allowsMultipleSelection
    panel.canChooseDirectories = false
    panel.message = "Select files to send to \(frame.securityOrigin.host)"
    let source = webView.url
    guard await panel.beginSheetModal(for: window) == .OK,
      page === webView, page?.url == source
    else { return nil }
    return panel.urls
  }

  func download(
    _ download: WKDownload, decidedPolicyForHTTPRedirection response: HTTPURLResponse,
    newRequest request: URLRequest
  ) async -> WKDownload.RedirectPolicy {
    .cancel
  }

  func download(
    _ download: WKDownload, decideDestinationUsing response: URLResponse,
    suggestedFilename: String
  ) async -> URL? {
    guard #available(macOS 15.2, *), download.webView === page, download.isUserInitiated,
      let window = activeWindow
    else {
      status?("Download declined")
      return nil
    }
    let panel = NSSavePanel()
    picker = panel
    defer { picker = nil }
    panel.nameFieldStringValue = URL(fileURLWithPath: suggestedFilename).lastPathComponent
    panel.message = "Save a file from \(response.url?.host ?? "this page")"
    guard await panel.beginSheetModal(for: window) == .OK, page != nil, let url = panel.url,
      !FileManager.default.fileExists(atPath: url.path)
    else {
      status?("Choose a new filename to save the download")
      return nil
    }
    transfers.insert(download)
    status?("Downloading")
    return url
  }

  func downloadDidFinish(_ download: WKDownload) {
    transfers.remove(download)
    status?("Download finished")
  }

  func download(_ download: WKDownload, didFailWithError error: Error, resumeData: Data?) {
    transfers.remove(download)
    status?("Download failed")
  }

  func close() {
    page = nil
    status = nil
    picker?.cancel(nil)
    for transfer in transfers { transfer.cancel(nil) }
    transfers.removeAll()
  }
}
