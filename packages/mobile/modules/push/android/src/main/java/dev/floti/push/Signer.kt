package dev.floti.push

import androidx.annotation.Keep
import java.security.KeyStore
import java.security.PrivateKey
import java.security.Signature

/** The phone's SSH key, which the app's `ssh-key` module makes. */
private const val SSH_KEY = "floti-ssh"

/** Signs a login for the core, which calls it on a thread of its own and is told of a failure. */
@Keep
internal object Signer {
  /** ECDSA over the SHA-256 of `data`, in DER. */
  @Keep
  fun sign(data: ByteArray): ByteArray {
    val keys = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    val key = keys.getKey(SSH_KEY, null) as? PrivateKey ?: error("this phone has no SSH key")
    return Signature.getInstance("SHA256withECDSA").run {
      initSign(key)
      update(data)
      sign()
    }
  }
}
