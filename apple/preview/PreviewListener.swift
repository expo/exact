import Network
import UIKit

/// The module host can update its display but cannot replace the running plan.
private final class PreviewListener {
  private let listener: NWListener

  init(_ path: String, _ view: SessionView) throws {
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .unix(path: path)
    listener = try NWListener(using: parameters)
    listener.newConnectionHandler = { [weak view] connection in
      connection.start(queue: .main)
      Self.receive(connection, view, Data())
    }
    listener.stateUpdateHandler = { [weak view] state in
      if case .failed(let error) = state {
        MainActor.assumeIsolated {
          view?.refuse("Cannot listen for preview settings: \(error)")
        }
      }
    }
    listener.start(queue: .main)
  }

  deinit { listener.cancel() }

  private static func receive(_ connection: NWConnection, _ view: SessionView?, _ prefix: Data) {
    connection.receive(minimumIncompleteLength: 1, maximumLength: 4096 - prefix.count) {
      [weak view] bytes, _, complete, error in
      guard error == nil, let view, let bytes, !bytes.isEmpty else {
        return connection.cancel()
      }
      let record = prefix + bytes
      guard let end = record.firstIndex(of: 10) else {
        guard !complete, record.count < 4096 else { return connection.cancel() }
        return receive(connection, view, record)
      }
      guard let answer = previewRequest(view, record[..<end]),
        var data = try? JSONSerialization.data(withJSONObject: answer)
      else { return connection.cancel() }
      data.append(10)
      connection.send(content: data, completion: .contentProcessed { _ in connection.cancel() })
    }
  }
}

func previewListener(_ path: String, _ view: SessionView) throws -> AnyObject? {
  try PreviewListener(path, view)
}
