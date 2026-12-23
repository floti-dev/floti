import Foundation
import Security

/**
 * What the app's core does for a notification (`crates/mobile-core/src/apple.rs`),
 * in the library JavaScript loads. No JavaScript has a part in it.
 */
enum Core {
  private struct Unread: Error {}

  /** A new pair for messages alone, 32 bytes each: its private half, then its public one. */
  static func newKey() -> Data? { answer { floti_push_new_key($0, $1) } }

  /** Carries `ask` to a host and says how it went. It waits, for up to 25 s. */
  static func send(_ ask: Ask, to host: String, kept: Data) -> Went? {
    guard
      let kept = try? JSONSerialization.jsonObject(with: kept),
      let ask = try? JSONSerialization.jsonObject(with: JSONEncoder().encode(ask)),
      let asked = try? JSONSerialization.data(withJSONObject: ["kept": kept, "host": host, "ask": ask])
    else { return nil }
    let outcome = answer { context, take in
      asked.withUnsafeBytes { floti_push_send($0.bindMemory(to: UInt8.self).baseAddress, $0.count, sign, context, take) }
    }
    return outcome.flatMap { try? JSONDecoder().decode(Went.self, from: $0) }
  }
}

/** Signs a login with the phone's SSH key, which the app's `ssh-key` module makes. */
private func sign(
  _ data: UnsafePointer<UInt8>?, _ count: Int, _ into: UnsafeMutableRawPointer?,
  _ take: (@convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void)?
) {
  let query: [CFString: Any] = [
    kSecClass: kSecClassKey,
    kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
    kSecAttrApplicationTag: Data("floti-ssh".utf8),
    kSecReturnRef: true
  ]
  var found: CFTypeRef?
  guard let data, let take, SecItemCopyMatching(query as CFDictionary, &found) == errSecSuccess, let found else { return }
  let signed = SecKeyCreateSignature(
    found as! SecKey, .ecdsaSignatureMessageX962SHA256, Data(bytes: data, count: count) as CFData, nil)
  (signed as Data?)?.withUnsafeBytes { take(into, $0.bindMemory(to: UInt8.self).baseAddress, $0.count) }
}
