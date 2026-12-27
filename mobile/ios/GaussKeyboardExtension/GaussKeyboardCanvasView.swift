import UIKit

/// Delegate protocol connecting `GaussKeyboardCanvasView` multi-touch gestures to `KeyboardViewController`.
protocol GaussKeyboardCanvasDelegate: AnyObject {
    func canvasDidEmitKeyToken(_ token: String)
    func canvasDidEmitLiteral(_ text: String)
    func canvasDidSwipe(_ path: String)
    func canvasDidOpenMoaDrag(consonant: String, dirs: String)
    func canvasDidBackspace()
    func canvasDidDeletePreview(_ count: Int)
    func canvasDidDeleteWords(_ count: Int)
    func canvasDidMoveCursor(steps: Int, selecting: Bool)
    func canvasDidChangeShift(_ state: GaussKeyboardCanvasView.ShiftState)
    func canvasDidChangeSymbolLayer(_ layer: GaussKeyboardCanvasView.SymbolLayer)
    func canvasDidTapGlobe()
    func canvasDidLongPressGlobe()
    func canvasDidTapEnter()
    func canvasDidDismissKeyboard()
}

/// Native iOS/iPadOS CoreGraphics multi-touch keyboard canvas matching Apple HIG proportions:
/// - iPhone: 42pt row height, floating key-press magnifier popup
/// - iPadOS: 56pt row height, staggered rows, left+right Shift, ergonomic Split thumb islands
/// - Semantic dynamic Light/Dark `UIColor`s, 5pt corner radius, 1pt bottom shadow bevel
/// - 4-slot multi-touch rollover, swipe trail, short key flick-up, OpenMoa 8-way drag,
///   Spacebar cursor trackpad + 2nd-finger selection, Backspace left-drag word delete & repeat.
final class GaussKeyboardCanvasView: UIView {
    struct KeySpec {
        let token: String
        let label: String
        let sub: String
        let weight: CGFloat
        let role: String
    }

    enum ShiftState {
        case off
        case once
        case caps
    }

    enum SymbolLayer {
        case alpha
        case numSym
        case moreSym
    }

    enum Posture {
        case docked
        case split
    }

    private struct PlacedKey {
        let spec: KeySpec
        let rect: CGRect
    }

    private enum GestureMode {
        case tap
        case swipe
        case openMoa
        case spaceTrackpad
        case backspaceDrag
    }

    private final class ActiveStroke {
        let touch: UITouch
        let startKey: PlacedKey
        let startPoint: CGPoint
        var currentPoint: CGPoint
        var currentKey: PlacedKey
        var mode: GestureMode
        var swipeKeys: [String] = []
        var swipePoints: [CGPoint] = []
        var openMoaDirs: [String] = []
        var lastDirPoint: CGPoint
        var trackpadAccumX: CGFloat = 0
        var deletePreviewCount: Int = 0
        var committedEarly: Bool = false

        init(touch: UITouch, key: PlacedKey, point: CGPoint, mode: GestureMode) {
            self.touch = touch
            self.startKey = key
            self.startPoint = point
            self.currentPoint = point
            self.currentKey = key
            self.mode = mode
            self.lastDirPoint = point
        }
    }

    weak var delegate: GaussKeyboardCanvasDelegate?

    private var rawRows: [[KeySpec]] = []
    private var placedKeys: [PlacedKey] = []
    private var activeStrokes: [ObjectIdentifier: ActiveStroke] = [:]
    private var lastShiftTapTime: TimeInterval = 0
    private var backspaceRepeatTimer: Timer?

    private var currentLayoutId: String = "dubeolsik"
    private var shiftState: ShiftState = .off
    private var symbolLayer: SymbolLayer = .alpha
    private var posture: Posture = .docked
    private var isPad: Bool = UIDevice.current.userInterfaceIdiom == .pad
    private var showsGlobeKey: Bool = true
    private var hapticsEnabled: Bool = true
    private var flickSubLabelsEnabled: Bool = true
    private var swipeEnabled: Bool = true

