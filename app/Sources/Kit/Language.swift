import Foundation

private let wanted = ProcessInfo.processInfo.environment["DISK_MANAGER_LANGUAGE"] ?? Locale.preferredLanguages.first ?? "en"

/// For the AI, which can write more languages than the app has.
let language = Locale(identifier: "en").localizedString(forIdentifier: wanted) ?? "English"

/// English sentences are their own keys. `ko.json` holds the Korean for them, including the engine's.
private let korean: [String: String] = {
    guard wanted.hasPrefix("ko"), let url = resource("ko.json"), let data = try? Data(contentsOf: url) else { return [:] }
    return (try? JSONDecoder().decode([String: String].self, from: data)) ?? [:]
}()

public func t(_ key: String, _ args: [String] = []) -> String {
    fill(korean[key] ?? key, args)
}

/// Puts values where `{}` stands. A translation in another word order says `{1}` for the second value.
public func fill(_ template: String, _ args: [String]) -> String {
    var out = "", rest = Substring(template), next = 0
    while let open = rest.firstIndex(of: "{"), let close = rest[open...].firstIndex(of: "}") {
        let inside = rest[rest.index(after: open)..<close]
        guard let at = inside.isEmpty ? next : Int(inside) else { out += rest[...open]; rest = rest[rest.index(after: open)...]; continue }
        out += rest[..<open] + (args.indices.contains(at) ? args[at] : "")
        next += 1
        rest = rest[rest.index(after: close)...]
    }
    return out + rest
}

/// A file that ships with the app. While developing it is found in the repository.
public func resource(_ name: String) -> URL? {
    // The menu bar program lives inside the app, at Contents/Library/LoginItems.
    let own = Bundle.main.bundleURL
    let outer = own.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
    var places = [own, outer].map { $0.appendingPathComponent("Contents/Resources") }
    if let repo = ProcessInfo.processInfo.environment["DISK_MANAGER_REPO"] {
        places += ["app/Resources", "design", "app/Fixtures"].map { URL(fileURLWithPath: repo).appendingPathComponent($0) }
    }
    return places.map { $0.appendingPathComponent(name) }.first { FileManager.default.fileExists(atPath: $0.path) }
}
