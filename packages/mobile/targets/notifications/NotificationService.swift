import UserNotifications

/**
 * Opens what a host sealed for this phone, in the place of the words Apple
 * passed on. iOS runs it for each notification, whether or not the app does,
 * and gives it 30 seconds. What cannot be opened is shown as it came.
 */
final class NotificationService: UNNotificationServiceExtension, @unchecked Sendable {
  private let lock = NSLock()
  private var show: ((UNNotificationContent) -> Void)?
  private var came = UNNotificationContent()

  override func didReceive(_ request: UNNotificationRequest, withContentHandler show: @escaping (UNNotificationContent) -> Void) {
    lock.withLock { (self.show, came) = (show, request.content) }
    guard let sealed = request.content.userInfo["m"] as? String else { return end(nil) }
    Task { end(await Opening.shown(sealed)) }
  }

  override func serviceExtensionTimeWillExpire() { end(nil) }

  private func end(_ content: UNNotificationContent?) {
    let show = lock.withLock {
      defer { self.show = nil }
      return self.show
    }
    show?(content ?? came)
  }
}
