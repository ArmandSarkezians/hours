import UIKit

@main
final class AppDelegate: UIResponder, UIApplicationDelegate {
    func application(
        _ application: UIApplication, didFinishLaunchingWithOptions options: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        true
    }

    func application(
        _ application: UIApplication, configurationForConnecting session: UISceneSession,
        options: UIScene.ConnectionOptions
    ) -> UISceneConfiguration {
        UISceneConfiguration(name: "Default", sessionRole: session.role)
    }
}

final class SceneDelegate: UIResponder, UIWindowSceneDelegate {
    var window: UIWindow?
    private var syncTimer: Timer?

    func scene(_ scene: UIScene, willConnectTo session: UISceneSession, options: UIScene.ConnectionOptions) {
        guard let scene = scene as? UIWindowScene else { return }
        let window = UIWindow(windowScene: scene)
        let nav = UINavigationController(rootViewController: BoardViewController())
        window.rootViewController = nav
        window.tintColor = Palette.tint("blue").accent
        window.makeKeyAndVisible()
        self.window = window
    }

    func sceneDidBecomeActive(_ scene: UIScene) {
        AppModel.shared.becameActive()
        // Pick up edits from the Mac while the app is open.
        syncTimer = Timer.scheduledTimer(withTimeInterval: 20, repeats: true) { _ in
            AppModel.shared.sync.syncNow()
        }
    }

    func sceneWillResignActive(_ scene: UIScene) {
        syncTimer?.invalidate()
        syncTimer = nil
    }

    func sceneDidEnterBackground(_ scene: UIScene) {
        // Push anything still pending before iOS suspends the app.
        let app = UIApplication.shared
        let task = app.beginBackgroundTask(withName: "sync")
        AppModel.shared.sync.syncNow()
        DispatchQueue.main.asyncAfter(deadline: .now() + 8) { app.endBackgroundTask(task) }
    }
}
