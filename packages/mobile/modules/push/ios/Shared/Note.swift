import CryptoKit
import Foundation

/** What a notification says, as the opener has it (`Note` in `crates/push-open`). */
struct Note: Codable, Equatable {
  struct Prompt: Codable, Equatable {
    let id: String
    let answers: [String]
  }

  /** The app's own id for the host. */
  let host: String
  /** The host's name. */
  let computer: String
  let session: Int
  let atMs: Int
  let name: String
  let agent: String
  /** `needsYou`, `finished`, `message`, or `gone` for what is over. */
  let kind: String
  let text: String?
  let cut: Bool
  let prompt: Prompt?

  var needsYou: Bool { kind == "needsYou" }
  /** What an agent wrote to the person itself stands beside its session's other one. */
  var isMessage: Bool { kind == "message" }
  var page: String { "\(host)/\(session)" }
  /** The link to its session's page (`src/notify/link.ts`). */
  var link: String { "floti://session/\(page)" }

  func isInPlaceOf(_ other: Note) -> Bool { page == other.page && isMessage == other.isMessage }
  /** Of one happening, as a prompt's own words come after it is known that there is one. */
  func saysMore(than other: Note) -> Bool { isInPlaceOf(other) && atMs == other.atMs && self != other }
}

/** What becomes of a session's notification, as the opener says it (`Told`). */
enum Told: Decodable, Equatable {
  case post(alert: Bool, Note)
  case takeDown(host: String, session: Int)

  private enum Key: String, CodingKey { case `is`, alert, note, host, session }

  init(from decoder: Decoder) throws {
    let told = try decoder.container(keyedBy: Key.self)
    if try told.decode(String.self, forKey: .is) == "post" {
      self = .post(alert: try told.decode(Bool.self, forKey: .alert), try told.decode(Note.self, forKey: .note))
    } else {
      self = .takeDown(host: try told.decode(String.self, forKey: .host), session: try told.decode(Int.self, forKey: .session))
    }
  }
}

/** What messages are opened with. The app keeps it where its extension reads it too, and nothing else is there. */
struct Keys: Codable, Equatable {
  struct Host: Codable, Equatable {
    let id: String
    let name: String
    let flotiHostKey: String
  }

  let messageKey: [UInt8]
  let hosts: [Host]

  /**
   * What a note is marked with where it was opened. The relay and Apple could
   * put one of their own in a notification, with other words over a prompt's
   * buttons, and do not have this.
   */
  var seal: SymmetricKey {
    HKDF<SHA256>.deriveKey(inputKeyMaterial: SymmetricKey(data: messageKey), info: Data("floti note 1".utf8), outputByteCount: 32)
  }
}
