import UserNotifications

extension Answer {
  /**
   * What is shown for an answer that went wrong: the note again, with its
   * buttons and with how it went before its words. Null for one that has
   * `news` in its place by now, unless it is a reply, which stands by itself.
   */
  func failed(_ went: Went, hasNews: Bool, keys: Keys) -> UNMutableNotificationContent? {
    if hasNews && !isReply { return nil }
    let content = note.content(.sound, keys: keys)
    let isLevel = ask.kind == "level"
    let how = went.how == "unknown" ? nil : isLevel ? "Not changed." : "Not sent."
    let says = [how, went.reason, isReply ? "Your reply is kept in the session." : nil].compactMap { $0 }.joined(separator: " ")
    content.body = isReply ? says : "\(said): \(says)\n\n\(note.words)"
    if hasNews { content.categoryIdentifier = "none" }
    return content
  }
}