    private let impactFeedback = UIImpactFeedbackGenerator(style: .light)

    override init(frame: CGRect) {
        super.init(frame: frame)
        isMultipleTouchEnabled = true
        isOpaque = false
        backgroundColor = .clear
        contentMode = .redraw
    }

    required init?(coder: NSCoder) {
        fatalError("init(coder:) has not been implemented")
    }

    func update(
        rows: [[KeySpec]],
        layoutId: String,
        shift: ShiftState,
        symbolLayer: SymbolLayer,
        posture: Posture,
        isPad: Bool,
        showsGlobeKey: Bool,
        haptics: Bool,
        flickSubLabels: Bool,
        swipe: Bool
    ) {
        self.rawRows = rows
        self.currentLayoutId = layoutId
        self.shiftState = shift
        self.symbolLayer = symbolLayer
        self.posture = posture
        self.isPad = isPad
        self.showsGlobeKey = showsGlobeKey
        self.hapticsEnabled = haptics
        self.flickSubLabelsEnabled = flickSubLabels
        self.swipeEnabled = swipe
        invalidateIntrinsicContentSize()
        setNeedsLayout()
        setNeedsDisplay()
    }

    override var intrinsicContentSize: CGSize {
        let rowH: CGFloat = isPad ? 56.0 : 42.0
        let vGap: CGFloat = isPad ? 8.0 : 10.0
        let totalRows = max(displayRows().count, 4)
        let height = CGFloat(totalRows) * rowH + CGFloat(totalRows + 1) * vGap + 4.0
        return CGSize(width: UIView.noIntrinsicMetric, height: height)
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        rebuildPlacedKeys()
    }

    // MARK: - Key Rows & Geometry

    private func displayRows() -> [[KeySpec]] {
        switch symbolLayer {
        case .numSym:
            return [
                ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                ["-", "/", ":", ";", "(", ")", "₩", "&", "@", "\""].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                [
                    KeySpec(token: "__more__", label: "#+=", sub: "", weight: 1.5, role: "mod"),
                    KeySpec(token: ".", label: ".", sub: "", weight: 1, role: "char"),
                    KeySpec(token: ",", label: ",", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "?", label: "?", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "!", label: "!", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "'", label: "'", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "__bs__", label: "⌫", sub: "", weight: 1.5, role: "action"),
                ],
                bottomRow(symLabel: "ABC"),
            ]
        case .moreSym:
            return [
                ["[", "]", "{", "}", "#", "%", "^", "*", "+", "="].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                ["_", "\\", "|", "~", "<", ">", "€", "£", "¥", "•"].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                [
                    KeySpec(token: "__num__", label: "123", sub: "", weight: 1.5, role: "mod"),
                    KeySpec(token: ".", label: ".", sub: "", weight: 1, role: "char"),
                    KeySpec(token: ",", label: ",", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "?", label: "?", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "!", label: "!", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "'", label: "'", sub: "", weight: 1, role: "char"),
                    KeySpec(token: "__bs__", label: "⌫", sub: "", weight: 1.5, role: "action"),
                ],
                bottomRow(symLabel: "ABC"),
            ]
        case .alpha:
            var out = rawRows
            if out.isEmpty {
                out = [
                    ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                    ["a", "s", "d", "f", "g", "h", "j", "k", "l"].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                    ["z", "x", "c", "v", "b", "n", "m"].map { KeySpec(token: $0, label: $0, sub: "", weight: 1, role: "char") },
                ]
            }
            if out.count >= 3 && out[0].count >= 8 {
                let shiftLabel: String = switch shiftState {
                case .caps: "⇪"
                case .once: "⇧"
                case .off: "⇧"
                }
                var row3 = [KeySpec(token: "__shift__", label: shiftLabel, sub: "", weight: 1.5, role: "mod")]
                row3.append(contentsOf: out[2])
                if isPad {
                    row3.append(KeySpec(token: "__shift__", label: shiftLabel, sub: "", weight: 1.25, role: "mod"))
                }
                row3.append(KeySpec(token: "__bs__", label: "⌫", sub: "", weight: 1.5, role: "action"))
                out[2] = row3
            } else if !out.isEmpty {
                var last = out[out.count - 1]
                last.append(KeySpec(token: "__bs__", label: "⌫", sub: "", weight: 1.2, role: "action"))
                out[out.count - 1] = last
            }
            out.append(bottomRow(symLabel: "?123"))
            return out
        }
    }

