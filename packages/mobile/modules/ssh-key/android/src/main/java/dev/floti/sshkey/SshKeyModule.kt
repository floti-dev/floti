package dev.floti.sshkey

import android.content.pm.PackageManager
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyInfo
import android.security.keystore.KeyProperties
import expo.modules.kotlin.exception.Exceptions
import expo.modules.kotlin.modules.Module
import expo.modules.kotlin.modules.ModuleDefinition
import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.security.PrivateKey
import java.security.ProviderException
import java.security.Signature
import java.security.interfaces.ECPublicKey
import java.security.spec.ECGenParameterSpec

private const val KEYSTORE = "AndroidKeyStore"
private const val ALIAS = "floti-ssh"

/** The bytes of a coordinate on P-256. */
private const val COORDINATE = 32

/**
 * The phone's SSH key: ECDSA on P-256, made in Android Keystore, in its
 * StrongBox where the phone has one. The private half never leaves it, and no
 * unlock or biometric prompt stands in front of a signature.
 */
class SshKeyModule : Module() {
  override fun definition() = ModuleDefinition {
    Name("FlotiSshKey")

    // The public point, uncompressed: 0x04, x, y. The key is made the first
    // time.
    AsyncFunction("publicPoint") { publicPoint() }

    // Where the key lives: "strongbox", "tee", "software" or "unknown".
    AsyncFunction("protection") { protection() }

    // ECDSA over the SHA-256 of the data, in DER.
    AsyncFunction("sign") { data: ByteArray ->
      Signature.getInstance("SHA256withECDSA").run {
        initSign(privateKey())
        update(data)
        sign()
      }
    }
  }

  private val keyStore: KeyStore by lazy { KeyStore.getInstance(KEYSTORE).apply { load(null) } }

  /** Makes the key unless there is one. Two calls at once make one key. */
  @Synchronized
  private fun ensureKey() {
    if (keyStore.containsAlias(ALIAS)) return
    if (hasStrongBox()) {
      try {
        return makeKey(strongBox = true)
      } catch (_: ProviderException) {
        // StrongBoxUnavailableException, or a phone that says it has one and
        // fails to use it: the key goes in the ordinary secure hardware.
      }
    }
    makeKey(strongBox = false)
  }

  private fun makeKey(strongBox: Boolean) {
    val spec =
      KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_SIGN)
        .setAlgorithmParameterSpec(ECGenParameterSpec("secp256r1"))
        .setDigests(KeyProperties.DIGEST_SHA256)
        .setUserAuthenticationRequired(false)
    if (strongBox && Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
      spec.setIsStrongBoxBacked(true)
    }
    KeyPairGenerator.getInstance(KeyProperties.KEY_ALGORITHM_EC, KEYSTORE).run {
      initialize(spec.build())
      generateKeyPair()
    }
  }

  private fun hasStrongBox(): Boolean {
    val context = appContext.reactContext ?: throw Exceptions.ReactContextLost()
    return Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
      context.packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE)
  }

  private fun privateKey(): PrivateKey {
    ensureKey()
    return keyStore.getKey(ALIAS, null) as PrivateKey
  }

  private fun publicPoint(): ByteArray {
    ensureKey()
    val point = (keyStore.getCertificate(ALIAS).publicKey as ECPublicKey).w
    return byteArrayOf(4) + coordinate(point.affineX) + coordinate(point.affineY)
  }

  /** `value` as exactly 32 bytes: BigInteger drops zeros and adds a sign byte. */
  private fun coordinate(value: BigInteger): ByteArray {
    val bytes = value.toByteArray().takeLast(COORDINATE).toByteArray()
    return ByteArray(COORDINATE - bytes.size) + bytes
  }

  @Suppress("DEPRECATION")
  private fun protection(): String {
    val key = privateKey()
    val info =
      KeyFactory.getInstance(key.algorithm, KEYSTORE).getKeySpec(key, KeyInfo::class.java)
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) {
      return if (info.isInsideSecureHardware) "tee" else "software"
    }
    return when (info.securityLevel) {
      KeyProperties.SECURITY_LEVEL_STRONGBOX -> "strongbox"
      KeyProperties.SECURITY_LEVEL_TRUSTED_ENVIRONMENT -> "tee"
      KeyProperties.SECURITY_LEVEL_SOFTWARE -> "software"
      else -> "unknown"
    }
  }
}
