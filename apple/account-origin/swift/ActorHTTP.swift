import Foundation

// Each pinned HTTPS hop gets its own proxy and connection pool.
func accountTask(
  _ session: URLSession, _ request: URLRequest, _ tasks: AccountOriginTasks,
  _ done: UnsafeMutableRawPointer?
) -> URLSessionDataTask {
  let port = exact_account_origin_proxy(done)
  guard port != 0 else { return session.dataTask(with: request) }
  let config = AccountOriginCarrier.configuration()
  config.connectionProxyDictionary = [
    "SOCKSEnable": 1, "SOCKSProxy": "127.0.0.1", "SOCKSPort": Int(port),
  ]
  let relay = URLSession(configuration: config, delegate: tasks, delegateQueue: nil)
  defer { relay.finishTasksAndInvalidate() }
  return relay.dataTask(with: request)
}