    private func bottomRow(symLabel: String) -> [KeySpec] {
        var row: [KeySpec] = [
            KeySpec(token: "__sym__", label: symLabel, sub: "", weight: 1.3, role: "mod"),
        ]
        if showsGlobeKey {
            row.append(KeySpec(token: "__globe__", label: "🌐", sub: "", weight: 1.1, role: "mod"))
        }
        row.append(KeySpec(token: ",", label: ",", sub: "", weight: 0.9, role: "char"))
        row.append(KeySpec(token: " ", label: "Gauss", sub: "", weight: 4.2, role: "space"))
        row.append(KeySpec(token: ".", label: ".", sub: "", weight: 0.9, role: "char"))
        row.append(KeySpec(token: "__enter__", label: "↵", sub: "", weight: 1.4, role: "enter"))
        if isPad {
            row.append(KeySpec(token: "__dismiss__", label: "⌄", sub: "", weight: 1.1, role: "mod"))
        }
        return row
    }

    private func rebuildPlacedKeys() {
        placedKeys.removeAll(keepingCapacity: true)
        let rows = displayRows()
        guard !rows.isEmpty, bounds.width > 0, bounds.height > 0 else { return }

        let hGap: CGFloat = isPad ? 6.0 : 5.0
        let vGap: CGFloat = isPad ? 8.0 : 10.0
        let outerMargin: CGFloat = isPad ? 8.0 : 3.0
        let maxContentW: CGFloat = isPad ? min(bounds.width - outerMargin * 2, 980.0) : (bounds.width - outerMargin * 2)
        let rowH: CGFloat = isPad ? 56.0 : 42.0
        let startX = (bounds.width - maxContentW) * 0.5
        var y: CGFloat = vGap * 0.5

        for (rowIdx, row) in rows.enumerated() {
            if isPad && posture == .split && row.count >= 4 {
                let splitIdx = row.count / 2
                let leftKeys = Array(row[..<splitIdx])
                let rightKeys = Array(row[splitIdx...])
                let islandW = min((bounds.width - outerMargin * 2) * 0.44, 390.0)
                placeRow(leftKeys, startX: outerMargin, width: islandW, y: y, rowH: rowH, hGap: hGap)
                placeRow(rightKeys, startX: bounds.width - outerMargin - islandW, width: islandW, y: y, rowH: rowH, hGap: hGap)
            } else {
                // Staggered QWERTY row 2 inset (0.5 key width on each side)
                let stagger: CGFloat = (symbolLayer == .alpha && rowIdx == 1 && row.count == 9 && rows[0].count == 10)
                    ? (maxContentW / 20.0)
                    : 0.0
                placeRow(row, startX: startX + stagger, width: maxContentW - stagger * 2.0, y: y, rowH: rowH, hGap: hGap)
            }
            y += rowH + vGap
        }
    }

    private func placeRow(_ row: [KeySpec], startX: CGFloat, width: CGFloat, y: CGFloat, rowH: CGFloat, hGap: CGFloat) {
        let totalWeight = row.reduce(CGFloat(0)) { $0 + $1.weight }
        guard totalWeight > 0 else { return }
        let usableW = max(width - hGap * CGFloat(max(row.count - 1, 0)), 1.0)
        var x = startX
        for spec in row {
            let w = usableW * (spec.weight / totalWeight)
            placedKeys.append(PlacedKey(spec: spec, rect: CGRect(x: x, y: y, width: w, height: rowH)))
            x += w + hGap
        }
    }

