/// The account door keeps this connection until it stops or the login retires.
private final class AccountStream {
  weak var owner: EventStreams?
  let stream: any StreamConnection
  let id: UInt64

  init(_ owner: EventStreams, _ stream: any StreamConnection, _ id: UInt64) {
    self.owner = owner
    self.stream = stream
    self.id = id
  }
}

func connectStream(
  _ owner: EventStreams, _ stream: any StreamConnection, _ id: UInt64, _ parts: [String]
) {
  guard let session = owner.sessionForStream else { return }
  // A malformed address must fail before the door lends the credentials.
  // The callback runs under its lease and cannot post back into the engine.
  guard URL(string: parts[0]) != nil else {
    owner.end(id, .failed, "The address is not a URL")
    return
  }
  let attempt = Unmanaged.passRetained(AccountStream(owner, stream, id))
  let status = exact_account_view_connect(session, id, attempt.toOpaque()) { raw, bytes, count in
    guard let raw else { return }
    let held = Unmanaged<AccountStream>.fromOpaque(raw)
    guard let bytes else {
      held.takeRetainedValue().stream.cancel()
      return
    }
    let connection = held.takeUnretainedValue()
    let request = UnsafeBufferPointer(start: bytes, count: count)
    let fields = request.split(separator: 0, omittingEmptySubsequences: false)
      .map { String(decoding: $0, as: UTF8.self) }
    connection.owner?.open(connection.stream, connection.id, fields)
  }
  guard status != 0 else { return }
  attempt.release()
  if status == 1 {
    DispatchQueue.main.asyncAfter(deadline: .now() + .milliseconds(20)) {
      [weak owner, weak stream] in
      guard let owner, let stream else { return }
      connectStream(owner, stream, id, parts)
    }
  } else if status == 2 {
    owner.end(id, .failed, "The account could not authorize the stream")
  } else {
    stream.cancel()
  }
}
