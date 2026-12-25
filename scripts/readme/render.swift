import AppKit

// Compose the two independent, full-size captures without launching either app.
let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
  .appendingPathComponent("../../docs/readme").standardizedFileURL
let check = CommandLine.arguments.dropFirst() == ["--check"]
func fail(_ message: String) -> Never {
  FileHandle.standardError.write(Data((message + "\n").utf8))
  exit(1)
}
if CommandLine.arguments.count > 1 && !check {
  fail("Usage: swift scripts/readme/render.swift [--check]")
}
func color(_ hex: Int, _ alpha: Double = 1) -> NSColor {
  NSColor(
    srgbRed: Double(hex >> 16) / 255, green: Double(hex >> 8 & 255) / 255,
    blue: Double(hex & 255) / 255, alpha: alpha)
}
let canvasWidth = 1995
let canvasHeight = 1057
func rect(_ x: Double, _ y: Double, _ w: Double, _ h: Double) -> NSRect {
  NSRect(x: x, y: Double(canvasHeight) - y - h, width: w, height: h)
}
func rounded(_ r: NSRect, _ radius: Double) -> NSBezierPath {
  NSBezierPath(roundedRect: r, xRadius: radius, yRadius: radius)
}
func paint(_ p: NSBezierPath, _ c: NSColor) {
  c.setFill()
  p.fill()
}
func circle(_ x: Double, _ y: Double, _ radius: Double, _ c: NSColor) {
  paint(NSBezierPath(ovalIn: rect(x - radius, y - radius, 2 * radius, 2 * radius)), c)
}
func shadows(_ p: NSBezierPath, _ alpha: Double, _ blur: Double, _ offset: Double) {
  NSGraphicsContext.saveGraphicsState()
  let shadow = NSShadow()
  shadow.shadowColor = color(0x061322, alpha)
  shadow.shadowBlurRadius = blur
  shadow.shadowOffset = NSSize(width: 0, height: -offset)
  shadow.set()
  paint(p, color(0x11161c))
  NSGraphicsContext.restoreGraphicsState()
}
func screen(_ name: String, _ size: (Int, Int), _ r: NSRect, _ radius: Double) {
  let file = root.appendingPathComponent("sources/\(name).png")
  guard let img = NSImage(contentsOf: file), let rep = img.representations.first else {
    fail("Cannot read \(file.path)")
  }
  guard (rep.pixelsWide, rep.pixelsHigh) == size else {
    fail("\(name).png must be \(size.0) × \(size.1) px, got \(rep.pixelsWide) × \(rep.pixelsHigh)")
  }
  NSGraphicsContext.saveGraphicsState()
  rounded(r, radius).addClip()
  img.draw(in: r, from: .zero, operation: .copy, fraction: 1)
  NSGraphicsContext.restoreGraphicsState()
}
// All measurements use the top-left corner of the 1995 × 1057 canvas.
func render(_ key: String, dark: Bool) -> Data {
  let bmp = NSBitmapImageRep(
    bitmapDataPlanes: nil, pixelsWide: canvasWidth, pixelsHigh: canvasHeight, bitsPerSample: 8,
    samplesPerPixel: 4,
    hasAlpha: true, isPlanar: false, colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0)!
  let g = NSGraphicsContext(bitmapImageRep: bmp)!
  NSGraphicsContext.current = g
  g.imageInterpolation = .high
  NSGraphicsContext.saveGraphicsState()
  let paper = rect(0, 0, 1995, 1057)
  rounded(paper, 36).addClip()
  let sky =
    dark
    ? [color(0x14233e), color(0x233c63), color(0x496892)]
    : [color(0xabe8eb), color(0xbce7f9), color(0xffefbc)]
  NSGradient(colors: sky)!.draw(in: paper, angle: 12)
  let sun = NSPoint(x: 1808, y: 961)
  NSGradient(
    starting: color(dark ? 0x7bb6fd : 0xfff4d6, 0.23), ending: color(dark ? 0x7bb6fd : 0xfff4d6, 0))!
    .draw(
      fromCenter: sun, radius: 50, toCenter: sun, radius: 710, options: .drawsBeforeStartingLocation
    )
  circle(1808, 96, 81, color(0xffffff, dark ? 0.08 : 0.29))
  if dark {
    let moon = NSBezierPath(ovalIn: rect(1756, 44, 104, 104))
    let shadow = NSBezierPath(ovalIn: rect(1793, 20, 104, 104))
    let cut = moon.cgPath.subtracting(shadow.cgPath)
    g.cgContext.setFillColor(color(0xfff5cf).cgColor)
    g.cgContext.addPath(cut)
    g.cgContext.fillPath()
    for (x, y, r) in [
      (1727.0, 54.0, 3.1), (1934, 106, 2.7), (1880, 29, 2), (1763, 158, 1.5), (1682, 118, 1.7),
      (1392, 48, 2), (520, 61, 2), (848, 25, 1.7), (1591, 34, 1.8),
    ] { circle(x, y, r, color(0xe8f4ff, 0.86)) }
  } else {
    circle(1808, 96, 52, color(0xffce71))
  }
  func wave(_ a: Double, _ b: Double, _ c: Double, _ e: Double, _ value: Int) {
    let w = NSBezierPath()
    w.move(to: NSPoint(x: -10, y: 1057 - a))
    w.curve(
      to: NSPoint(x: 2005, y: 1057 - e), controlPoint1: NSPoint(x: 610, y: 1057 - b),
      controlPoint2: NSPoint(x: 1530, y: 1057 - c))
    w.line(to: NSPoint(x: 2005, y: -10))
    w.line(to: NSPoint(x: -10, y: -10))
    w.close()
    paint(w, color(value))
  }
  wave(380, 80, 1180, 360, dark ? 0x1d4c6a : 0x74cbd6)
  wave(505, 175, 1365, 453, dark ? 0x17617a : 0x50bfcc)
  wave(694, 386, 1300, 737, dark ? 0x197488 : 0x90e2db)
  wave(906, 750, 1235, 845, dark ? 0x1b526e : 0x59bfd4)
  wave(940, 746, 1275, 896, dark ? 0x1c3e5a : 0x85dcee)

  // Desktop window, then iPhone bezel and Dynamic Island.
  let desktop = rect(45, 79, 1538, 860)
  let frame = rounded(desktop, 24)
  shadows(frame, 0.20, 44, 16)
  shadows(frame, 0.11, 8, 2)
  screen("desktop/" + key, (2640, 1476), desktop, 24)
  color(0x000000, 0.13).setStroke()
  frame.lineWidth = 1
  frame.stroke()
  let shell = rect(1559, 171, 394, 821)
  let phone = rounded(shell, 67)
  shadows(phone, 0.29, 42, 20)
  shadows(phone, 0.16, 12, 5)
  paint(phone, color(0x8696a7))
  paint(rounded(shell.insetBy(dx: 2, dy: 2), 65), color(0x273446))
  paint(rounded(shell.insetBy(dx: 5, dy: 5), 62), color(0x080c13))
  let glass = rect(1574, 186, 364, 791)
  screen("ios/" + key, (1206, 2622), glass, 53)
  paint(rounded(rect(1702, 196, 108, 33), 16.5), color(0x090e14))
  NSGraphicsContext.restoreGraphicsState()
  g.flushGraphics()
  return bmp.representation(using: .png, properties: [:])!
}

for language in ["en", "zh-CN"] {
  for theme in ["light", "dark"] {
    let dark = theme == "dark"
    let output = root.appendingPathComponent("board-\(language)\(dark ? "-dark" : "").png")
    let png = render(language + "-" + theme, dark: dark)
    if (try? Data(contentsOf: output)) == png { continue }
    if check { fail("Out of date: \(output.lastPathComponent)") }
    try png.write(to: output, options: .atomic)
    print("Updated \(output.lastPathComponent)")
  }
}
