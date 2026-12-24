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
        guard let url = given.map({ URL(fileURLWithPath: $0) }) ?? resource("example.json"), var plan = try? JSONDecoder().decode(Plan.self, from: Data(contentsOf: url)) else {
            print("no example.json: set DISK_MANAGER_REPO"); exit(1)
        }
        let isExample = given == nil
        if isExample { plan.createdAt = Date().addingTimeInterval(-120).ISO8601Format() }
        let opinions = resource("opinions.json").flatMap { try? JSONDecoder().decode([String: [String: Opinion]].self, from: Data(contentsOf: $0)) } ?? [:]
        let model = { (theme: String) -> Model in
            var other = plan
            (other.chip, other.free, other.total) = ("M4", 118_000_000_000, 494_000_000_000)
            let m = Model(devices: [Device(host: nil, plan: plan), Device(host: "studio", plan: other), Device(host: "travel")], theme: theme)
            m.devices[0].isExample = isExample
            m.devices[0].opinions = isExample ? opinions[t("sky") == "sky" ? "en" : "ko"] ?? [:] : [:]
            m.devices[2].problem = "ssh: connect to host travel port 22: Operation timed out"
            return m
        }
        let small = CGSize(width: 700, height: 740), large = CGSize(width: 1000, height: 740)
        func shoot(_ name: String, _ size: CGSize, dark: Bool = false, _ change: (Model) -> Void = { _ in }) {
            let m = model("sky")
            change(m)
            draw(RootView(model: m).environment(\.colorScheme, dark ? .dark : .light), size, dark, "\(folder)/\(name).png")
        }
        shoot("main-light", small)
        shoot("main-dark", small, dark: true)
        shoot("detail-light", large) { $0.devices[0].opened = ["worktree"]; $0.devices[0].detail = plan.items[0].id }
        shoot("detail-dark", large, dark: true) { $0.devices[0].opened = ["look-worktree"]; $0.devices[0].detail = plan.items.first { $0.verdict == .check }?.id }
        shoot("offline", small) { $0.page = .device("travel") }
        shoot("settings", small) { $0.page = .settings }
        shoot("settings-dark", small, dark: true) { $0.page = .settings }
        shoot("done", small) { m in
            let gone = m.devices[0].picked
            m.devices[0].done = Cleaned(outcomes: [], before: 0, after: gone.reduce(0) { $0 + $1.size.sure })
        }
        for (name, items) in [("confirm", model("sky").devices[0].picked), ("confirm-discard", plan.items.filter(\.needsBackup).prefix(1).map { $0 })] {
            let device = model("sky").devices[0]
            for dark in [false, true] {
                let sheet = ConfirmSheet(device: device, asked: .init(items: items, discard: name != "confirm"))
                    .environment(\.palette, Theme.named("sky").palette(dark: dark)).environment(\.colorScheme, dark ? .dark : .light)
                draw(sheet, nil, dark, "\(folder)/\(name)-\(dark ? "dark" : "light").png")
            }
        }
        let offered = ["claude-sonnet-5-5", "claude-haiku-5-5"]
        let steps: [(String, Connecting.Service, [String]?, Connecting.Step)] = [
            ("connect", .anthropic, nil, .entering), ("connect-model", .anthropic, offered, .entering), ("connect-trying", .openai, ["gpt-mini"], .trying),
            ("connect-done", .anthropic, offered, .connected), ("connect-ollama", .ollama, nil, .entering), ("connect-other", .other, [], .entering),
        ]
        for (name, service, models, step) in steps {
            for dark in [false, true] {
                let entered = Connecting(now: nil)
                entered.isExample = true
                entered.service = service
                entered.key = models == nil || service == .other ? "" : "sk-example-example-example"
                (entered.models, entered.model, entered.step) = (models, models?.first ?? "", step)
                if service == .ollama { entered.problem = t("{} cannot be reached: {}", ["127.0.0.1:11434", "curl: (7)"]) }
                let theme = Theme.named("sky")
                draw(ConnectSheet(entered: entered, theme: theme) {}.environment(\.palette, theme.palette(dark: dark)).environment(\.colorScheme, dark ? .dark : .light),
                     nil, dark, "\(folder)/\(name)-\(dark ? "dark" : "light").png")
            }
        }
        for dark in [false, true] {
            let m = model("sky")
            (m.devices[0].opened, m.devices[0].detail) = (["worktree"], plan.items.first { $0.name == "shop/feat/labels" }?.id)
            let panel = NSImage(contentsOfFile: "\(folder)/panel-\(dark ? "dark" : "light").png")
            draw(Hero(model: m, dark: dark, panel: panel, free: size(plan.free)).environment(\.colorScheme, dark ? .dark : .light), CGSize(width: 1400, height: 860), dark, "\(folder)/hero-\(dark ? "dark" : "light").png")
        }
        for dark in [false, true] {
            let device = model("sky").devices[0]
            guard let item = plan.items.first(where: { $0.name == "api/fix/upload-retry" }) else { break }
            draw(DetailView(device: device, item: item, close: {}).environment(\.palette, Theme.named("sky").palette(dark: dark)).environment(\.colorScheme, dark ? .dark : .light).font(.system(size: 13)),
                 CGSize(width: 440, height: 400), dark, "\(folder)/opinion-\(dark ? "dark" : "light").png")
        }
        let six = VStack(spacing: 24) {
            ForEach([Array(Theme.order[..<3]), Array(Theme.order[3...])], id: \.self) { row in
                HStack(spacing: 24) { ForEach(row, id: \.self) { id in Miniature(model: model(id), dark: row.firstIndex(of: id) == 1) } }
            }
        }
        draw(six, nil, false, "\(folder)/themes.png")
        exit(0)
    }

    private static func draw(_ view: some View, _ size: CGSize?, _ dark: Bool, _ file: String) {
        let host = NSHostingView(rootView: view)
        let window = NSWindow(contentRect: CGRect(origin: .zero, size: size ?? host.fittingSize), styleMask: [.borderless], backing: .buffered, defer: false)
        window.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        window.contentView = host
        host.layoutSubtreeIfNeeded()
        RunLoop.main.run(until: Date().addingTimeInterval(0.6))
        // Twice the size, as on a Retina display.
        let real = host.bounds.size
        guard let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(real.width) * 2, pixelsHigh: Int(real.height) * 2, bitsPerSample: 8, samplesPerPixel: 4,
                                           hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return }
        image.size = real
        host.cacheDisplay(in: host.bounds, to: image)
        try? image.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: file))
    }
}

