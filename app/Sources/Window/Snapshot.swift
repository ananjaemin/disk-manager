import AppKit
import Kit
import SwiftUI

/// Draws every page with example data into PNG files, without showing a window:
/// `DiskManager --snapshot <folder> [plan.json]`. This is how the design is checked.
@MainActor
enum Snapshot {
    static func run(into folder: String, plan given: String?) {
        let app = NSApplication.shared
        app.setActivationPolicy(.prohibited)
        guard let url = given.map({ URL(fileURLWithPath: $0) }) ?? resource("example.json"), let plan = try? JSONDecoder().decode(Plan.self, from: Data(contentsOf: url)) else {
            print("no example.json: set DISK_MANAGER_REPO"); exit(1)
        }
        let model = { () -> Model in
            let m = Model(devices: [Device(host: nil, plan: plan), Device(host: "studio"), Device(host: "air")])
            if let url = resource("opinions.json"), let data = try? Data(contentsOf: url) { m.devices[0].opinions = (try? JSONDecoder().decode([String: Opinion].self, from: data)) ?? [:] }
            m.devices[2].problem = "ssh: connect to host air port 22: Operation timed out"
            return m
        }
        let small = CGSize(width: 700, height: 740), large = CGSize(width: 1000, height: 740)
        func shoot(_ name: String, _ size: CGSize, dark: Bool = false, _ change: (Model) -> Void = { _ in }) {
            let m = model()
            change(m)
            draw(RootView(model: m).environment(\.colorScheme, dark ? .dark : .light), size, dark, "\(folder)/\(name).png")
        }
        shoot("main-light", small)
        shoot("main-dark", small, dark: true)
        shoot("detail-light", large) { $0.devices[0].opened = ["worktree"]; $0.devices[0].detail = plan.items[0].id }
        shoot("detail-dark", large, dark: true) { $0.devices[0].opened = ["look-worktree"]; $0.devices[0].detail = plan.items.first { $0.verdict == .check }?.id }
        shoot("offline", small) { $0.page = .device("air") }
        shoot("settings", small) { $0.page = .settings }
        shoot("settings-dark", small, dark: true) { $0.page = .settings }
        shoot("done", small) { m in
            let gone = m.devices[0].picked
            m.devices[0].done = Cleaned(outcomes: [], before: 0, after: gone.reduce(0) { $0 + $1.size.sure })
        }
        for (name, items) in [("confirm", model().devices[0].picked), ("confirm-discard", plan.items.filter(\.needsBackup).prefix(1).map { $0 })] {
            let device = model().devices[0]
            for dark in [false, true] {
                let sheet = ConfirmSheet(device: device, asked: .init(items: items, discard: name != "confirm"))
                    .environment(\.palette, Theme.named(Settings.theme).palette(dark: dark)).environment(\.colorScheme, dark ? .dark : .light)
                draw(sheet, nil, dark, "\(folder)/\(name)-\(dark ? "dark" : "light").png")
            }
        }
        exit(0)
    }

    private static func draw(_ view: some View, _ size: CGSize?, _ dark: Bool, _ file: String) {
        let host = NSHostingView(rootView: view)
        let window = NSWindow(contentRect: CGRect(origin: .zero, size: size ?? host.fittingSize), styleMask: [.borderless], backing: .buffered, defer: false)
        window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.6))
        guard let image = host.bitmapImageRepForCachingDisplay(in: host.bounds) else { return }
        host.cacheDisplay(in: host.bounds, to: image)
        try? image.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: file))
    }
}
