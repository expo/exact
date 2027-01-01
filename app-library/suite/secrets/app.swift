import ExactApp

final class SecretsApp {
  func secretOp(_ op: String) async throws -> String {
    switch op {
    case "read":
      return try await Secrets.readString("token") ?? "missing"
    case "big":
      let payload = [UInt8](repeating: UInt8(ascii: "K"), count: 72 * 1024)
      try await Secrets.write("token", bytes: payload)
      let got = try await Secrets.read("token") ?? []
      return "big:\(got.count)"
    case "denied":
      do {
        _ = try await Secrets.read("ungranted")
        throw ExactError.code("E_BUG", "ungranted key succeeded")
      } catch let err as ExactError where err.code == "E_DENIED" {
        return "denied"
      }
    case "save":
      try await Secrets.write("token", string: "after-reload")
      return "saved"
    case "delete":
      try await Secrets.delete("token")
      return "deleted"
    case "keys":
      let k1 = try await Secrets.Keys.make("hw_key")
      let k2 = try await Secrets.Keys.make("hw_peer")
      let sig = try await Secrets.Keys.sign("hw_key", data: Array("challenge".utf8))
      let s1 = try await Secrets.Keys.agree("hw_key", peerPublicKey: k2.publicKey)
      let s2 = try await Secrets.Keys.agree("hw_peer", peerPublicKey: k1.publicKey)
      try await Secrets.Keys.delete("hw_key")
      let gone = try await Secrets.Keys.publicKey("hw_key") == nil
      if k1.publicKey.count == 65 && !sig.isEmpty && s1 == s2 && s1.count == 32 && gone {
        return "keys-ok"
      }
      return "keys-bad"
    default:
      throw ExactError.code("E_BAD_OP", op)
    }
  }
}

let exactApp = exactExport(SecretsApp.self, "secretOp")
