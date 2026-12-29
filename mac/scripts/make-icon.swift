// Draws the app icon. Usage: swift make-icon.swift <output.iconset>
import AppKit

let folder = URL(fileURLWithPath: CommandLine.arguments[1])
try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)

func draw(_ pixels: Int) -> Data {
    let rep = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: pixels, pixelsHigh: pixels, bitsPerSample: 8, samplesPerPixel: 4,
                               hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
    NSGraphicsContext.saveGraphicsState()
    NSGraphicsContext.current = NSGraphicsContext(bitmapImageRep: rep)
    let scale = CGFloat(pixels) / 1024
    NSGraphicsContext.current!.cgContext.scaleBy(x: scale, y: scale)
    let tile = NSBezierPath(roundedRect: NSRect(x: 100, y: 100, width: 824, height: 824), xRadius: 186, yRadius: 186)
    NSGradient(colors: [NSColor(white: 0.23, alpha: 1), NSColor(white: 0.11, alpha: 1)])!.draw(in: tile, angle: -90)

    let ink = NSBezierPath()
    ink.lineWidth = 74
    ink.lineCapStyle = .round
    ink.lineJoinStyle = .round
    ink.move(to: NSPoint(x: 655, y: 672))
    ink.curve(to: NSPoint(x: 512, y: 512), controlPoint1: NSPoint(x: 560, y: 830), controlPoint2: NSPoint(x: 250, y: 640))
    ink.curve(to: NSPoint(x: 362, y: 352), controlPoint1: NSPoint(x: 780, y: 384), controlPoint2: NSPoint(x: 470, y: 190))
    NSColor(red: 0.45, green: 0.86, blue: 0.62, alpha: 1).setStroke()
    ink.stroke()
    NSColor.white.setFill()
    NSBezierPath(ovalIn: NSRect(x: 655 - 26, y: 672 - 26, width: 52, height: 52)).fill()
    NSGraphicsContext.restoreGraphicsState()
    return rep.representation(using: .png, properties: [:])!
}

for size in [16, 32, 128, 256, 512] {
    try draw(size).write(to: folder.appendingPathComponent("icon_\(size)x\(size).png"))
    try draw(size * 2).write(to: folder.appendingPathComponent("icon_\(size)x\(size)@2x.png"))
}
