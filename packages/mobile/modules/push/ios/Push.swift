import UIKit
import UserNotifications

/**
 * The switch for notifications and what it keeps, one in a process. It is
 * there before JavaScript, whatever began the process.
 *
 * What is kept is in the keychain and there only while the switch is on: the
 * hosts and what a login takes, as JavaScript handed them over, and the key and
 * address messages come to. The extension is given the message key and what the
 * hosts' messages are known by, and none of the rest.
 */
final class Push: @unchecked Sendable {
  static let shared = Push()

  /** Told that `state`, the registration or an unsent text may have changed. */
  var changed: () -> Void = {}
  /** Told that `tapped` has a link. */
  var opened: () -> Void = {}

  private let kept = Item("kept")
  private let lock = NSRecursiveLock()
  /** The person does not let the app notify, as the system last said. */
  private var isBlocked = false
  private var way = "ready"
  /** The session whose page the app has open, `host/session`, or empty. */
  private var page = ""
  private var link: String?

  private static let privateKey = "messageKey"
  private static let publicKey = "messagePublicKey"
  private static let address = "address"
  private static let keyBytes = 32

  /** The app starts, maybe only for an answer. */
  func begin() {
    UNUserNotificationCenter.current().setNotificationCategories(categories())
    Answers.shared.settleLeft()
    look()
    settle()
  }

  // MARK: the switch

  var on: Bool { lock.withLock { read() != nil } }

  func state() -> [String: Any] { lock.withLock { ["on": read() != nil, "notifications": !isBlocked, "push": way] } }

  /** What the core is given, or null with the switch off. */
  func forCore() -> Data? { lock.withLock { try? kept.read() } }

  /** The switch is on, with `plan`: what JavaScript hands over, and again when it changes. */
  func use(_ plan: String) throws {
    let hosts = try lock.withLock {
      guard var next = try JSONSerialization.jsonObject(with: Data(plan.utf8)) as? [String: Any] else { throw NotAPlan() }
      if let before = read(), before[Push.privateKey] != nil {
        for own in [Push.privateKey, Push.publicKey, Push.address] { next[own] = before[own] }
      } else {
        guard let pair = Core.newKey(), pair.count == 2 * Push.keyBytes else { throw NotAPlan() }
        next[Push.privateKey] = pair.prefix(Push.keyBytes).map(Int.init)
        next[Push.publicKey] = pair.suffix(Push.keyBytes).map(Int.init)
      }
      let json = try JSONSerialization.data(withJSONObject: next)
      // Read as the extension's own, which leaves out the rest.
      let keys = try JSONDecoder().decode(Keys.self, from: json)
      try sharedKeys.write(JSONEncoder().encode(keys))
      try kept.write(json)
      return Set(keys.hosts.map(\.id))
    }
    Task { await Delivered.takeDown { !hosts.contains($0.host) } }
    settle()
    look()
  }

  /** The switch is off: nothing of it stays here. */
  func off() {
    lock.withLock {
      kept.delete()
      sharedKeys.delete()
      if let marks {
        for file in [marks, marks.deletingPathExtension().appendingPathExtension("lock")] { try? FileManager.default.removeItem(at: file) }
      }
    }
    UNUserNotificationCenter.current().removeAllDeliveredNotifications()
    DispatchQueue.main.async { UIApplication.shared.unregisterForRemoteNotifications() }
  }

  /** Asks Apple for the phone's address, at every start, as it may be another. */
  func settle() {
    if on { DispatchQueue.main.async { UIApplication.shared.registerForRemoteNotifications() } }
  }

  /** Apple gave the phone this address, the same one or another. */
  func addressed(_ token: Data) {
    reached("ready")
    let hosts: [String] = lock.withLock {
      // It came after the switch went off.
      guard var all = read() else { return [] }
      let address = ["kind": addressKind(), "value": token.map { String(format: "%02x", $0) }.joined()]
      if all[Push.address] as? [String: String] == address { return [] }
      all[Push.address] = address
      guard let json = try? JSONSerialization.data(withJSONObject: all), (try? kept.write(json)) != nil else { return [] }
      return (all["hosts"] as? [[String: Any]] ?? []).compactMap { $0["id"] as? String }
    }
    if hosts.isEmpty { return }
    changed()
    // JavaScript does too, on each connection it makes.
    hosts.forEach { Answers.shared.register($0) }
  }

