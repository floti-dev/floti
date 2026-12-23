import Foundation
import UniformTypeIdentifiers

/** The most read of a file the user chose. */
private let mostRead = 100 * 1024 * 1024

/**
 * The app's copies of what the user took, chose or pasted. Each may have the
 * place and the camera in it, so none outlives being read.
 */
actor Files {
  private let folder: URL
  /** The ones still on their way, as from iCloud. */
  private var coming: [URL: Task<Void, Error>] = [:]

  /** Deletes what an app that was ended left behind. */
  init() {
    folder = FileManager.default.temporaryDirectory.appendingPathComponent("pictures", isDirectory: true)
    try? FileManager.default.removeItem(at: folder)
  }

  /** The address of a new file, which `write` makes from now on. What fails is known when it is read. */
  func add(_ write: @escaping @Sendable (URL) async throws -> Void) -> String {
    let file = folder.appendingPathComponent(UUID().uuidString)
    let folder = folder
    coming[file] = Task {
      try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
      try await write(file)
    }
    return file.absoluteString
  }

  /** The picture at `address`, which is deleted. */
  func take(_ address: String) async throws -> Data {
    let file = try own(address)
    defer { discard(file) }
    try await coming[file]?.value
    let size = try file.resourceValues(forKeys: [.fileSizeKey]).fileSize ?? 0
    guard size <= mostRead else { throw NotAPicture() }
    return try Data(contentsOf: file)
  }

  func discard(_ address: String) {
    if let file = try? own(address) { discard(file) }
  }

  private func discard(_ file: URL) {
    let writing = coming.removeValue(forKey: file)
    writing?.cancel()
    Task {
      // It may be written until then.
      _ = await writing?.result
      try? FileManager.default.removeItem(at: file)
    }
  }

  /** Only what the app itself handed out is a picture of the user's choosing. */
  private func own(_ address: String) throws -> URL {
    guard let file = URL(string: address), coming[file] != nil else { throw NotAPicture() }
    return file
  }
}

extension NSItemProvider {
  var hasPicture: Bool { hasItemConformingToTypeIdentifier(UTType.image.identifier) }

  /** Writes its picture to `file`, as it is. */
  func write(to file: URL) async throws {
    try await withCheckedThrowingContinuation { (done: CheckedContinuation<Void, Error>) in
      _ = loadFileRepresentation(forTypeIdentifier: UTType.image.identifier) { given, error in
        do {
          guard let given else { throw error ?? NotAPicture() }
          // It is gone once this returns.
          try FileManager.default.copyItem(at: given, to: file)
          done.resume()
        } catch {
          done.resume(throwing: error)
        }
      }
    }
  }
}
