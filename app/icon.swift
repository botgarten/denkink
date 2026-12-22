// Draws the app's icon: a stroke that is as wide as the ring around the pointer.
// swift icon.swift FOLDER.iconset
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
for (points, scale) in [16, 32, 128, 256, 512].flatMap({ p in [(p, 1), (p, 2)] }) {
    let px = points * scale
    let rep = NSBitmapImageRep(
        bitmapDataPlanes: nil, pixelsWide: px, pixelsHigh: px, bitsPerSample: 8,
        samplesPerPixel: 4, hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB,
        bytesPerRow: 0, bitsPerPixel: 0)!
    let c = NSGraphicsContext(bitmapImageRep: rep)!.cgContext
    c.scaleBy(x: CGFloat(px) / 1024, y: CGFloat(px) / 1024)
    let page = CGPath(
        roundedRect: CGRect(x: 100, y: 100, width: 824, height: 824),
        cornerWidth: 185, cornerHeight: 185, transform: nil)
    c.addPath(page)
    c.setFillColor(CGColor(red: 0.98, green: 0.98, blue: 0.97, alpha: 1))
    c.fillPath()
    let ink = CGColor(red: 0.12, green: 0.16, blue: 0.28, alpha: 1)
    c.setStrokeColor(ink)
    c.setLineCap(.round)
    c.setLineWidth(84)
    c.move(to: CGPoint(x: 260, y: 400))
    c.addCurve(
        to: CGPoint(x: 700, y: 640), control1: CGPoint(x: 420, y: 900),
        control2: CGPoint(x: 500, y: 120))
    c.strokePath()
    c.setLineWidth(20)
    c.strokeEllipse(in: CGRect(x: 610, y: 550, width: 180, height: 180))
    let name = "icon_\(points)x\(points)\(scale == 2 ? "@2x" : "").png"
    try rep.representation(using: .png, properties: [:])!.write(to: folder.appending(path: name))
}
