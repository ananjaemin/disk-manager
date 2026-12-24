import AppKit
import Kit
import Observation
import ServiceManagement

@MainActor @Observable
final class Model {
    enum Page: Hashable { case device(String), log, settings }

    var devices: [Device]
    var page: Page
    var theme: String { didSet { Settings.theme = theme } }
    var look = Settings.look { didSet { Settings.look = look } }

    init(devices: [Device]? = nil, theme: String = Settings.theme) {
        self.theme = theme
        let all = devices ?? ([Device(host: nil)] + Files.hosts().map { Device(host: $0) })
        self.devices = all
        page = .device(all[0].id)
    }

    var current: Device? {
        guard case let .device(id) = page else { return nil }
        return devices.first { $0.id == id }
    }

    /// Shows the last results at once, then asks every Mac.
    func start() {
        devices.forEach { $0.load() }
        devices.forEach { $0.scan() }
    }

    func name(_ device: Device) -> String {
        let all = names(devices.map { ($0.host, $0.plan?.chip) })
        return devices.firstIndex { $0 === device }.map { all[$0] } ?? device.name
    }

    func open(_ device: Device) {
        page = .device(device.id)
        if device.host != nil, !device.isBusy, device.checked == nil { device.scan() }
    }
}

/// One Mac: what was found there, what is ticked, and what is happening.
@MainActor @Observable
final class Device: Identifiable {
    enum Work: Equatable { case none, scanning, cleaning(String) }

    let host: String?
    let engine = Engine()
    nonisolated var id: String { host ?? "" }
    /// Before the Mac has said what it is.
    var name: String { plan?.chip.flatMap { $0.isEmpty ? nil : $0 } ?? host ?? Machine.name }

    private(set) var plan: Plan?
    private(set) var work = Work.none
    /// Why the last attempt failed.
    var problem: String?
    /// When this window last got an answer.
    private(set) var checked: Date?
    var chosen: Set<String> = []
    var opened: Set<String> = []
    /// The item whose details are shown.
    var detail: String?
    /// What the last delete did, until something else is chosen.
    var done: Cleaned?
    /// What the AI thinks, by item.
    var opinions: [String: Opinion] = [:]
    private(set) var isThinking = false
    private(set) var aiProblem: String?
    /// An engine of its own: closing the window or a new scan must not mix with it.
    @ObservationIgnored private let adviser = Engine()
    /// Goes up when the answers that are on their way are not wanted any more.
    @ObservationIgnored private var asked = 0
    /// Items waiting for a yes.
    var asking: Asking?

    struct Asking: Identifiable {
        let id = UUID()
        var items: [Item]
        var discard: Bool
    }

    init(host: String?, plan: Plan? = nil) {
        self.host = host
        if let plan { show(plan); checked = Date() }
    }

    var isBusy: Bool { work != .none }
    var isCleaning: Bool { if case .cleaning = work { true } else { false } }
    /// For pictures: everything comes from the plan, nothing from this Mac.
    var isExample = false
    var free: Int64? { host == nil && !isExample ? Machine.space().free : plan?.free }
    var total: Int64? { host == nil && !isExample ? Machine.space().total : plan?.total }

    func items(_ verdict: Verdict) -> [Item] { plan?.items.filter { $0.verdict == verdict } ?? [] }
    var ready: [ItemGroup] { ItemGroup.of(items(.ready).filter { $0.size.max >= 1_000_000 }) }
    var look: [ItemGroup] { ItemGroup.of(items(.check)) }
    var picked: [Item] { items(.ready).filter { chosen.contains($0.id) } }
    var shownItem: Item? { detail.flatMap { id in plan?.items.first { $0.id == id } } }

    func load() { if let plan = Files.plan(host) { show(plan) } }

    private func show(_ new: Plan) {
        let known = Set(plan?.items.filter { $0.verdict == .ready }.map(\.id) ?? [])
        let now = new.items.filter { $0.verdict == .ready }
        // Keep what a person ticked or cleared. Only items that are new get the usual start.
        let fresh = now.filter { !known.contains($0.id) && ItemGroup.startsChecked($0.group) }.map(\.id)
        chosen = chosen.intersection(now.map(\.id)).union(fresh)
        plan = new
        if shownItem == nil { detail = nil }
    }

