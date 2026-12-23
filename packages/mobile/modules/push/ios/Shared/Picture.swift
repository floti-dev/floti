import Intents
import UserNotifications

extension Note {
  /**
   * `content` as something the agent says to the person, which has iOS show the
   * agent's mark in the place of the app's icon. As it was where there is no
   * mark, or where the app may not.
   *
   * It is not donated to iOS, which would then suggest sessions as people to
   * write to.
   */
  func pictured(_ content: UNMutableNotificationContent, keys: Keys) -> UNNotificationContent {
    guard !needsYou, kind != "gone", let file = Bundle.main.url(forResource: agent, withExtension: "png") else { return content }
    // It has no line below its title.
    let title = keys.hosts.count > 1 ? "\(content.title) · \(computer)" : content.title
    let agent = INPerson(
      personHandle: INPersonHandle(value: page, type: .unknown), nameComponents: nil, displayName: title,
      image: INImage(url: file), contactIdentifier: nil, customIdentifier: nil)
    let says = INSendMessageIntent(
      recipients: nil, outgoingMessageType: .outgoingMessageText, content: content.body, speakableGroupName: nil,
      conversationIdentifier: page, serviceName: nil, sender: agent, attachments: nil)
    guard let updated = try? content.updating(from: says) else { return content }
    return updated
  }
}
