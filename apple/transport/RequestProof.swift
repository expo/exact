import Foundation

struct RequestProof {
  private var collected = false
  private var started = false

  mutating func collect(_ metrics: URLSessionTaskMetrics) {
    collected = true
    // A retry or redirect can have sent an earlier transaction. The system repeats a GET.
    // https://developer.apple.com/documentation/foundation/urlsessiontaskmetrics/transactionmetrics
    started =
      started || metrics.redirectCount != 0
      || metrics.transactionMetrics.contains {
        $0.requestStartDate != nil || ["GET", "HEAD"].contains($0.request.httpMethod)
      }
  }

  func isUnsent(_ error: Error?) -> Bool {
    guard collected, !started else { return false }
    guard let error = error as NSError?, error.domain == NSURLErrorDomain else { return false }
    switch URLError.Code(rawValue: error.code) {
    case .cannotFindHost, .dnsLookupFailed, .cannotConnectToHost,
      .notConnectedToInternet, .dataNotAllowed, .internationalRoamingOff,
      .secureConnectionFailed, .serverCertificateHasBadDate, .serverCertificateUntrusted,
      .serverCertificateHasUnknownRoot, .serverCertificateNotYetValid,
      .clientCertificateRejected, .clientCertificateRequired:
      return true
    default:
      return false
    }
  }
}
