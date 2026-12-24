import Foundation

public struct EngineError: Error, LocalizedError {
    public var message: String
    public var errorDescription: String? { message }
}

/// Runs the engine and waits for its answer. Nothing of it stays in memory afterwards.
public final class Engine: @unchecked Sendable {
    private let lock = NSLock()
    private var running: Process?

    public init() {}

    static var program: URL? {
        if let given = ProcessInfo.processInfo.environment["DISK_MANAGER_ENGINE"] { return URL(fileURLWithPath: given) }
        let own = Bundle.main.bundleURL
        let outer = own.deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()
        return [own, outer].map { $0.appendingPathComponent("Contents/Helpers/disk-manager") }.first { FileManager.default.isExecutableFile(atPath: $0.path) }
    }

    /// `input` is small, and hidden from other programs, unlike `args`. `step` gets each progress line. An exit code of 1 with an answer means some items were left alone.
    public func run(_ args: [String], host: String? = nil, input: Data? = nil, step: (@Sendable (String) -> Void)? = nil) async throws -> Data {
        guard let program = Self.program else { throw EngineError(message: t("The engine is missing. Install the app again.")) }
        return try await withCheckedThrowingContinuation { done in
            DispatchQueue.global(qos: .utility).async {
                done.resume(with: Result { try self.wait(program, args + (host.map { ["--host", $0] } ?? []), input, step) })
            }
        }
    }

    private func wait(_ program: URL, _ args: [String], _ input: Data?, _ step: (@Sendable (String) -> Void)?) throws -> Data {
        let process = Process(), out = Pipe(), err = Pipe()
        process.executableURL = program
        process.arguments = args
        // Finder starts apps with a short PATH, without git's and gh's usual places.
        var env = ProcessInfo.processInfo.environment
        env["PATH"] = [NSHomeDirectory() + "/.local/bin", "/opt/homebrew/bin", "/usr/local/bin", env["PATH"] ?? "/usr/bin:/bin:/usr/sbin:/sbin"].joined(separator: ":")
        process.environment = env
        (process.standardOutput, process.standardError, process.standardInput) = (out, err, FileHandle.nullDevice)
        if let input {
            // Written before the start: it fits into the pipe, and an engine that ends early cannot break it.
            let pipe = Pipe()
            try pipe.fileHandleForWriting.write(contentsOf: input)
            try pipe.fileHandleForWriting.close()
            process.standardInput = pipe
        }
        var last = ""
        let lines = DispatchGroup()
        lines.enter()
        DispatchQueue.global(qos: .utility).async {
            var rest = Data()
            while case let piece = err.fileHandleForReading.availableData, !piece.isEmpty {
                rest += piece
                while let end = rest.firstIndex(of: 10) {
                    let line = String(decoding: rest[rest.startIndex..<end], as: UTF8.self)
                    rest = Data(rest[(end + 1)...])
                    if line.hasPrefix("... ") { step?(String(line.dropFirst(4))) } else if !line.isEmpty { last = line }
                }
            }
            if !rest.isEmpty { last = String(decoding: rest, as: UTF8.self) }
            lines.leave()
        }
        try process.run()
        lock.withLock { running = process }
        let data = out.fileHandleForReading.readDataToEndOfFile()
        lines.wait()
        process.waitUntilExit()
        lock.withLock { running = nil }
        if process.terminationStatus > 1 || data.isEmpty && process.terminationStatus != 0 {
            throw EngineError(message: last.replacingOccurrences(of: "disk-manager: ", with: "").trimmingCharacters(in: .whitespacesAndNewlines))
        }
        return data
    }

    /// Stops the engine, which stops whatever it is running.
    public func stop() { lock.withLock { running?.terminate() } }

    public func scan(host: String?, background: Bool = false, step: (@Sendable (String) -> Void)? = nil) async throws -> Plan {
        let data = try await run(["scan", "--json"] + (background ? ["--background"] : []), host: host, step: step)
        let plan = try JSONDecoder().decode(Plan.self, from: data)
        if let host { try? Files.keep(data, Summary(plan), host: host) }
        Settings.tell()
        return plan
    }

    /// Only for items that a person has just confirmed.
    public func clean(_ plan: String, _ ids: [String], discard: Bool, host: String?, step: (@Sendable (String) -> Void)? = nil) async throws -> Cleaned {
        let data = try await run(["clean", plan] + ids + ["--confirmed", "--json"] + (discard ? ["--discard"] : []), host: host, step: step)
        return try JSONDecoder().decode(Cleaned.self, from: data)
    }

    /// Always asked from this Mac, also about another one's items.
    public func advise(host: String?) async throws -> Advised {
        let data = try await run(["advise"] + (host.map { [Files.file($0).path] } ?? []) + ["--json", "--language", language])
        return try JSONDecoder().decode(Advised.self, from: data)
    }

    /// `models` lists what an AI offers, `connect` tries it out and saves it. An empty key keeps the saved one.
    public func ai(_ what: String, url: String, model: String = "", key: String) async throws -> AIAnswer {
        let input = try JSONEncoder().encode(["url": url, "model": model, "key": key])
        guard input.count < 16_000 else { throw EngineError(message: t("That is too long for a key.")) }
        return try JSONDecoder().decode(AIAnswer.self, from: try await run(["ai", what, "--json"], input: input))
    }

    public func disconnectAI() async throws -> AIAnswer {
        try JSONDecoder().decode(AIAnswer.self, from: try await run(["ai", "disconnect", "--json"]))
    }

    public func log(host: String?) async throws -> [LogEntry] {
        try JSONDecoder().decode([LogEntry].self, from: try await run(["log", "--json"], host: host)).reversed()
    }
}
