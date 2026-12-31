import Foundation

func accountProtocol(
  _ tasks: AccountOriginTasks, _ task: URLSessionTask, _ metrics: URLSessionTaskMetrics
) {
  let id = ObjectIdentifier(task)
  tasks.flight.withLock {
    let named = $0.pending[id]?.response?.named(by: metrics)
    $0.pending[id]?.response = named
  }
}
