package dev.floti.push

import android.app.Notification
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.Bundle
import android.service.notification.StatusBarNotification
import androidx.core.app.NotificationChannelCompat
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.app.Person
import androidx.core.app.RemoteInput
import androidx.core.content.ContextCompat
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import org.json.JSONObject

private const val NEEDS_YOU = "needs-you"
private const val FINISHED = "finished"
private const val MESSAGES = "messages"

/** What a session came to, by its tag. */
private const val SESSION_ID = 2

/** What stands for all of a computer's, by the host, until they are opened up. */
private const val ALL_ID = 3

/** A reply that did not get there and whose session has other news by now, by the session's tag. */
private const val UNSENT_ID = 4

/** What its agent wrote to the person itself, beside the session's other one. */
private const val MESSAGE_ID = 5

/** The button that has the person told less of a session, as the app calls that level. */
internal const val LESS_LABEL = "Only when it needs me"

/** What a notification was made of, for making it again with an answer in it. */
private const val NOTE = "dev.floti.push.note"
private const val SAID = "dev.floti.push.said"

/** How long one stays that the person has answered, should the host's word that it is over be late. */
private const val ANSWERED_MS = 30_000L

/** An adaptive icon's side, and the mark's in it, in dp. */
private const val ICON_DP = 108
private const val MARK_DP = 44

/** What the person answered in a notification, and how it went. */
internal class Said(
  /** In their words, or the button's. */
  val text: String,
  /** What Floti says of it. */
  val went: String,
  val how: How,
)

internal enum class How {
  GOING,
  DONE,
  /** It did not get there, or may not have. */
  FAILED,
}

/** An agent program Floti has a mark of, by the host's backend id. */
private enum class Agent(val id: String, val title: String, val mark: Int) {
  CLAUDE_CODE("claude-code", "Claude Code", R.drawable.agent_claude_code),
  CODEX("codex", "Codex", R.drawable.agent_codex),
  ANTIGRAVITY("antigravity", "Antigravity", R.drawable.agent_antigravity),
}

/**
 * The app's notifications: a conversation for each session, grouped by
 * computer. The lock screen shows none of their words where the person hides
 * them. A `note` is the core's (`push::Note`), with whether the phone has
 * `several` computers.
 */
internal class Shown(private val app: Context) {
  private val manager = NotificationManagerCompat.from(app)

  init {
    fun channel(id: String, importance: Int, name: String) =
      NotificationChannelCompat.Builder(id, importance).setName(name).build()
    manager.createNotificationChannelsCompat(
      listOf(
        channel(NEEDS_YOU, NotificationManagerCompat.IMPORTANCE_HIGH, "Needs you"),
        channel(FINISHED, NotificationManagerCompat.IMPORTANCE_DEFAULT, "Finished"),
        channel(MESSAGES, NotificationManagerCompat.IMPORTANCE_HIGH, "Messages from agents"),
      )
    )
    // Version 0.1's, for the entry its service had.
    manager.deleteNotificationChannel("watching")
  }

  val allowed: Boolean get() = manager.areNotificationsEnabled()

  /** Does what the core made of a message (`push::Told`). */
  fun told(told: JSONObject, several: Boolean) {
    if (told.getString("is") == "takeDown") return takeDown(told.getString("host"), told.getLong("session"))
    val note = told.getJSONObject("note").put("several", several)
    val alert = told.getBoolean("alert")
    if (!alert) {
      // One the person swiped away does not come back to say more, nor over their answer.
      val there = active(tagOf(note), idOf(note)) ?: return
      if (there.extras.getBoolean(SAID)) return
    }
    post(note, null, alert)
  }

  /** Says how an answer to `note` goes, unless another has its place by now. */
  fun answered(note: JSONObject, said: Said, isReply: Boolean) {
    val there = active(tagOf(note), idOf(note))?.extras?.getString(NOTE)?.let(::JSONObject)
    when {
      there?.getLong("atMs") == note.getLong("atMs") -> post(note, said, alert = said.how == How.FAILED)
      said.how == How.FAILED && isReply -> post(note, said, alert = true, id = UNSENT_ID)
    }
  }

  /** Without the permission the system shows none, and says nothing of it. */
  @Suppress("MissingPermission")
  fun post(note: JSONObject, said: Said?, alert: Boolean, id: Int = idOf(note)) {
    val tag = tagOf(note)
    val host = note.getString("host")
    val name = note.getString("name").ifBlank { "Session ${note.getLong("session")}" }
    val agent = agentOf(note)
    val opens = opens(host, note.getLong("session"))
    val builder =
      NotificationCompat.Builder(app, if (note.needsYou) NEEDS_YOU else if (note.isMessage) MESSAGES else FINISHED)
        .setSmallIcon(R.drawable.floti_mark)
        .setStyle(conversation(note, name, agent, said))
        .setWhen(note.getLong("atMs"))
        .setCategory(NotificationCompat.CATEGORY_MESSAGE)
        .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
        .setAllowSystemGeneratedContextualActions(false)
        .setOnlyAlertOnce(!alert)
        .setAutoCancel(true)
        .setContentIntent(activity(opens))
        .setDeleteIntent(Buttons.tidy(app, tag))
        .setGroup(groupOf(host))
        .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
        .addExtras(
          Bundle().apply {
            putString(NOTE, note.toString())
            putBoolean(SAID, said != null)
          }
        )
    if (id != UNSENT_ID) {
      publish(tag, name, agent, opens)
      builder.setShortcutId(tag)
      actionsOf(note, said).forEach { builder.addAction(it) }
      if (said?.how == How.DONE) builder.setTimeoutAfter(ANSWERED_MS)
    }
    manager.notify(tag, id, builder.build())
    manager.notify(host, ALL_ID, all(host, note.getString("computer")))
  }

