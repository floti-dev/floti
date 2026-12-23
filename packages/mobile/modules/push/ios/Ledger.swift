import Foundation

/** What the core carries to a host (`push::Ask`). */
struct Ask: Codable, Equatable {
  let kind: String
  var session: Int?
  var promptId: String?
  var answer: String?
  var text: String?
  var once: [UInt8]?
  var level: String?

  private enum CodingKeys: String, CodingKey {
    case kind = "is"
    case session, promptId, answer, text, once, level
  }

  static let register = Ask(kind: "register")
}

/** How an answer went, as the core's `push::Outcome` has it. */
struct Went: Codable, Equatable {
  let how: String
  var reason: String?

  private enum CodingKeys: String, CodingKey {
    case how = "is"
    case reason
  }
}

/** What the person answered to a note: `said` is their reply, or the button's name. */
struct Answer: Codable, Equatable {
  let note: Note
  let ask: Ask
  let said: String
  /** An earlier answer to the same prompt may have arrived. */
  var unsure = false

  var isReply: Bool { ask.kind == "text" }
  /** The prompt it is for, or null. */
  fileprivate var prompt: String? { ask.kind == "prompt" ? "\(note.page)/\(ask.promptId ?? "")" : nil }
}

/** How many answered prompts are remembered, the newest. */
private let mostPrompts = 100

/**
 * The answers on their way, the replies that did not get there, and which
 * prompts were answered. It outlives the process, as an answer may.
 *
 * A prompt takes one answer. Where an earlier try may have arrived, a refusal
 * does not say that it did not. As Android's (`Ledger.kt`).
 */
final class Ledger: @unchecked Sendable {
  private enum Prompt: String, Codable { case going, done, unsure }

  private struct Answered: Codable {
    let id: String
    let how: Prompt
  }

  private struct Kept: Codable {
    var going: [String: Answer] = [:]
    var unsent: [String: String] = [:]
    /** The newest last. */
    var prompts: [Answered] = []
  }

  private let store: Store
  private let lock = NSLock()
  /** Those this process has in hand, which are not left over from another. */
  private var inHand: Set<String> = []

  init(_ store: Store) { self.store = store }

  /** Keeps `answer` and says whether it is to be carried. */
  func begin(_ id: String, _ answer: Answer) throws -> Bool {
    try lock.withLock {
      var all = try read()
      var answer = answer
      if let prompt = answer.prompt {
        let before = all.prompts.first { $0.id == prompt }?.how
        if before == .going || before == .done { return false }
        answer.unsure = before == .unsure
        note(prompt, .going, in: &all)
      }
      all.going[id] = answer
      try write(all)
      inHand.insert(id)
      return true
    }
  }

  /** The answer is over, as it `went`. Answers it, how that is to be told and whether that was kept, or null when it was over before. */
  func end(_ id: String, _ went: Went) -> (Answer, Went, isKept: Bool)? {
    lock.withLock {
      guard var all = try? read(), let answer = all.going.removeValue(forKey: id) else { return nil }
      inHand.remove(id)
      var told = went
      if let prompt = answer.prompt {
        if went.how == "refused" && answer.unsure { told = Went(how: "unknown", reason: "Your first answer may have arrived.") }
        note(prompt, told.how == "done" ? .done : told.how == "unknown" ? .unsure : nil, in: &all)
      }
      if answer.isReply && told.how != "done" {
        // Below one that is still there.
        all.unsent[answer.note.page] = [all.unsent[answer.note.page], answer.ask.text].compactMap { $0 }.joined(separator: "\n\n")
      }
      return (answer, told, isKept: (try? write(all)) != nil)
    }
  }

  /** Those another process left behind. */
  func left() -> [String] {
    lock.withLock { ((try? read())?.going.keys).map { $0.filter { !inHand.contains($0) } } ?? [] }
  }

  /** The reply of `session`, `host/number`, that did not get there, or null. */
  func unsent(_ session: String) -> String? {
    lock.withLock { (try? read())?.unsent[session] }
  }

  /** `text` was used, or is not wanted. Another that came meanwhile stays. */
  func drop(_ session: String, _ text: String) throws {
    try lock.withLock {
      var all = try read()
      guard all.unsent[session] == text else { return }
      all.unsent[session] = nil
      try write(all)
    }
  }

  /** Takes it out first, so it is the newest. */
  private func note(_ prompt: String, _ how: Prompt?, in all: inout Kept) {
    all.prompts.removeAll { $0.id == prompt }
    if let how { all.prompts.append(Answered(id: prompt, how: how)) }
    all.prompts = all.prompts.suffix(mostPrompts)
  }

  private func read() throws -> Kept {
    guard let kept = try store.read() else { return Kept() }
    return (try? JSONDecoder().decode(Kept.self, from: kept)) ?? Kept()
  }

  private func write(_ all: Kept) throws {
    if all.going.isEmpty && all.unsent.isEmpty && all.prompts.isEmpty { return store.delete() }
    try store.write(JSONEncoder().encode(all))
  }
}
