import UIKit

func exact_session_date_languages(
  _ raw: UnsafeMutableRawPointer, _ mask: UnsafeMutablePointer<UInt32>,
  _ context: UnsafeMutableRawPointer,
  _ emit: (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void
) -> Bool {
  let startup = Startup.from(raw)
  guard startup.refusal.utf8CodeUnitCount == 0 else { return false }
  mask.pointee = 0
  if startup.acceptsMetrics {
    let tag: StaticString = "de"
    emit(context, tag.utf8Start, tag.utf8CodeUnitCount)
  }
  return true
}

@main @MainActor
struct Resident {
  static var observers = 0
  static func main() throws {
    let view = SessionView()
    view.traitOverrides.displayScale = 2
    let empty = Startup(acceptsMetrics: false)
    try ButtonEnvironment.install(view, empty.raw, false)
    precondition(empty.measurement == nil && observers == 0)
    let failed = Startup(refusal: "invalid plan")
    do {
      try ButtonEnvironment.install(view, failed.raw, false)
      fatalError("accepted a failed session")
    } catch let error as NSError {
      precondition(error.domain == "invalid plan" && observers == 0)
    }
    let dated = Startup()
    try ButtonEnvironment.install(view, dated.raw, false)
    precondition(dated.measurement != nil && observers == 1)
    print("Resident dates passed")
  }
}
