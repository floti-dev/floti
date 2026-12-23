import CryptoKit
import ExpoModulesCore
import Security

private let tag = Data("floti-ssh".utf8)

/** Why the keychain or the enclave refused, by its own number. It names nothing of the key's. */
private final class KeyFailed: GenericException<String>, @unchecked Sendable {
  override var reason: String { "The phone's key could not be used: \(param)" }
}

/**
 * The phone's SSH key: ECDSA on P-256, made in the Secure Enclave where there
 * is one, and in the keychain in a simulator without it. The private half has
 * no way out of the enclave, is on no other phone, and asks for no Face ID or
 * passcode: it signs from the first unlock after a start.
 */
public final class SshKeyModule: Module {
  /** Two calls at once make one key. */
  private let making = NSLock()

  public func definition() -> ModuleDefinition {
    Name("FlotiSshKey")

    // The public point, uncompressed: 0x04, x, y. The key is made the first
    // time.
    AsyncFunction("publicPoint") { () throws -> Data in
      guard let key = SecKeyCopyPublicKey(try self.key()) else { throw KeyFailed("it has no public half") }
      var error: Unmanaged<CFError>?
      guard let point = SecKeyCopyExternalRepresentation(key, &error) else { throw failure(error) }
      return point as Data
    }

    // Where the key lives: "enclave" or "software".
    AsyncFunction("protection") { () throws -> String in
      let attributes = SecKeyCopyAttributes(try self.key()) as? [CFString: Any]
      return attributes?[kSecAttrTokenID] as? String == kSecAttrTokenIDSecureEnclave as String ? "enclave" : "software"
    }

    // ECDSA over the SHA-256 of the data, in DER.
    AsyncFunction("sign") { (data: Data) throws -> Data in
      var error: Unmanaged<CFError>?
      guard let signature = SecKeyCreateSignature(try self.key(), .ecdsaSignatureMessageX962SHA256, data as CFData, &error) else {
        throw failure(error)
      }
      return signature as Data
    }
  }

  private func key() throws -> SecKey {
    try making.withLock { try saved() ?? made() }
  }

  /** The key there is, or null when there is none. One that cannot be read is a failure, and never made anew. */
  private func saved() throws -> SecKey? {
    let query: [CFString: Any] = [
      kSecClass: kSecClassKey,
      kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
      kSecAttrApplicationTag: tag,
      kSecReturnRef: true
    ]
    var found: CFTypeRef?
    let status = SecItemCopyMatching(query as CFDictionary, &found)
    if status == errSecItemNotFound { return nil }
    guard status == errSecSuccess, let found else { throw KeyFailed("keychain \(status)") }
    return (found as! SecKey)
  }

  private func made() throws -> SecKey {
    let enclave = SecureEnclave.isAvailable
    var error: Unmanaged<CFError>?
    guard
      let access = SecAccessControlCreateWithFlags(
        nil, kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly, enclave ? .privateKeyUsage : [], &error
      )
    else { throw failure(error) }
    var attributes: [CFString: Any] = [
      kSecAttrKeyType: kSecAttrKeyTypeECSECPrimeRandom,
      kSecAttrKeySizeInBits: 256,
      kSecPrivateKeyAttrs: [
        kSecAttrIsPermanent: true,
        kSecAttrApplicationTag: tag,
        kSecAttrAccessControl: access
      ] as [CFString: Any]
    ]
    if enclave { attributes[kSecAttrTokenID] = kSecAttrTokenIDSecureEnclave }
    guard let key = SecKeyCreateRandomKey(attributes as CFDictionary, &error) else { throw failure(error) }
    return key
  }
}

private func failure(_ error: Unmanaged<CFError>?) -> KeyFailed {
  guard let error = error?.takeRetainedValue() else { return KeyFailed("unknown") }
  return KeyFailed("\(CFErrorGetDomain(error) as String) \(CFErrorGetCode(error))")
}
