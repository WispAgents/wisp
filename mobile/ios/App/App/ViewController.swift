import Capacitor
import UIKit

/// Capacitor's view controller with the app's own plugins registered (Main.storyboard names it). Plugins
/// from npm are found through capacitor.config.json's list; the app's own Swift plugins are registered here.
class ViewController: CAPBridgeViewController {
    override open func capacitorDidLoad() {
        bridge?.registerPluginInstance(WispSshPlugin())
        // LocalNotifications: the page's notes (NotificationsPlugin.swift)
        bridge?.registerPluginInstance(NotificationsPlugin())
    }
}
