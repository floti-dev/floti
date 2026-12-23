import UIKit
import UserNotifications

/**
 * What a person answered in a notification, carried to its host while iOS lets
 * the app run in the background. An answer is kept until it is known how it
 * went, and a reply that did not get there until it is used in the session's
 * box.
 *
 * iOS takes a notification down as it is answered, so only what went wrong is
 * told.
 */
final class Answers: @unchecked Sendable {
  static let shared = Answers()

  private static let own = "answer"
  private static let locked = "The phone’s keychain could not be read."
  private let ledger = Ledger(Item("answers"))
  private let work = DispatchQueue(label: "dev.floti.push.answers", attributes: .concurrent)

  /** Whether the app itself tells there how an answer went. */
  static func isOwn(_ content: UNNotificationContent) -> Bool { content.userInfo[own] != nil }

  /** The person answered `note` by `button`. It returns once the answer is kept, and the app has time to carry it. */
  func given(_ note: Note, _ button: Button, reply: String?) {
    let ask: Ask
    let said: String
    switch button {
    case .reply:
      guard let reply, !reply.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return }
      var once = [UInt8](repeating: 0, count: 16)
      for at in once.indices { once[at] = .random(in: 0...255) }
      (ask, said) = (Ask(kind: "text", session: note.session, text: reply, once: once), reply)
    case .less:
      (ask, said) = (Ask(kind: "level", session: note.session, level: "needsMe"), Button.lessLabel)
    case .allow, .deny:
      guard let prompt = note.prompt else { return }
      let isAllow = button == .allow
      ask = Ask(kind: "prompt", session: note.session, promptId: prompt.id, answer: isAllow ? "allowOnce" : "deny")
      said = isAllow ? "Allow" : "Deny"
    case .terminal: return
    }
    let answer = Answer(note: note, ask: ask, said: said)
    let id = UUID().uuidString
    let time = Time { self.settle(id, Went(how: "unknown", reason: "It may not have arrived.")) }
    do {
      guard try ledger.begin(id, answer) else { return time.end() }
    } catch {
      tell(answer, Went(how: "notSent", reason: Answers.locked), isKept: false)
      return time.end()
    }
    work.async {
      self.settle(id, self.send(ask, to: note.host))
      time.end()
    }
  }

  /** Tells `host` where messages come to from here on. */
  func register(_ host: String) {
    let time = Time {}
    work.async {
      _ = self.send(.register, to: host)
      time.end()
    }
  }

  private func send(_ ask: Ask, to host: String) -> Went {
    guard let kept = Push.shared.forCore() else { return Went(how: "notSent", reason: "Notifications were turned off.") }
    return Core.send(ask, to: host, kept: kept) ?? Went(how: "notSent", reason: "Floti could not send it.")
  }

  private func settle(_ id: String, _ went: Went) {
    guard let (answer, told, isKept) = ledger.end(id, went), told.how != "done" else { return }
    tell(answer, told, isKept: isKept)
    if answer.isReply { Push.shared.changed() }
  }

  /** What was still going when the process last ended. */
  func settleLeft() {
    work.async {
      for id in self.ledger.left() { self.settle(id, Went(how: "unknown", reason: "It may not have arrived.")) }
    }
  }

  /** Says that an answer did not get there, or may not have. */
  private func tell(_ answer: Answer, _ went: Went, isKept: Bool) {
    guard let keys = Opening.keys() else { return }
    show("answer/\(answer.note.page)") {
      let hasNews = await Delivered.all(keys).contains { $0.note.isInPlaceOf(answer.note) && $0.note.atMs > answer.note.atMs }
      return answer.failed(went, isKept: isKept, hasNews: hasNews, keys: keys)
    }
  }

  /** The person answered `request`, and there are no keys to know it by. */
  func unread(_ request: UNNotificationRequest) {
    // There are none once the switch is off, which takes all of them down.
    do { if try sharedKeys.read() == nil { return } } catch {}
    show("answer/\(request.identifier)") { notSent(request.content, Answers.locked) }
  }

  /** It is waited for, as the app may be suspended once this returns. */
  private func show(_ id: String, _ make: @escaping () async -> UNMutableNotificationContent?) {
    let told = DispatchSemaphore(value: 0)
    Task {
      defer { told.signal() }
      guard let content = await make() else { return }
      content.userInfo[Answers.own] = true
      try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: id, content: content, trigger: nil))
    }
    _ = told.wait(timeout: .now() + 2)
  }

  /** The reply of a session that did not get there, or null. */
  func unsent(_ host: String, _ session: Int) -> String? { ledger.unsent("\(host)/\(session)") }

  /** `text` was used, or is not wanted. */
  func drop(_ host: String, _ session: Int, _ text: String) throws { try ledger.drop("\(host)/\(session)", text) }
}

/** The time iOS gives the app to end what it does, once it is behind. `up` is called just before that is over. */
private final class Time: @unchecked Sendable {
  private var id = UIBackgroundTaskIdentifier.invalid
  private let lock = NSLock()

  init(up: @escaping () -> Void) {
    let id = UIApplication.shared.beginBackgroundTask { [self] in
      up()
      end()
    }
    lock.withLock { self.id = id }
  }

  func end() {
    let id = lock.withLock {
      defer { self.id = .invalid }
      return self.id
    }
    if id != .invalid { UIApplication.shared.endBackgroundTask(id) }
  }
}
