import ExpoModulesCore
import UserNotifications

/** What iOS tells the app of its notifications, from before JavaScript is there. */
public final class PushDelegate: ExpoAppDelegateSubscriber {
  // The system's center does not hold on to it.
  private static let answered = Answered()

  public func application(_ application: UIApplication, didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]? = nil) -> Bool {
    UNUserNotificationCenter.current().delegate = PushDelegate.answered
    Push.shared.begin()
    return true
  }

  public func applicationDidBecomeActive(_ application: UIApplication) { Push.shared.look() }

  public func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
    Push.shared.addressed(deviceToken)
  }

  public func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
    Push.shared.notAddressed(error)
  }

  /** A message that shows nothing: something is over. */
  public func application(
    _ application: UIApplication, didReceiveRemoteNotification userInfo: [AnyHashable: Any],
    fetchCompletionHandler done: @escaping (UIBackgroundFetchResult) -> Void
  ) {
    Task {
      if let sealed = userInfo["m"] as? String { _ = await Opening.shown(sealed) }
      done(.newData)
    }
  }
}

private final class Answered: NSObject, UNUserNotificationCenterDelegate {
  /**
   * The person tapped the notification or a button. The answer is kept and the
   * app's time asked for before `done`, which ends the time that comes with the tap.
   */
  func userNotificationCenter(
    _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse, withCompletionHandler done: @escaping () -> Void
  ) {
    defer { done() }
    let content = response.notification.request.content
    let button = Button(rawValue: response.actionIdentifier)
    guard let keys = Opening.keys() else {
      if let button, button != .terminal { Answers.shared.unread(response.notification.request) }
      return
    }
    guard let note = Note(of: content, keys: keys) ?? opened(content, keys) else { return }
    switch button {
    case .terminal: Push.shared.open("\(note.link)/terminal")
    case let button?: Answers.shared.given(note, button, reply: (response as? UNTextInputNotificationResponse)?.userText)
    case nil:
      if response.actionIdentifier == UNNotificationDefaultActionIdentifier { Push.shared.open(note.link) }
    }
  }

  func userNotificationCenter(
    _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
    withCompletionHandler present: @escaping (UNNotificationPresentationOptions) -> Void
  ) {
    let content = notification.request.content
    #if targetEnvironment(simulator)
    if let sealed = content.userInfo["m"] as? String {
      extend(sealed, after: content.userInfo["after"] as? Double ?? 3)
      return present([])
    }
    #endif
    present(Push.shared.inFront(content))
  }

  #if targetEnvironment(simulator)
  /**
   * Shows what the extension would, which `simctl push` does not run, so
   * notifications can be worked on without Apple. The message has to come with
   * the app in front, and is shown some seconds later, to be left by then.
   */
  private func extend(_ sealed: String, after seconds: Double) {
    Task {
      guard let content = await Opening.shown(sealed) else { return }
      let trigger = UNTimeIntervalNotificationTrigger(timeInterval: seconds, repeats: false)
      try? await UNUserNotificationCenter.current().add(UNNotificationRequest(identifier: UUID().uuidString, content: content, trigger: trigger))
    }
  }
  #endif

  /** One that came with its words still sealed, as the extension had no time for it. */
  private func opened(_ content: UNNotificationContent, _ keys: Keys) -> Note? {
    guard let sealed = content.userInfo["m"] as? String, case let .post(_, note)? = Opening.told(sealed, keys: keys) else { return nil }
    return note
  }
}
