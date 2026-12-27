// Draws the app's icon, the logo from core/src/logo.rs: a line, and the ring of the pen at its end. With
// "page" the same on a sheet of paper, for the files.
// swift icon.swift FOLDER.iconset [page]
import AppKit

// A test in core/src/logo.rs compares these with the logo in the app. y goes down.
let line =
    "M225.25 722.94 C285.40 564.74 321.66 409.82 385.93 409.82 C457.62 409.82 517.77 651.26 591.93 651.26 C664.44 651.26 712.23 499.64 752.61 374.39"
let lineWidth = 73.3
let ring = 88.2
let ringWidth = 17.3

func color(_ c: Int, _ alpha: CGFloat = 1) -> CGColor {
    let part = { (shift: Int) in CGFloat(c >> shift & 255) / 255 }
    return CGColor(srgbRed: part(16), green: part(8), blue: part(0), alpha: alpha)
}
let ink = 0x1f2a4a
let blue = 0x2676ff

let v = line.split(whereSeparator: { "MC ".contains($0) }).map { CGFloat(Double($0)!) }
let points = stride(from: 0, to: v.count, by: 2).map { CGPoint(x: v[$0], y: v[$0 + 1]) }

let onPage = CommandLine.arguments.last == "page"
let folder = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
for (size, scale) in [16, 32, 128, 256, 512].flatMap({ p in [(p, 1), (p, 2)] }) {
    let px = size * scale
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    let c = NSGraphicsContext(bitmapImageRep: rep)!.cgContext
    let unit = CGFloat(px) / 1024
    c.translateBy(x: 0, y: CGFloat(px))
    c.scaleBy(x: unit, y: -unit)
    // Shadows do not follow the scale, and up is up for them.
    let shadow = { (down: CGFloat, blur: CGFloat, alpha: CGFloat) in
        c.setShadow(
            offset: CGSize(width: 0, height: -down * unit), blur: blur * unit,
            color: color(ink, alpha))
    }
    if onPage {
        let (left, right, top, bottom, fold) = (162.0, 862.0, 62.0, 962.0, 210.0)
        c.move(to: CGPoint(x: left, y: bottom))
        for p in [(left, top), (right - fold, top), (right, top + fold), (right, bottom)] {
            c.addLine(to: CGPoint(x: p.0, y: p.1))
        }
        c.closePath()
        let sheet = c.path!
        shadow(10, 30, 0.35)
        c.setFillColor(color(0xffffff))
        c.fillPath()
        c.setShadow(offset: .zero, blur: 0, color: nil)
        // On white, its edge is seen, too.
        c.addPath(sheet)
        c.setLineWidth(6)
        c.setStrokeColor(color(ink, 0.2))
        c.strokePath()
        c.move(to: CGPoint(x: right - fold, y: top))
        c.addLine(to: CGPoint(x: right - fold, y: top + fold))
        c.addLine(to: CGPoint(x: right, y: top + fold))
        c.closePath()
        c.setFillColor(color(blue))
        c.fillPath()
        c.translateBy(x: 512, y: 590)
        c.scaleBy(x: 0.76, y: 0.76)
        c.translateBy(x: -512, y: -512)
    } else {
        c.addPath(
            CGPath(
                roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824),
                cornerWidth: 200, cornerHeight: 200, transform: nil))
        shadow(12, 28, 0.28)
        c.setFillColor(color(0xffffff))
        c.fillPath()
        c.setShadow(offset: .zero, blur: 0, color: nil)
    }
    c.setStrokeColor(color(ink))
    c.setLineCap(.round)
    c.setLineJoin(.round)
    // In the smallest ones, a thin ring would only be a gray haze.
    let least = px < 64 ? 1.2 / unit : 0
    c.setLineWidth(max(lineWidth, 1.6 * least))
    c.move(to: points[0])
    for i in stride(from: 1, to: points.count, by: 3) {
        c.addCurve(to: points[i + 2], control1: points[i], control2: points[i + 1])
    }
    c.strokePath()
    let end = points.last!
    c.setLineWidth(max(ringWidth, least))
    c.strokeEllipse(in: CGRect(x: end.x - ring, y: end.y - ring, width: 2 * ring, height: 2 * ring))
    let name = "icon_\(size)x\(size)\(scale == 2 ? "@2x" : "").png"
    try rep.representation(using: .png, properties: [:])!.write(to: folder.appending(path: name))
}
