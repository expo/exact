import Foundation

// Each pinned HTTPS hop gets its own proxy and connection pool.
func accountRelay(_ port: UInt16, _ tasks: AccountOriginTasks) -> URLSession? {
  let config = AccountOriginCarrier.configuration()
  config.connectionProxyDictionary = [
    "SOCKSEnable": 1, "SOCKSProxy": "127.0.0.1", "SOCKSPort": Int(port),
  ]
  return URLSession(configuration: config, delegate: tasks, delegateQueue: nil)
}
