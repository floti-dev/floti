import ExpoModulesCore
import UIKit

private final class NotRead: Exception, @unchecked Sendable {
  override var code: String { "ERR_PICTURE" }
  override var reason: String { "The picture could not be read" }
}

private final class NoCamera: Exception, @unchecked Sendable {
  override var code: String { "ERR_CAMERA" }
  override var reason: String { "The phone has no camera the app may use" }
}

public final class PicturesModule: Module {
  private let files = Files()

  public func definition() -> ModuleDefinition {
    Name("FlotiPictures")

    Class(Picture.self) {
      Property("width") { (picture: Picture) in picture.width }
      Property("height") { (picture: Picture) in picture.height }
    }

    AsyncFunction("decode") { (bytes: Data, width: Int, height: Int, pixels: Int) async throws -> Picture in
      let decoded = try await reading { try decode(bytes, Most(width: width, height: height, pixels: pixels)) }
      return Picture(UIImage(cgImage: decoded.image))
    }

    AsyncFunction("prepare") { (address: String, longest: Int) async throws -> [String: Any] in
      let files = self.files
      let (body, type) = try await reading { try encode(decode(try await files.take(address), Most(width: longest, height: longest))) }
      return ["body": body, "type": type]
    }

    AsyncFunction("discard") { (address: String) async in await self.files.discard(address) }

    AsyncFunction("choose") { (most: Int) async -> [String] in await self.lent(await PhotoPicker().ask(most)) }

    AsyncFunction("take") { () async throws -> String? in
      guard await Camera.allowed() else { throw NoCamera() }
      guard let taken = await Camera().ask() else { return nil }
      return await self.files.add { file in
        guard let written = taken.jpegData(compressionQuality: 0.95) else { throw NotAPicture() }
        try written.write(to: file)
      }
    }

    // What it is said to hold tells nobody: iOS asks the user before an app reads the rest.
    Function("canPaste") { UIPasteboard.general.hasImages }

    AsyncFunction("pasted") { () async -> [String] in
      await self.lent(UIPasteboard.general.itemProviders.filter(\.hasPicture))
    }

    View(PictureView.self) {
      Prop("picture") { (view: PictureView, picture: Picture?) in view.show(picture) }
      Prop("fills") { (view: PictureView, fills: Bool?) in view.fill(fills ?? false) }
    }
  }

  /** Where each picture will be, in their order. */
  private func lent(_ pictures: [NSItemProvider]) async -> [String] {
    var addresses: [String] = []
    for picture in pictures {
      // Each is read by the one who writes it, and by nobody else.
      nonisolated(unsafe) let picture = picture
      addresses.append(await files.add { try await picture.write(to: $0) })
    }
    return addresses
  }
}

/** Off the threads the app is drawn on. Why it failed is not said: it may name the file. */
private func reading<T>(_ read: @escaping @Sendable () async throws -> T) async throws -> T {
  do {
    return try await Task.detached(priority: .userInitiated, operation: read).value
  } catch {
    throw NotRead()
  }
}
