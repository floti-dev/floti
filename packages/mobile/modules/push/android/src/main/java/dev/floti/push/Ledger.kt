package dev.floti.push

import org.json.JSONArray
import org.json.JSONObject

private const val GOING = "going"
private const val UNSENT = "unsent"
private const val PROMPTS = "prompts"
private const val DONE = "done"
private const val UNSURE = "unsure"

/** How many answered prompts are remembered, the newest. */
private const val MOST_PROMPTS = 100

/** Where JSON is kept. */
internal interface Store {
  fun read(): JSONObject?

  fun write(json: JSONObject)

  fun delete()
}

/** How an answer went, as the core's `push::Outcome` has it. */
internal class Went(val how: String, val reason: String)

/**
 * The answers on their way, the replies that did not get there, and which
 * prompts were answered. It outlives the process, as an answer may.
 *
 * A prompt takes one answer. Another tap on its buttons, before they are gone
 * from the screen, begins none, so no refusal of a second is told over the
 * first. Where an earlier try may have arrived, a refusal does not say that it
 * did not.
 */
internal class Ledger(private val store: Store) {
  /** Those this process has in hand, which are not left over from another. */
  private val inHand = mutableSetOf<Int>()

  /** Keeps `answer`, whose `ask` is what the core carries, and says whether it is to be carried. */
  @Synchronized
  fun begin(id: Int, answer: JSONObject): Boolean {
    val prompt = promptOf(answer)
    val all = store.read() ?: JSONObject()
    val prompts = promptsOf(all)
    val before = prompts[prompt]
    if (before == GOING || before == DONE) return false
    if (prompt != null) keepPrompts(all, prompts.also { it[prompt] = GOING })
    all.part(GOING).put(id.toString(), answer.put(UNSURE, before == UNSURE))
    inHand += id
    keep(all)
    return true
  }

  /** The answer to carry, or null when there is none any more. One that was begun to be carried before may have arrived then. */
  @Synchronized
  fun carry(id: Int): JSONObject? {
    inHand += id
    val all = store.read() ?: return null
    val answer = all.part(GOING).optJSONObject(id.toString()) ?: return null
    if (answer.optBoolean("tried")) answer.put(UNSURE, true)
    keep(all.apply { part(GOING).put(id.toString(), answer.put("tried", true)) })
    return answer
  }

  /** The answer is over, as it `went`. Answers it and how that is to be told, or null when it was over before. */
  @Synchronized
  fun end(id: Int, went: Went): Pair<JSONObject, Went>? {
    val all = store.read() ?: return null
    val answer = all.part(GOING).remove(id.toString()) as JSONObject? ?: return null
    inHand -= id
    val prompt = promptOf(answer)
    val told =
      if (prompt != null && went.how == "refused" && answer.optBoolean(UNSURE)) Went("unknown", "Your first answer may have arrived.")
      else went
    if (prompt != null) {
      val prompts = promptsOf(all)
      // Taken out first, so it is the newest.
      prompts.remove(prompt)
      if (told.how == "done") prompts[prompt] = DONE
      if (told.how == "unknown") prompts[prompt] = UNSURE
      keepPrompts(all, prompts)
    }
    val ask = answer.getJSONObject("ask")
    if (ask.getString("is") == "text" && told.how != "done") {
      // Below one that is still there.
      val unsent = all.part(UNSENT)
      val session = sessionOf(answer)
      unsent.put(session, listOf(unsent.optString(session), ask.getString("text")).filter(String::isNotEmpty).joinToString("\n\n"))
    }
    keep(all)
    return answer to told
  }

  /** Those another process left behind. */
  @Synchronized
  fun left(): List<Int> {
    val going = store.read()?.optJSONObject(GOING) ?: return emptyList()
    return going.keys().asSequence().map(String::toInt).filter { it !in inHand }.toList()
  }

  /** The reply of `session`, `host/number`, that did not get there, or null. */
  @Synchronized fun unsent(session: String): String? = store.read()?.optJSONObject(UNSENT)?.optString(session)?.ifEmpty { null }

  /** `text` was used, or is not wanted. Another that came meanwhile stays. */
  @Synchronized
  fun drop(session: String, text: String) {
    val all = store.read() ?: return
    val unsent = all.part(UNSENT)
    if (unsent.optString(session) != text) return
    unsent.remove(session)
    keep(all)
  }

  /** How each prompt that was answered stands, the newest last. */
  private fun promptsOf(all: JSONObject): LinkedHashMap<String?, String> {
    val kept = all.optJSONArray(PROMPTS) ?: JSONArray()
    val prompts = LinkedHashMap<String?, String>()
    for (at in 0 until kept.length()) kept.getJSONArray(at).let { prompts[it.getString(0)] = it.getString(1) }
    return prompts
  }

  private fun keepPrompts(all: JSONObject, prompts: Map<String?, String>) {
    val newest = prompts.entries.toList().takeLast(MOST_PROMPTS)
    all.put(PROMPTS, JSONArray(newest.map { (prompt, state) -> JSONArray(listOf(prompt, state)) }))
  }

  private fun keep(all: JSONObject) {
    val isEmpty = all.part(GOING).length() + all.part(UNSENT).length() + promptsOf(all).size == 0
    if (isEmpty) store.delete() else store.write(all)
  }

  private fun promptOf(answer: JSONObject): String? {
    val ask = answer.getJSONObject("ask")
    return if (ask.getString("is") == "prompt") "${sessionOf(answer)}/${ask.getString("promptId")}" else null
  }

  private fun sessionOf(answer: JSONObject) = answer.getJSONObject("note").run { "${getString("host")}/${getLong("session")}" }

  private fun JSONObject.part(name: String): JSONObject = optJSONObject(name) ?: JSONObject().also { put(name, it) }
}
