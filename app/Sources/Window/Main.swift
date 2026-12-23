import AppKit
import Kit
import SwiftUI

@main
enum Main {
    @MainActor static func main() {
        let words = CommandLine.arguments
        if let at = words.firstIndex(of: "--snapshot"), words.count > at + 1 {
            Snapshot.run(into: words[at + 1], plan: words.count > at + 2 ? words[at + 2] : nil)
            return
        }
        // For install.sh. Only the installed app itself may register its menu bar program.
        if let at = words.firstIndex(of: "--open-at-login"), words.count > at + 1 {
            print("Open at login: \(Helper.openAtLogin(["on": true, "off": false][words[at + 1]]))")
            return
        }
        DiskManagerApp.main()
    }
}

struct DiskManagerApp: App {
    @NSApplicationDelegateAdaptor private var delegate: Delegate

    var body: some Scene {
        Window("Disk Manager", id: "main") {
            RootView(model: delegate.model)
                .frame(minWidth: 680, minHeight: 560)
                .background(WindowSetup())
        }
        .windowStyle(.hiddenTitleBar)
        .windowResizability(.contentMinSize)
        .defaultSize(width: 980, height: 740)
        .commands {
            CommandGroup(replacing: .newItem) {}
            CommandGroup(replacing: .appSettings) {
                Button(t("Settings…")) { delegate.model.page = .settings }.keyboardShortcut(",")
            }
            CommandGroup(after: .toolbar) {
                Button(t("Check again")) { delegate.model.current?.scan() }.keyboardShortcut("r")
            }
        }
    }
}

/// Closing the window ends the program, which gives all of its memory back.
@MainActor
final class Delegate: NSObject, NSApplicationDelegate {
    let model = Model()

    func applicationDidFinishLaunching(_: Notification) {
        model.start()
        Helper.sync()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_: NSApplication) -> Bool { true }

    /// A delete that a person confirmed is finished first. The window may already be gone.
    func applicationShouldTerminate(_ app: NSApplication) -> NSApplication.TerminateReply {
        guard model.devices.contains(where: \.isCleaning) else {
            model.devices.forEach { $0.engine.stop() }
            return .terminateNow
        }
        Task {
            while model.devices.contains(where: \.isCleaning) { try? await Task.sleep(for: .milliseconds(200)) }
            app.reply(toApplicationShouldTerminate: true)
        }
        return .terminateLater
    }
}

/// The content reaches under the title bar, and the window can be moved by its background.
private struct WindowSetup: NSViewRepresentable {
    func makeNSView(context _: Context) -> NSView {
        let view = NSView()
        DispatchQueue.main.async {
            view.window?.titlebarAppearsTransparent = true
            view.window?.isMovableByWindowBackground = true
            view.window?.tabbingMode = .disallowed
        }
        return view
    }
    func updateNSView(_: NSView, context _: Context) {}
}
