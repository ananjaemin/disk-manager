@testable import DiskManager
@testable import Kit
import XCTest

let repo = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent().deletingLastPathComponent()

final class KitTests: XCTestCase {
    func testValuesFillASentenceInTheOrderTheLanguageWants() {
        XCTAssertEqual(fill("{} of {}", ["1", "2"]), "1 of 2")
        XCTAssertEqual(fill("{1}에서 {0}개", ["3", "Mac"]), "Mac에서 3개")
        XCTAssertEqual(fill("{} {}", ["{}"]), "{} ")
        XCTAssertEqual(fill("a {b} c", []), "a {b} c")
    }

    func testSizesReadLikeInSystemSettings() {
        XCTAssertEqual([size(994_662_584_320), size(17_900_000_000), size(4_000_000), size(-1)], ["995GB", "17.9GB", "4MB", "0MB"])
    }

    func testAMacIsCalledByItsChipUnlessTwoAreTheSame() {
        XCTAssertEqual(names([(nil, nil), ("work", "M1 Pro"), ("air", nil)]), [Machine.name, "M1 Pro", "air"])
        XCTAssertEqual(names([(nil, nil), ("a", "M2"), ("b", "M2")]), [Machine.name, "a", "b"])
    }

    func testMosaicAreasAreTrueToSize() {
        let weights = [15.1, 7.5, 3, 1.1]
        let tiles = mosaic(weights.map { ($0, $0) }, in: CGRect(x: 0, y: 0, width: 450, height: 170))
        XCTAssertEqual(tiles.count, 4)
        for (weight, frame) in tiles { XCTAssertEqual(frame.width * frame.height, 450 * 170 * weight / weights.reduce(0, +), accuracy: 1) }
    }

