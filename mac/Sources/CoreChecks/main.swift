import Foundation
import SquiggleCore

struct SeededRandom: RandomNumberGenerator {
    var state: UInt64
    mutating func next() -> UInt64 {
        state &+= 0x9E3779B97F4A7C15
        var z = state
        z = (z ^ (z >> 30)) &* 0xBF58476D1CE4E5B9
        z = (z ^ (z >> 27)) &* 0x94D049BB133111EB
        return z ^ (z >> 31)
    }
}

var random = SeededRandom(state: 7)
var failures = 0
func check(_ condition: Bool, _ message: String) {
    print(condition ? "  ok    \(message)" : "  FAIL  \(message)")
    if !condition { failures += 1 }
}
func uniform(_ range: ClosedRange<Double>) -> Double { Double.random(in: range, using: &random) }

/// Redraws a clean shape the way a hurried finger would: tilted, stretched, wobbly, with rounded corners.
func humanize(_ clean: Stroke, mess: Double = 1) -> Stroke {
    var points = clean.resampled(to: 70)
    for _ in 0..<Int(uniform(1...4) * mess) {
        points = points.indices.map { i in
            guard i > 0, i < points.count - 1 else { return points[i] }
            return Point((points[i-1].x + points[i].x + points[i+1].x) / 3, (points[i-1].y + points[i].y + points[i+1].y) / 3)
        }
    }
    let tilt = uniform(-14...14) * mess * .pi / 180, stretch = uniform(0.75...1.35), scale = uniform(0.5...1.4)
    let skew = uniform(-0.18...0.18) * mess
    let (p1, p2, a1, a2) = (uniform(0...6.28), uniform(0...6.28), uniform(0...1.6) * mess, uniform(0...1.6) * mess)
    return points.enumerated().map { i, p in
        let t = Double(i) / 70 * 2 * .pi
        let x = (p.x + p.y * skew) * stretch + a1 * sin(t * 1.5 + p1) + uniform(-0.25...0.25)
        let y = p.y + a2 * sin(t * 1.5 + p2) + uniform(-0.25...0.25)
        return Point((x * cos(tilt) - y * sin(tilt)) * scale + 50, (x * sin(tilt) + y * cos(tilt)) * scale + 20)
    }
}

/// Harsher redraw: also rounds corners by up to 4 mm either side, leaves small hooks at the ends, and
/// moves at an uneven speed with a slow start and finish, sampled the way TouchEngine samples it.
func hurry(_ clean: Stroke, mess: Double = 1) -> Stroke {
    let drawn = humanize(clean, mess: mess)
    var points = drawn.resampled(to: max(20, Int(drawn.pathLength * 2)))
    let rounding = Int(uniform(0...8) * mess)
    points = points.indices.map { i in
        let reach = min(rounding, i, points.count - 1 - i), window = points[(i - reach)...(i + reach)]
        return Point(window.reduce(0) { $0 + $1.x } / Double(window.count), window.reduce(0) { $0 + $1.y } / Double(window.count))
    }
    func hook(from end: Point) -> Point {
        let angle = uniform(0...6.28), length = uniform(0...3) * mess
        return Point(end.x + length * cos(angle), end.y + length * sin(angle))
    }
    if uniform(0...1) < 0.4 { points.insert(hook(from: points[0]), at: 0) }
    if uniform(0...1) < 0.4 { points.append(hook(from: points[points.count - 1])) }

    let path = points.resampled(to: 400), frames = Int(uniform(20...70)), easing = uniform(1...2.2)
    let (surge, phase) = (uniform(0...0.1), uniform(0...6.28))
    var sampled: Stroke = []
    for frame in 0..<frames {
        let time = Double(frame) / Double(frames - 1)
        let eased = time < 0.5 ? pow(2 * time, easing) / 2 : 1 - pow(2 - 2 * time, easing) / 2
        let along = min(max(eased + surge * sin(time * 9 + phase) * time * (1 - time), 0), 1)
        let p = path[Int(along * 399)], point = Point(p.x + uniform(-0.15...0.15), p.y + uniform(-0.15...0.15))
        if sampled.isEmpty || sampled[sampled.count - 1].distance(to: point) >= 0.5 { sampled.append(point) }
    }
    return sampled
}

/// Starts late or stops early, so one half is up to a third shorter than the other.
func lopsided(_ clean: Stroke) -> Stroke {
    let points = hurry(clean).resampled(to: 100), missing = Int(uniform(0...16))
    return uniform(0...1) < 0.5 ? Array(points.dropFirst(missing)) : Array(points.dropLast(missing))
}