    func scan() {
        guard !isBusy else { return }
        work = .scanning
        problem = nil
        Task {
            do {
                show(try await engine.scan(host: host))
                checked = Date()
                advise()
            } catch { problem = error.localizedDescription }
            work = .none
        }
    }

    /// Asks only about items that are new or changed: the engine remembers the rest.
    func advise() {
        guard Settings.opinions, Files.ai() != nil, plan != nil, !isThinking else { return }
        isThinking = true
        aiProblem = nil
        let now = asked
        Task {
            do {
                let advised = try await adviser.advise(host: host)
                if now == asked { (opinions, aiProblem) = (advised.opinions, advised.problem?.shown) }
            } catch { if now == asked { aiProblem = error.localizedDescription } }
            isThinking = false
            // Another AI was connected meanwhile, or this one switched off and on.
            if now != asked { advise() }
        }
    }

    /// Also stops asking: nothing more goes to an AI that was disconnected.
    func forgetOpinions() {
        asked += 1
        adviser.stop()
        (opinions, aiProblem) = ([:], nil)
    }

    func pick(_ items: [Item], _ on: Bool) {
        done = nil
        items.forEach { if on { chosen.insert($0.id) } else { chosen.remove($0.id) } }
    }

    func ask(_ items: [Item]) {
        guard !items.isEmpty, !isBusy else { return }
        asking = Asking(items: items, discard: items.contains(where: \.needsBackup))
    }

    /// Runs only from the button of the sheet that listed exactly these items.
    func delete(_ asked: Asking) {
        guard let plan, !isBusy else { return }
        asking = nil
        work = .cleaning("")
        problem = nil
        Task {
            do {
                let result = try await engine.clean(plan.id, asked.items.map(\.id), discard: asked.discard, host: host) { [weak self] name in
                    Task { @MainActor in if self?.isCleaning == true { self?.work = .cleaning(name) } }
                }
                done = result
                let gone = Set(result.outcomes.filter { $0.status == "deleted" }.map(\.id))
                self.plan?.items.removeAll { gone.contains($0.id) }
                chosen.subtract(gone)
                if let detail, gone.contains(detail) { self.detail = nil }
            } catch { problem = error.localizedDescription }
            work = .none
            scan()
        }
    }
}

/// The menu bar program inside this app.
@MainActor
enum Helper {
    private static var service: SMAppService { .loginItem(identifier: Settings.menuID) }
    static var atLogin: Bool {
        get { service.status == .enabled }
        set { try? newValue ? service.register() : service.unregister() }
    }

    /// Changes it, or with nil only looks, and says how it is now. macOS can also wait for the owner's yes in System Settings.
    static func openAtLogin(_ on: Bool?) -> String {
        do { if let on { try on ? service.register() : service.unregister() } } catch { if atLogin != on { return "failed, \(error.localizedDescription)" } }
        return switch service.status {
        case .enabled: "on"
        case .requiresApproval: "waiting for System Settings > General > Login Items"
        default: "off"
        }
    }

    private static var running: [NSRunningApplication] { NSRunningApplication.runningApplications(withBundleIdentifier: Settings.menuID) }

    /// Starts the menu bar program. Replacing the app in Finder leaves the old one running, and macOS ties
    /// the login item to the exact program, so after an update both are renewed.
    static func sync() {
        // Opened from the disk image, or moved aside by macOS because it was: not a place to stay.
        let path = Bundle.main.bundlePath
        guard !path.hasPrefix("/Volumes/"), !path.contains("/AppTranslocation/") else { return }
        Task {
            if Settings.menuVersion != Settings.version {
                let atLogin = atLogin
                if atLogin { try? await service.unregister() }
                running.forEach { $0.terminate() }
                for _ in 0..<30 where !running.isEmpty { try? await Task.sleep(for: .milliseconds(100)) }
                if atLogin {
                    try? service.register()
                    // macOS starts it with that.
                    for _ in 0..<20 where running.isEmpty { try? await Task.sleep(for: .milliseconds(100)) }
                }
            }
            if running.isEmpty { start() }
        }
    }

    static func start() {
        let app = Bundle.main.bundleURL.appendingPathComponent("Contents/Library/LoginItems/Disk Manager Menu.app")
        guard FileManager.default.fileExists(atPath: app.path) else { return }
        let how = NSWorkspace.OpenConfiguration()
        how.activates = false
        NSWorkspace.shared.openApplication(at: app, configuration: how)
    }
}
