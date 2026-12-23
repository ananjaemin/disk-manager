import AppKit
import Kit

// This program runs all day, so it does as little as possible: it reads two numbers every few minutes,
// draws with AppKit alone, and builds its panel only while it is open.

@MainActor
final class MenuBar: NSObject, NSApplicationDelegate, NSPopoverDelegate {
    private let item = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
    private var timer: Timer?
    private var popover: NSPopover?
    private var daily: NSBackgroundActivityScheduler?
    private var scanning = false { didSet { rebuild() } }

    func applicationDidFinishLaunching(_: Notification) {
        Settings.menuVersion = Settings.version
        let icon = NSImage(systemSymbolName: "internaldrive", accessibilityDescription: nil)
        icon?.isTemplate = true
        item.button?.image = icon
        item.button?.imagePosition = .imageLeading
        item.button?.font = .monospacedDigitSystemFont(ofSize: 13, weight: .medium)
        item.button?.target = self
        item.button?.action = #selector(toggle)
        // Coalesced with other wake-ups of the Mac, so it costs no extra one.
        timer = Timer.scheduledTimer(withTimeInterval: 300, repeats: true) { [weak self] _ in MainActor.assumeIsolated { self?.refresh() } }
        timer?.tolerance = 150
        NSWorkspace.shared.notificationCenter.addObserver(self, selector: #selector(refresh), name: NSWorkspace.didWakeNotification, object: nil)
        DistributedNotificationCenter.default().addObserver(self, selector: #selector(changed), name: Settings.changed, object: nil, suspensionBehavior: .deliverImmediately)
        changed()
    }

    @objc private func changed() {
        Settings.store.synchronize()
        refresh()
        rebuild()
        if Settings.daily, daily == nil {
            nonisolated(unsafe) let work = NSBackgroundActivityScheduler(identifier: "dev.disk-manager.daily")
            (work.repeats, work.interval, work.tolerance, work.qualityOfService) = (true, 24 * 3600, 6 * 3600, .background)
            work.schedule { done in
                Task { @MainActor [weak self] in
                    if work.shouldDefer { done(.deferred); return }
                    await self?.scan(background: true)
                    done(.finished)
                }
            }
            daily = work
        } else if !Settings.daily, daily != nil {
            daily?.invalidate()
            daily = nil
        }
    }

    @objc private func refresh() {
        guard let button = item.button else { return }
        let free = Machine.space().free, low = free < Settings.low
        let show = Settings.number == .always || Settings.number == .low && low
        let title = show ? " " + size(free) : ""
        if button.title != title { button.title = title }
        let tint: NSColor? = low ? .systemOrange : nil
        if button.contentTintColor != tint { button.contentTintColor = tint }
        button.setAccessibilityLabel(t(low ? "Little space left: {}" : "Disk space: {} free", [size(free)]))
    }

    @objc private func toggle() {
        if let popover { popover.close(); return }
        guard let button = item.button else { return }
        let new = NSPopover()
        new.behavior = .transient
        new.delegate = self
        new.contentViewController = Panel(scanning: scanning, scan: { [weak self] in Task { await self?.scan(background: false) } }, close: { [weak self] in self?.popover?.close() })
        popover = new
        refresh()
        new.show(relativeTo: button.bounds, of: button, preferredEdge: .minY)
        new.contentViewController?.view.window?.makeKey()
    }

    private func rebuild() {
        guard let popover, popover.isShown else { return }
        popover.contentViewController = Panel(scanning: scanning, scan: { [weak self] in Task { await self?.scan(background: false) } }, close: { [weak self] in self?.popover?.close() })
    }

    func popoverDidClose(_: Notification) {
        popover?.contentViewController = nil
        popover = nil
        // Hands freed pages back to the system at once.
        DispatchQueue.main.async { malloc_zone_pressure_relief(nil, 0) }
    }

    private func scan(background: Bool) async {
        guard !scanning else { return }
        scanning = true
        // Only the summary file is read afterwards; the plan itself never comes in here.
        _ = try? await Engine().run(["scan", "--quiet"] + (background ? ["--background"] : []))
        // Other Macs only once a day. One that sleeps keeps its last answer.
        if background { for host in Files.hosts() { _ = try? await Engine().scan(host: host, background: true) } }
        scanning = false
        Settings.tell()
        malloc_zone_pressure_relief(nil, 0)
    }
}

/// What opens under the menu bar: every Mac, its free space, and what could go.
@MainActor
final class Panel: NSViewController {
    private let scanning: Bool, scan: () -> Void, close: () -> Void
    private static let width: CGFloat = 300
    /// For pictures: nothing comes from this Mac.
    static var isExample = false

    init(scanning: Bool, scan: @escaping () -> Void, close: @escaping () -> Void) {
        (self.scanning, self.scan, self.close) = (scanning, scan, close)
        super.init(nibName: nil, bundle: nil)
    }
    required init?(coder _: NSCoder) { nil }

    override func loadView() {
        let dark = switch Settings.look {
        case .system: NSApp.effectiveAppearance.bestMatch(from: [.aqua, .darkAqua]) == .darkAqua
        case .dark: true
        case .light: false
        }
        let p = Theme.named(Settings.theme).palette(dark: dark)
        let hosts: [String?] = [nil] + Files.hosts(), summaries = hosts.map(Files.summary)
        let called = names(zip(hosts, summaries).map { ($0, $1?.chip) })
        let macs = zip(zip(hosts, called), summaries).map { (host: $0.0, name: $0.1, summary: $1) }
        let known = macs.compactMap(\.summary)

        let stack = NSStackView()
        (stack.orientation, stack.alignment, stack.spacing) = (.vertical, .leading, 0)
        stack.edgeInsets = NSEdgeInsets(top: 14, left: 8, bottom: 10, right: 8)

        let bytes = known.reduce(0) { $0 + $1.ready.bytes }
        let number = label(size(bytes), .systemFont(ofSize: 32, weight: .bold), p.ink)
        let under = label(known.count > 1 ? t("can be freed on {} Macs", [String(known.count)]) : t("can be freed on this Mac"), .systemFont(ofSize: 13), p.ink2)
        for view in [number, under] { stack.addArrangedSubview(inset(view, 12)) }
        stack.setCustomSpacing(10, after: stack.arrangedSubviews[1])

        for mac in macs {
            let space = mac.host == nil && !Self.isExample ? Machine.space() : mac.summary.map { ($0.free, $0.total) } ?? (0, 0)
            let note = switch mac.summary {
            case nil: t("Not checked")
            case let s? where s.ready.bytes < 50_000_000: t("Nothing to clean up")
            case let s?: t("{} can be freed", [size(s.ready.bytes)])
            }
            let row = Row(name: mac.name, note: note, value: space.1 > 0 ? size(space.0) : "", used: space.1 > 0 ? 1 - Double(space.0) / Double(space.1) : nil, palette: p) { [close] in
                close()
                Self.openApp()
            }
            stack.addArrangedSubview(row)
            row.widthAnchor.constraint(equalToConstant: Self.width - 16).isActive = true
        }

        let line = NSBox()
        line.boxType = .separator
        stack.setCustomSpacing(8, after: stack.arrangedSubviews.last!)
        stack.addArrangedSubview(line)
        stack.setCustomSpacing(8, after: line)

        let when = label(scanning ? t("Checking…") : known.first.map { t("Checked {}", [ago($0.at)]) } ?? "", .systemFont(ofSize: 12), p.ink2)
        let more = NSPopUpButton(frame: .zero, pullsDown: true)
        (more.isBordered, more.imagePosition) = (false, .imageOnly)
        (more.cell as? NSPopUpButtonCell)?.arrowPosition = .noArrow
        more.addItem(withTitle: "")
        more.item(at: 0)?.image = NSImage(systemSymbolName: "ellipsis.circle", accessibilityDescription: t("More"))
        more.menu?.addItem(action(t("Check now"), #selector(check), enabled: !scanning))
        more.menu?.addItem(action(t("Quit"), #selector(quit)))
        more.menu?.autoenablesItems = false
        more.setAccessibilityLabel(t("More"))
        let open = NSButton(title: t("Open"), target: self, action: #selector(openWindow))
        open.bezelStyle = .rounded
        open.keyEquivalent = "\r"
        open.bezelColor = p.accent
        let foot = NSStackView(views: [when, NSView(), more, open])
        foot.spacing = 6
        let box = inset(foot, 8)
        stack.addArrangedSubview(box)
        box.widthAnchor.constraint(equalToConstant: Self.width - 16).isActive = true

        stack.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
        stack.wantsLayer = true
        stack.layer?.backgroundColor = p.pane.withAlphaComponent(0.6).cgColor
        stack.translatesAutoresizingMaskIntoConstraints = false
        stack.widthAnchor.constraint(equalToConstant: Self.width).isActive = true
        view = stack
        preferredContentSize = stack.fittingSize
    }

    private func label(_ text: String, _ font: NSFont, _ color: NSColor) -> NSTextField {
        let field = NSTextField(labelWithString: text)
        (field.font, field.textColor, field.lineBreakMode) = (font, color, .byTruncatingTail)
        return field
    }

    private func inset(_ view: NSView, _ side: CGFloat) -> NSStackView {
        let box = NSStackView(views: [view])
        box.edgeInsets = NSEdgeInsets(top: 0, left: side, bottom: 0, right: side)
        return box
    }

    private func action(_ title: String, _ what: Selector, enabled: Bool = true) -> NSMenuItem {
        let item = NSMenuItem(title: title, action: what, keyEquivalent: "")
        (item.target, item.isEnabled) = (self, enabled)
        return item
    }

    @objc private func check() { scan() }
    @objc private func quit() { NSApp.terminate(nil) }
    @objc private func openWindow() { close(); Self.openApp() }

    /// The window is the app around this program.
    static func openApp() {
        var app = Bundle.main.bundleURL
        for _ in 0..<4 { app.deleteLastPathComponent() }
        guard app.pathExtension == "app" else { return }
        NSWorkspace.shared.openApplication(at: app, configuration: NSWorkspace.OpenConfiguration())
    }
}

/// One Mac, drawn in a single view.
@MainActor
final class Row: NSControl {
    private let name, note, value: String, used: Double?, p: Palette, act: () -> Void
    private var over = false { didSet { needsDisplay = true } }

    init(name: String, note: String, value: String, used: Double?, palette: Palette, act: @escaping () -> Void) {
        (self.name, self.note, self.value, self.used, p, self.act) = (name, note, value, used, palette, act)
        super.init(frame: .zero)
        setAccessibilityElement(true)
        setAccessibilityRole(.button)
        setAccessibilityLabel([name, value.isEmpty ? "" : t("{} free", [value]), note].filter { !$0.isEmpty }.joined(separator: ", "))
        addTrackingArea(NSTrackingArea(rect: .zero, options: [.mouseEnteredAndExited, .activeAlways, .inVisibleRect], owner: self))
    }
    required init?(coder _: NSCoder) { nil }

    override var isFlipped: Bool { true }
    override var acceptsFirstResponder: Bool { true }
    override var intrinsicContentSize: NSSize { NSSize(width: NSView.noIntrinsicMetric, height: 52) }
    override func mouseEntered(with _: NSEvent) { over = true }
    override func mouseExited(with _: NSEvent) { over = false }
    override func mouseUp(with e: NSEvent) { if bounds.contains(convert(e.locationInWindow, from: nil)) { act() } }
    override func keyDown(with e: NSEvent) { if e.charactersIgnoringModifiers == " " { act() } else { super.keyDown(with: e) } }
    override func accessibilityPerformPress() -> Bool { act(); return true }
    override func drawFocusRingMask() { NSBezierPath(roundedRect: bounds, xRadius: 10, yRadius: 10).fill() }
    override var focusRingMaskBounds: NSRect { bounds }

    override func draw(_: NSRect) {
        if over { p.accent.withAlphaComponent(0.1).setFill(); NSBezierPath(roundedRect: bounds, xRadius: 10, yRadius: 10).fill() }
        laptop(CGRect(x: 12, y: 12, width: 38, height: 28))
        let text = { (s: String, font: NSFont, color: NSColor) in NSAttributedString(string: s, attributes: [.font: font, .foregroundColor: color]) }
        text(name, .systemFont(ofSize: 13, weight: .semibold), p.ink).draw(at: CGPoint(x: 61, y: 9))
        text(note, .systemFont(ofSize: 12), p.ink2).draw(at: CGPoint(x: 61, y: 27))
        let right = text(value, .monospacedDigitSystemFont(ofSize: 15, weight: .semibold), p.ink)
        right.draw(at: CGPoint(x: bounds.width - 12 - right.size().width, y: 17))
    }

    private func laptop(_ r: CGRect) {
        let s = r.width / 30, strength: CGFloat = used == nil ? 0.5 : 0.9
        let screen = CGRect(x: r.minX + 4.2 * s, y: r.minY + 1.7 * s, width: 21.6 * s, height: 15.6 * s)
        let frame = NSBezierPath(roundedRect: screen, xRadius: 2.6 * s, yRadius: 2.6 * s)
        p.card.setFill(); frame.fill()
        if let used {
            let inner = screen.insetBy(dx: 1.7 * s, dy: 1.7 * s), h = inner.height * min(1, max(0, used))
            p.accent.withAlphaComponent(0.8).setFill()
            NSBezierPath(roundedRect: CGRect(x: inner.minX, y: inner.maxY - h, width: inner.width, height: h), xRadius: s, yRadius: s).fill()
        } else { frame.setLineDash([2.4 * s, 2 * s], count: 2, phase: 0) }
        p.ink.withAlphaComponent(strength).setStroke()
        frame.lineWidth = 1.4 * s; frame.stroke()
        let base = NSBezierPath()
        (base.lineWidth, base.lineCapStyle) = (1.7 * s, .round)
        base.move(to: CGPoint(x: r.minX + 1.6 * s, y: r.minY + 19.9 * s)); base.line(to: CGPoint(x: r.minX + 28.4 * s, y: r.minY + 19.9 * s)); base.stroke()
    }
}

@main
enum Main {
    @MainActor static func main() {
        let app = NSApplication.shared
        app.setActivationPolicy(.accessory)
        if let at = CommandLine.arguments.firstIndex(of: "--snapshot"), CommandLine.arguments.count > at + 1 {
            Panel.isExample = true
            for dark in [false, true] {
                app.appearance = NSAppearance(named: dark ? .darkAqua : .aqua)
                snapshot("\(CommandLine.arguments[at + 1])/panel-\(dark ? "dark" : "light").png")
            }
            return
        }
        let menuBar = MenuBar()
        app.delegate = menuBar
        app.run()
    }

    /// Draws the panel into a file, to check its design without opening it.
    @MainActor private static func snapshot(_ file: String) {
        let view = Panel(scanning: false, scan: {}, close: {}).view
        let window = NSWindow(contentRect: CGRect(origin: .zero, size: view.fittingSize), styleMask: [.borderless], backing: .buffered, defer: false)
        window.contentView = view
        view.layoutSubtreeIfNeeded()
        // Twice the size, as on a Retina display.
        let size = view.bounds.size
        guard let image = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: Int(size.width) * 2, pixelsHigh: Int(size.height) * 2, bitsPerSample: 8, samplesPerPixel: 4,
                                           hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0) else { return }
        image.size = size
        view.cacheDisplay(in: view.bounds, to: image)
        try? image.representation(using: .png, properties: [:])?.write(to: URL(fileURLWithPath: file))
    }
}