let config = Configuration.starter(spotifyPath: "/Applications/Spotify.app")
let recognizer = config.makeRecognizer()
func name(_ match: Recognizer.Match?) -> String { config.gestures.first { $0.id == match?.id }?.name ?? "none" }

let shapes: [(String, Stroke)] = [("S", Shapes.s), (">", Shapes.right), ("<", Shapes.left), ("^", Shapes.up), ("v", Shapes.down)]
let redraws: [(String, (Stroke) -> Stroke)] = [("messy", { humanize($0) }), ("hurried", { hurry($0) }), ("lopsided", lopsided)]
for (style, redraw) in redraws {
    print("Starter shapes, 2,000 \(style) drawings each")
    for (label, shape) in shapes {
        for reversed in [false, true] {
            var counts: [String: Int] = [:]
            for _ in 0..<2000 {
                counts[name(recognizer.recognize(redraw(reversed ? shape.reversed() : shape))), default: 0] += 1
            }
            let right = Double(counts[label] ?? 0) / 20
            let wrong = counts.filter { $0.key != label && $0.key != "none" }.values.reduce(0, +)
            check(right >= 95 && wrong == 0, "\(label)\(reversed ? " reversed" : "         ") recognised \(right)%, mistaken for another \(wrong)")
        }
    }
}

print("Things that are not gestures")
func arc(_ from: Double, _ to: Double, rx: Double = 20, ry: Double = 20) -> Stroke {
    (0...40).map { let a = (from + (to - from) * Double($0) / 40) * .pi / 180; return Point(20 + rx * cos(a), 20 + ry * sin(a)) }
}
func line(_ from: Point, _ angle: Double, _ length: Double) -> Point {
    Point(from.x + length * cos(angle), from.y + length * sin(angle))
}
let decoys: [(String, () -> Stroke)] = [
    ("straight move", { let a = uniform(0...6.28); return humanize([Point(20, 20), Point(20 + 40 * cos(a), 20 + 40 * sin(a))]) }),
    ("gentle curve", { let a = uniform(0...360); return humanize(arc(a, a + uniform(30...80), rx: 40, ry: 40)) }),
    ("wandering pointer", {
        var p = Point(50, 40), heading = uniform(0...6.28), turn = 0.0
        return (0..<60).map { _ in
            turn = turn * 0.8 + uniform(-0.12...0.12); heading += turn
            p = Point(p.x + cos(heading), p.y + sin(heading)); return p
        }
    }),
    ("hurried straight move", { hurry([Point(20, 20), line(Point(20, 20), uniform(0...6.28), 40)]) }),
    ("hurried curve, either way", {
        let a = uniform(0...360), curve = arc(a, a + uniform(30...80), rx: 40, ry: 40)
        return hurry(uniform(0...1) < 0.5 ? curve : curve.reversed())
    }),
    ("overshoot and correct", {
        let a = uniform(0...6.28), end = line(Point(20, 20), a, 40)
        return hurry([Point(20, 20), end, line(end, a + .pi + uniform(-0.8...0.8), uniform(4...12))])
    }),
    ("two moves in one stroke", {
        let corner = line(Point(20, 20), uniform(0...6.28), 30)
        return hurry([Point(20, 20), corner, line(corner, uniform(0...6.28), uniform(10...40))])
    }),
    ("circle", { let a = uniform(0...360); return humanize(arc(a, a + 360)) }),
    ("L", { humanize([Point(8, 38), Point(8, 4), Point(30, 4)]) }),
    ("hurried L", { hurry([Point(8, 38), Point(8, 4), Point(30, 4)]) }),
    ("Z", { humanize([Point(5, 38), Point(33, 38), Point(5, 4), Point(33, 4)]) }),
    ("W", { humanize([Point(0, 35), Point(10, 5), Point(20, 30), Point(30, 5), Point(40, 35)]) }),
    ("round arch", { humanize(arc(180, 0)) }),
]
for (label, make) in decoys {
    let hits = (0..<2000).filter { _ in recognizer.recognize(make()) != nil }.count
    // An arch is close enough to "^" that matching it is fine, and two straight moves often do draw a real "v" or ">".
    if label == "round arch" || label == "two moves in one stroke" { print("  info  \(label) fires \(Double(hits) / 20)%") }
    else { check(hits <= 40, "\(label) fires \(Double(hits) / 20)%") }
}
check(recognizer.recognize(Shapes.s.map { Point($0.x / 5, $0.y / 5) }) == nil, "tiny scribble ignored")

