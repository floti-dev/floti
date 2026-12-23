package dev.floti.push

import android.app.KeyguardManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.util.Log
import androidx.core.app.RemoteInput
import org.json.JSONObject

internal const val ALLOW = "dev.floti.push.ALLOW"
internal const val DENY = "dev.floti.push.DENY"
internal const val REPLY = "dev.floti.push.REPLY"
internal const val LESS = "dev.floti.push.LESS"
private const val TIDY = "dev.floti.push.TIDY"
private const val NOTE = "note"

/** The notifications' buttons, and their going away. */
internal class Buttons : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val text = RemoteInput.getResultsFromIntent(intent)?.getCharSequence(REPLY)?.toString()
    val receiving = goAsync()
    Answers.work.execute {
      runCatching {
          when (intent.action) {
            TIDY -> intent.data?.path?.removePrefix("/")?.let(Push.shown::dismissed)
            else -> answered(context, intent, text)
          }
        }
        .onFailure { Log.w(TAG, "could not take an answer: ${it.javaClass.simpleName}") }
      receiving.finish()
    }
  }

  private fun answered(context: Context, intent: Intent, text: String?) {
    val note = JSONObject(intent.getStringExtra(NOTE) ?: return)
    val said =
      when (intent.action) {
        ALLOW -> "Allow"
        DENY -> "Deny"
        LESS -> LESS_LABEL
        else -> text?.takeIf { it.isNotBlank() } ?: return
      }
    // From Android 12 the system asks for the unlock itself.
    val locked = context.getSystemService(KeyguardManager::class.java).isDeviceLocked
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S && locked && intent.action in listOf(ALLOW, REPLY)) {
      Push.shown.post(note, Said(said, "Not sent. Unlock the phone first.", How.FAILED), alert = false)
      return
    }
    Answers.given(note, intent.action ?: return, said, promptId = intent.data?.lastPathSegment.orEmpty())
  }

  companion object {
    /**
     * Has `what` be the answer to `note`. Each prompt has an intent of its own,
     * so a button that is still on the screen never answers a later one.
     */
    fun answer(app: Context, note: JSONObject, what: String, promptId: String): PendingIntent {
      val place = "${note.getString("host")}/${note.getLong("session")}/${note.getString("kind")}"
      val link = "floti://answer/$place/${note.getLong("atMs")}/$promptId"
      val intent = Intent(what, Uri.parse(link), app, Buttons::class.java).putExtra(NOTE, note.toString())
      // The system writes the text into a reply's.
      val mutable =
        when {
          what != REPLY -> PendingIntent.FLAG_IMMUTABLE
          Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> PendingIntent.FLAG_MUTABLE
          else -> 0
        }
      return PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_UPDATE_CURRENT or mutable)
    }

    /** Hears that the person swiped away one of the session `tag` names. */
    fun tidy(app: Context, tag: String): PendingIntent {
      val intent = Intent(TIDY, Uri.parse("floti://answer/$tag"), app, Buttons::class.java)
      return PendingIntent.getBroadcast(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)
    }
  }
}
