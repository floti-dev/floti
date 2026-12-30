import ExpoModulesCore

public final class MicrophoneModule: Module {
  private let listenings = Listenings()

  public func definition() -> ModuleDefinition {
    Name("FlotiMicrophone")

    AsyncFunction("open") { () throws -> Int in try self.listenings.open() }

    AsyncFunction("next") { (number: Int) async -> Data? in await self.listenings.next(number) }

    Function("close") { (number: Int) in self.listenings.close(number) }

    // Also as the phone is locked.
    OnAppEntersBackground { self.listenings.setBehind(true) }

    OnAppEntersForeground { self.listenings.setBehind(false) }

    // Also as the JavaScript is loaded again.
    OnDestroy { self.listenings.end() }
  }
}

/**
 * The one that listens, by its number, until all it heard was taken. One that
 * is still being opened as all is to stop is closed as soon as it is open.
 */
private final class Listenings: @unchecked Sendable {
  private let lock = NSLock()
  private var listening: (number: Int, it: Listening)?
  private var last = 0
  private var isBehind = false
  private var isEnded = false

  func open() throws -> Int {
    let number = try begin()
    // Not under the lock: whoever stops all does not wait for it.
    let made = try Listening()
    if !keep(made, as: number) { made.close() }
    return number
  }

  func next(_ number: Int) async -> Data? {
    let next = await find(number)?.next()
    if next == nil { forget(number) }
    return next
  }

  func close(_ number: Int) {
    find(number)?.close()
  }

  func setBehind(_ behind: Bool) {
    lock.lock()
    defer { lock.unlock() }
    isBehind = behind
    if behind { listening?.it.close() }
  }

  /** Nobody is left to take what was heard. */
  func end() {
    lock.lock()
    defer { lock.unlock() }
    isEnded = true
    listening?.it.close()
    listening = nil
  }

  private func begin() throws -> Int {
    lock.lock()
    defer { lock.unlock() }
    if isEnded { throw NotOpened() }
    listening?.it.close()
    listening = nil
    last += 1
    return last
  }

  /** Whether it is still wanted. */
  private func keep(_ made: Listening, as number: Int) -> Bool {
    lock.lock()
    defer { lock.unlock() }
    if number != last || isEnded { return false }
    listening = (number, made)
    return !isBehind
  }

  private func find(_ number: Int) -> Listening? {
    lock.lock()
    defer { lock.unlock() }
    return listening?.number == number ? listening?.it : nil
  }

  private func forget(_ number: Int) {
    lock.lock()
    defer { lock.unlock() }
    if listening?.number == number { listening = nil }
  }
}
