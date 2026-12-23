package dev.floti.push

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Build
import android.os.PersistableBundle
import android.util.Log
import java.security.SecureRandom
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import org.json.JSONArray
import org.json.JSONObject

private const val GOING = "going"
private const val UNSENT = "unsent"
private const val REGISTER = "register"
private const val ONCE_BYTES = 16

/**
 * What a person answered in a notification, carried to its host by a job, as
 * the process may not outlive the tap. An answer is kept sealed until it is
 * known how it went, and a reply that did not get there until it is used in
 * the session's box.
 *
 * A job asks for no network: one without internet may still reach a computer
 * beside it, and what cannot is said at once.
 */
internal object Answers {
  val work: ExecutorService = Executors.newCachedThreadPool()
  private val random = SecureRandom()
  private lateinit var app: Context
  private lateinit var sealed: Sealed

  fun begin(app: Context) {
    this.app = app
    sealed = Sealed(app, "push-answers.sealed")
    work.execute { runCatching { settleLeft() } }
  }

  /** The person answered `note` by the button `what`: `said` is their reply, or the button's name. */
  fun given(note: JSONObject, what: String, said: String, promptId: String) {
    val ask = JSONObject().put("session", note.getLong("session"))
    when (what) {
      REPLY -> {
        val once = ByteArray(ONCE_BYTES).also(random::nextBytes)
        ask.put("is", "text").put("text", said).put("once", JSONArray(once.numbers()))
      }
      LESS -> ask.put("is", "level").put("level", "needsMe")
      else -> ask.put("is", "prompt").put("promptId", promptId).put("answer", if (what == ALLOW) "allowOnce" else "deny")
    }
    val id = random.nextInt(Int.MAX_VALUE)
    val answer = JSONObject().put("note", note).put("ask", ask).put("said", said)
    change { it.part(GOING).put(id.toString(), answer) }
    Push.shown.post(note, Said(said, "Sending", How.GOING), alert = false)
    if (!schedule(id, null)) settle(id, outcome("notSent", "Android did not let it be sent."))
  }

  /** Tells `host` where messages come to from here on. JavaScript does too, on each connection it makes. */
  fun register(host: String) {
    schedule(random.nextInt(Int.MAX_VALUE), PersistableBundle().apply { putString(REGISTER, host) })
  }

  private fun schedule(id: Int, extras: PersistableBundle?): Boolean {
    val jobs = app.getSystemService(JobScheduler::class.java)
    fun job() =
      JobInfo.Builder(id, ComponentName(app, Carrier::class.java)).apply { if (extras != null) setExtras(extras) }
    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
      if (jobs.schedule(job().setExpedited(true).build()) == JobScheduler.RESULT_SUCCESS) return true
    }
    // The app has used up its share of those, or the system has none.
    return jobs.schedule(job().setOverrideDeadline(0).build()) == JobScheduler.RESULT_SUCCESS
  }

  /** Does what job `id` is for, and waits for it. */
  fun carry(id: Int, register: String?) {
    if (register != null) {
      send(register, JSONObject().put("is", "register"))
      return
    }
    val answer = going(id) ?: return
    val note = answer.getJSONObject("note")
    settle(id, send(note.getString("host"), answer.getJSONObject("ask")))
  }

  private fun send(host: String, ask: JSONObject): JSONObject {
    val kept = Push.kept() ?: return outcome("notSent", "Notifications were turned off.")
    val sent = Core.send(Signer, kept.bytes(), host, ask.bytes()) ?: return outcome("notSent", "Floti could not send it.")
    return JSONObject(sent.decodeToString())
  }

  /** Says how it went, and keeps a reply that did not get there. */
  private fun settle(id: Int, outcome: JSONObject) {
    val answer = going(id) ?: return
    val note = answer.getJSONObject("note")
    val said = answer.getString("said")
    val ask = answer.getJSONObject("ask")
    val isReply = ask.getString("is") == "text"
    val isLevel = ask.getString("is") == "level"
    val how = outcome.getString("is")
    val done = how == "done"
    val session = "${note.getString("host")}/${note.getLong("session")}"
    change {
      it.part(GOING).remove(id.toString())
      if (isReply && !done) {
        // Below one that is still there.
        val unsent = it.part(UNSENT)
        unsent.put(session, listOf(unsent.optString(session), said).filter(String::isNotEmpty).joinToString("\n\n"))
      }
    }
    val went =
      when {
        done && isReply -> "Sent"
        done && isLevel -> "Changed"
        done -> if (said == "Allow") "Allowed" else "Denied"
        else ->
          listOfNotNull(
              (if (isLevel) "Not changed." else "Not sent.").takeIf { how != "unknown" },
              outcome.getString("reason"),
              "Your reply is kept in the session.".takeIf { isReply },
            )
            .joinToString(" ")
      }
    Push.shown.answered(note, Said(said, went, if (done) How.DONE else How.FAILED), isReply)
    if (isReply && !done) Push.changed()
  }

  /** What was still going when the process last ended, with no job left to go on with it. */
  private fun settleLeft() {
    val jobs = app.getSystemService(JobScheduler::class.java)
    val left = synchronized(this) { sealed.read()?.optJSONObject(GOING)?.keys()?.asSequence()?.toList() }.orEmpty()
    for (id in left.map(String::toInt)) {
      if (jobs.getPendingJob(id) == null) settle(id, outcome("unknown", "It may not have arrived."))
    }
  }

  @Synchronized private fun going(id: Int): JSONObject? = sealed.read()?.optJSONObject(GOING)?.optJSONObject(id.toString())

  /** The reply of a session that did not get there, or null. */
  @Synchronized
  fun unsent(host: String, session: Long): String? =
    sealed.read()?.optJSONObject(UNSENT)?.optString("$host/$session")?.ifEmpty { null }

  /** `text` was used, or is not wanted. Another that came meanwhile stays. */
  fun drop(host: String, session: Long, text: String) = change {
    val unsent = it.part(UNSENT)
    if (unsent.optString("$host/$session") == text) unsent.remove("$host/$session")
  }

  @Synchronized
  private fun change(act: (JSONObject) -> Unit) {
    val all = sealed.read() ?: JSONObject()
    act(all)
    if (all.part(GOING).length() + all.part(UNSENT).length() == 0) sealed.delete() else sealed.write(all)
  }

  private fun JSONObject.part(name: String): JSONObject = optJSONObject(name) ?: JSONObject().also { put(name, it) }

  private fun outcome(how: String, reason: String) = JSONObject().put("is", how).put("reason", reason)
}

/** The jobs themselves. */
internal class Carrier : JobService() {
  override fun onStartJob(job: JobParameters): Boolean {
    Answers.work.execute {
      runCatching { Answers.carry(job.jobId, job.extras.getString(REGISTER)) }
        .onFailure { Log.w(TAG, "could not carry an answer: ${it.javaClass.simpleName}") }
      jobFinished(job, false)
    }
    return true
  }

  /** It goes on for as long as the process does. What it does not come to is settled as the next one begins. */
  override fun onStopJob(job: JobParameters): Boolean = false
}
