import WebKit

/** The most a plugin's icon may be before it is read, twice what a host gives. */
private let iconCharacters = 1024 * 1024

/** An SVG drawn as an image runs no script and follows no reference. */
private let draws = """
const image = new Image()
await new Promise((done, failed) => {
  image.onload = done
  image.onerror = failed
  image.src = address
})
const canvas = document.createElement('canvas')
canvas.width = canvas.height = side
const width = image.naturalWidth || side
const height = image.naturalHeight || side
const scale = side / Math.max(width, height)
canvas.getContext('2d').drawImage(image, (side - width * scale) / 2, (side - height * scale) / 2, width * scale, height * scale)
return canvas.toDataURL('image/png')
"""

/** Draws plugins' icons, in a web view that is there while one is drawn: iOS itself reads no SVG. */
@MainActor
final class Glyphs {
  private var web: Task<WKWebView?, Never>?
  private var drawing = 0

  /**
   * A plugin's icon, a PNG or an SVG in a `data:` address, as a PNG of `side`
   * px square, or null for one that cannot be drawn. Only its shape matters:
   * what shows it gives it its colour.
   */
  func draw(_ address: String, side: Int) async -> String? {
    guard address.utf8.count <= iconCharacters, address.hasPrefix("data:image/"), side > 0 else { return nil }
    let made = web ?? Task { await sealedWebView(pages: nil) }
    web = made
    drawing += 1
    defer {
      drawing -= 1
      if drawing == 0 { web = nil }
    }
    let drawn = try? await made.value?.callAsyncJavaScript(
      draws, arguments: ["address": address, "side": side], in: nil, contentWorld: .defaultClient
    )
    return drawn as? String
  }
}
