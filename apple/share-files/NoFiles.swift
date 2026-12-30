import Foundation

struct ShareFiles {
  @inline(__always) func activityFile(_ url: URL) -> Any { url }
  @inline(__always) func read(_: UInt32, _: UInt32) -> Bool { false }

  @inline(__always) func insert(
    into _: inout [Any], pictures _: Int, mac _: Bool, item _: (URL) -> Any
  ) throws -> (@MainActor () -> Void)? { nil }
}
