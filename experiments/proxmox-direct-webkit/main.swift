// Isolated React/WebKit UI check. Uses simulated IPC and a nonpersistent store.
import Cocoa
import WebKit

var snapshotView: WKWebView?
final class ResultHandler: NSObject, WKScriptMessageHandler {
    func userContentController(_ controller: WKUserContentController, didReceive message: WKScriptMessage) {
        guard let result = message.body as? [String: Any] else { exit(1) }
        if let name = result["capture"] as? String,
           name.range(of: "^[a-z-]+$", options: .regularExpression) != nil,
           let directory = ProcessInfo.processInfo.environment["VMANYWARE_UI_CAPTURES"],
           let view = snapshotView {
            let destination = URL(fileURLWithPath: directory, isDirectory: true)
            do { try FileManager.default.createDirectory(at: destination, withIntermediateDirectories: true) }
            catch { print("Cannot create snapshot directory: \(error)"); exit(1) }
            view.takeSnapshot(with: nil) { image, error in
                guard error == nil, let data = image?.tiffRepresentation,
                      let bitmap = NSBitmapImageRep(data: data),
                      let png = bitmap.representation(using: .png, properties: [:]) else {
                    print("Cannot capture fixture screenshot: \(String(describing: error))"); exit(1)
                }
                do { try png.write(to: destination.appendingPathComponent("\(name)-\(CommandLine.arguments[3]).png")) }
                catch { print("Cannot save fixture screenshot: \(error)"); exit(1) }
                view.evaluateJavaScript("window.__vmanywareCaptureDone()", completionHandler: nil)
            }
            return
        }
        if let progress = result["progress"] as? String { FileHandle.standardOutput.write(Data(("UI step: " + progress + "\n").utf8)); return }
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
if ProcessInfo.processInfo.environment["VMANYWARE_UI_CAPTURES"] != nil {
    configuration.userContentController.addUserScript(WKUserScript(source: "window.__vmanywareCaptureEnabled = true", injectionTime: .atDocumentStart, forMainFrameOnly: true))
}
configuration.userContentController.addUserScript(WKUserScript(source: script, injectionTime: .atDocumentStart, forMainFrameOnly: true))
let frame = NSRect(x: 0, y: 0, width: Double(CommandLine.arguments[3])!, height: 844)
let webView = WKWebView(frame: frame, configuration: configuration)
snapshotView = webView
let window = NSWindow(contentRect: frame, styleMask: [.titled], backing: .buffered, defer: false)
window.title = "VMAnyware direct Proxmox UI fixture"
window.contentView = webView
window.orderBack(nil)
webView.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))
// Drive test predicates from the host, like an external browser automation driver.
// This does not trigger application refreshes or replace its polling timers.
let driver = DispatchSource.makeTimerSource(queue: .main)
driver.schedule(deadline: .now() + .milliseconds(50), repeating: .milliseconds(50))
driver.setEventHandler { webView.evaluateJavaScript("if (window.__vmanywareUiPoll) window.__vmanywareUiPoll()", completionHandler: nil) }
driver.resume()

// Long creation scenarios traverse every earlier review and simulated polling step.
DispatchQueue.main.asyncAfter(deadline: .now() + 60) {
    webView.evaluateJavaScript("window.__vmanywareUiDiagnostic ? window.__vmanywareUiDiagnostic() : (window.__vmanywareUiStep || 'initial load')") { value, _ in
        print("Direct UI check timed out at: \(value ?? "unknown")")
        exit(1)
    }
}
app.run()