print("Recorded gestures")
do {
    let swipeLeft = Gesture(name: "left", examples: [[Point(60, 40), Point(20, 40)]], action: .playPause)
    let swipeRight = Gesture(name: "right", examples: [[Point(20, 40), Point(60, 40)]], action: .mute)
    let custom = Configuration(gestures: [swipeLeft, swipeRight]).makeRecognizer()
    check(custom.recognize([Point(70, 42), Point(25, 40)])?.id == swipeLeft.id, "left swipe is not a right swipe")
    check(custom.recognize([Point(25, 40), Point(70, 42)])?.id == swipeRight.id, "right swipe is not a left swipe")
    var kept = true
    for (_, shape) in shapes {
        let recorded = Gesture(name: "x", examples: [humanize(shape, mess: 0.5)], action: .mute)
        let one = Configuration(gestures: [recorded]).makeRecognizer()
        kept = kept && (0..<500).filter { _ in one.recognize(humanize(shape, mess: 0.6)) != nil }.count >= 450
    }
    check(kept, "one recorded example is enough to match redraws 90% of the time")
    let left = [Point(60, 40), Point(20, 40)], down = [Point(40, 60), Point(40, 20)]
    let swipes = [left, left.reversed(), down, down.reversed()]
    for (i, swipe) in swipes.enumerated() {
        var right = 0, wrong = 0
        for _ in 0..<50 {
            let recorded = swipes.map { Gesture(name: "swipe", examples: [hurry($0, mess: 0.5)], action: .mute) }
            let four = Configuration(gestures: recorded).makeRecognizer()
            for _ in 0..<20 {
                guard let match = four.recognize(hurry(swipe, mess: 0.6)) else { continue }
                if match.id == recorded[i].id { right += 1 } else { wrong += 1 }
            }
        }
        check(right >= 900 && wrong == 0, "\(["left", "right", "down", "up"][i]) swipe, one example each: recognised \(Double(right) / 10)%, wrong way \(wrong)")
    }
    let data = try JSONEncoder().encode(config)
    check(try JSONDecoder().decode(Configuration.self, from: data) == config, "settings survive saving and loading")
}

