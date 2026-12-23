package dev.floti.push

import android.content.BroadcastReceiver
import android.content.ContentProvider
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.database.Cursor
import android.net.Uri

/** A push service that contacts nobody. A host is given its address, and `PretendMessage` brings the messages. */
private class Pretend : PushService {
  override val kind = "fcm"

  override val way = Way.ready

  override fun begin() {}

  override fun register(asked: (Boolean) -> Unit) {
    asked(true)
    Answers.work.execute { Push.addressed("pretend") }
  }

  override fun forget(done: (Boolean) -> Unit) = done(true)
}

/** Puts it in Google's place while no project is filled in. A provider is made before the application begins. */
class PretendSetup : ContentProvider() {
  override fun onCreate(): Boolean {
    if (!GoogleProject.isFilledIn) Push.service = { Pretend() }
    return true
  }

  override fun query(uri: Uri, columns: Array<String>?, where: String?, values: Array<String>?, order: String?): Cursor? = null

  override fun getType(uri: Uri): String? = null

  override fun insert(uri: Uri, values: ContentValues?): Uri? = null

  override fun delete(uri: Uri, where: String?, values: Array<String>?): Int = 0

  override fun update(uri: Uri, values: ContentValues?, where: String?, args: Array<String>?): Int = 0
}

/** Hands on a sealed message as `Messages` does. One that no host of the phone's sealed opens nothing. */
class PretendMessage : BroadcastReceiver() {
  override fun onReceive(context: Context, intent: Intent) {
    val receiving = goAsync()
    Answers.work.execute {
      Push.came(intent.getStringExtra("m"))
      receiving.finish()
    }
  }
}