  /** What the agent said or asks, then what the person answered and how that went. */
  private fun conversation(note: JSONObject, name: String, agent: Person, said: Said?): NotificationCompat.Style {
    val now = System.currentTimeMillis()
    // As a group's, whose title is the session's name and not the agent's.
    val style =
      NotificationCompat.MessagingStyle(Person.Builder().setName("You").build())
        .setConversationTitle(name)
        .setGroupConversation(true)
        .addMessage(textOf(note), note.getLong("atMs"), agent)
    if (said != null) {
      style.addMessage(said.text, now, null as Person?)
      val floti = Person.Builder().setName("Floti").setIcon(icon(R.drawable.floti_mark)).build()
      style.addMessage(said.went, now, floti)
    }
    return style
  }

  private fun textOf(note: JSONObject): String {
    val text = if (note.isNull("text")) "" else note.getString("text")
    if (text.isBlank()) return if (note.needsYou) "Needs you" else if (note.isMessage) "Sent you a message" else "Finished"
    if (!note.getBoolean("cut")) return text
    return if (note.needsYou) "$text…\n\nToo long to show in full." else "$text…"
  }

  private fun actionsOf(note: JSONObject, said: Said?): List<NotificationCompat.Action> {
    // There is more to say to a session, and a prompt takes one answer.
    if (said?.how == How.GOING || said?.how == How.DONE && note.needsYou) return emptyList()
    fun action(label: String, what: String, ask: String) =
      NotificationCompat.Action.Builder(0, label, Buttons.answer(app, note, what, ask))
    if (!note.needsYou) {
      val reply =
        action("Reply", REPLY, "")
          .addRemoteInput(RemoteInput.Builder(REPLY).setLabel("Reply").build())
          .setAllowGeneratedReplies(false)
          .setSemanticAction(NotificationCompat.Action.SEMANTIC_ACTION_REPLY)
          // What it says is run on the computer.
          .setAuthenticationRequired(true)
          .build()
      if (note.isMessage) return listOf(reply)
      return listOf(reply, action(LESS_LABEL, LESS, "").build())
    }
    val prompt = note.optJSONObject("prompt")
    val answers = prompt?.getJSONArray("answers")?.let { all -> List(all.length()) { all.getString(it) } }.orEmpty()
    val terminal by lazy {
      val opens = opens(note.getString("host"), note.getLong("session"), "/terminal")
      NotificationCompat.Action.Builder(0, "Open terminal", activity(opens)).build()
    }
    return buildList {
      if ("allowOnce" in answers) {
        add(action("Allow", ALLOW, prompt!!.getString("id")).setAuthenticationRequired(true).build())
      }
      if ("deny" in answers) add(action("Deny", DENY, prompt!!.getString("id")).build())
      if ("allowOnce" !in answers) add(terminal)
    }
  }

  /**
   * What stands for a computer's. The system makes one of its own where an app
   * has none, and a tap on that takes every session's down.
   */
  private fun all(host: String, computer: String): Notification =
    NotificationCompat.Builder(app, FINISHED)
      .setSmallIcon(R.drawable.floti_mark)
      .setSubText(computer)
      .setVisibility(NotificationCompat.VISIBILITY_PRIVATE)
      .setGroup(groupOf(host))
      .setGroupSummary(true)
      .setGroupAlertBehavior(NotificationCompat.GROUP_ALERT_CHILDREN)
      .setContentIntent(app.packageManager.getLaunchIntentForPackage(app.packageName)?.let(::activity))
      .build()

  /** The session was dealt with. What its agent wrote stays, and so does a reply that did not get there. */
  fun takeDown(host: String, session: Long) = cancel(host, setOf("$host/$session" to SESSION_ID))

  /** The person has the session on the screen, with any reply that did not get there in its box. */
  fun seen(host: String, session: Long) {
    cancel(host, setOf(SESSION_ID, MESSAGE_ID, UNSENT_ID).map { "$host/$session" to it }.toSet())
  }

  /** Takes down those of `host` that say what is over, but of the sessions that still need the person or are at rest. */
  fun stand(host: String, needsYou: Set<Long>, finished: Set<Long>) {
    val over =
      manager.activeNotifications.filter { each ->
        if (each.id != SESSION_ID || each.tag?.substringBefore('/') != host) return@filter false
        val note = JSONObject(each.notification.extras.getString(NOTE) ?: return@filter false)
        note.getLong("session") !in if (note.needsYou) needsYou else finished
      }
    cancel(host, over.map { it.tag to it.id }.toSet())
  }