    // MARK: - CoreGraphics Drawing

    override func draw(_ rect: CGRect) {
        guard let ctx = UIGraphicsGetCurrentContext() else { return }
        let dark = traitCollection.userInterfaceStyle == .dark

        let keyBg = dark ? UIColor(white: 0.275, alpha: 1.0) : UIColor.white
        let modBg = dark ? UIColor(white: 0.175, alpha: 1.0) : UIColor(red: 0.678, green: 0.702, blue: 0.737, alpha: 1.0)
        let activeKeyBg = dark ? UIColor(white: 0.39, alpha: 1.0) : UIColor(red: 0.85, green: 0.88, blue: 0.93, alpha: 1.0)
        let accentBg = dark ? UIColor(red: 0.04, green: 0.52, blue: 1.0, alpha: 1.0) : UIColor(red: 0.0, green: 0.48, blue: 1.0, alpha: 1.0)
        let shadowColor = dark ? UIColor(white: 0.06, alpha: 0.85) : UIColor(white: 0.55, alpha: 0.8)
        let inkColor = dark ? UIColor(white: 0.98, alpha: 1.0) : UIColor(white: 0.07, alpha: 1.0)
        let subColor = dark ? UIColor(white: 0.65, alpha: 1.0) : UIColor(white: 0.42, alpha: 1.0)

        let pressedTokens = Set(activeStrokes.values.map { $0.currentKey.spec.token })
        let cornerRadius: CGFloat = 5.5

        for placed in placedKeys {
            let spec = placed.spec
            let pressed = pressedTokens.contains(spec.token)
            let isShiftLit = spec.token == "__shift__" && shiftState != .off
            let fill: UIColor = switch spec.role {
            case "enter": accentBg
            case "mod", "action": isShiftLit ? accentBg : (pressed ? activeKeyBg : modBg)
            default: pressed ? activeKeyBg : keyBg
            }

            // 1pt bottom bevel shadow
            let shadowRect = placed.rect.offsetBy(dx: 0, dy: 1.2)
            let shadowPath = UIBezierPath(roundedRect: shadowRect, cornerRadius: cornerRadius)
            shadowColor.setFill()
            shadowPath.fill()

            // Keycap body
            let keyPath = UIBezierPath(roundedRect: placed.rect, cornerRadius: cornerRadius)
            fill.setFill()
            keyPath.fill()

            // Top-right flick sub-label
            if flickSubLabelsEnabled && !spec.sub.isEmpty && spec.role == "char" {
                let subAttrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.systemFont(ofSize: isPad ? 11.0 : 9.5, weight: .medium),
                    .foregroundColor: subColor,
                ]
                let subSize = (spec.sub as NSString).size(withAttributes: subAttrs)
                let subPt = CGPoint(x: placed.rect.maxX - subSize.width - 4.0, y: placed.rect.minY + 2.5)
                (spec.sub as NSString).draw(at: subPt, withAttributes: subAttrs)
            }

            // Main key label
            let labelColor: UIColor = (spec.role == "enter" || isShiftLit) ? .white : inkColor
            let fontSize: CGFloat = if spec.role == "space" {
                13.0
            } else if spec.label.count > 2 {
                13.0
            } else {
                isPad ? 21.0 : 19.0
            }
            let attrs: [NSAttributedString.Key: Any] = [
                .font: UIFont.systemFont(ofSize: fontSize, weight: spec.role == "char" ? .regular : .medium),
                .foregroundColor: labelColor,
            ]
            let size = (spec.label as NSString).size(withAttributes: attrs)
            let pt = CGPoint(
                x: placed.rect.midX - size.width * 0.5,
                y: placed.rect.midY - size.height * 0.5
            )
            (spec.label as NSString).draw(at: pt, withAttributes: attrs)
        }