print("Touch handling")
let pad = Point(119, 80)
func touch(_ x: Double, _ y: Double, id: Int = 1) -> [Touch] { [Touch(id: id, position: Point(x, y))] }
var anytime = EdgeSettings()
anytime.needsHotkey = false
func run(_ frames: [([Touch], HotkeyState)], typing: Bool = false, edge: EdgeSettings = anytime) -> [TouchEngine.Event] {
    var engine = TouchEngine(padSize: pad, edge: edge)
    return frames.flatMap { engine.process($0.0, hotkey: $0.1, isTyping: typing) }
}
func finished(_ events: [TouchEngine.Event]) -> [Stroke] {
    events.compactMap { if case .strokeFinished(let s) = $0 { return s } else { return nil } }
}
func slid(_ events: [TouchEngine.Event]) -> Double {
    events.reduce(0) { if case .edgeMoved(let d) = $1 { return $0 + d } else { return $0 } }
}
let caret = Shapes.up.resampled(to: 30).map { touch($0.x + 40, $0.y + 20) }
do {
    let drawn = finished(run(caret.map { ($0, .armed) } + [([], .armed)]))
    check(drawn.count == 1 && name(recognizer.recognize(drawn[0])) == "^", "⌘ + draw ^ then lift gives ^")
    let early = finished(run(caret.map { ($0, .armed) } + [(caret.last!, .up), ([], .up)]))
    check(early.count == 1 && name(recognizer.recognize(early[0])) == "^", "letting go of ⌘ first also works")
    check(run(caret.map { ($0, .up) } + [([], .up)]).isEmpty, "drawing without ⌘ does nothing")
    let twice = finished(run((caret.map { ($0, HotkeyState.armed) } + [([], .armed)]) + (caret.map { ($0, .armed) } + [([], .armed)])))
    check(twice.count == 2, "holding ⌘ and drawing twice fires twice")
    let clicked = run(caret.prefix(20).map { ($0, .armed) } + caret.suffix(10).map { ($0, .spent) } + [([], .spent)])
    check(finished(clicked).isEmpty && clicked.contains(.strokeCancelled), "⌘-click or ⌘C mid-drawing cancels it")
    let scrolled = run(caret.prefix(10).map { ($0, .armed) } + caret.suffix(20).map { ($0 + touch(80, 40, id: 2), .armed) } + [(caret.last!, .armed), ([], .armed)])
    check(finished(scrolled).isEmpty, "a second finger cancels the drawing")
}
do {
    func slide(_ x: Double, _ from: Double, _ to: Double, drift: Double = 0) -> [([Touch], HotkeyState)] {
        (0...40).map { (touch(x - drift * Double($0) / 40, from + (to - from) * Double($0) / 40), .up) } + [([], .up)]
    }
    let up = run(slide(116, 20, 60))
    check(up.first == .edgeTouched && up.contains(.edgeBegan) && up.last == .edgeEnded, "edge slide starts and ends")
    check(abs(slid(up) - 0.45) < 0.02, "sliding half the height up gives +\(String(format: "%.2f", slid(up)))")
    check(slid(run(slide(116, 60, 20))) < -0.4, "sliding down lowers it")
    check(slid(run(slide(100, 20, 60))) == 0, "vertical move away from the edge does nothing")
    check(slid(run((0...40).map { (touch(116 - Double($0), 40 + Double($0) * 0.3), .up) })) == 0, "moving inward from the edge moves the pointer only")
    check(slid(run((0...20).map { (touch(90 + Double($0) * 1.3, 40), .up) } + slide(116, 40, 70))) == 0, "pointer drifting into the edge does nothing")
    check(run(slide(116, 20, 60), typing: true).isEmpty, "edge ignored while typing")
    // Measured from real slides: they start 0 to 9 mm in, drift up to 3 mm sideways, and often have ⌘ held.
    for (state, label) in [(HotkeyState.up, "no key"), (.armed, "⌘ held"), (.spent, "⌘ held after a click")] {
        let works = [0.1, 2.9, 8.3, 9.0].allSatisfy { fromEdge in
            [-3.0, 0, 3].allSatisfy { drift in
                [(25.0, 59.0), (59, 25)].allSatisfy { from, to in
                    let events = run(slide(119 - fromEdge, from, to, drift: drift).map { ($0.0, state) })
                    return abs(slid(events)) > 0.3 && finished(events).isEmpty && events.last == .edgeEnded
                }
            }
        }
        check(works, "real-sized edge slides work with \(label)")
    }
    for (label, shape) in shapes {
        for stroke in [shape, shape.reversed()] {
            // Placed so the drawing starts 3 mm from the edge, running off the pad's side if it has to.
            let moved = stroke.resampled(to: 40).map { touch($0.x - stroke[0].x + 116, $0.y + 20) }
            let events = run(moved.map { ($0, .armed) } + [([], .armed)])
            check(slid(events) == 0 && finished(events).count == 1 && name(recognizer.recognize(finished(events)[0])) == label,
                  "⌘-drawing \(label)\(stroke == shape ? "" : " reversed") from inside the strip still works")
        }
    }
    check(run(slide(116, 40, 42)).last == .edgeEnded, "a short touch in the strip is let go")

    let withCommand = EdgeSettings()
    func slides(_ state: HotkeyState, fromEdge: Double = 2, _ from: Double = 25, _ to: Double = 59) -> Double {
        slid(run(slide(119 - fromEdge, from, to, drift: 2).map { ($0.0, state) }, edge: withCommand))
    }
    check([0.1, 2.9, 8.3, 11].allSatisfy { run(slide(119 - $0, 25, 59), edge: withCommand).isEmpty }, "set to need ⌘, the edge does nothing without it")
    check([0.1, 2.9, 8.3, 11].allSatisfy { slides(.armed, fromEdge: $0) > 0.3 && slides(.armed, fromEdge: $0, 59, 25) < -0.3 }, "set to need ⌘, it works both ways with it")
    var narrow = withCommand
    narrow.width = 2
    func narrowSlide(_ fromEdge: Double) -> Double { slid(run(slide(119 - fromEdge, 25, 59, drift: 2).map { ($0.0, .armed) }, edge: narrow)) }
    check(narrowSlide(0.1) > 0.3 && narrowSlide(1.8) > 0.3 && narrowSlide(2.9) == 0, "a 2 mm strip works right at the edge and nowhere else")
    let fingerFirst = (0..<10).map { _ in (touch(116, 25), HotkeyState.up) } + slide(116, 25, 59).map { ($0.0, .armed) }
    check(slid(run(fingerFirst, edge: withCommand)) > 0.3, "resting a finger there before pressing ⌘ works too")
    let letGo = slide(116, 25, 59).enumerated().map { ($1.0, $0 < 25 ? HotkeyState.armed : .up) }
    check(slid(run(letGo, edge: withCommand)) > 0.3, "letting go of ⌘ mid-slide keeps the slide going")
    for (label, shape) in shapes {
        let moved = shape.resampled(to: 40).map { (touch($0.x - shape[0].x + 116, $0.y + 20), HotkeyState.armed) }
        let events = run(moved + [([], .armed)], edge: withCommand)
        check(finished(events).last.flatMap(recognizer.recognize).map { name($0) } == label && slid(events) == 0, "\(label) from inside the strip is still a drawing")
    }
    check(slid(run(slide(116, 20, 60).map { ($0.0.isEmpty ? [] : $0.0 + touch(100, 40, id: 2), .up) })) == 0, "two-finger scroll at the edge does nothing")
}

