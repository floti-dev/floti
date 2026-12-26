import ExpoModulesCore
import SafariServices

private final class NotShown: Exception, @unchecked Sendable {
  override var code: String { "ERR_LOCAL_PAGE" }
  override var reason: String { "The page could not be shown" }
}

public final class LocalPageModule: Module {
  /** Tells of the page the user closes. A page holds it only weakly. */
  private var closing: Closing?

  public func definition() -> ModuleDefinition {
    Name("FlotiLocalPage")

    // The app itself stays in front of the user, under the page, so nothing says "shown" here.
    Events("shown", "left")

    AsyncFunction("show") { (address: String, ground: Int) in
      guard let url = URL(string: address), let over = self.appContext?.utilities?.currentViewController() else {
        throw NotShown()
      }
      let closing = Closing { [weak self] in
        self?.closing = nil
        self?.sendEvent("left")
      }
      let page = SFSafariViewController(url: url)
      page.preferredBarTintColor = UIColor(argb: ground)
      page.delegate = closing
      page.modalPresentationStyle = .fullScreen
      self.closing = closing
      over.present(page, animated: true)
    }.runOnQueue(.main)
  }
}

private final class Closing: NSObject, SFSafariViewControllerDelegate {
  private let closed: () -> Void

  init(closed: @escaping () -> Void) {
    self.closed = closed
  }

  func safariViewControllerDidFinish(_ controller: SFSafariViewController) {
    closed()
  }
}

extension UIColor {
  /** As React Native's `processColor` gives one. */
  fileprivate convenience init(argb: Int) {
    let part = { (shift: Int) in CGFloat((argb >> shift) & 0xFF) / 255 }
    self.init(red: part(16), green: part(8), blue: part(0), alpha: part(24))
  }
}
