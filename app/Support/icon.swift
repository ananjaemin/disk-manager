// Draws the app icon: the mosaic on a sky. `swift Support/icon.swift <file.icns>`
import AppKit

func color(_ hex: UInt32, _ a: CGFloat = 1) -> CGColor {
    CGColor(srgbRed: CGFloat(hex >> 16 & 255) / 255, green: CGFloat(hex >> 8 & 255) / 255, blue: CGFloat(hex & 255) / 255, alpha: a)
}

func draw(_ px: Int) -> Data {
    let c = CGContext(data: nil, width: px, height: px, bitsPerComponent: 8, bytesPerRow: 0, space: CGColorSpace(name: CGColorSpace.sRGB)!, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue)!
    let s = CGFloat(px) / 1024
    c.scaleBy(x: s, y: s)
    let body = CGPath(roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824), cornerWidth: 186, cornerHeight: 186, transform: nil)
    c.saveGState(); c.setShadow(offset: CGSize(width: 0, height: -10 * s), blur: 28 * s, color: color(0x0A2A5A, 0.35)); c.addPath(body); c.setFillColor(color(0xCFE3FA)); c.fillPath(); c.restoreGState()
    c.saveGState(); c.addPath(body); c.clip()
    let sky = CGGradient(colorsSpace: nil, colors: [color(0xF3F8FE), color(0xBFDAF8)] as CFArray, locations: nil)!
    c.drawLinearGradient(sky, start: CGPoint(x: 0, y: 924), end: CGPoint(x: 0, y: 100), options: [])
    for (r, top, bottom) in [(700.0, 0xA9CDF6, 0x74ABF0), (500, 0x7FB2F1, 0x4A8BE4)] as [(CGFloat, UInt32, UInt32)] {
        c.saveGState(); c.addEllipse(in: CGRect(x: 900 - r, y: 20 - r, width: 2 * r, height: 2 * r)); c.clip()
        c.drawLinearGradient(CGGradient(colorsSpace: nil, colors: [color(top), color(bottom)] as CFArray, locations: nil)!, start: CGPoint(x: 0, y: 20 + r), end: CGPoint(x: 0, y: 100), options: []); c.restoreGState()
    }
    let tiles: [(CGRect, UInt32, UInt32)] = [
        (CGRect(x: 232, y: 292, width: 324, height: 440), 0x3585EA, 0x0B57BA),
        (CGRect(x: 580, y: 484, width: 212, height: 248), 0x1D95AF, 0x086A80),
        (CGRect(x: 580, y: 292, width: 212, height: 168), 0x7A74E8, 0x4C46C0),
    ]
    for (r, top, bottom) in tiles {
        let tile = CGPath(roundedRect: r, cornerWidth: 52, cornerHeight: 52, transform: nil)
        c.saveGState(); c.setShadow(offset: CGSize(width: 0, height: -12 * s), blur: 26 * s, color: color(0x0A2A5A, 0.3)); c.addPath(tile); c.setFillColor(color(bottom)); c.fillPath(); c.restoreGState()
        c.saveGState(); c.addPath(tile); c.clip()
        c.drawLinearGradient(CGGradient(colorsSpace: nil, colors: [color(top), color(bottom)] as CFArray, locations: nil)!, start: CGPoint(x: 0, y: r.maxY), end: CGPoint(x: 0, y: r.minY), options: []); c.restoreGState()
    }
    c.restoreGState()
    return NSBitmapImageRep(cgImage: c.makeImage()!).representation(using: .png, properties: [:])!
}

let out = URL(fileURLWithPath: CommandLine.arguments[1])
let set = out.deletingPathExtension().appendingPathExtension("iconset")
try FileManager.default.createDirectory(at: set, withIntermediateDirectories: true)
for side in [16, 32, 128, 256, 512] {
    try draw(side).write(to: set.appendingPathComponent("icon_\(side)x\(side).png"))
    try draw(side * 2).write(to: set.appendingPathComponent("icon_\(side)x\(side)@2x.png"))
}
let tool = Process()
tool.executableURL = URL(fileURLWithPath: "/usr/bin/iconutil")
tool.arguments = ["-c", "icns", set.path, "-o", out.path]
try tool.run()
tool.waitUntilExit()
try FileManager.default.removeItem(at: set)
exit(tool.terminationStatus)
