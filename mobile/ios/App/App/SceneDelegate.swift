import UIKit

@_silgen_name("rune_ios_open_url")
private func runeOpenURL(_ url: UnsafePointer<CChar>?) -> Bool

class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        window.rootViewController = Phone.shared.start()
        self.window = window
        window.makeKeyAndVisible()
        open(options.urlContexts.map(\.url) + options.userActivities.compactMap(\.webpageURL))
    }

    func scene(_ scene: UIScene, openURLContexts contexts: Set<UIOpenURLContext>) { open(contexts.map(\.url)) }

    func scene(_ scene: UIScene, continue activity: NSUserActivity) { open([activity.webpageURL].compactMap { $0 }) }

    private func open(_ urls: [URL]) { urls.forEach { _ = runeOpenURL($0.absoluteString) } }
}
