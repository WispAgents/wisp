import Capacitor
import UIKit

/// Capacitor's view controller with the app's own plugin registered (Main.storyboard names it). Plugins
/// from npm are found through capacitor.config.json's list; the app's own Swift plugin is registered here.
class ViewController: CAPBridgeViewController {
    override open func capacitorDidLoad() {
        bridge?.registerPluginInstance(WispSshPlugin())
    }
}
