package dev.floti.push

import android.content.Context
import android.content.SharedPreferences
import android.util.Base64
import android.util.Log
import java.io.File
import java.security.KeyStore
import org.json.JSONArray
import org.json.JSONObject

internal const val TAG = "FlotiPush"

private const val ON = "on"
private const val FORGET = "forget"
private const val PRIVATE_KEY = "messageKey"
private const val PUBLIC_KEY = "messagePublicKey"
private const val ADDRESS = "address"
private const val KEY_BYTES = 32

/** An unpadded base64url string, as a message comes. */
private const val BASE64 = Base64.URL_SAFE or Base64.NO_PADDING or Base64.NO_WRAP

/**
 * The switch for notifications and what it keeps, one in a process. It is there
 * before anything else of the app (`PushPackage`), whatever began the process.
 *
 * What is kept is sealed and there only while the switch is on: the hosts and
 * what a login takes, as JavaScript handed them over, and the key and address
 * messages come to.
 */
internal object Push {
  /** Told that `state`, the registration or an unsent text may have changed. */
  @Volatile var changed: () -> Unit = {}

  private lateinit var app: Context
  private lateinit var switch: SharedPreferences
  private lateinit var sealed: Sealed
  private lateinit var marks: File
  private lateinit var through: Google
  private lateinit var address: Address
  lateinit var shown: Shown
    private set

  /** How many of the app's activities are on the screen. */
  @Volatile private var showing = 0

  /** The session whose page the app has open, `host/session`, or empty. It counts while the app is on the screen. */
  @Volatile private var page = ""

  /** The push service was asked for an address and could not be reached. */
  @Volatile private var unreachable = false

  fun begin(app: Context) {
    this.app = app
    switch = app.getSharedPreferences("floti-push", Context.MODE_PRIVATE)
    sealed = Sealed(app, "push.sealed")
    marks = File(app.noBackupFilesDir, "push-told.json")
    through = Google(app)
    address =
      Address(
        through,
        on = { on },
        owed = { switch.getBoolean(FORGET, false) },
        registered = ::reached,
        forgotten = { switch.edit().remove(FORGET).commit() },
      )
    shown = Shown(app)
    takeOver()
    if (on) through.begin()
    Answers.begin(app)
  }

  /** Version 0.1 kept the switch elsewhere, with files that go. */
  private fun takeOver() {
    val before = app.getSharedPreferences("floti-watch", Context.MODE_PRIVATE)
    if (before.all.isEmpty()) return
    if (before.getBoolean(ON, false)) switch.edit().putBoolean(ON, true).commit()
    before.edit().clear().commit()
    for (name in listOf("watch.sealed", "watch-told.json")) File(app.noBackupFilesDir, name).delete()
    runCatching { KeyStore.getInstance("AndroidKeyStore").apply { load(null) }.deleteEntry("floti-watch") }
  }

  /** Off in a build push is not set up in, whatever the user chose in another. */
  val on: Boolean get() = switch.getBoolean(ON, false) && through.way != Way.notSetUp

  fun state(): Map<String, Any> {
    val way = through.way
    val push = if (way == Way.ready && on && unreachable) "unreachable" else way.name
    return mapOf("on" to on, "notifications" to shown.allowed, "push" to push)
  }

  /** What the core is given, or null with the switch off. */
  @Synchronized fun kept(): JSONObject? = if (on) sealed.read() else null