  /** Takes down those of `host`, by tag and id, and what is left standing for none. */
  private fun cancel(host: String, gone: Set<Pair<String, Int>>) {
    for ((tag, id) in gone) manager.cancel(tag, id)
    // They may still be listed for a moment.
    val isGone = { each: StatusBarNotification -> (each.tag to each.id) in gone }
    for (tag in gone.map { it.first }.toSet()) unpublish(tag, isGone)
    tidy(host, isGone)
  }

  /** The person swiped away one of the session `tag` names. */
  fun dismissed(tag: String) {
    unpublish(tag)
    tidy(tag.substringBefore('/'))
  }

  /** Takes down what stands for a computer's once there is none. */
  private fun tidy(host: String, but: (StatusBarNotification) -> Boolean = { false }) {
    val left = manager.activeNotifications.any { it.id != ALL_ID && it.tag?.substringBefore('/') == host && !but(it) }
    if (!left) manager.cancel(host, ALL_ID)
  }

  /** Takes down those of computers that are not among `hosts` any more. */
  fun keepOnly(hosts: Set<String>) {
    val byHost = manager.activeNotifications.filter { it.tag != null }.groupBy { it.tag.substringBefore('/') }
    for ((host, theirs) in byHost) {
      if (host !in hosts) cancel(host, theirs.map { it.tag to it.id }.toSet())
    }
  }

  fun takeAllDown() {
    keepOnly(emptySet())
    manager.cancelAll()
  }

  private fun active(tag: String, id: Int): Notification? =
    manager.activeNotifications.find { it.id == id && it.tag == tag }?.notification

  private fun idOf(note: JSONObject) = if (note.isMessage) MESSAGE_ID else SESSION_ID

  /**
   * Makes the session a conversation to the system, which it takes from a
   * shortcut. That goes with the last of its notifications, and is on the app's icon until then.
   */
  private fun publish(tag: String, name: String, agent: Person, opens: Intent) {
    val shortcut =
      ShortcutInfoCompat.Builder(app, tag)
        .setShortLabel(name)
        .setPerson(agent)
        .apply { agent.icon?.let { setIcon(it) } }
        .setIntent(opens)
        .setLongLived(true)
        .build()
    ShortcutManagerCompat.pushDynamicShortcut(app, shortcut)
  }

  /** Takes the shortcut away once no notification of the session's is left but one of a reply. */
  private fun unpublish(tag: String, but: (StatusBarNotification) -> Boolean = { false }) {
    val left = manager.activeNotifications.any { it.tag == tag && it.id != UNSENT_ID && !but(it) }
    if (!left) ShortcutManagerCompat.removeLongLivedShortcuts(app, listOf(tag))
  }

  /** The agent, and its computer where there are several: a conversation shows no other line of the app's. */
  private fun agentOf(note: JSONObject): Person {
    val id = note.getString("agent")
    val known = Agent.entries.find { it.id == id }
    val computer = note.getString("computer").takeIf { note.getBoolean("several") }
    return Person.Builder()
      .setKey("${note.getString("host")}/$id")
      .setName(listOfNotNull(known?.title ?: id.ifBlank { "Agent" }, computer).joinToString(" · "))
      .setIcon(known?.let { icon(it.mark) })
      .build()
  }

  /** A mark on the app icon's ground, for the system to cut to its shape. */
  private fun icon(mark: Int): IconCompat {
    val density = app.resources.displayMetrics.density
    val side = (ICON_DP * density).toInt()
    val inset = ((ICON_DP - MARK_DP) / 2 * density).toInt()
    val face = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
    val canvas = Canvas(face)
    canvas.drawColor(ContextCompat.getColor(app, R.color.mark_ground))
    ContextCompat.getDrawable(app, mark)?.mutate()?.run {
      setTint(ContextCompat.getColor(app, R.color.mark))
      setBounds(inset, inset, side - inset, side - inset)
      draw(canvas)
    }
    return IconCompat.createWithAdaptiveBitmap(face)
  }

  /** The link to a session's page. Only this app is given it, whatever else takes such a link. */
  private fun opens(host: String, session: Long, view: String = "") =
    Intent(Intent.ACTION_VIEW, Uri.parse("floti://session/$host/$session$view")).setPackage(app.packageName)

  private fun activity(intent: Intent): PendingIntent =
    PendingIntent.getActivity(app, 0, intent, PendingIntent.FLAG_IMMUTABLE)

  private fun groupOf(host: String) = "sessions/$host"

  private fun tagOf(note: JSONObject) = "${note.getString("host")}/${note.getLong("session")}"
}

private val JSONObject.needsYou: Boolean get() = getString("kind") == "needsYou"

private val JSONObject.isMessage: Boolean get() = getString("kind") == "message"
