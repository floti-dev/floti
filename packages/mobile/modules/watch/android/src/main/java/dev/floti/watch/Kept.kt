package dev.floti.watch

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
private const val SEAL = "floti-watch"
private const val CIPHER = "AES/GCM/NoPadding"
private const val IV_BYTES = 12
private const val TAG_BITS = 128

/**
 * What the service needs while there is no JavaScript to ask: the hosts with
 * their pinned keys, and the phone's device key. It is sealed by a key that
 * never leaves the phone's keystore, in a folder no backup takes, and is there
 * only while the switch is on.
 */
internal class Kept(private val app: Context) {
  private val file = AtomicFile(File(app.noBackupFilesDir, "watch.sealed"))
  private val switch = app.getSharedPreferences("floti-watch", Context.MODE_PRIVATE)

  /** The core's own: what it told, in ids and times. */
  val marks: String = File(app.noBackupFilesDir, "watch-told.json").path

  val on: Boolean get() = switch.getBoolean("on", false)

  val hasHosts: Boolean get() = switch.getBoolean("hosts", false)

  fun save(plan: String) {
    val cipher = Cipher.getInstance(CIPHER).apply { init(Cipher.ENCRYPT_MODE, key() ?: makeKey()) }
    val sealed = cipher.iv + cipher.doFinal(plan.encodeToByteArray())
    val out = file.startWrite()
    try {
      out.write(sealed)
      file.finishWrite(out)
    } catch (error: Exception) {
      file.failWrite(out)
      throw error
    }
    val hosts = JSONObject(plan).getJSONArray("hosts").length() > 0
    switch.edit().putBoolean("on", true).putBoolean("hosts", hosts).commit()
  }

  fun load(): String {
    val sealed = file.readFully()
    val cipher = Cipher.getInstance(CIPHER)
    cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
    return cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES).decodeToString()
  }

  fun delete() {
    switch.edit().clear().commit()
    file.delete()
    keys().deleteEntry(SEAL)
  }

  private fun keys(): KeyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }

  private fun key(): SecretKey? = keys().getKey(SEAL, null) as SecretKey?

  private fun makeKey(): SecretKey {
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
