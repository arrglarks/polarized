// swift webkit.swift <URL>: opens a page in the Mac's WebKit, the app's
// engine there, until it is stopped (`time.mjs`).
import AppKit
import WebKit

let app = NSApplication.shared
app.setActivationPolicy(.accessory)
let config = WKWebViewConfiguration()
config.preferences.inactiveSchedulingPolicy = .none
// macOS slows down what a window shows that nobody can see, which would make
// the web look slower than it is in the app.
let busy = ProcessInfo.processInfo.beginActivity(options: [.userInitiated, .latencyCritical], reason: "Measuring")
let window = NSWindow(
  contentRect: NSRect(x: 0, y: 0, width: 300, height: 200), styleMask: [.titled], backing: .buffered, defer: false)
let view = WKWebView(frame: window.contentView!.bounds, configuration: config)
view.setValue(false, forKey: "windowOcclusionDetectionEnabled")
window.contentView!.addSubview(view)
window.orderBack(nil)
view.load(URLRequest(url: URL(string: CommandLine.arguments[1])!))
app.run()
