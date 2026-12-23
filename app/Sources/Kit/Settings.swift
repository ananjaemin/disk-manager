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

    /// Other Macs from the engine's settings, by name.
    public static func hosts() -> [String] {
        guard let data = try? Data(contentsOf: config), let all = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return [] }
        return ((all["hosts"] as? [String: Any]) ?? [:]).keys.sorted()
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
        return String(cString: text).replacingOccurrences(of: "Apple ", with: "")
    }()

    public static func space() -> (free: Int64, total: Int64) {
        var s = statfs()
        guard statfs(NSHomeDirectory(), &s) == 0 else { return (0, 0) }
        return (Int64(s.f_bavail) * Int64(s.f_bsize), Int64(s.f_blocks) * Int64(s.f_bsize))
    }
}