/// Layers instead of a blur, which these pictures cannot hold.
private struct SoftShadow: View {
    var radius: CGFloat
    var body: some View {
        ZStack { ForEach(0..<24, id: \.self) { i in RoundedRectangle(cornerRadius: radius + CGFloat(i) * 1.4).fill(.black.opacity(0.013)).padding(8 - CGFloat(i) * 1.7) } }.offset(y: 16)
    }
}

/// The window as it looks on a desktop.
private struct Framed: View {
    var model: Model
    var size: CGSize

    var body: some View {
        RootView(model: model).frame(width: size.width, height: size.height)
            .overlay(alignment: .topLeading) {
                HStack(spacing: 8) { ForEach(["#ff5f57", "#febc2e", "#28c840"], id: \.self) { Circle().fill(NSColor(hex: $0).ui).frame(width: 12, height: 12) } }.padding(20)
            }
            .clipShape(.rect(cornerRadius: 20))
            .overlay(RoundedRectangle(cornerRadius: 20).strokeBorder(.white.opacity(0.35), lineWidth: 0.5))
            .background { SoftShadow(radius: 20) }
    }
}

/// The first picture of the README: window, menu bar and panel together.
private struct Hero: View {
    var model: Model
    var dark: Bool
    var panel: NSImage?
    var free: String

    var body: some View {
        ZStack(alignment: .topLeading) {
            Art(theme: Theme.named(model.theme), dark: dark)
            Framed(model: model, size: CGSize(width: 960, height: 700)).offset(x: 70, y: 92)
            HStack(spacing: 6) {
                Spacer()
                HStack(spacing: 5) { Image(systemName: "internaldrive"); Text(free) }
                    .padding(.horizontal, 9).padding(.vertical, 3).background(.white.opacity(dark ? 0.2 : 0.5), in: .rect(cornerRadius: 6))
                Text("9:41").padding(.horizontal, 14)
            }
            .font(.system(size: 13, weight: .medium)).foregroundStyle(dark ? .white : .black)
            .frame(height: 32).background(.white.opacity(dark ? 0.08 : 0.35))
            if let panel {
                Image(nsImage: panel).resizable().frame(width: panel.size.width / (panel.size.width > 400 ? 2 : 1), height: panel.size.height / (panel.size.width > 400 ? 2 : 1))
                    .background(dark ? Color(white: 0.13) : .white).clipShape(.rect(cornerRadius: 16))
                    .overlay(RoundedRectangle(cornerRadius: 16).strokeBorder(.white.opacity(dark ? 0.2 : 0.6), lineWidth: 0.5))
                    .background { SoftShadow(radius: 16) }
                    .offset(x: 1060, y: 42)
            }
        }
        .frame(width: 1400, height: 860).clipShape(.rect(cornerRadius: 18))
    }
}

private struct Miniature: View {
    var model: Model
    var dark: Bool

    var body: some View {
        Framed(model: model, size: CGSize(width: 700, height: 520)).environment(\.colorScheme, dark ? .dark : .light)
            .scaleEffect(0.62).frame(width: 434, height: 322).padding(33)
            .background(Art(theme: Theme.named(model.theme), dark: dark)).clipShape(.rect(cornerRadius: 16))
    }
}