    /// A sentence without Korean would show up in English in the middle of a Korean page.
    func testEverySentenceHasKorean() throws {
        let korean = try JSONDecoder().decode([String: String].self, from: Data(contentsOf: repo.appendingPathComponent("app/Resources/ko.json")))
        var keys = Theme.order
        for (folder, pattern) in [("engine/src", #"say!\("((?:[^"\\]|\\.)*)""#), ("app/Sources", #"\bt\("((?:[^"\\]|\\.)*)""#)] {
            let find = try NSRegularExpression(pattern: pattern)
            for file in try FileManager.default.subpathsOfDirectory(atPath: repo.appendingPathComponent(folder).path) where file.hasSuffix(".rs") || file.hasSuffix(".swift") {
                let text = try String(contentsOf: repo.appendingPathComponent("\(folder)/\(file)"), encoding: .utf8)
                keys += find.matches(in: text, range: NSRange(text.startIndex..., in: text)).map { String(text[Range($0.range(at: 1), in: text)!]) }
            }
        }
        XCTAssertGreaterThan(keys.count, 150)
        func holes(_ s: String) -> Int { s.matches(of: #/\{\d?\}/#).count }
        for key in Set(keys).subtracting(["", "a {} b"]) where !key.hasPrefix("in use by {} and {}") {
            guard let translated = korean[key] else { XCTFail("no Korean for: \(key)"); continue }
            XCTAssertEqual(holes(key), holes(translated), key)
        }
    }

    func testAThemeFileHoldsEveryTheme() throws {
        struct File: Decodable { var themes: [String: Theme] }
        let themes = try JSONDecoder().decode(File.self, from: Data(contentsOf: repo.appendingPathComponent("design/themes.json"))).themes
        XCTAssertEqual(Set(themes.keys), Set(Theme.order))
        for theme in themes.values { XCTAssertTrue(theme.kinds.count == 5 && theme.wall.count == 2 && theme.accent.count == 2) }
    }

    func testTheFirstVersionsLogStillOpens() throws {
        let plain = try JSONDecoder().decode(Sentence.self, from: Data("\"Rebuilt {} once.\"".utf8))
        XCTAssertEqual(plain.shown, "Rebuilt {} once.")
    }
}

/// The window's logic with the real engine, on a repository made for the test.
@MainActor
final class DeviceTests: XCTestCase {
    private var home: URL!

    override func setUp() async throws {
        let engine = repo.appendingPathComponent("engine/target/release/disk-manager").path
        try XCTSkipUnless(FileManager.default.isExecutableFile(atPath: engine), "build the engine first")
        home = URL(fileURLWithPath: NSTemporaryDirectory()).resolvingSymlinksInPath().appendingPathComponent("disk-manager-app-\(UUID().uuidString)")
        try FileManager.default.createDirectory(at: home.appendingPathComponent("code/app"), withIntermediateDirectories: true)
        for (key, value) in ["HOME": home.path, "DISK_MANAGER_ENGINE": engine, "XDG_CONFIG_HOME": home.appendingPathComponent(".config").path, "DISK_MANAGER_STATE": home.appendingPathComponent("state").path] { setenv(key, value, 1) }
        try sh("""
        mkdir -p .config/disk-manager && echo '{"repoRoots": ["~/code"], "idleDays": {"worktree": 0}}' > .config/disk-manager/config.json
        export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@example.com GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@example.com
        git init -q --bare -b main origin.git && cd code/app && git init -q -b main
        echo a > a.txt && git add . && git commit -qm first && git remote add origin ../../origin.git
        git push -q -u origin main && git remote set-head origin main
        git worktree add -q -b done ../done && git worktree add -q -b draft ../draft
        echo unsaved > ../draft/a.txt
        """)
    }

    override func tearDown() async throws { if let home { try? FileManager.default.removeItem(at: home) } }

    private func sh(_ script: String) throws {
        let p = Process()
        (p.executableURL, p.arguments, p.currentDirectoryURL) = (URL(fileURLWithPath: "/bin/sh"), ["-ec", script], home)
        try p.run(); p.waitUntilExit()
        XCTAssertEqual(p.terminationStatus, 0)
    }

    private func settle(_ d: Device) async throws {
        try await Task.sleep(for: .milliseconds(100))
        for _ in 0..<600 where d.isBusy { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertNil(d.problem)
    }

    func testScanAskDeleteAndTheLog() async throws {
        let d = Device(host: nil)
        d.scan()
        try await settle(d)
        let done = try XCTUnwrap(d.plan?.items.first { $0.name == "app/done" }), draft = try XCTUnwrap(d.plan?.items.first { $0.name == "app/draft" })
        XCTAssertEqual([done.verdict, draft.verdict], [.ready, .check])
        XCTAssertEqual(draft.losses, ["a.txt (changed)"])
        XCTAssertTrue(d.chosen.contains(done.id) && !d.chosen.contains(draft.id))

        // Asking deletes nothing.
        d.ask([done])
        XCTAssertFalse(try XCTUnwrap(d.asking).discard)
        XCTAssertTrue(FileManager.default.fileExists(atPath: try XCTUnwrap(done.path)))
        d.delete(d.asking!)
        try await settle(d)
        XCTAssertEqual(d.done?.outcomes.map(\.status), ["deleted"])
        XCTAssertFalse(FileManager.default.fileExists(atPath: done.path!))
        XCTAssertNil(d.plan?.items.first { $0.id == done.id })

        // Work that is saved nowhere else goes only with a backup.
        d.ask([draft])
        XCTAssertTrue(try XCTUnwrap(d.asking).discard)
        try sh("echo later > code/draft/new.txt")
        d.delete(d.asking!)
        try await settle(d)
        XCTAssertEqual(d.done?.outcomes.map(\.status), ["skipped"])
        XCTAssertTrue(FileManager.default.fileExists(atPath: draft.path!))
        d.ask([try XCTUnwrap(d.plan?.items.first { $0.name == "app/draft" })])
        d.delete(d.asking!)
        try await settle(d)
        XCTAssertEqual(d.done?.outcomes.map(\.status), ["deleted"])
        let backup = try XCTUnwrap(d.done?.outcomes.first?.backup)
        XCTAssertTrue(FileManager.default.fileExists(atPath: backup + "/files.tar.gz"))

        let log = try await Engine().log(host: nil)
        XCTAssertEqual(log.map(\.item.name), ["app/draft", "app/done"])
    }

    func testAnAIThatDoesNotAnswerIsNotSaved() async throws {
        let before = try Data(contentsOf: home.appendingPathComponent(".config/disk-manager/config.json"))
        let entered = Connecting(now: nil)
        XCTAssertFalse(entered.isReady, "a key is missing")
        entered.key = "sk-test"
        XCTAssertTrue(entered.isReady)
        entered.service = .other
        XCTAssertEqual(entered.key, "", "a key is never carried over to another server")
        entered.address = "http://127.0.0.1:9/v1"
        await entered.lookAhead()
        XCTAssertNil(entered.problem, "nobody asked to call an address that may be half typed")
        await entered.look()
        XCTAssertTrue(try XCTUnwrap(entered.problem).contains("127.0.0.1:9"))
        XCTAssertNil(entered.models)
        entered.models = ["m"]
        entered.model = "m"
        await entered.connect()
        XCTAssertEqual(entered.step, .entering)
        XCTAssertNotNil(entered.problem)
        XCTAssertEqual(try Data(contentsOf: home.appendingPathComponent(".config/disk-manager/config.json")), before)
        entered.address = "http://127.0.0.1:10/v1"
        XCTAssertTrue(entered.models == nil && entered.problem == nil, "another address starts over")
    }

    func testAnUnknownMacIsAProblemNotAnEmptyList() async throws {
        let d = Device(host: "nowhere")
        d.scan()
        try await Task.sleep(for: .milliseconds(100))
        for _ in 0..<100 where d.isBusy { try await Task.sleep(for: .milliseconds(100)) }
        XCTAssertTrue(try XCTUnwrap(d.problem).contains("nowhere"))
        XCTAssertNil(d.plan)
    }
}
