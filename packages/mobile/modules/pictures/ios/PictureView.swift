import ExpoModulesCore
import UIKit

/** A decoded picture, which JavaScript holds and lets go. */
final class Picture: SharedRef<UIImage> {
  override var nativeRefType: String { "image" }

  var width: Int { ref.cgImage?.width ?? 0 }
  var height: Int { ref.cgImage?.height ?? 0 }

  /** So that what holds it is cleared away as soon as what it holds would ask for. */
  override func getAdditionalMemoryPressure() -> Int {
    ref.cgImage.map { $0.bytesPerRow * $0.height } ?? 0
  }
}

final class PictureView: ExpoView {
  private let image = UIImageView()

  required init(appContext: AppContext? = nil) {
    super.init(appContext: appContext)
    // Not this view itself: React Native masks an image view in one that clips, to the size it has before it is laid out.
    image.clipsToBounds = true
    image.contentMode = .scaleAspectFit
    addSubview(image)
  }

  override func layoutSubviews() {
    super.layoutSubviews()
    image.frame = bounds
  }

  func show(_ picture: Picture?) {
    image.image = picture?.ref
  }

  func fill(_ fills: Bool) {
    image.contentMode = fills ? .scaleAspectFill : .scaleAspectFit
  }
}