print("Pauses, holding and circling")
/// Plays a stroke through the engine at 100 frames a second. Speed dips at corners, as a real finger's does,
/// and `pauses` maps a share of the way along (0...1) to seconds spent resting there.
func play(_ stroke: Stroke, seconds: Double, pauses: [(at: Double, for: Double)] = [], restAtEnd: Double = 0,
          dial: Bool = false, lift: Bool = true, engine: inout TouchEngine) -> [TouchEngine.Event] {
    engine.isDialEnabled = dial
    let frames = max(Int(seconds * 100), 4), points = stroke.resampled(to: frames)
    var time = 100.0, events: [TouchEngine.Event] = [], waiting = pauses
    func send(_ p: Point) {
        time += 0.01
        events += engine.process(touch(p.x + uniform(-0.1...0.1), p.y + uniform(-0.1...0.1)), hotkey: .armed, time: time)
    }
    for (i, p) in points.enumerated() {
        send(p)
        if let next = waiting.first, Double(i) / Double(frames) >= next.at {
            waiting.removeFirst()
            for _ in 0..<Int(next.for * 100) { send(p) }
        }
    }
    for _ in 0..<Int(restAtEnd * 100) { send(points[points.count - 1]) }
    if lift { events += engine.process([], hotkey: .armed, time: time + 0.01) }
    return events
}
func play(_ stroke: Stroke, seconds: Double, pauses: [(at: Double, for: Double)] = [], restAtEnd: Double = 0, dial: Bool = false) -> [TouchEngine.Event] {
    var engine = TouchEngine(padSize: Point(400, 400), edge: EdgeSettings())
    return play(stroke, seconds: seconds, pauses: pauses, restAtEnd: restAtEnd, dial: dial, engine: &engine)
}
func matched(_ events: [TouchEngine.Event]) -> String { name(finished(events).last.flatMap(recognizer.recognize)) }
func away(_ stroke: Stroke) -> Stroke { stroke.map { Point($0.x + 60, $0.y + 60) } }

