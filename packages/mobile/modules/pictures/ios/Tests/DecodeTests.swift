import CoreGraphics
import ImageIO
import UniformTypeIdentifiers
import XCTest
@testable import Decode

/** A picture whose left half is red and right half blue, or clear, as a file of `type` that says `more`. */
private func file(_ width: Int, _ height: Int, _ type: UTType, clear: Bool = false, _ more: [CFString: Any] = [:]) -> Data {
  let canvas = CGContext(
    data: nil, width: width, height: height, bitsPerComponent: 8, bytesPerRow: 0,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
  )!
  canvas.setFillColor(CGColor(srgbRed: 1, green: 0, blue: 0, alpha: 1))
  canvas.fill(CGRect(x: 0, y: 0, width: width / 2, height: height))
  if !clear {
    canvas.setFillColor(CGColor(srgbRed: 0, green: 0, blue: 1, alpha: 1))
    canvas.fill(CGRect(x: width / 2, y: 0, width: width - width / 2, height: height))
  }
  let body = NSMutableData()
  let out = CGImageDestinationCreateWithData(body, type.identifier as CFString, 1, nil)!
  CGImageDestinationAddImage(out, canvas.makeImage()!, more as CFDictionary)
  CGImageDestinationFinalize(out)
  return body as Data
}

/** The colour at a place, from the top left. */
private func color(_ image: CGImage, _ x: Int, _ y: Int) -> [Int] {
  var pixel = [UInt8](repeating: 0, count: 4)
  let canvas = CGContext(
    data: &pixel, width: 1, height: 1, bitsPerComponent: 8, bytesPerRow: 4,
    space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
  )!
  canvas.draw(image, in: CGRect(x: -x, y: y - image.height + 1, width: image.width, height: image.height))
  return pixel.map(Int.init)
}

private func said(_ file: Data) -> [CFString: Any] {
  CGImageSourceCopyPropertiesAtIndex(CGImageSourceCreateWithData(file as CFData, nil)!, 0, nil) as! [CFString: Any]
}

private let any = Most(width: 10_000, height: 10_000)

final class DecodeTests: XCTestCase {
  func testStaysWithinEverySide() throws {
    let wide = file(400, 200, .png)
    func size(_ most: Most) throws -> [Int] {
      let image = try decode(wide, most).image
      return [image.width, image.height]
    }
    XCTAssertEqual(try size(any), [400, 200])
    XCTAssertEqual(try size(Most(width: 100, height: 1000)), [100, 50])
    XCTAssertEqual(try size(Most(width: 1000, height: 50)), [100, 50])
    XCTAssertEqual(try size(Most(width: 1000, height: 1000, pixels: 20_000)), [200, 100])
  }

  func testTurnsAPictureTheRightWayUp() throws {
    // Stored on its side: its left is its top.
    let turned = try decode(file(400, 200, .jpeg, [kCGImagePropertyOrientation: 6]), Most(width: 100, height: 1000)).image
    XCTAssertEqual([turned.width, turned.height], [100, 200])
    XCTAssertGreaterThan(color(turned, 50, 20)[0], 200)
    XCTAssertGreaterThan(color(turned, 50, 180)[2], 200)
  }

  func testWritesNothingButItsPixels() throws {
    let place: [CFString: Any] = [kCGImagePropertyGPSLatitude: 51.5, kCGImagePropertyGPSLatitudeRef: "N"]
    let taken = file(40, 20, .jpeg, [
      kCGImagePropertyGPSDictionary: place, kCGImagePropertyOrientation: 6,
      kCGImagePropertyTIFFDictionary: [kCGImagePropertyTIFFMake: "Camera"]
    ])
    XCTAssertNotNil(said(taken)[kCGImagePropertyGPSDictionary])
    let (body, type) = try encode(decode(taken, any))
    XCTAssertEqual(type, "image/jpeg")
    let now = said(body)
    XCTAssertNil(now[kCGImagePropertyGPSDictionary])
    XCTAssertNil((now[kCGImagePropertyTIFFDictionary] as? [CFString: Any])?[kCGImagePropertyTIFFMake])
    XCTAssertEqual(now[kCGImagePropertyOrientation] as? Int ?? 1, 1)
    XCTAssertEqual(now[kCGImagePropertyPixelHeight] as? Int, 40)
  }

  func testKeepsWhatIsSharpAndPutsTheRestOnWhite() throws {
    let drawing = try decode(file(40, 20, .png, clear: true), any)
    XCTAssertEqual(color(drawing.image, 30, 10)[3], 0)
    XCTAssertEqual(try encode(drawing).type, "image/png")
    let photo = try encode(Decoded(image: drawing.image, type: .heic))
    XCTAssertEqual(photo.type, "image/jpeg")
    let seen = color(try decode(photo.body, any).image, 35, 10)
    XCTAssertTrue(seen.allSatisfy { $0 > 240 }, "\(seen)")
  }

  func testRefusesWhatIsNoPicture() {
    XCTAssertThrowsError(try decode(Data("no picture".utf8), any))
    XCTAssertThrowsError(try decode(Data(), any))
  }
}
