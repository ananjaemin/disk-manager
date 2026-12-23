import AppKit

public struct Theme: Codable, Sendable {
    public var name: String, tint: String
    /// Light, then dark.
    public var accent: [String], onAccent: [String]
    /// Worktree, build output, download, emulator, model.
    public var kinds: [String], kindsDark: [String]?
    public var art: String, wall: [[String]]

    private struct File: Codable { var themes: [String: Theme] }

    public static let order = ["sky", "sea", "lilac", "dusk", "citrus", "graphite"]
    public static let all: [String: Theme] = {
        guard let url = resource("themes.json"), let data = try? Data(contentsOf: url) else { return [:] }
        return (try? JSONDecoder().decode(File.self, from: data))?.themes ?? [:]
    }()
    static let plain = Theme(name: "", tint: "#2f63ad", accent: ["#0b63ce", "#62adff"], onAccent: ["#ffffff", "#03203f"],
                             kinds: ["#0b63ce", "#0a7890", "#5a54d0", "#b45c06", "#c13f63"], kindsDark: nil, art: "none", wall: [["#eaf3fd"], ["#0b1322"]])
    public static func named(_ id: String) -> Theme { all[id] ?? all["sky"] ?? plain }

    public func palette(dark: Bool) -> Palette { Palette(self, dark: dark) }
}

/// Every color of the interface, mixed from one theme.
public struct Palette {
    public let dark: Bool
    public let accent, accentEdge, onAccent, ink, ink2, ink3, pane, card, line, line2, box, warn, delete: NSColor
    public let kinds: [NSColor]
    public let wall: [NSColor]

    init(_ theme: Theme, dark: Bool) {
        let m = dark ? 1 : 0
        let h = NSColor(hex: theme.tint), white = NSColor.white
        self.dark = dark
        accent = NSColor(hex: theme.accent[m])
        accentEdge = accent.mix(dark ? white : .black, 0.12)
        onAccent = NSColor(hex: theme.onAccent[m])
        ink = dark ? NSColor(hex: "#f1f3f4") : NSColor(hex: "#0f1011").mix(h, 0.16)
        ink2 = dark ? NSColor(hex: "#b2b6ba").mix(h, 0.08) : NSColor(hex: "#50545a").mix(h, 0.16)
        ink3 = dark ? NSColor(hex: "#a0a4a8").mix(h, 0.08) : NSColor(hex: "#61656a").mix(h, 0.14)
        pane = dark ? NSColor(hex: "#17181a").mix(h, 0.06) : NSColor(hex: "#fdfdfd").mix(h, 0.015)
        card = dark ? NSColor(hex: "#222427").mix(h, 0.08) : white
        let edge = dark ? white : h.mix(.black, 0.55)
        line = edge.withAlphaComponent(dark ? 0.085 : 0.10)
        line2 = edge.withAlphaComponent(dark ? 0.20 : 0.22)
        box = dark ? NSColor(hex: "#8d9194").mix(h, 0.12) : NSColor(hex: "#74787a").mix(h, 0.18)
        warn = NSColor(hex: dark ? "#ffb45c" : "#9a4a00")
        delete = NSColor(hex: dark ? "#dc4037" : "#d0342c")
        kinds = dark ? (theme.kindsDark?.map(NSColor.init(hex:)) ?? theme.kinds.map { NSColor(hex: $0).mix(white, 0.03) }) : theme.kinds.map(NSColor.init(hex:))
        wall = theme.wall[m].map(NSColor.init(hex:))
    }

    /// A kind that stays: pale, but still that kind.
    public func pale(_ kind: Int) -> NSColor { card.mix(kinds[kind], dark ? 0.30 : 0.15) }
    public func onPale(_ kind: Int) -> NSColor { ink.mix(kinds[kind], dark ? 0.34 : 0.74) }
}

extension NSColor {
    public convenience init(hex: String) {
        let n = UInt32(hex.dropFirst(), radix: 16) ?? 0
        self.init(srgbRed: CGFloat(n >> 16 & 255) / 255, green: CGFloat(n >> 8 & 255) / 255, blue: CGFloat(n & 255) / 255, alpha: 1)
    }

    /// This color with `part` of the other one.
    public func mix(_ other: NSColor, _ part: CGFloat) -> NSColor {
        guard let a = usingColorSpace(.sRGB), let b = other.usingColorSpace(.sRGB) else { return self }
        func m(_ x: CGFloat, _ y: CGFloat) -> CGFloat { x + (y - x) * part }
        return NSColor(srgbRed: m(a.redComponent, b.redComponent), green: m(a.greenComponent, b.greenComponent), blue: m(a.blueComponent, b.blueComponent), alpha: 1)
    }
}
