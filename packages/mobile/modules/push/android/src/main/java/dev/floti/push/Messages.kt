package dev.floti.push

import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage

/** What Google calls, on a thread of its own and with the phone held awake for as long as it takes. */
internal class Messages : FirebaseMessagingService() {
  /** The installation is what the phone is addressed by (`firebase_messaging_installation_id_enabled`). */
  override fun onRegistered(installationId: String) = Push.addressed(installationId)

  override fun onMessageReceived(message: RemoteMessage) = Push.came(message.data["m"])
}
