import AVFoundation
import ExpoModulesCore

final class NotOpened: Exception, @unchecked Sendable {
  override var code: String { "ERR_MICROPHONE" }
  override var reason: String { "The microphone could not be opened" }
}

private let rate = 16_000.0

/** A tenth of a second of 16-bit samples. */
private let piece = 3_200

/** Five seconds. With as much untaken, whoever took it is gone. */
private let mostPieces = 50

/**
 * All are started and stopped in one order, as they share the phone's audio
 * session: what one lets go of late would be another's.
 */
private let order = DispatchQueue(label: "dev.floti.microphone")

/**
 * The microphone while it is open. Its sound is in memory, until it is taken.
 * It closes by itself once nobody takes it any more.
 */
final class Listening: @unchecked Sendable {
  private let engine = AVAudioEngine()
  private let lock = NSLock()

  // These only in `order`.
  private var watching: [NSObjectProtocol] = []
  private var isStopped = false

  // Each of these only under the lock.
  private var pieces: [Data] = []
  private var filling = Data()
  private var isOver = false
  private var asker: CheckedContinuation<Data?, Never>?

  init() throws {
    try order.sync { try start() }
  }

  private func start() throws {
    let session = AVAudioSession.sharedInstance()
    // First, so that nothing that takes the microphone meanwhile is missed.
    watchForOthers()
    do {
      // What else plays is quiet meanwhile. During a call it is refused.
      try session.setCategory(.record, mode: .default)
      try session.setActive(true)
      let input = engine.inputNode
      let from = input.outputFormat(forBus: 0)
      guard
        from.sampleRate > 0, from.channelCount > 0,
        let to = AVAudioFormat(commonFormat: .pcmFormatInt16, sampleRate: rate, channels: 1, interleaved: true),
        let converter = AVAudioConverter(from: from, to: to)
      else { throw NotOpened() }
      input.installTap(onBus: 0, bufferSize: 1_024, format: from) { [weak self] heard, _ in
        self?.hear(heard, converter)
      }
      engine.prepare()
      try engine.start()
      watchForChange()
      if isClosed { throw NotOpened() }
    } catch {
      stop()
      throw NotOpened()
    }
  }

  private var isClosed: Bool {
    lock.lock()
    defer { lock.unlock() }
    return isOver
  }

  /** The next piece, or nil once it is over and all was taken. */
  func next() async -> Data? {
    await withCheckedContinuation { (asked: CheckedContinuation<Data?, Never>) in
      lock.lock()
      if pieces.isEmpty && !isOver {
        asker = asked
        lock.unlock()
        return
      }
      let next = pieces.isEmpty ? nil : pieces.removeFirst()
      lock.unlock()
      asked.resume(returning: next)
    }
  }

  func close() {
    lock.lock()
    if isOver {
      lock.unlock()
      return
    }
    isOver = true
    if !filling.isEmpty { pieces.append(filling) }
    filling = Data()
    let asked = asker
    asker = nil
    let next = asked == nil || pieces.isEmpty ? nil : pieces.removeFirst()
    lock.unlock()
    asked?.resume(returning: next)
    // One that is still being started is stopped after that.
    order.async { self.stop() }
  }

  /** In `order` and not under the lock: it waits for the last of the sound to be heard. */
  private func stop() {
    if isStopped { return }
    isStopped = true
    engine.inputNode.removeTap(onBus: 0)
    engine.stop()
    for each in watching { NotificationCenter.default.removeObserver(each) }
    watching = []
    try? AVAudioSession.sharedInstance().setActive(false, options: .notifyOthersOnDeactivation)
  }

  /** A call, Siri or an alarm takes the microphone. */
  private func watchForOthers() {
    let center = NotificationCenter.default
    watching = [
      center.addObserver(forName: AVAudioSession.interruptionNotification, object: nil, queue: .main) { [weak self] told in
        let kind = told.userInfo?[AVAudioSessionInterruptionTypeKey] as? UInt
        if kind == AVAudioSession.InterruptionType.began.rawValue { self?.close() }
      },
      center.addObserver(forName: AVAudioSession.mediaServicesWereResetNotification, object: nil, queue: .main) { [weak self] _ in
        self?.close()
      }
    ]
  }

  /** What is plugged in or out takes it too. Starting may be such a change itself, so this is watched once it runs. */
  private func watchForChange() {
    let center = NotificationCenter.default
    watching.append(
      center.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
        self?.close()
      }
    )
  }

  private func hear(_ heard: AVAudioPCMBuffer, _ converter: AVAudioConverter) {
    let room = AVAudioFrameCount(Double(heard.frameLength) * rate / heard.format.sampleRate) + 32
    guard let samples = AVAudioPCMBuffer(pcmFormat: converter.outputFormat, frameCapacity: room) else { return }
    var isGiven = false
    var failure: NSError?
    converter.convert(to: samples, error: &failure) { _, status in
      status.pointee = isGiven ? .noDataNow : .haveData
      defer { isGiven = true }
      return isGiven ? nil : heard
    }
    guard failure == nil, samples.frameLength > 0, let from = samples.int16ChannelData else { return }
    add(Data(bytes: from[0], count: Int(samples.frameLength) * 2))
  }

  private func add(_ sound: Data) {
    lock.lock()
    if isOver {
      lock.unlock()
      return
    }
    filling.append(sound)
    while filling.count >= piece {
      // Copied, so that each begins at 0.
      pieces.append(Data(filling.prefix(piece)))
      filling = Data(filling.dropFirst(piece))
    }
    guard let asked = asker, !pieces.isEmpty else {
      let isLeft = pieces.count >= mostPieces
      lock.unlock()
      if isLeft { close() }
      return
    }
    asker = nil
    let next = pieces.removeFirst()
    lock.unlock()
    asked.resume(returning: next)
  }
}
