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

    OnDestroy { self.listenings.closeAll() }
  }
}

/** Each until all it heard was taken. */
private final class Listenings: @unchecked Sendable {
  private let lock = NSLock()
  private var all: [Int: Listening] = [:]
  private var last = 0
  private var isBehind = false

  func open() throws -> Int {
    closeAll()
    let listening = try Listening()
    lock.lock()
    last += 1
    all[last] = listening
    let number = last
    let isLate = isBehind
    lock.unlock()
    // The app went behind as it was opened.
    if isLate { listening.close() }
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
    isBehind = behind
    lock.unlock()
    if behind { closeAll() }
  }

  func closeAll() {
    lock.lock()
    let open = Array(all.values)
    lock.unlock()
    for each in open { each.close() }
  }

  private func find(_ number: Int) -> Listening? {
    lock.lock()
    defer { lock.unlock() }
    return all[number]
  }

  private func forget(_ number: Int) {
    lock.lock()
    defer { lock.unlock() }
    all[number] = nil
  }
}