for (label, shape) in shapes {
    let hits = (0..<1000).filter { _ in
        // A quick to unhurried drawing that lingers at one corner, as people do.
        matched(play(away(hurry(shape)), seconds: uniform(0.35...1.3), pauses: [(0.5, uniform(0...0.15))])) == label
    }.count
    check(hits >= 950, "\(label) drawn at a natural pace is recognised \(Double(hits) / 10)%")
}
do {
    func twoMoves() -> Stroke {
        let a = uniform(0...6.28), b = uniform(0...6.28), l = uniform(15...50), m = uniform(15...50)
        return hurry([Point(100, 100), Point(100 + l * cos(a), 100 + l * sin(a)),
                      Point(100 + l * cos(a) + m * cos(b), 100 + l * sin(a) + m * sin(b))], mess: 0.5)
    }
    var stopped = 0, flowing = 0
    for _ in 0..<2000 {
        let moves = twoMoves()
        // The corner sits where the first move ends, so find it by the sharpest turn.
        let p = moves.resampled(to: 60)
        let corner = (8..<52).max { i, j in
            func bend(_ k: Int) -> Double { abs(remainder(atan2(p[k+6].y - p[k].y, p[k+6].x - p[k].x) - atan2(p[k].y - p[k-6].y, p[k].x - p[k-6].x), 2 * .pi)) }
            return bend(i) < bend(j)
        }!
        if matched(play(moves, seconds: uniform(0.4...1), pauses: [(Double(corner) / 60, uniform(0.27...0.6))])) != "none" { stopped += 1 }
        if matched(play(moves, seconds: uniform(0.4...1))) != "none" { flowing += 1 }
    }
    check(stopped <= 40, "two pointer moves with a stop between them fire \(Double(stopped) / 20)%")
    print("  info  two pointer moves with no stop fire \(Double(flowing) / 20)%")

    let waited = play(away(Shapes.s), seconds: 0.8, pauses: [(0, 1.5)])
    check(matched(waited) == "S", "resting before drawing doesn't matter")
}
do {
    let held = play(away(Shapes.s), seconds: 0.8, restAtEnd: 0.6)
    let strokes = held.compactMap { if case .strokeHeld(let s) = $0 { return s } else { return nil } }
    check(strokes.count == 1 && name(recognizer.recognize(strokes[0])) == "S", "holding at the end of an S is noticed once")
    check(matched(held) == "S", "a hold nobody uses still counts when the finger lifts")
    check(!play(away(Shapes.s), seconds: 0.8).contains { if case .strokeHeld = $0 { return true } else { return false } }, "a normal S is not a hold")

    var engine = TouchEngine(padSize: Point(400, 400))
    _ = play(away(Shapes.s), seconds: 0.8, restAtEnd: 0.5, lift: false, engine: &engine)
    engine.beginHold()
    let drifting = (0..<50).flatMap { engine.process(touch(90 + Double($0) * 0.3, 70), hotkey: .up, time: 200 + Double($0) * 0.01) }
    check(drifting.isEmpty, "moving or letting go of ⌘ while peeking changes nothing")
    check(engine.process([], hotkey: .up, time: 201) == [.holdEnded], "lifting ends the peek")
}
do {
    func circles(_ turns: Double, radius: Double, clockwise: Bool = true, squash: Double = 1) -> Stroke {
        let start = uniform(0...6.28)
        return (0...Int(turns * 60)).map { let a = start + (clockwise ? -1 : 1) * Double($0) / 60 * 2 * .pi
            return Point(100 + radius * cos(a) + uniform(-0.3...0.3), 100 + radius * squash * sin(a) + uniform(-0.3...0.3)) }
    }
    func dialled(_ events: [TouchEngine.Event]) -> Double? {
        guard events.contains(.dialBegan) else { return nil }
        return events.reduce(0) { if case .dialTurned(let t) = $1 { return $0 + t } else { return $0 } }
    }
    var right = true, never = true
    for _ in 0..<200 {
        let radius = uniform(6...18), turns = uniform(2.5...5)
        for clockwise in [true, false] {
            let turned = dialled(play(circles(turns, radius: radius, clockwise: clockwise), seconds: turns * uniform(0.4...1), dial: true)) ?? 0
            right = right && abs(turned - (turns - 1.25) * (clockwise ? 1 : -1)) < 0.35
        }
        never = never && dialled(play(circles(uniform(0.9...1.12), radius: radius), seconds: 0.7, dial: true)) == nil
    }
    check(right, "circling either way dials the right amount")
    check(never, "a single circle doesn't start the dial")
    check(dialled(play(circles(3, radius: 12), seconds: 2)) == nil, "no dial where it's switched off")
    let shapesDial = shapes.filter { _, shape in (0..<200).contains { _ in dialled(play(away(hurry(shape)), seconds: 0.7, dial: true)) != nil } }
    check(shapesDial.isEmpty, "no starter shape starts the dial")
    let spun = play(circles(3, radius: 12), seconds: 2, dial: true)
    check(spun.last == .dialEnded && finished(spun).isEmpty, "a dial ends on lift and draws nothing")
}

print("Scribble")
do {
    func scribble(_ legs: Int, angle: Double, length: Double, drift: Double) -> Stroke {
        let corners = (0...legs).map { i -> Point in
            let along = (i % 2 == 0 ? 0 : length) * uniform(0.8...1.2), across = Double(i) * drift
            return Point(100 + along * cos(angle) - across * sin(angle), 100 + along * sin(angle) + across * cos(angle))
        }
        return hurry(corners, mess: 0.6)
    }
    let hits = (0..<2000).filter { _ in
        matched(play(scribble(Int.random(in: 6...10, using: &random), angle: uniform(0...6.28), length: uniform(18...40), drift: uniform(0...4)),
                     seconds: uniform(0.6...1.5), dial: true)) == "Scribble"
    }.count
    check(hits >= 1900, "scribbles in any direction are recognised \(Double(hits) / 20)%")
    let others: [(String, Stroke)] = shapes + [
        ("Z", [Point(5, 38), Point(33, 38), Point(5, 4), Point(33, 4)]),
        ("W", [Point(0, 35), Point(10, 5), Point(20, 30), Point(30, 5), Point(40, 35)]),
        ("M", [Point(0, 5), Point(8, 35), Point(20, 12), Point(32, 35), Point(40, 5)]),
        ("circles", (0...180).map { let a = Double($0) / 60 * 2 * .pi; return Point(20 + 15 * cos(a), 20 + 15 * sin(a)) }),
    ]
    let confused = others.filter { _, shape in (0..<2000).contains { _ in hurry(shape).isScribble } }.map(\.0)
    check(confused.isEmpty, "no other shape counts as a scribble \(confused)")
    check(!(0..<2000).contains { _ in decoys[2].1().isScribble }, "wandering pointer never counts as a scribble")
}

