package dev.floti.push

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent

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
