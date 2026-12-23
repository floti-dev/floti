package dev.floti.push

import android.content.Context
import com.google.android.gms.common.ConnectionResult
import com.google.android.gms.common.GoogleApiAvailabilityLight
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.installations.FirebaseInstallations
import com.google.firebase.messaging.FirebaseMessaging

/** An old Google Play services still carries messages. */
private val NOT_THERE = setOf(ConnectionResult.SERVICE_MISSING, ConnectionResult.SERVICE_DISABLED, ConnectionResult.SERVICE_INVALID)

/** Whether messages can come to this phone at all. The names are JavaScript's too. */
internal enum class Way {
  ready,
  notSetUp,
  noPlayServices,
}

/**
 * What messages come through. An address it gives comes to `Push.addressed`,
 * and a message to `Push.came`. Google's library is started here and not by its
 * own provider, which the manifest takes out, so nothing contacts Google before
 * the switch is on.
 */
internal class Google(private val app: Context) {
  /** The kind of its addresses, as the relay knows it. */
  val kind = "fcm"

  val way: Way
    get() =
      when {
        !GoogleProject.isFilledIn -> Way.notSetUp
        GoogleApiAvailabilityLight.getInstance().isGooglePlayServicesAvailable(app) in NOT_THERE -> Way.noPlayServices
        else -> Way.ready
      }

  /** Makes it ready to be given messages, contacting nobody. */
  fun begin() {
    if (FirebaseApp.getApps(app).isNotEmpty()) return
    val options =
      FirebaseOptions.Builder()
        .setProjectId(GoogleProject.PROJECT_ID)
        .setApplicationId(GoogleProject.APPLICATION_ID)
        .setApiKey(GoogleProject.API_KEY)
        .setGcmSenderId(GoogleProject.SENDER_ID)
        .build()
    FirebaseApp.initializeApp(app, options)
  }

  /** Asks for this phone's address, again each time: it changes by itself. `asked` is told whether it was reached. */
  fun register(asked: (Boolean) -> Unit) {
    begin()
    FirebaseMessaging.getInstance().register().addOnCompleteListener { asked(it.isSuccessful) }
  }

  /** Has it forget the phone. `done` is told whether it has. */
  fun forget(done: (Boolean) -> Unit) {
    begin()
    FirebaseMessaging.getInstance()
      .unregister()
      .continueWithTask { gone ->
        // Without a failure to tell of, the address itself goes too.
        if (gone.isSuccessful) FirebaseInstallations.getInstance().delete() else gone
      }
      .addOnCompleteListener { done(it.isSuccessful) }
  }
}