print("Learning a new shape")
do {
    let triangle: Stroke = [Point(5, 5), Point(20, 35), Point(35, 5), Point(5, 5)]
    let check1: Stroke = [Point(5, 20), Point(15, 5), Point(38, 38)]
    func offer(_ strokes: [Stroke], gap: Double = 2) -> [ShapeLearner.Progress] {
        var learner = ShapeLearner()
        return strokes.enumerated().map { learner.offer($1, closest: recognizer.ranking($1).first?.score ?? 0, time: Double($0) * gap) }
    }
    for (label, shape) in [("triangle", triangle), ("check mark", check1)] {
        let learned = (0..<500).filter { _ in
            if case .learned(let kept) = offer((0..<3).map { _ in humanize(shape, mess: 0.6) }).last { return kept.count == 3 } else { return false }
        }.count
        check(learned >= 425, "a \(label) drawn three times is learned \(Double(learned) / 5)%")
    }
    check(offer([triangle, triangle, triangle])[1] == .onceMore, "the second drawing asks for one more")
    check(offer([triangle, triangle, triangle], gap: 8).allSatisfy { $0 == .nothing }, "too far apart, nothing is learned")
    check(offer([triangle, check1, triangle]).allSatisfy { $0 == .nothing }, "different shapes, nothing is learned")
    check((0..<500).allSatisfy { _ in offer((0..<3).map { _ in humanize(Shapes.s) }).allSatisfy { $0 == .nothing } }, "a gesture that already exists isn't learned again")
    let wandering = (0..<2000).filter { _ in offer((0..<3).map { _ in decoys[2].1() }).contains { $0 != .nothing } }.count
    check(wandering <= 20, "three wandering pointer moves get a message \(Double(wandering) / 20)%")
}

print("Guessing while drawing")
do {
    // The starters, plus letters whose beginnings are easily confused with them.
    let letters: [(String, Stroke)] = [
        ("C", arc(50, 310, rx: 15, ry: 18)), ("N", [Point(5, 4), Point(5, 36), Point(28, 4), Point(28, 36)]),
        ("Y", [Point(4, 36), Point(18, 20), Point(32, 36), Point(12, 0)]), ("L", [Point(8, 38), Point(8, 4), Point(30, 4)]),
    ]
    let all = config.gestures + letters.map { Gesture(name: $0.0, examples: [humanize($0.1, mess: 0.4)], action: .mute) }
    let guesser = Guesser(all)
    func label(_ guess: Guesser.Guess?) -> String { all.first { $0.id == guess?.id }?.name ?? "none" }
    var first: [Int: Int] = [:], topTwo: [Int: Int] = [:], total = 0, worst: [String: Int] = [:], closest = 0.0
    for (name, shape) in shapes + letters {
        for _ in 0..<150 {
            let whole = hurry(shape)
            total += 1
            for percent in [35, 50, 75, 90] {
                let guesses = guesser.guesses(for: Array(whole.prefix(max(2, whole.count * percent / 100))))
                if label(guesses.first) == name { first[percent, default: 0] += 1 } else if percent == 90 { worst["\(name) taken for \(label(guesses.first))", default: 0] += 1 }
                if guesses.prefix(2).contains(where: { label($0) == name }) { topTwo[percent, default: 0] += 1 }
            }
            // How far off the dotted line's end is from where the drawing really ended.
            let half = Array(whole.prefix(whole.count * 3 / 4))
            if let guess = guesser.guesses(for: half).first, label(guess) == name, let end = guess.rest.last { closest += end.distance(to: whole.last!) / whole.extent }
        }
    }
    for percent in [35, 50, 75, 90] {
        print("  info  \(percent)% drawn: first guess right \(first[percent]! * 100 / total)%, in the first two \(topTwo[percent]! * 100 / total)%")
    }
    print("  info  missed at 90%: \(worst)")
    check(topTwo[50]! * 100 >= total * 85, "halfway through, the shape is one of the first two guesses")
    check(first[75]! * 100 >= total * 85, "three quarters through, the first guess is right")
    check(first[90]! * 100 >= total * 93, "near the end, the first guess is right")
    let off = closest / Double(first[75]!)
    check(off < 0.35, "the dotted line ends \(Int(off * 100))% of the shape's size from the real end")
    check(guesser.guesses(for: [Point(5, 5), Point(8, 5)]).isEmpty, "no guess from the first few millimetres")
    let started = Date(), drawn = hurry(Shapes.s)
    for _ in 0..<200 { _ = guesser.guesses(for: drawn) }
    let each = Date().timeIntervalSince(started) * 5
    check(each < 3, "a guess takes \(String(format: "%.2f", each)) ms")
}