  /** The switch is on, with `plan`: what JavaScript hands over, and again when it changes. */
  @Synchronized
  fun use(plan: String) {
    check(through.way == Way.ready) { "push is not there" }
    val before = kept()
    val kept = JSONObject(plan)
    if (before?.has(PRIVATE_KEY) == true) {
      for (own in listOf(PRIVATE_KEY, PUBLIC_KEY, ADDRESS)) kept.putOpt(own, before.opt(own))
    } else {
      val pair = checkNotNull(Core.newKey()) { "no key could be made" }
      kept.put(PRIVATE_KEY, JSONArray(pair.copyOfRange(0, KEY_BYTES).numbers()))
      kept.put(PUBLIC_KEY, JSONArray(pair.copyOfRange(KEY_BYTES, pair.size).numbers()))
    }
    sealed.write(kept)
    // It is to be registered anew, whatever was still to be forgotten.
    switch.edit().putBoolean(ON, true).remove(FORGET).commit()
    shown.keepOnly(kept.hosts().map { it.getString("id") }.toSet())
    if (!kept.has(ADDRESS)) settle()
  }

  /** The switch is off: nothing of it stays here, and the push service forgets the phone as soon as it can be reached. */
  @Synchronized
  fun off() {
    if (through.way != Way.notSetUp) switch.edit().putBoolean(FORGET, true).commit()
    switch.edit().remove(ON).commit()
    sealed.delete()
    marks.delete()
    shown.takeAllDown()
    settle()
  }

  /** Has the push service know the phone or forget it, as the switch is. */
  fun settle() {
    if (through.way == Way.ready) address.settle()
  }

  private fun reached(reached: Boolean) {
    if (!reached) Log.w(TAG, "could not register for messages")
    if (unreachable == reached) {
      unreachable = !reached
      changed()
    }
  }

  /** The push service gave the phone this address, the same one or another. */
  fun addressed(value: String) {
    val hosts =
      synchronized(this) {
        // It came after the switch went off.
        val kept = kept() ?: return
        val address = JSONObject().put("kind", through.kind).put("value", value)
        if (kept.optJSONObject(ADDRESS)?.toString() == address.toString()) return
        sealed.write(kept.put(ADDRESS, address))
        kept.hosts().map { it.getString("id") }
      }
    changed()
    hosts.forEach { Answers.register(it) }
  }

  /** What `push:register` takes, or null while there is nothing to be told. */
  fun registration(): Map<String, Any>? {
    val kept = kept() ?: return null
    val address = kept.optJSONObject(ADDRESS) ?: return null
    val key = kept.getJSONArray(PUBLIC_KEY)
    return mapOf(
      "kind" to address.getString("kind"),
      "value" to address.getString("value"),
      "key" to ByteArray(key.length()) { key.getInt(it).toByte() },
    )
  }

  /** A message came, in base64url. It is opened, and shown or taken down, before this returns. */
  fun came(message: String?) {
    // Its kind alone is logged: an exception may hold what was to be shown.
    runCatching {
        val bytes = Base64.decode(message ?: return, BASE64)
        val kept = kept() ?: return
        val told = Core.open(bytes, kept.bytes(), marks.path, showing > 0, page) ?: return
        shown.told(JSONObject(told.decodeToString()), kept.hosts().size > 1)
      }
      .onFailure { Log.w(TAG, "could not show a message: ${it.javaClass.simpleName}") }
  }

  /** The person has the session on the screen, which ends what its notifications say. */
  @Synchronized
  fun seen(host: String, session: Long) {
    page = "$host/$session"
    shown.seen(host, session)
  }

  /** They left its page, which another's may have taken the place of. */
  @Synchronized
  fun left(host: String, session: Long) {
    if (page == "$host/$session") page = ""
  }

  /** An activity came on the screen, or left it. */
  fun moved(shows: Boolean) {
    if (!shows) {
      showing--
      return
    }
    if (showing++ > 0) return
    // Google's own word: ask each time the app is opened, as an address does not last.
    settle()
  }
}

/** The hosts of what is kept. */
internal fun JSONObject.hosts(): List<JSONObject> = getJSONArray("hosts").let { all -> List(all.length()) { all.getJSONObject(it) } }

internal fun JSONObject.bytes(): ByteArray = toString().encodeToByteArray()

/** As the core reads bytes. */
internal fun ByteArray.numbers(): List<Int> = map { it.toInt() and 0xff }
