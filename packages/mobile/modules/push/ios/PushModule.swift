import ExpoModulesCore

/** The notifications' switch and what of them is JavaScript's to do. */
public final class PushModule: Module {
  public func definition() -> ModuleDefinition {
    Name("FlotiPush")

    Events("changed", "opened")

    OnCreate { [weak self] in
      Push.shared.changed = { [weak self] in self?.sendEvent("changed") }
      Push.shared.opened = { [weak self] in self?.sendEvent("opened") }
    }

    OnDestroy {
      Push.shared.changed = {}
      Push.shared.opened = {}
    }

    Function("state") { Push.shared.state() }

    AsyncFunction("use") { (plan: String) in try Push.shared.use(plan) }

    AsyncFunction("off") { Push.shared.off() }

    AsyncFunction("registration") { Push.shared.registration() }

    Function("again") { Push.shared.settle() }

    AsyncFunction("askToNotify") { () async in await Push.shared.ask() }

    Function("openNotifications") {
      DispatchQueue.main.async {
        if let page = URL(string: UIApplication.openNotificationSettingsURLString) { UIApplication.shared.open(page) }
      }
    }

    Function("seen") { (host: String, session: Int) in Push.shared.seen(host, session) }

    Function("left") { (host: String, session: Int) in Push.shared.left(host, session) }

    Function("stand") { (host: String, needsYou: [Int], finished: [Int]) in
      Push.shared.stand(host, needsYou: Set(needsYou), finished: Set(finished))
    }

    AsyncFunction("unsent") { (host: String, session: Int) in Answers.shared.unsent(host, session) }

    AsyncFunction("drop") { (host: String, session: Int, text: String) in try Answers.shared.drop(host, session, text) }

    Function("tapped") { Push.shared.tapped() }
  }
}
