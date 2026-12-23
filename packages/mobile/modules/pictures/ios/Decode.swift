import CoreGraphics
import Foundation
import ImageIO
import UniformTypeIdentifiers

struct NotAPicture: Error {}

/** The most of a picture that is decoded: its sides, and all its pixels together. Its shape stays. */
struct Most {
  let width: Int
  let height: Int
  var pixels = Int.max

  func scale(_ width: Int, _ height: Int) -> Double {
    let (w, h) = (Double(width), Double(height))
    return min(1, Double(self.width) / w, Double(self.height) / h, (Double(pixels) / (w * h)).squareRoot())
  }
}

struct Decoded {
  let image: CGImage
  let type: UTType?
}

/** The picture in `bytes`, the right way up and no larger than `most`, in sRGB. The first of one that moves. */
func decode(_ bytes: Data, _ most: Most) throws -> Decoded {
  guard
    let source = CGImageSourceCreateWithData(bytes as CFData, [kCGImageSourceShouldCache: false] as CFDictionary),
    let said = CGImageSourceCopyPropertiesAtIndex(source, 0, nil) as? [CFString: Any],
    let across = said[kCGImagePropertyPixelWidth] as? Int, let down = said[kCGImagePropertyPixelHeight] as? Int,
    across > 0, down > 0
  else { throw NotAPicture() }
  // From the fifth on, it is stored on its side.
  let sideways = (said[kCGImagePropertyOrientation] as? Int ?? 1) >= 5
  let (width, height) = sideways ? (down, across) : (across, down)
  let scale = most.scale(width, height)
  let (w, h) = (scaled(width, scale), scaled(height, scale))
  let options: [CFString: Any] = [
    kCGImageSourceCreateThumbnailFromImageAlways: true,
    kCGImageSourceCreateThumbnailWithTransform: true,
    kCGImageSourceThumbnailMaxPixelSize: max(w, h)
  ]
  guard let read = CGImageSourceCreateThumbnailAtIndex(source, 0, options as CFDictionary) else { throw NotAPicture() }
  let clear = ![.none, .noneSkipFirst, .noneSkipLast].contains(read.alphaInfo)
  let type = CGImageSourceGetType(source).flatMap { UTType($0 as String) }
  return Decoded(image: try drawn(read, w, h, clear: clear), type: type)
}

/** `image` as its pixels alone, on white unless it may be `clear`. */
private func drawn(_ image: CGImage, _ width: Int, _ height: Int, clear: Bool) throws -> CGImage {
  guard
    let colors = CGColorSpace(name: CGColorSpace.sRGB),
    let canvas = CGContext(
      data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0, space: colors,
      bitmapInfo: (clear ? CGImageAlphaInfo.premultipliedLast : .noneSkipLast).rawValue
    )
  else { throw NotAPicture() }
  let all = CGRect(x: 0, y: 0, width: width, height: height)
  if !clear {
    canvas.setFillColor(CGColor(srgbRed: 1, green: 1, blue: 1, alpha: 1))
    canvas.fill(all)
  }
  canvas.interpolationQuality = .high
  canvas.draw(image, in: all)
  guard let drawn = canvas.makeImage() else { throw NotAPicture() }
  return drawn
}

private func scaled(_ side: Int, _ scale: Double) -> Int { max(1, Int((Double(side) * scale).rounded())) }

/** A PNG larger than this is a photo by its content, and goes as a JPEG. */
private let mostPng = 3 * 1024 * 1024
private let quality = 0.88
private let sharp: [UTType] = [.png, .gif, .webP]

/**
 * `decoded` written anew, from its pixels alone: nothing the file said beside
 * them, such as where it was taken, is in it. What was sharp stays a PNG.
 */
func encode(_ decoded: Decoded) throws -> (body: Data, type: String) {
  if let type = decoded.type, sharp.contains(type) {
    let png = try written(decoded.image, .png)
    if png.count <= mostPng { return (png, "image/png") }
  }
  let image = decoded.image
  // A JPEG has nothing to see through, and would have black there.
  let opaque = image.alphaInfo == .noneSkipLast ? image : try drawn(image, image.width, image.height, clear: false)
  return (try written(opaque, .jpeg), "image/jpeg")
}

private func written(_ image: CGImage, _ type: UTType) throws -> Data {
  let body = NSMutableData()
  guard let file = CGImageDestinationCreateWithData(body, type.identifier as CFString, 1, nil) else { throw NotAPicture() }
  CGImageDestinationAddImage(file, image, [kCGImageDestinationLossyCompressionQuality: quality] as CFDictionary)
  guard CGImageDestinationFinalize(file) else { throw NotAPicture() }
  return body as Data
}
