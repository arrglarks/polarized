// PROTOTYPE for #533, throwaway: reads a folder inside ~/Documents, optionally
// after asking for it in the open panel, and appends what happened to a file.
import AppKit

let args = CommandLine.arguments
func arg(_ name: String) -> String? {
    guard let i = args.firstIndex(of: "--" + name), i + 1 < args.count else { return nil }
    return args[i + 1]
}

guard let folder = arg("folder"), let out = arg("out"), let step = arg("step") else {
    fatalError("run this through run.sh")
}

func report(_ what: String, _ result: String, _ start: Date) {
    let ms = Int(Date().timeIntervalSince(start) * 1000)
    let line = [step, buildName, what, result, "\(ms) ms"].joined(separator: "\t") + "\n"
    let handle = FileHandle(forWritingAtPath: out)!
    handle.seekToEndOfFile()
    handle.write(line.data(using: .utf8)!)
    handle.closeFile()
}

func failure() -> String { "FAILED: " + String(cString: strerror(errno)) }

func list(_ path: String) {
    let start = Date()
    guard let dir = opendir(path) else { return report("list folder", failure(), start) }
    errno = 0
    var count = 0
    while let entry = readdir(dir) {
        let name = withUnsafePointer(to: &entry.pointee.d_name) {
            $0.withMemoryRebound(to: CChar.self, capacity: 1024) { String(cString: $0) }
        }
        if name.hasSuffix(".txt") { count += 1 }
    }
    let result = errno == 0 ? "ok, \(count) files" : failure()
    closedir(dir)
    report("list folder", result, start)
}

func read(_ what: String, _ path: String) {
    let start = Date()
    let fd = open(path, O_RDONLY)
    guard fd >= 0 else { return report(what, failure(), start) }
    var buffer = [UInt8](repeating: 0, count: 64)
    let n = Darwin.read(fd, &buffer, buffer.count)
    let result = n > 0 ? "ok" : (n == 0 ? "FAILED: empty" : failure())
    close(fd)
    report(what, result, start)
}

let app = NSApplication.shared
if args.contains("--panel") {
    app.setActivationPolicy(.regular)
    app.activate(ignoringOtherApps: true)
    let panel = NSOpenPanel()
    panel.canChooseDirectories = true
    panel.canChooseFiles = false
    panel.message = "Select the folder \"logs\" and click Open"
    panel.directoryURL = URL(fileURLWithPath: folder).deletingLastPathComponent()
    if let seconds = arg("cancel-after").flatMap(Double.init) {
        RunLoop.main.add(Timer(timeInterval: seconds, repeats: false) { _ in panel.cancel(nil) }, forMode: .common)
    }
    let start = Date()
    let answer = panel.runModal()
    let chosen = panel.url?.resolvingSymlinksInPath().path
    guard answer == .OK, chosen == URL(fileURLWithPath: folder).resolvingSymlinksInPath().path else {
        report("choose folder", "WRONG FOLDER or cancelled", start)
        exit(1)
    }
    report("choose folder", "ok", start)
}
list(folder + "/Chatlogs")
read("read old file", folder + "/Chatlogs/old.txt")
if args.contains("--new") { read("read new file", folder + "/Chatlogs/new.txt") }