        // Glowing swipe trail
        for stroke in activeStrokes.values where stroke.mode == .swipe && stroke.swipePoints.count >= 2 {
            let trail = UIBezierPath()
            trail.move(to: stroke.swipePoints[0])
            for pt in stroke.swipePoints.dropFirst() {
                trail.addLine(to: pt)
            }
            ctx.saveGState()
            accentBg.withAlphaComponent(0.75).setStroke()
            trail.lineWidth = 4.5
            trail.lineCapStyle = .round
            trail.lineJoinStyle = .round
            trail.stroke()
            ctx.restoreGState()
        }

        // Phone floating key-press magnifier popup
        if !isPad {
            for stroke in activeStrokes.values where stroke.mode == .tap && stroke.currentKey.spec.role == "char" {
                let k = stroke.currentKey
                let popW = max(k.rect.width * 1.35, 44.0)
                let popH: CGFloat = 52.0
                let popRect = CGRect(
                    x: max(4.0, min(bounds.width - popW - 4.0, k.rect.midX - popW * 0.5)),
                    y: max(2.0, k.rect.minY - popH - 6.0),
                    width: popW,
                    height: popH
                )
                let popPath = UIBezierPath(roundedRect: popRect, cornerRadius: 8.0)
                keyBg.setFill()
                popPath.fill()
                shadowColor.setStroke()
                popPath.lineWidth = 0.8
                popPath.stroke()

                let attrs: [NSAttributedString.Key: Any] = [
                    .font: UIFont.systemFont(ofSize: 28.0, weight: .medium),
                    .foregroundColor: inkColor,
                ]
                let sz = (k.spec.label as NSString).size(withAttributes: attrs)
                (k.spec.label as NSString).draw(
                    at: CGPoint(x: popRect.midX - sz.width * 0.5, y: popRect.midY - sz.height * 0.5),
                    withAttributes: attrs
                )
            }
        }
    }

    // MARK: - Multi-Touch & Gesture Engine

    private func hitKey(at point: CGPoint, strict: Bool) -> PlacedKey? {
        if let exact = placedKeys.first(where: { $0.rect.contains(point) }) {
            return exact
        }
        if strict { return nil }
        return placedKeys.min(by: { hypot($0.rect.midX - point.x, $0.rect.midY - point.y) < hypot($1.rect.midX - point.x, $1.rect.midY - point.y) })
    }

    override func touchesBegan(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            let pt = touch.location(in: self)
            guard let key = hitKey(at: pt, strict: false) else { continue }
            if hapticsEnabled { impactFeedback.impactOccurred() }

            // 4-slot multi-touch rollover: commit prior pending tap stroke cleanly in press order
            if key.spec.role == "char" && activeStrokes.count < 4 {
                for existing in activeStrokes.values where existing.mode == .tap && !existing.committedEarly && existing.startKey.spec.role == "char" {
                    existing.committedEarly = true
                    delegate?.canvasDidEmitKeyToken(existing.startKey.spec.token)
                }
            }

            let mode: GestureMode = switch key.spec.token {
            case " ": .spaceTrackpad
            case "__bs__": .backspaceDrag
            default: .tap
            }
            let stroke = ActiveStroke(touch: touch, key: key, point: pt, mode: mode)
            if key.spec.role == "char" {
                stroke.swipeKeys.append(key.spec.token)
                stroke.swipePoints.append(pt)
            }
            activeStrokes[ObjectIdentifier(touch)] = stroke

            if key.spec.token == "__bs__" {
                startBackspaceRepeatTimer()
            }
        }
        setNeedsDisplay()
    }

    override func touchesMoved(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let stroke = activeStrokes[ObjectIdentifier(touch)] else { continue }
            let pt = touch.location(in: self)
            let dx = pt.x - stroke.currentPoint.x
            stroke.currentPoint = pt

            switch stroke.mode {
            case .spaceTrackpad:
                stroke.trackpadAccumX += dx
                let step: CGFloat = 14.0
                if abs(stroke.trackpadAccumX) >= step {
                    let steps = Int(stroke.trackpadAccumX / step)
                    stroke.trackpadAccumX -= CGFloat(steps) * step
                    let selecting = activeStrokes.count >= 2
                    delegate?.canvasDidMoveCursor(steps: steps, selecting: selecting)
                }

            case .backspaceDrag:
                let totalDx = pt.x - stroke.startPoint.x
                if totalDx < -18.0 {
                    stopBackspaceRepeatTimer()
                    let words = max(1, Int(abs(totalDx) / 36.0))
                    if words != stroke.deletePreviewCount {
                        stroke.deletePreviewCount = words
                        delegate?.canvasDidDeletePreview(words)
                    }
                } else if stroke.deletePreviewCount > 0 {
                    stroke.deletePreviewCount = 0
                    delegate?.canvasDidDeletePreview(0)
                }

            case .openMoa:
                let ddx = pt.x - stroke.lastDirPoint.x
                let ddy = pt.y - stroke.lastDirPoint.y
                if hypot(ddx, ddy) >= 24.0 {
                    let dir = sector8(dx: ddx, dy: ddy)
                    if stroke.openMoaDirs.last != dir {
                        stroke.openMoaDirs.append(dir)
                    }
                    stroke.lastDirPoint = pt
                }

            case .tap, .swipe:
                if currentLayoutId == "openmoa" && stroke.startKey.spec.role == "char" {
                    if hypot(pt.x - stroke.startPoint.x, pt.y - stroke.startPoint.y) >= 24.0 {
                        stroke.mode = .openMoa
                        stroke.openMoaDirs = [sector8(dx: pt.x - stroke.startPoint.x, dy: pt.y - stroke.startPoint.y)]
                        stroke.lastDirPoint = pt
                        continue
                    }
                }
                if swipeEnabled && symbolLayer == .alpha && stroke.startKey.spec.role == "char" {
                    if let hovered = hitKey(at: pt, strict: true), hovered.spec.role == "char" {
                        stroke.currentKey = hovered
                        if stroke.swipeKeys.last != hovered.spec.token {
                            stroke.swipeKeys.append(hovered.spec.token)
                        }
                        if stroke.swipeKeys.count >= 2 && hypot(pt.x - stroke.startPoint.x, pt.y - stroke.startPoint.y) >= 20.0 {
                            stroke.mode = .swipe
                        }
                    }
                    if stroke.mode == .swipe {
                        stroke.swipePoints.append(pt)
                    }
                }
            }
        }
        setNeedsDisplay()
    }

    override func touchesEnded(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            guard let stroke = activeStrokes.removeValue(forKey: ObjectIdentifier(touch)) else { continue }
            finishStroke(stroke)
        }
        if activeStrokes.values.allSatisfy({ $0.startKey.spec.token != "__bs__" }) {
            stopBackspaceRepeatTimer()
        }
        setNeedsDisplay()
    }

    override func touchesCancelled(_ touches: Set<UITouch>, with event: UIEvent?) {
        for touch in touches {
            if let stroke = activeStrokes.removeValue(forKey: ObjectIdentifier(touch)), stroke.deletePreviewCount > 0 {
                delegate?.canvasDidDeletePreview(0)
            }
        }
        stopBackspaceRepeatTimer()
        setNeedsDisplay()
    }

    private func finishStroke(_ stroke: ActiveStroke) {
        if stroke.committedEarly { return }
        let dx = stroke.currentPoint.x - stroke.startPoint.x
        let dy = stroke.currentPoint.y - stroke.startPoint.y

        switch stroke.mode {
        case .spaceTrackpad:
            if hypot(dx, dy) < 12.0 {
                delegate?.canvasDidEmitKeyToken(" ")
            }
        case .backspaceDrag:
            stopBackspaceRepeatTimer()
            if stroke.deletePreviewCount > 0 {
                let n = stroke.deletePreviewCount
                delegate?.canvasDidDeletePreview(0)
                delegate?.canvasDidDeleteWords(n)
            } else {
                delegate?.canvasDidBackspace()
            }
        case .openMoa:
            if !stroke.openMoaDirs.isEmpty {
                delegate?.canvasDidOpenMoaDrag(consonant: stroke.startKey.spec.token, dirs: stroke.openMoaDirs.joined(separator: ","))
            } else {
                delegate?.canvasDidEmitKeyToken(stroke.startKey.spec.token)
            }
        case .swipe:
            let isShortUpFlick = dy < -24.0 && abs(dy) > abs(dx) * 1.6 && stroke.swipeKeys.count <= 2 && hypot(dx, dy) < 68.0
            if isShortUpFlick && !stroke.startKey.spec.sub.isEmpty {
                delegate?.canvasDidEmitLiteral(stroke.startKey.spec.sub)
            } else {
                delegate?.canvasDidSwipe(stroke.swipeKeys.joined())
            }
        case .tap:
            let tok = stroke.startKey.spec.token
            let isShortUpFlick = dy < -24.0 && abs(dy) > abs(dx) * 1.6
            if isShortUpFlick && !stroke.startKey.spec.sub.isEmpty && stroke.startKey.spec.role == "char" {
                delegate?.canvasDidEmitLiteral(stroke.startKey.spec.sub)
                return
            }
            switch tok {
            case "__shift__":
                let now = CACurrentMediaTime()
                let next: ShiftState = if shiftState == .once && (now - lastShiftTapTime) < 0.35 {
                    .caps
                } else if shiftState == .off {
                    .once
                } else {
                    .off
                }
                lastShiftTapTime = now
                delegate?.canvasDidChangeShift(next)
            case "__sym__":
                delegate?.canvasDidChangeSymbolLayer(symbolLayer == .alpha ? .numSym : .alpha)
            case "__more__":
                delegate?.canvasDidChangeSymbolLayer(.moreSym)
            case "__num__":
                delegate?.canvasDidChangeSymbolLayer(.numSym)
            case "__globe__":
                delegate?.canvasDidTapGlobe()
            case "__enter__":
                delegate?.canvasDidTapEnter()
            case "__dismiss__":
                delegate?.canvasDidDismissKeyboard()
            case "__bs__":
                delegate?.canvasDidBackspace()
            default:
                if symbolLayer == .alpha {
                    delegate?.canvasDidEmitKeyToken(tok)
                } else {
                    delegate?.canvasDidEmitLiteral(tok)
                }
            }
        }
    }

    private func startBackspaceRepeatTimer() {
        stopBackspaceRepeatTimer()
        backspaceRepeatTimer = Timer.scheduledTimer(withTimeInterval: 0.42, repeats: false) { [weak self] _ in
            self?.backspaceRepeatTimer = Timer.scheduledTimer(withTimeInterval: 0.08, repeats: true) { [weak self] _ in
                self?.delegate?.canvasDidBackspace()
            }
        }
    }

    private func stopBackspaceRepeatTimer() {
        backspaceRepeatTimer?.invalidate()
        backspaceRepeatTimer = nil
    }

    private func sector8(dx: CGFloat, dy: CGFloat) -> String {
        let deg = atan2(dy, dx) * 180.0 / .pi
        switch deg {
        case -22.5..<22.5: return "R"
        case 22.5..<67.5: return "DR"
        case 67.5..<112.5: return "D"
        case 112.5..<157.5: return "DL"
        case -67.5..<(-22.5): return "UR"
        case -112.5..<(-67.5): return "U"
        case -157.5..<(-112.5): return "UL"
        default: return "L"
        }
    }
}
