import Foundation
import Security

/** The app group of the app and its extension, which names a group of the keychain as well. */
let appGroup = "group.dev.floti.mobile"

/**
 * Bytes in the keychain, readable from the first unlock after a start, as a
 * notification comes to a locked phone. They are never on another one.
 */
final class Item: Store {
  private let query: [CFString: Any]

  /** `isShared`: the extension reads it too. */
  init(_ name: String, isShared: Bool = false) {
    var query: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: "floti-push", kSecAttrAccount: name]
    if isShared { query[kSecAttrAccessGroup] = appGroup }
    self.query = query
  }

  /** Null where there is none. It throws where there may be one that cannot be read now. */
  func read() throws -> Data? {
    var found: CFTypeRef?
    let status = SecItemCopyMatching(query.merging([kSecReturnData: true]) { $1 } as CFDictionary, &found)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess, let data = found as? Data else { throw KeychainFailed(status: status) }
    return data
  }

  func write(_ data: Data) throws {
    let kept: [CFString: Any] = [kSecValueData: data, kSecAttrAccessible: kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly]
    var status = SecItemUpdate(query as CFDictionary, kept as CFDictionary)
    if status == errSecItemNotFound { status = SecItemAdd(query.merging(kept) { $1 } as CFDictionary, nil) }
    guard status == errSecSuccess else { throw KeychainFailed(status: status) }
  }

  func delete() { SecItemDelete(query as CFDictionary) }
}

struct KeychainFailed: Error {
  let status: OSStatus
}

/** `Keys`, while notifications are on. */
let sharedKeys = Item("keys", isShared: true)