  func notAddressed(_ error: Error) {
    // 3000 is a build without the right to push (`aps-environment`).
    reached((error as NSError).code == 3000 ? "notSetUp" : "unreachable")
  }

  private func reached(_ now: String) {
    let isAnother = lock.withLock {
      defer { way = now }
      return way != now
    }
    if isAnother { changed() }
  }

  /** What `push:register` takes, or null while there is nothing to be told. */
  func registration() -> [String: Any]? {
    lock.withLock {
      guard
        let all = read(), let address = all[Push.address] as? [String: String], let kind = address["kind"], let value = address["value"],
        let key = all[Push.publicKey] as? [Int]
      else { return nil }
      return ["kind": kind, "value": value, "key": Data(key.map { UInt8(truncatingIfNeeded: $0) })]
    }
  }

  private func read() -> [String: Any]? {
    guard let json = try? kept.read() else { return nil }
    return try? JSONSerialization.jsonObject(with: json) as? [String: Any]
  }

  // MARK: what the system lets the app do

  /** Asks the user whether the app may notify, where the system still asks. */
  func ask() async {
    _ = try? await UNUserNotificationCenter.current().requestAuthorization(options: [.alert, .sound])
    await allows()
  }

  /**
   * The user may have changed it in the system's settings. With the switch on
   * they are asked where they never were: the switch may outlive the app's
   * removal, and what they let it do does not.
   */
  func look() {
    Task {
      let isUnasked = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus == .notDetermined
      let isInFront = await MainActor.run { UIApplication.shared.applicationState == .active }
      if isUnasked && isInFront && on { await ask() } else { await allows() }
    }
  }

  private func allows() async {
    let now = await UNUserNotificationCenter.current().notificationSettings().authorizationStatus == .denied
    let isAnother = lock.withLock {
      defer { isBlocked = now }
      return isBlocked != now
    }
    if isAnother { changed() }
  }

  // MARK: the app's pages

  /** The person has the session on the screen, which ends what its notifications say. */
  func seen(_ host: String, _ session: Int) {
    lock.withLock { page = "\(host)/\(session)" }
    Task { await Delivered.takeDown { $0.host == host && $0.session == session } }
  }

  /** They left its page, which another's may have taken the place of. */
  func left(_ host: String, _ session: Int) {
    lock.withLock { if page == "\(host)/\(session)" { page = "" } }
  }

  /** Takes down those of `host` that say what is over, but of the sessions that still need the person or are at rest. */
  func stand(_ host: String, needsYou: Set<Int>, finished: Set<Int>) {
    Task {
      await Delivered.takeDown {
        $0.host == host && !$0.isMessage && !($0.needsYou ? needsYou : finished).contains($0.session)
      }
    }
  }

  /**
   * How one is shown that comes with the app in front. The person sees there
   * what a session needs, but not what an agent wrote, unless its page is open.
   */
  func inFront(_ content: UNNotificationContent) -> UNNotificationPresentationOptions {
    let shows: UNNotificationPresentationOptions = [.banner, .list, .sound]
    if Answers.isOwn(content) { return shows }
    guard let keys = Opening.keys(), let note = Note(of: content, keys: keys) else { return shows }
    return note.isMessage && lock.withLock { page != note.page } ? shows : []
  }

  /** A notification was tapped, which opens `link` as soon as JavaScript can. */
  func open(_ link: String) {
    lock.withLock { self.link = link }
    opened()
  }

  /** The link that was tapped and not yet opened, once. */
  func tapped() -> String? {
    lock.withLock {
      defer { link = nil }
      return link
    }
  }
}

private struct NotAPlan: Error {}

/**
 * Apple's server that knows the phone: its sandbox for a development build and
 * the simulator, its own for the App Store's and TestFlight's, which come
 * without a profile.
 */
private func addressKind() -> String {
  #if targetEnvironment(simulator)
  return "apns-sandbox"
  #else
  guard
    let file = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision"), let profile = try? Data(contentsOf: file),
    let start = profile.range(of: Data("<plist".utf8)), let end = profile.range(of: Data("</plist>".utf8)),
    let plist = try? PropertyListSerialization.propertyList(from: profile[start.lowerBound..<end.upperBound], format: nil) as? [String: Any],
    let rights = plist["Entitlements"] as? [String: Any]
  else { return "apns" }
  return rights["aps-environment"] as? String == "development" ? "apns-sandbox" : "apns"
  #endif
}
