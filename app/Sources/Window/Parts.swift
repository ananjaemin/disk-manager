import Kit
import SwiftUI

extension EnvironmentValues { @Entry var palette = Theme.named("sky").palette(dark: false) }

extension Color {
    init(_ ns: NSColor, _: Void = ()) { self.init(nsColor: ns) }
}

extension NSColor { var ui: Color { Color(nsColor: self) } }

/// The colored square in front of every kind.
struct KindTile: View {
    @Environment(\.palette) private var p
    var group: ItemGroup
    var side: CGFloat = 30

    var body: some View {
        let color = p.kinds[group.color]
        Image(systemName: group.symbol)
            .font(.system(size: side * 0.47, weight: .medium))
            .foregroundStyle(.white)
            .frame(width: side, height: side)
            .background(LinearGradient(colors: [color.mix(.white, 0.16).ui, color.ui], startPoint: .top, endPoint: .bottom), in: .rect(cornerRadius: side * 0.3))
            .accessibilityHidden(true)
    }
}

/// A Mac whose screen fills up with what is used.
struct Laptop: View {
    @Environment(\.palette) private var p
    var used: Double?
    var width: CGFloat = 30

    var body: some View {
        Canvas { g, size in
            let s = size.width / 30
            let screen = CGRect(x: 4.2 * s, y: 1.7 * s, width: 21.6 * s, height: 15.6 * s)
            let frame = Path(roundedRect: screen, cornerRadius: 2.6 * s)
            g.fill(frame, with: .color(p.card.ui))
            if let used {
                let inner = screen.insetBy(dx: 1.7 * s, dy: 1.7 * s)
                let h = inner.height * min(1, max(0, used))
                g.fill(Path(roundedRect: CGRect(x: inner.minX, y: inner.maxY - h, width: inner.width, height: h), cornerRadius: 1 * s), with: .color(p.accent.ui.opacity(0.8)))
            }
            let dash: [CGFloat] = used == nil ? [2.4 * s, 2 * s] : []
            g.stroke(frame, with: .color(p.ink.ui.opacity(used == nil ? 0.5 : 0.9)), style: StrokeStyle(lineWidth: 1.4 * s, dash: dash))
            g.stroke(Path { $0.move(to: CGPoint(x: 1.6 * s, y: 19.9 * s)); $0.addLine(to: CGPoint(x: 28.4 * s, y: 19.9 * s)) },
                     with: .color(p.ink.ui.opacity(used == nil ? 0.5 : 0.9)), style: StrokeStyle(lineWidth: 1.7 * s, lineCap: .round))
        }
        .frame(width: width, height: width * 22 / 30)
        .accessibilityHidden(true)
    }
}

struct Pill: ButtonStyle {
    enum Role { case plain, main, delete }
    @Environment(\.palette) private var p
    @Environment(\.isEnabled) private var enabled
    var role = Role.plain
    var big = false

    func makeBody(configuration c: Configuration) -> some View {
        let fill: AnyShapeStyle = switch role {
        case .plain: AnyShapeStyle(p.card.ui)
        case .main: AnyShapeStyle(LinearGradient(colors: [p.accent.ui, p.accentEdge.ui], startPoint: .top, endPoint: .bottom))
        case .delete: AnyShapeStyle(p.delete.ui)
        }
        c.label
            .font(.system(size: big ? 14 : 13, weight: role == .plain ? .medium : .semibold))
            .foregroundStyle(role == .plain ? p.ink.ui : role == .main ? p.onAccent.ui : .white)
            .padding(.horizontal, big ? 22 : 15)
            .frame(minHeight: big ? 38 : 30)
            // An edge drawn as a larger shape behind: a stroked capsule gets stray lines at its ends.
            .background { Capsule().fill(fill).padding(role == .plain ? 1 : 0).background(role == .plain ? AnyShapeStyle(p.card.mix(p.ink, 0.22).ui) : fill, in: .capsule) }
            .brightness(c.isPressed ? -0.05 : 0)
            .opacity(enabled ? 1 : 0.4)
            .contentShape(.capsule)
    }
}

/// Rows on a card, with hairlines that start under the text.
struct Card<Content: View>: View {
    @Environment(\.palette) private var p
    @ViewBuilder var content: Content

    var body: some View {
        VStack(spacing: 0) { content }
            .background(p.card.ui)
            .clipShape(.rect(cornerRadius: 14))
            .overlay(RoundedRectangle(cornerRadius: 14).strokeBorder(p.line.ui))
    }
}

struct Hairline: View {
    @Environment(\.palette) private var p
    var inset: CGFloat = 55
    var body: some View { p.line.ui.frame(height: 1).padding(.leading, inset) }
}

struct Heading: View {
    @Environment(\.palette) private var p
    var title: String
    var value = ""

    var body: some View {
        HStack {
            SwiftUI.Text(title).font(.system(size: 13, weight: .semibold)).foregroundStyle(p.ink.ui)
            Spacer()
            SwiftUI.Text(value).font(.system(size: 13).monospacedDigit()).foregroundStyle(p.ink2.ui)
        }
        .padding(.horizontal, 2).padding(.top, 20).padding(.bottom, 8)
        .accessibilityAddTraits(.isHeader)
    }
}

/// Ticked, empty, or some of a group.
struct Tick: View {
    @Environment(\.palette) private var p
    var state: Bool?
    var label: String
    var toggle: () -> Void

    var body: some View {
        Button(action: toggle) {
            ZStack {
                RoundedRectangle(cornerRadius: 5).fill(state == false ? .clear : p.accent.ui)
                if state == false { RoundedRectangle(cornerRadius: 5).strokeBorder(p.box.ui, lineWidth: 1.3) }
                if state != false { Image(systemName: state == nil ? "minus" : "checkmark").font(.system(size: 9.5, weight: .bold)).foregroundStyle(p.onAccent.ui) }
            }
            .frame(width: 16, height: 16).padding(6).contentShape(.rect)
        }
        .buttonStyle(.plain).padding(-6)
        .accessibilityLabel(label)
        .accessibilityValue(state == nil ? t("some") : state == true ? t("on") : t("off"))
        .accessibilityAddTraits(.isToggle)
    }
}
