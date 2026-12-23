import AVFoundation
import PhotosUI
import UIKit

/** The system's photo picker, which hands over what the user chose and nothing else. It needs no permission. */
@MainActor
final class PhotoPicker: NSObject, PHPickerViewControllerDelegate, UIAdaptivePresentationControllerDelegate {
  private var answer: CheckedContinuation<[NSItemProvider], Never>?

  /** What the user chose, `most` at the most, or nothing. */
  func ask(_ most: Int) async -> [NSItemProvider] {
    guard let front = await front() else { return [] }
    var asked = PHPickerConfiguration()
    asked.filter = .images
    asked.selectionLimit = most
    asked.selection = .ordered
    // It is read here whatever it is, and need not be written anew first.
    asked.preferredAssetRepresentationMode = .current
    let picker = PHPickerViewController(configuration: asked)
    picker.delegate = self
    return await withCheckedContinuation { continuation in
      answer = continuation
      front.present(picker, animated: true)
      picker.presentationController?.delegate = self
    }
  }

  private func end(_ chosen: [NSItemProvider]) {
    answer?.resume(returning: chosen)
    answer = nil
  }

  func picker(_ picker: PHPickerViewController, didFinishPicking results: [PHPickerResult]) {
    picker.dismiss(animated: true)
    end(results.map(\.itemProvider))
  }

  func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
    end([])
  }
}

/** The camera, for one picture. */
@MainActor
final class Camera: NSObject, UIImagePickerControllerDelegate, UINavigationControllerDelegate {
  private var answer: CheckedContinuation<UIImage?, Never>?

  /** Whether there is one, and the user lets the app use it, who is asked the first time. */
  static func allowed() async -> Bool {
    guard UIImagePickerController.isSourceTypeAvailable(.camera) else { return false }
    return await AVCaptureDevice.requestAccess(for: .video)
  }

  /** The picture the user took, or null when they took none. */
  func ask() async -> UIImage? {
    guard let front = await front() else { return nil }
    let camera = UIImagePickerController()
    camera.sourceType = .camera
    camera.delegate = self
    camera.modalPresentationStyle = .fullScreen
    return await withCheckedContinuation { continuation in
      answer = continuation
      front.present(camera, animated: true)
    }
  }

  private func end(_ camera: UIImagePickerController, _ taken: UIImage?) {
    camera.dismiss(animated: true)
    answer?.resume(returning: taken)
    answer = nil
  }

  func imagePickerController(_ picker: UIImagePickerController, didFinishPickingMediaWithInfo info: [UIImagePickerController.InfoKey: Any]) {
    end(picker, info[.originalImage] as? UIImage)
  }

  func imagePickerControllerDidCancel(_ picker: UIImagePickerController) {
    end(picker, nil)
  }
}

/** How often, and how many times, it is looked whether the sheet has gone. */
private let look: UInt64 = 50_000_000
private let looks = 40

/** What to present over. The sheet that asked is on its way out, and would take with it what is presented over it. */
@MainActor
private func front() async -> UIViewController? {
  let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
  let scene = scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
  guard let root = scene?.keyWindow?.rootViewController else { return nil }
  for _ in 0..<looks where root.presentedViewController != nil { try? await Task.sleep(nanoseconds: look) }
  var front = root
  while let over = front.presentedViewController { front = over }
  return front
}
