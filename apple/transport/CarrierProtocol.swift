import Foundation

func carrierProtocol(
  _ carrier: URLCarrier, _ task: URLSessionTask, _ metrics: URLSessionTaskMetrics
) {
  let id = task.taskIdentifier
  carrier.responses[id] = carrier.responses[id]?.named(by: metrics)
}
