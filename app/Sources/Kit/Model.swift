import Foundation

public enum Verdict: String, Codable, Sendable { case ready, check, blocked }

/// A sentence from the engine. `key` is the English sentence with `{}` where the values go.
public struct Sentence: Codable, Hashable, Sendable {
    public var text: String
    public var key: String
    public var args: [String]

    public init(_ text: String) { (self.text, key, args) = (text, "{}", [text]) }

    public init(from decoder: Decoder) throws {
        // The log of the first version holds plain sentences.
        if let plain = try? decoder.singleValueContainer().decode(String.self) {
            (text, key, args) = (plain, "{}", [plain])
        } else {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            text = try c.decode(String.self, forKey: .text)
            key = try c.decode(String.self, forKey: .key)
            args = try c.decode([String].self, forKey: .args)
        }
    }

    public var shown: String { t(key, args) }
}

public struct Size: Codable, Hashable, Sendable {
    /// Freed for certain.
    public var min: Int64?
    /// Freed at most.
    public var max: Int64
    public var sure: Int64 { min ?? 0 }
}

public struct Activity: Codable, Hashable, Sendable { public var at: String, source: String }

public struct HistoryEntry: Codable, Hashable, Sendable {
    public var source: String, title: String, at: String?, ref: String
    public var live: Bool?, open: Bool?
}

public struct Facts: Codable, Hashable, Sendable { public var sizeAsOf: String? }

public struct Item: Codable, Hashable, Identifiable, Sendable {
    public var id: String, kind: String, group: String, name: String, path: String?
    public var size: Size
    public var what: Sentence
    public var lastActivity: Activity?
    public var verdict: Verdict
    public var reasons: [Sentence]
    public var recovery: Sentence
    public var loses: [String]
    public var history: [HistoryEntry]
    public var facts: Facts

    /// Xcode adds 28 letters to each folder name that say nothing to a person.
    public var title: String {
        guard let path, path.contains("/DerivedData/"), let dash = name.lastIndex(of: "-"), name.distance(from: dash, to: name.endIndex) == 29 else { return name }
        return String(name[..<dash])
    }

    /// What would be gone, without git's signs.
    public var losses: [String] {
        loses.map { line in
            if line.hasPrefix("ignored: ") { return t("{} (ignored by git)", [String(line.dropFirst(9))]) }
            let parts = line.split(separator: " ", maxSplits: 1).map(String.init)
            guard kind == "worktree", parts.count == 2 else { return t(line) }
            return parts[0] == "??" ? t("{} (new)", [parts[1]]) : parts[0].contains("D") ? t("{} (deleted)", [parts[1]]) : t("{} (changed)", [parts[1]])
        }
    }

    /// Unsaved work goes with it, so it is backed up and decided about alone.
    public var needsBackup: Bool { kind == "worktree" && !loses.isEmpty }
}

public struct Plan: Codable, Sendable {
    public var id: String, host: String, chip: String?, createdAt: String
    public var free: Int64, total: Int64
    public var items: [Item]
    public var warnings: [String]
}

public struct Outcome: Codable, Identifiable, Sendable {
    public var id: String, name: String, status: String
    public var detail: Sentence, reasons: [Sentence], backup: String?
}

public struct Cleaned: Codable, Sendable {
    public var outcomes: [Outcome], before: Int64, after: Int64
    public init(outcomes: [Outcome], before: Int64, after: Int64) { (self.outcomes, self.before, self.after) = (outcomes, before, after) }
}

/// What an AI thinks an item was for. It is shown, and changes nothing else.
public struct Opinion: Codable, Hashable, Sendable {
    public enum Advice: String, Codable, Sendable { case delete, keep, look }
    public var what: String, advice: Advice, why: String

    public var title: String {
        switch advice {
        case .delete: t("Can probably go")
        case .keep: t("Better kept")
        case .look: t("Check first")
        }
    }
}

public struct Advised: Codable, Sendable { public var opinions: [String: Opinion], problem: Sentence? }

/// What setting up an AI has led to.
public struct AIAnswer: Codable, Sendable { public var models: [String], problem: Sentence? }

public struct LogEntry: Codable, Sendable {
    public var at: String, event: String, plan: String, item: Item
    public var freed: Int64?, backup: String?, error: String?
}

/// The little that the menu bar shows.
public struct Summary: Codable, Sendable {
    public struct Part: Codable, Sendable { public var count: Int, bytes: Int64 }
    public var host: String, chip: String?, at: String, free: Int64, total: Int64, ready: Part, check: Part

