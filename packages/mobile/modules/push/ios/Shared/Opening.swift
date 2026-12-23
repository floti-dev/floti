import Foundation
import UserNotifications

/** The file that remembers what was told, which the app and its extension both have. */
var marks: URL? {
  FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: appGroup)?.appendingPathComponent("push-told.json")
}

/**
 * Opens what a host sent, by the one function both the app and its extension
 * use: another would leave the marks without the newest messages, and an older
 * one would then be told as the newest.
 */
enum Opening {
  private struct Asked: Encodable {
    let sealed: String
    let keys: Keys
    let marks: String
  }

  static func keys() -> Keys? {
    guard let kept = try? sharedKeys.read() else { return nil }
    return try? JSONDecoder().decode(Keys.self, from: kept)
  }

  /** What becomes of the message, or null where it cannot be opened or changes nothing. */
  static func told(_ sealed: String, keys: Keys) -> Told? {
    guard let marks, let asked = try? JSONEncoder().encode(Asked(sealed: sealed, keys: keys, marks: marks.path)) else { return nil }
    let told = answer { context, take in
      asked.withUnsafeBytes { floti_push_open($0.bindMemory(to: UInt8.self).baseAddress, $0.count, context, take) }
    }
    return told.flatMap { try? JSONDecoder().decode(Told.self, from: $0) }
  }

  /** What is shown for the message in place of what came with it, once the session's last one is down. */
  static func shown(_ sealed: String) async -> UNNotificationContent? {
    guard let keys = keys(), let told = told(sealed, keys: keys) else { return nil }
    switch told {
    case let .post(alert, note):
      let before = await Delivered.takeDown { $0.isInPlaceOf(note) }
      return note.pictured(note.content(.of(alert, note, inPlaceOf: before), keys: keys), keys: keys)
    case let .takeDown(host, session):
      await Delivered.takeDown { $0.host == host && $0.session == session && !$0.isMessage }
      return nil
    }
  }
}

/** Those the phone shows. */
enum Delivered {
  static func all(_ keys: Keys? = Opening.keys()) async -> [(id: String, note: Note)] {
    guard let keys else { return [] }
    return await UNUserNotificationCenter.current().deliveredNotifications().compactMap { each in
      Note(of: each.request.content, keys: keys).map { (each.request.identifier, $0) }
    }
  }

  /** Answers those it took down. */
  @discardableResult
  static func takeDown(_ isOver: (Note) -> Bool) async -> [Note] {
    let over = await all().filter { isOver($0.note) }
    if !over.isEmpty { UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: over.map(\.id)) }
    return over.map(\.note)
  }
}

/** What a C function answers through its callback, or null when it did not. */
func answer(_ ask: (UnsafeMutableRawPointer, @escaping @convention(c) (UnsafeMutableRawPointer?, UnsafePointer<UInt8>?, Int) -> Void) -> Void)
  -> Data?
{
  var answer: Data?
  withUnsafeMutablePointer(to: &answer) { place in
    ask(UnsafeMutableRawPointer(place)) { context, bytes, count in
      guard let context, let bytes else { return }
      context.assumingMemoryBound(to: Data?.self).pointee = Data(bytes: bytes, count: count)
    }
  }
  return answer
}
