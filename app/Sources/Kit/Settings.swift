import Foundation

/// Chosen in the window, followed by the menu bar.
public enum Settings {
    public static let store = UserDefaults(suiteName: "dev.disk-manager.shared")!
    /// Sent to the other program after a change or a scan.
    public static let changed = Notification.Name("dev.disk-manager.changed")
    public static let menuID = "dev.disk-manager.menu"

    public enum Look: String, CaseIterable, Sendable { case system, light, dark }
    public enum Number: String, CaseIterable, Sendable { case always, low, never }

    public static var theme: String {
        get { store.string(forKey: "theme") ?? "sky" }
        set { store.set(newValue, forKey: "theme"); tell() }
    }
    public static var look: Look {
        get { Look(rawValue: store.string(forKey: "look") ?? "") ?? .system }
        set { store.set(newValue.rawValue, forKey: "look"); tell() }
    }
    public static var number: Number {
        get { Number(rawValue: store.string(forKey: "number") ?? "") ?? .always }
        set { store.set(newValue.rawValue, forKey: "number"); tell() }
    }
    public static var daily: Bool {
        get { store.bool(forKey: "daily") }
        set { store.set(newValue, forKey: "daily"); tell() }
    }

    /// Off stops all questions to the AI. On does nothing until one is connected.
    public static var opinions: Bool {
        get { store.object(forKey: "opinions") as? Bool ?? true }
        set { store.set(newValue, forKey: "opinions") }
    }

    /// The version of the menu bar program that started last, so the window notices an old one.
    public static var menuVersion: String? {
        get { store.string(forKey: "menuVersion") }
        set { store.set(newValue, forKey: "menuVersion") }
    }

    /// Both programs carry the same one.
    public static var version: String {
        ["CFBundleShortVersionString", "CFBundleVersion"].compactMap { Bundle.main.infoDictionary?[$0] as? String }.joined(separator: " ")
    }

    public static func tell() {
        DistributedNotificationCenter.default().postNotificationName(changed, object: nil, userInfo: nil, deliverImmediately: true)
    }

    /// Below this the menu bar warns.
    public static let low: Int64 = 100_000_000_000
}

/// The same folder the engine uses.
public enum Files {
    static let env = ProcessInfo.processInfo.environment
    static let home = FileManager.default.homeDirectoryForCurrentUser
    public static let state = env["DISK_MANAGER_STATE"].map { URL(fileURLWithPath: $0) } ?? home.appendingPathComponent(".local/state/disk-manager")
    static let config = (env["XDG_CONFIG_HOME"].map { URL(fileURLWithPath: $0) } ?? home.appendingPathComponent(".config")).appendingPathComponent("disk-manager/config.json")

    private static func settings(_ name: String) -> [String: Any] {
        guard let data = try? Data(contentsOf: config), let all = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [:] }
        return all[name] as? [String: Any] ?? [:]
    }

    /// Other Macs from the engine's settings, by name.
    public static func hosts() -> [String] { settings("hosts").keys.sorted() }

    public struct AI: Equatable, Sendable {
        public var url: String, model: String, hasKey: Bool
        public init(url: String, model: String, hasKey: Bool) { (self.url, self.model, self.hasKey) = (url, model, hasKey) }
        /// Such as "api.openai.com".
        public var server: String { URLComponents(string: url)?.host ?? url }
    }

    /// The AI that gives opinions, if one is connected.
    public static func ai() -> AI? {
        let ai = settings("ai")
        guard let url = ai["url"] as? String, let model = ai["model"] as? String else { return nil }
        return AI(url: url, model: model, hasKey: ai["keychain"] as? Bool == true || ai["keyFile"] is String)
    }

    public static func summary(_ host: String?) -> Summary? {
        read(host.map { state.appendingPathComponent("hosts/\($0).summary.json") } ?? state.appendingPathComponent("summary.json"))
    }

    /// The last plan, to show at once and while a Mac cannot be reached.
    public static func plan(_ host: String?) -> Plan? {
        if let host { return read(state.appendingPathComponent("hosts/\(host).json")) }
        let folder = state.appendingPathComponent("plans")
        let last = (try? FileManager.default.contentsOfDirectory(atPath: folder.path))?.filter { $0.hasSuffix(".json") }.max()
        return last.flatMap { read(folder.appendingPathComponent($0)) }
    }

    static func file(_ host: String) -> URL { state.appendingPathComponent("hosts/\(host).json") }

    public static func keep(_ plan: Data, _ summary: Summary, host: String) throws {
        let folder = state.appendingPathComponent("hosts")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true, attributes: [.posixPermissions: 0o700])
        try plan.write(to: folder.appendingPathComponent("\(host).json"), options: .atomic)
        try JSONEncoder().encode(summary).write(to: folder.appendingPathComponent("\(host).summary.json"), options: .atomic)
    }

    static func read<T: Decodable>(_ url: URL) -> T? {
        (try? Data(contentsOf: url)).flatMap { try? JSONDecoder().decode(T.self, from: $0) }
    }
}

public enum Machine {
    /// Such as "M1 Max": shorter than the computer's name, and it says which Mac it is.
    public static let name: String = {
        var size = 0
        sysctlbyname("machdep.cpu.brand_string", nil, &size, nil, 0)
        var text = [CChar](repeating: 0, count: size)
        sysctlbyname("machdep.cpu.brand_string", &text, &size, nil, 0)
        let chip = String(cString: text)
        return chip.hasPrefix("Intel") ? "Intel Mac" : chip.replacingOccurrences(of: "Apple ", with: "")
    }()

    public static func space() -> (free: Int64, total: Int64) {
        var s = statfs()
        guard statfs(NSHomeDirectory(), &s) == 0 else { return (0, 0) }
        return (Int64(s.f_bavail) * Int64(s.f_bsize), Int64(s.f_blocks) * Int64(s.f_bsize))
    }
}