    public init(_ plan: Plan) {
        func part(_ v: Verdict) -> Part {
            let own = plan.items.filter { $0.verdict == v }
            return Part(count: own.count, bytes: own.reduce(0) { $0 + $1.size.sure })
        }
        (host, chip, at, free, total, ready, check) = (plan.host, plan.chip, plan.createdAt, plan.free, plan.total, part(.ready), part(.check))
    }
}

/// What to call each Mac: its chip, or its name in the settings when two would look the same.
public func names(_ macs: [(host: String?, chip: String?)]) -> [String] {
    let chips = macs.map { $0.chip ?? ($0.host == nil ? Machine.name : "") }
    return zip(macs, chips).map { mac, chip in chip.isEmpty || mac.host != nil && chips.filter { $0 == chip }.count > 1 ? mac.host ?? Machine.name : chip }
}

/// Items that share one decision.
public struct ItemGroup: Identifiable, Sendable {
    public var id: String
    public var items: [Item]
    public init(id: String, items: [Item]) { (self.id, self.items) = (id, items) }
    public var bytes: Int64 { items.reduce(0) { $0 + $1.size.sure } }

    public static let order = ["worktree", "orphan-build", "leftover", "download", "build", "simulator", "emulator", "runtime", "model"]

    public static func of(_ items: [Item]) -> [ItemGroup] {
        let groups = Dictionary(grouping: items, by: \.group).map { ItemGroup(id: $0, items: $1) }
        return groups.sorted { $0.bytes != $1.bytes ? $0.bytes > $1.bytes : $0.id < $1.id }
    }

    /// Deleting these costs time or settings later, so a person ticks them.
    public static func startsChecked(_ id: String) -> Bool { ["worktree", "orphan-build", "leftover", "download"].contains(id) }

    public var title: String {
        switch id {
        case "worktree": items.allSatisfy { $0.verdict == .ready } ? t("Finished worktrees") : t("Worktrees")
        case "orphan-build": t("Build output without a project")
        case "leftover": t("Leftover app copies")
        case "download": t("Downloads")
        case "build": t("Build output")
        case "simulator": t("iOS simulators")
        case "emulator": t("Android emulators")
        case "runtime": t("Simulator runtimes")
        case "model": t("AI models")
        default: id
        }
    }

    /// What deleting means, in a few words.
    public var note: String {
        switch id {
        case "worktree": t("Merged. The branches stay")
        case "orphan-build": t("The project folder is gone")
        case "leftover": t("The apps make new ones")
        case "download": t("Downloaded again when needed")
        case "build": t("The next build is slow once")
        case "simulator", "emulator": t("Their apps and logins go too")
        case "runtime": t("Downloaded again in Xcode")
        case "model": t("May be hard to download again")
        default: ""
        }
    }

    public var symbol: String {
        switch id {
        case "worktree": "arrow.triangle.branch"
        case "orphan-build", "build": "hammer.fill"
        case "leftover": "square.on.square"
        case "download": "arrow.down.circle"
        case "simulator", "emulator": "iphone"
        case "runtime": "opticaldisc"
        default: "shippingbox"
        }
    }

    /// Which of the theme's five kind colors it wears.
    public var color: Int {
        switch id {
        case "worktree": 0
        case "orphan-build", "build": 1
        case "download", "leftover": 2
        case "simulator", "emulator", "runtime": 3
        default: 4
        }
    }
}

/// Gigabytes as macOS counts them, so the numbers match System Settings.
public func gigabytes(_ bytes: Int64) -> String {
    let g = Double(bytes) / 1e9
    return g >= 99.95 ? String(format: "%.0f", g) : String(format: "%.1f", g)
}

public func size(_ bytes: Int64) -> String {
    bytes >= 50_000_000 ? gigabytes(bytes) + "GB" : "\(max(0, bytes) / 1_000_000)MB"
}

private let times: ISO8601DateFormatter = {
    let f = ISO8601DateFormatter()
    f.formatOptions = [.withInternetDateTime, .withFractionalSeconds]
    return f
}()

public func date(_ iso: String) -> Date? { times.date(from: iso) ?? ISO8601DateFormatter().date(from: iso) }

public func ago(_ iso: String, now: Date = Date()) -> String {
    guard let then = date(iso) else { return "" }
    let seconds = now.timeIntervalSince(then)
    switch seconds {
    case ..<60: return t("just now")
    case ..<3600: return t("{} min ago", [String(Int(seconds / 60))])
    case ..<86400: return t("{} h ago", [String(Int(seconds / 3600))])
    case ..<172800: return t("yesterday")
    default: return t("{} days ago", [String(Int(seconds / 86400))])
    }
}
