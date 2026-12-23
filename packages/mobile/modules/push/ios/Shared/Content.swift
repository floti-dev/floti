import CryptoKit
import Foundation
import UserNotifications

/** The buttons, by what each does. */
enum Button: String {
  case allow, deny, reply, less, terminal

  /** The button that has the person told less of a session, as the app calls that level. */
  static let lessLabel = "Only when it needs me"

  /** Allow and Reply have something run on the computer, so iOS asks for the unlock first. */
  fileprivate var action: UNNotificationAction {
    switch self {
    case .allow: UNNotificationAction(identifier: rawValue, title: "Allow", options: .authenticationRequired)
    case .deny: UNNotificationAction(identifier: rawValue, title: "Deny")
    case .reply:
      UNTextInputNotificationAction(
        identifier: rawValue, title: "Reply", options: .authenticationRequired, textInputButtonTitle: "Send", textInputPlaceholder: ""
      )
    case .less: UNNotificationAction(identifier: rawValue, title: Button.lessLabel)
    case .terminal: UNNotificationAction(identifier: rawValue, title: "Open terminal", options: .foreground)
    }
  }
}

/** The sets of buttons a notification may have. iOS shows only one it was told of before. */
private let sets: [[Button]] = [[.allow, .deny], [.allow], [.deny, .terminal], [.terminal], [.reply], [.reply, .less], []]

private func nameOf(_ buttons: [Button]) -> String {
  buttons.isEmpty ? "none" : buttons.map(\.rawValue).joined(separator: "+")
}

func categories() -> Set<UNNotificationCategory> {
  Set(
    sets.map {
      // Where the person hides what notifications say, this is all a lock screen has.
      UNNotificationCategory(
        identifier: nameOf($0), actions: $0.map(\.action), intentIdentifiers: [], hiddenPreviewsBodyPlaceholder: "A session has news"
      )
    })
}

private let agents = ["claude-code": "Claude Code", "codex": "Codex", "antigravity": "Antigravity"]

/** How a notification comes. */
enum Alert {
  case sound, banner, quiet

  /** Of the opener's `alert`, and those it is shown `inPlaceOf`. */
  static func of(_ alert: Bool, _ note: Note, inPlaceOf others: [Note]) -> Alert {
    // The banner of the other goes with it, and only this one may have the buttons.
    alert ? .sound : others.contains(where: note.saysMore) ? .banner : .quiet
  }
}

extension Note {
  var buttons: [Button] {
    if kind == "gone" { return [] }
    if isMessage { return [.reply] }
    if !needsYou { return [.reply, .less] }
    let answers = prompt?.answers ?? []
    let canAllow = answers.contains("allowOnce")
    return (canAllow ? [.allow] : []) + (answers.contains("deny") ? [.deny] : []) + (canAllow ? [] : [.terminal])
  }

  var words: String {
    guard let text, !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else {
      return needsYou ? "Needs you" : isMessage ? "Sent you a message" : kind == "gone" ? "Dealt with" : "Finished"
    }
    if !cut { return text }
    return needsYou ? "\(text)…\n\nToo long to show in full." : "\(text)…"
  }

  /** The notification that says it. */
  func content(_ alert: Alert, keys: Keys) -> UNMutableNotificationContent {
    let content = UNMutableNotificationContent()
    let isNamed = !name.trimmingCharacters(in: .whitespaces).isEmpty
    content.title = isNamed ? name : "Session \(session)"
    let agent = agents[agent] ?? (agent.isEmpty ? "Agent" : agent)
    content.subtitle = keys.hosts.count > 1 ? "\(agent) · \(computer)" : agent
    content.body = words
    content.categoryIdentifier = nameOf(buttons)
    content.threadIdentifier = host
    content.sound = alert == .sound ? .default : nil
    content.interruptionLevel = alert == .quiet ? .passive : .active
    if let note = try? JSONEncoder().encode(self) {
      content.userInfo = ["note": note, "seal": Data(HMAC<SHA256>.authenticationCode(for: note, using: keys.seal))]
    }
    return content
  }

  /** What a notification of the app's says, or null for one that nothing here opened. */
  init?(of content: UNNotificationContent, keys: Keys) {
    guard
      let note = content.userInfo["note"] as? Data, let seal = content.userInfo["seal"] as? Data,
      HMAC<SHA256>.isValidAuthenticationCode(seal, authenticating: note, using: keys.seal),
      let read = try? JSONDecoder().decode(Note.self, from: note)
    else { return nil }
    self = read
  }
}
