import Kit
import SwiftUI

/// The picture behind the window, drawn from a theme's colors. Shapes live in a 1000 x 760 field.
struct Art: View {
    var theme: Theme
    var dark: Bool

    var body: some View {
        Canvas(rendersAsynchronously: false) { g, size in
            let c = theme.wall[dark ? 1 : 0].map { NSColor(hex: $0).ui }
            guard c.count >= 5 else { g.fill(Path(CGRect(origin: .zero, size: size)), with: .color(c.first ?? .clear)); return }
            let scale = max(size.width / 1000, size.height / 760)
            g.translateBy(x: (size.width - 1000 * scale) / 2, y: (size.height - 760 * scale) / 2)
            g.scaleBy(x: scale, y: scale)
            paint(&g, c)
        }
        .accessibilityHidden(true)
    }

    private func paint(_ g: inout GraphicsContext, _ c: [Color]) {
        let all = Path(CGRect(x: 0, y: 0, width: 1000, height: 760))
        func fade(_ a: Color, _ b: Color, _ from: CGPoint = .zero, _ to: CGPoint = CGPoint(x: 0, y: 760)) -> GraphicsContext.Shading {
            .linearGradient(Gradient(colors: [a, b]), startPoint: from, endPoint: to)
        }
        func circle(_ x: CGFloat, _ y: CGFloat, _ r: CGFloat) -> Path { Path(ellipseIn: CGRect(x: x - r, y: y - r, width: 2 * r, height: 2 * r)) }
        /// A hill from one side to the other, down to the bottom.
        func hill(_ y0: CGFloat, _ a: (CGFloat, CGFloat, CGFloat, CGFloat, CGFloat, CGFloat), _ b: (CGFloat, CGFloat, CGFloat, CGFloat)) -> Path {
            Path {
                $0.move(to: CGPoint(x: 0, y: y0))
                $0.addCurve(to: CGPoint(x: a.4, y: a.5), control1: CGPoint(x: a.0, y: a.1), control2: CGPoint(x: a.2, y: a.3))
                $0.addCurve(to: CGPoint(x: 1000, y: b.2), control1: CGPoint(x: 2 * a.4 - a.2, y: 2 * a.5 - a.3), control2: CGPoint(x: b.0, y: b.1))
                $0.addLine(to: CGPoint(x: 1000, y: 760)); $0.addLine(to: CGPoint(x: 0, y: 760)); $0.closeSubpath()
            }
        }
        let across = CGPoint(x: 1000, y: 300)
        switch theme.art {
        case "waves":
            g.fill(all, with: fade(c[0], c[1]))
            g.fill(hill(250, (180, 150, 330, 330, 560, 270), (860, 130, 210, 0)), with: fade(c[2], c[1], CGPoint(x: 0, y: 200), across))
            g.fill(hill(430, (200, 330, 380, 520, 620, 440), (900, 330, 380, 0)), with: fade(c[3], c[2], CGPoint(x: 0, y: 400), CGPoint(x: 1000, y: 500)))
            g.fill(hill(620, (220, 530, 420, 690, 660, 620), (900, 540, 570, 0)), with: fade(c[4], c[3], CGPoint(x: 0, y: 600), CGPoint(x: 1000, y: 700)))
        case "glow":
            g.fill(all, with: .color(c[0]))
            for (color, x, y, r) in [(c[1], 130.0, 640.0, 420.0), (c[2], 900, 90, 410), (c[3], 860, 720, 400), (c[4], 330, 60, 320)] {
                g.fill(circle(x, y, r), with: .radialGradient(Gradient(colors: [color, color.opacity(0.7), color.opacity(0)]), center: CGPoint(x: x, y: y), startRadius: 0, endRadius: r))
            }
        case "dunes":
            g.fill(all, with: fade(c[0], c[1]))
            g.fill(circle(800, 250, 120), with: .color(c.last!))
            g.fill(hill(400, (260, 300, 420, 330, 640, 420), (900, 440, 380, 0)), with: fade(c[2], c[3], CGPoint(x: 0, y: 330)))
            g.fill(hill(560, (160, 560, 420, 440, 660, 540), (920, 640, 600, 0)), with: fade(c[3], c[4], CGPoint(x: 0, y: 480)))
        case "fruit":
            g.fill(all, with: .color(c[0]))
            for (color, x, y, r) in [(c[1], 60.0, 700.0, 330.0), (c[2], 950, 120, 250), (c[3], 880, 760, 210), (c[4], 330, 30, 120)] { g.fill(circle(x, y, r), with: .color(color)) }
        case "folds":
            g.fill(all, with: fade(c[0], c[1], .zero, CGPoint(x: 1000, y: 760)))
            for (i, y) in [330.0, 560, 790].enumerated() {
                let fold = Path { $0.move(to: CGPoint(x: 0, y: y)); $0.addLine(to: CGPoint(x: 1000, y: y - 290)); $0.addLine(to: CGPoint(x: 1000, y: 1100)); $0.addLine(to: CGPoint(x: 0, y: 1100)); $0.closeSubpath() }
                g.fill(fold, with: fade(c[i + 2], c[i + 1], CGPoint(x: 0, y: y), CGPoint(x: 1000, y: y + 100)))
            }
        default:
            g.fill(all, with: fade(c[0], c[1]))
            for (i, (x, y, r)) in [(880.0, 900.0, 820.0), (930, 930, 620), (980, 960, 420)].enumerated() {
                g.fill(circle(x, y, r), with: fade(c[i + 1], c[i + 2], CGPoint(x: 0, y: y - r), CGPoint(x: 0, y: 760)))
            }
        }
    }
}