print("Different apps and older files")
do {
    func does(_ gesture: String, in app: String?) -> Action? { config.gestures.first { $0.name == gesture }?.action(for: app).action }
    check(does("<", in: Browser.chrome.rawValue) == .keystroke(.back) && does(">", in: Browser.safari.rawValue) == .keystroke(.forward), "< and > move through pages in browsers")
    check(does(">", in: "com.spotify.client") == .nextTrack && does(">", in: nil) == .nextTrack, "> still skips songs elsewhere")
    check(does("Scribble", in: Browser.chrome.rawValue) == .keystroke(.closeTab) && does("Scribble", in: "com.apple.finder") == .nothing, "scribble closes tabs only in browsers")

    // The last version's format, with one changed and one recorded gesture.
    let old = """
    {"edge":{"enabled":true,"width":15,"sensitivity":1.146},"gestures":[
     {"id":"\(UUID())","name":"<","examples":[[{"x":1,"y":2},{"x":3,"y":4}]],"eitherDirection":true,"action":{"previousTrack":{}},"enabled":true},
     {"id":"\(UUID())","name":">","examples":[[{"x":1,"y":2},{"x":3,"y":4}]],"eitherDirection":true,"action":{"mute":{}},"enabled":true},
     {"id":"\(UUID())","name":"Mine","examples":[[{"x":1,"y":2},{"x":3,"y":4}]],"eitherDirection":false,"action":{"openApp":{"path":"/a.app"}},"enabled":false}]}
    """
    var loaded = try JSONDecoder().decode(Configuration.self, from: Data(old.utf8))
    check(loaded.gestures.count == 3 && loaded.edge.width == 15 && !loaded.gestures[2].enabled, "last version's file loads complete")
    check(loaded.hotkey == .command && Configuration.starter(spotifyPath: "").hotkey == .option, "older files keep ⌘, new ones use ⌥")
    loaded.edge.needsHotkey = false
    let again = try JSONDecoder().decode(Configuration.self, from: JSONEncoder().encode(loaded))
    check(again == loaded, "the key and edge settings survive saving and loading")
    let codes = Hotkey.allCases.flatMap(\.keyCodes)
    check(Set(codes).count == codes.count && Set(codes).isSubset(of: Hotkey.allModifiers), "every hotkey has keys of its own")
    loaded.upgrade()
    check(loaded.gestures[0].appActions.count == 2 && loaded.gestures[1].appActions.isEmpty && loaded.gestures[1].action == .mute, "upgrading leaves changed gestures alone")
    check(loaded.gestures.filter(\.isScribble).count == 1, "upgrading adds the scribble")
    loaded.gestures.removeAll(where: \.isScribble); loaded.upgrade()
    check(!loaded.gestures.contains(where: \.isScribble), "a deleted scribble stays deleted")
    if CommandLine.arguments.count > 1 {
        var mine = try JSONDecoder().decode(Configuration.self, from: Data(contentsOf: URL(fileURLWithPath: CommandLine.arguments[1])))
        let before = mine
        mine.upgrade()
        let kept = before.gestures.allSatisfy { was in mine.gestures.contains { $0.id == was.id && $0.examples == was.examples && $0.action == was.action } }
        check(kept && mine.edge == before.edge, "your saved file keeps all \(before.gestures.count) gestures: \(mine.gestures.map(\.name))")
    }
}

print(failures == 0 ? "\nAll checks passed" : "\n\(failures) failed")
exit(failures == 0 ? 0 : 1)
