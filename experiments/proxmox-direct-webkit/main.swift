// Isolated React/WebKit UI check. Uses simulated IPC and a nonpersistent store.
import Cocoa
import WebKit

final class ResultHandler: NSObject, WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let result = message.body as? [String: Any] else { exit(1) }
        print(result["message"] as? String ?? "Invalid result")
        exit(result["ok"] as? Bool == true ? 0 : 1)
    }
}
let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let configuration = WKWebViewConfiguration()
configuration.websiteDataStore = .nonPersistent()
// Test-only: run deterministic JS even when the host session hides test windows.
if #available(macOS 26.0, *) { configuration.preferences.inactiveSchedulingPolicy = .none }
let result = ResultHandler()
configuration.userContentController.add(result, name: "result")
let script = try String(contentsOfFile: CommandLine.arguments[2], encoding: .utf8)
configuration.userContentController.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentStart, forMainFrameOnly: true))
let frame = NSRect(x: 0, y: 0, width: Double(CommandLine.arguments[3])!, height: 844)
let webView = WKWebView(frame: frame, configuration: configuration)
let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
window.title = "VMAnyware direct Proxmox UI fixture"
window.contentView = webView
window.orderBack(nil)
webView.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))
DispatchQueue.main.asyncAfter(deadline: .now() + 30) { print("Direct UI check timed out"); exit(1) }
app.run()
