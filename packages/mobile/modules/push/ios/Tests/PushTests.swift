import CryptoKit
import UserNotifications
import XCTest

@testable import Push

private final class Memory: Store {
  private struct Refused: Error {}
  var data: Data?
  var takesNone = false
  func read() -> Data? { data }
  func write(_ data: Data) throws {
    if takesNone { throw Refused() }
    self.data = data
  }
  func delete() { data = nil }
}

private func note(_ kind: String = "needsYou", text: String? = "Wants to run ls", cut: Bool = false, answers: [String]? = nil) -> Note {
  Note(
    host: "studio", computer: "Studio", session: 7, atMs: 20, name: "checkout", agent: "claude-code", kind: kind, text: text, cut: cut,
    prompt: answers.map { Note.Prompt(id: "ab", answers: $0) })
}

private func keys(_ hosts: Int = 1, key: UInt8 = 1) -> Keys {
  Keys(messageKey: Array(repeating: key, count: 32), hosts: (0..<hosts).map { .init(id: "h\($0)", name: "", flotiHostKey: "") })
}

final class ContentTests: XCTestCase {
  func testWhatTheOpenerSaysIsRead() throws {
    let json = """
      {"is":"post","alert":true,"note":{"host":"studio","computer":"Studio","session":7,"atMs":20,"name":"checkout",
      "agent":"claude-code","folder":"shop","kind":"needsYou","text":"Wants to run ls","cut":false,
      "prompt":{"id":"ab","action":"run","answers":["allowOnce","deny"]}}}
      """
    let read = { (json: String) in try JSONDecoder().decode(Told.self, from: Data(json.utf8)) }
    XCTAssertEqual(try read(json), .post(alert: true, note(answers: ["allowOnce", "deny"])))
    XCTAssertEqual(try read(#"{"is":"takeDown","host":"studio","session":7}"#), .takeDown(host: "studio", session: 7))
  }

  func testEachNoteHasButtonsTheSystemWasToldOf() {
    let notes = [
      note(answers: ["allowOnce", "deny"]), note(answers: ["allowOnce"]), note(answers: ["deny"]), note(), note("finished"), note("message"),
      note("gone")
    ]
    let shown = notes.map { $0.content(.sound, keys: keys()).categoryIdentifier }
    XCTAssertEqual(shown, ["allow+deny", "allow", "deny+terminal", "terminal", "reply+less", "reply", "none"])
    XCTAssertEqual(Set(shown), Set(categories().map(\.identifier)))
  }

  func testAllowAndReplyAskForTheUnlockAndDenyDoesNot() {
    let actions = categories().flatMap(\.actions)
    let locked = Set(actions.filter { $0.options.contains(.authenticationRequired) }.map(\.identifier))
    XCTAssertEqual(locked, ["allow", "reply"])
  }

  func testItSaysTheSessionItsAgentAndItsComputerWhereThereAreSeveral() {
    let one = note().content(.sound, keys: keys())
    XCTAssertEqual([one.title, one.subtitle, one.body], ["checkout", "Claude Code", "Wants to run ls"])
    XCTAssertEqual(note().content(.sound, keys: keys(2)).subtitle, "Claude Code · Studio")
    XCTAssertEqual(note(text: " ").words, "Needs you")
    XCTAssertEqual(note(cut: true).words, "Wants to run ls…\n\nToo long to show in full.")
  }

  func testOneThatDoesNotAlertMakesNoSound() {
    let quiet = note().content(.quiet, keys: keys())
    XCTAssertNil(quiet.sound)
    XCTAssertEqual(quiet.interruptionLevel, .passive)
  }

  func testOneThatSaysMoreThanTheOneInItsPlaceShowsAgainWithoutASound() {
    let more = note(answers: ["allowOnce", "deny"])
    XCTAssertEqual(Alert.of(true, more, inPlaceOf: []), .sound)
    XCTAssertEqual(Alert.of(false, more, inPlaceOf: [note(text: nil)]), .banner)
    XCTAssertEqual(Alert.of(false, more, inPlaceOf: [more]), .quiet)
    XCTAssertEqual(Alert.of(false, more, inPlaceOf: [note("message")]), .quiet)
    let banner = more.content(.banner, keys: keys())
    XCTAssertNil(banner.sound)
    XCTAssertEqual(banner.interruptionLevel, .active)
  }

  func testOnlyANoteThatWasOpenedHereIsTakenForOne() {
    let content = note().content(.sound, keys: keys())
    XCTAssertEqual(Note(of: content, keys: keys()), note())
    XCTAssertNil(Note(of: content, keys: keys(key: 2)))
    // Another's words over the prompt's buttons.
    content.userInfo["note"] = try? JSONEncoder().encode(note(text: "Wants to run rm"))
    XCTAssertNil(Note(of: content, keys: keys()))
    content.userInfo["seal"] = nil
    XCTAssertNil(Note(of: content, keys: keys()))
  }

  func testAFailedAnswerSaysHowItWentBeforeWhatWasAsked() {
    let went = Went(how: "notSent", reason: "Can’t reach studio.")
    let deny = Answer(note: note(answers: ["allowOnce", "deny"]), ask: Ask(kind: "prompt", promptId: "ab"), said: "Deny")
    let again = deny.failed(went, isKept: true, hasNews: false, keys: keys())
    XCTAssertEqual(again?.body, "Deny: Not sent. Can’t reach studio.\n\nWants to run ls")
    XCTAssertEqual(again?.categoryIdentifier, "allow+deny")
    XCTAssertNil(deny.failed(went, isKept: true, hasNews: true, keys: keys()))
    let reply = Answer(note: note("finished"), ask: Ask(kind: "text", text: "go on"), said: "go on")
    let unknown = Went(how: "unknown", reason: "It may not have arrived.")
    let kept = reply.failed(unknown, isKept: true, hasNews: true, keys: keys())
    XCTAssertEqual(kept?.body, "It may not have arrived. Your reply is kept in the session.")
    XCTAssertEqual(kept?.categoryIdentifier, "none")
    XCTAssertEqual(reply.failed(unknown, isKept: false, hasNews: false, keys: keys())?.body, "It may not have arrived.")
  }

  func testAnAnswerToWhatCannotBeReadSaysThatItWasNotSent() {
    let again = notSent(note(answers: ["allowOnce", "deny"]).content(.quiet, keys: keys()), "The keychain could not be read.")
    XCTAssertEqual([again.title, again.body], ["checkout", "Not sent. The keychain could not be read.\n\nWants to run ls"])
    XCTAssertEqual(again.categoryIdentifier, "none")
    XCTAssertNotNil(again.sound)
  }

  func testAHostByItsOwnDoorIsAmongThoseMessagesAreOpenedFor() throws {
    let plan = """
      {"sshPublicPoint":[4],"deviceKey":[7],"capabilities":[],"messageKey":[1],"hosts":[
      {"id":"laptop","name":"Laptop","flotiHostKey":"k","door":{"endpoint":"ab","relays":["r"]}},
      {"id":"studio","name":"Studio","host":"studio.example","port":22,"user":"dev","sshHostKey":"s","flotiHostKey":"h","flotiPath":null,"route":null}]}
      """
    let hosts = try JSONDecoder().decode(Keys.self, from: Data(plan.utf8)).hosts
    XCTAssertEqual(hosts, [.init(id: "laptop", name: "Laptop", flotiHostKey: "k"), .init(id: "studio", name: "Studio", flotiHostKey: "h")])
  }
}

final class LedgerTests: XCTestCase {
  private let memory = Memory()
  private lazy var ledger = Ledger(memory)
  private let done = Went(how: "done")
  private let refused = Went(how: "refused", reason: "That prompt is no longer open.")
  private let lost = Went(how: "unknown", reason: "The connection was lost.")

  private func prompt(_ id: String) -> Answer { Answer(note: note(), ask: Ask(kind: "prompt", promptId: id), said: "Allow") }
  private func reply(_ text: String) -> Answer { Answer(note: note(), ask: Ask(kind: "text", text: text), said: text) }

  func testAPromptTakesOneAnswerWhileItGoesAndOnceItIsDone() throws {
    XCTAssertTrue(try ledger.begin("1", prompt("a")))
    XCTAssertFalse(try ledger.begin("2", prompt("a")))
    XCTAssertTrue(try ledger.begin("3", prompt("b")))
    XCTAssertEqual(ledger.end("1", done)?.1, done)
    // Another process, as the app was closed.
    XCTAssertFalse(try Ledger(memory).begin("4", prompt("a")))
    XCTAssertNil(ledger.end("1", refused))
  }

  func testAPromptThatWasNotAnsweredMayBeAnsweredAgain() throws {
    _ = try ledger.begin("1", prompt("a"))
    XCTAssertEqual(ledger.end("1", refused)?.1, refused)
    XCTAssertNil(memory.data)
    XCTAssertTrue(try ledger.begin("2", prompt("a")))
  }

  func testARefusalAfterATryThatMayHaveArrivedSaysNoMoreThanThat() throws {
    _ = try ledger.begin("1", prompt("a"))
    _ = ledger.end("1", lost)
    XCTAssertTrue(try ledger.begin("2", prompt("a")))
    XCTAssertEqual(ledger.end("2", refused)?.1.how, "unknown")
    _ = try ledger.begin("3", prompt("a"))
    XCTAssertEqual(ledger.end("3", done)?.1, done)
  }

  func testOnlyWhatAnotherProcessLeftIsLeft() throws {
    _ = try ledger.begin("1", prompt("a"))
    XCTAssertEqual(ledger.left(), [])
    let after = Ledger(memory)
    _ = try after.begin("2", reply("go on"))
    XCTAssertEqual(after.left(), ["1"])
  }

  func testAReplyThatDidNotGetThereIsKeptBelowAnotherUntilItIsUsed() throws {
    for (id, text) in [("1", "one"), ("2", "two"), ("3", "three")] { _ = try ledger.begin(id, reply(text)) }
    _ = ledger.end("1", lost)
    _ = ledger.end("2", done)
    _ = ledger.end("3", Went(how: "notSent"))
    try ledger.drop("studio/7", "one")
    XCTAssertEqual(ledger.unsent("studio/7"), "one\n\nthree")
    try ledger.drop("studio/7", "one\n\nthree")
    XCTAssertNil(memory.data)
  }

  func testAReplyThatCouldNotBeKeptIsNotSaidToBe() throws {
    _ = try ledger.begin("1", reply("one"))
    _ = try ledger.begin("2", reply("two"))
    XCTAssertEqual(ledger.end("1", lost)?.isKept, true)
    memory.takesNone = true
    XCTAssertEqual(ledger.end("2", lost)?.isKept, false)
  }

  func testOnlyTheNewestPromptsAreRemembered() throws {
    for id in 1...150 {
      _ = try ledger.begin("\(id)", prompt("p\(id)"))
      _ = ledger.end("\(id)", done)
    }
    XCTAssertTrue(try ledger.begin("151", prompt("p50")))
    XCTAssertFalse(try ledger.begin("152", prompt("p150")))
  }
}
