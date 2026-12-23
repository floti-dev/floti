package dev.floti.push

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.AtomicFile
import java.io.File
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import org.json.JSONObject

private const val KEYSTORE = "AndroidKeyStore"
private const val SEAL = "floti-push"
private const val CIPHER = "AES/GCM/NoPadding"
private const val IV_BYTES = 12
private const val TAG_BITS = 128

/**
 * A file of JSON, sealed by a key that never leaves the phone's keystore, in a
 * folder no backup takes. Each has one owner, which reads and writes it under
 * its own lock.
 */
internal class Sealed(app: Context, name: String) : Store {
  private val file = AtomicFile(File(app.noBackupFilesDir, name))

  /** Null where there is none, or none that can be read any more. */
  override fun read(): JSONObject? =
    runCatching {
        val sealed = file.readFully()
        val cipher = Cipher.getInstance(CIPHER)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
        JSONObject(cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES).decodeToString())
      }
      .getOrNull()

  override fun write(json: JSONObject) {
    val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.ENCRYPT_MODE, key()) }
    val sealed = cipher.iv + cipher.doFinal(json.toString().encodeToByteArray())
    val out = file.startWrite()
    try {
      out.write(sealed)
      file.finishWrite(out)
    } catch (error: Exception) {
      file.failWrite(out)
      throw error
    }
  }

  override fun delete() = file.delete()

  private companion object {
    /** The one key of all of them, made the first time. */
    @Synchronized
    fun key(): SecretKey {
      val keys = KeyStore.getInstance(KEYSTORE).apply { load(null) }
      (keys.getKey(SEAL, null) as SecretKey?)?.let { return it }
      val spec =
        KeyGenParameterSpec.Builder(SEAL, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
          .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
          .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
          .setKeySize(256)
          .build()
      return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).run {
        init(spec)
        generateKey()
      }
    }
  }
}
