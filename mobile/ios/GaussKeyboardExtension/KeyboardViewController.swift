import UIKit
import GaussMobileFFI

/// Native iOS/iPadOS UIInputViewController backed by pure-Rust `libgauss_mobile_ffi.a`
/// and `GaussKeyboardCanvasView`.
///
/// App Store Guideline 4.4.1 & Privacy Compliance:
/// - Works fully offline with `RequestsOpenAccess = false`.
/// - Mandatory Globe button gated on `needsInputModeSwitchKey`.
/// - Respects `isSecureTextEntry` (disables LM expansion, suggestions, personal writes, and voice).
/// - Uses App Group container (`group.com.gausskeyboard.shared`) for `< 25 MB` mmap/personal storage.
final class KeyboardViewController: UIInputViewController, GaussKeyboardCanvasDelegate {
    private struct LocaleItem: Decodable {
        let id: String
        let name: String
        let rtl: Bool
        let mode: String
    }

    private struct LayoutItem: Decodable {
        let id: String
        let name: String
        let category: String
    }

    private struct KeyCellDTO: Decodable {
        let token: String
        let label: String
        let sub: String?
        let weight: Double?
        let role: String?
    }

    private struct EngineEventDTO: Decodable {
        let commit: String
        let preedit: String
        let backspace: Bool
        let delete_count: Int?
        let suggestions: [String]
    }

    private struct VoiceCleanupDTO: Decodable {
        let allowed: Bool
        let text: String
        let prompt: String
        let feedback: String
    }

    private enum DrawerMode {
        case none
        case locales
        case layouts
    }

    private static let appGroupId = "group.com.gausskeyboard.shared"
    private static let darwinVoiceTranscriptName = "com.gausskeyboard.voice.transcript" as CFString

    private var engine: OpaquePointer?
    private var locales: [LocaleItem] = []
    private var layouts: [LayoutItem] = []

    private var currentLocale: String = "ko"
    private var previousLocale: String = "en"
    private var currentLayout: String = "dubeolsik"
    private var shiftState: GaussKeyboardCanvasView.ShiftState = .off
    private var symbolLayer: GaussKeyboardCanvasView.SymbolLayer = .alpha
    private var posture: GaussKeyboardCanvasView.Posture = .docked
    private var drawerMode: DrawerMode = .none

    private var isSecureField: Bool = false
    private var suggestions: [String] = []
    private var statusMessage: String = ""
    private var lastVoiceStyled: String?
    private var lastVoiceRaw: String?

    private let blurView = UIVisualEffectView(effect: UIBlurEffect(style: .systemChromeMaterial))
    private let rootStack = UIStackView()
    private let accessoryBar = UIStackView()
    private let suggestionStack = UIStackView()
    private let codingStrip = UIStackView()
    private let drawerScroll = UIScrollView()
    private let drawerStack = UIStackView()
    private let canvasView = GaussKeyboardCanvasView()

    private var heightConstraint: NSLayoutConstraint?

    override func viewDidLoad() {
        super.viewDidLoad()
        engine = gauss_mobile_new()
        configureAppGroupDataDir()
        loadCatalogs()
        applyLocaleAndLayout()
        buildViewHierarchy()
        registerDarwinVoiceObserver()
        rebuildAll()
    }

    deinit {
        CFNotificationCenterRemoveEveryObserver(
            CFNotificationCenterGetDarwinNotifyCenter(),
            Unmanaged.passUnretained(self).toOpaque()
        )
        if let engine {
            gauss_mobile_free(engine)
            self.engine = nil
        }
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        syncFieldTraits()
    }

    override func viewWillTransition(to size: CGSize, with coordinator: UIViewControllerTransitionCoordinator) {
        super.viewWillTransition(to: size, with: coordinator)
        coordinator.animate(alongsideTransition: nil) { [weak self] _ in
            self?.rebuildAll()
        }
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        rebuildAll()
    }

    // MARK: - Setup & App Group

    private func configureAppGroupDataDir() {
        guard let engine,
              let container = FileManager.default.containerURL(forSecurityApplicationGroupIdentifier: Self.appGroupId)
        else { return }
        let dataDir = container.appendingPathComponent("gauss-data", isDirectory: true)
        try? FileManager.default.createDirectory(at: dataDir, withIntermediateDirectories: true)
        _ = dataDir.path.withCString { gauss_mobile_set_data_dir(engine, $0) }
    }

    private func loadCatalogs() {
        if let json = takeRustString(gauss_mobile_list_locales()),
           let data = json.data(using: .utf8),
           let parsed = try? JSONDecoder().decode([LocaleItem].self, from: data) {
            locales = parsed
        }
        if let json = takeRustString(gauss_mobile_list_layouts()),
           let data = json.data(using: .utf8),
           let parsed = try? JSONDecoder().decode([LayoutItem].self, from: data) {
            layouts = parsed
        }
    }

    private func applyLocaleAndLayout() {
        guard let engine else { return }
        _ = currentLocale.withCString { gauss_mobile_set_locale(engine, $0) }
        if currentLocale == "ko" {
            _ = currentLayout.withCString { gauss_mobile_set_layout(engine, $0) }
        }
    }

    private func syncFieldTraits() {
        guard let engine else { return }
        let secure = textDocumentProxy.isSecureTextEntry ?? false
        isSecureField = secure
        gauss_mobile_set_sensitive(engine, secure)
        if secure {
            clearVoiceRevertState()
            suggestions = []
        }

        let category: String
        switch textDocumentProxy.keyboardType {
        case .URL: category = "url"
        case .emailAddress: category = "email"
        case .numberPad, .decimalPad, .phonePad: category = "number"
        default: category = "text"
        }
        category.withCString { gauss_mobile_set_category(engine, $0) }
        if category == "number" {
            symbolLayer = .numSym
        }
        rebuildAll()
    }

    // MARK: - View Hierarchy

    private func buildViewHierarchy() {
        blurView.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(blurView)

        rootStack.axis = .vertical
        rootStack.spacing = 4
        rootStack.translatesAutoresizingMaskIntoConstraints = false
        view.addSubview(rootStack)

        accessoryBar.axis = .horizontal
        accessoryBar.alignment = .center
        accessoryBar.spacing = 6
        accessoryBar.isLayoutMarginsRelativeArrangement = true
        accessoryBar.layoutMargins = UIEdgeInsets(top: 4, left: 8, bottom: 2, right: 8)
        accessoryBar.heightAnchor.constraint(equalToConstant: 36).isActive = true

        suggestionStack.axis = .horizontal
        suggestionStack.distribution = .fillEqually
        suggestionStack.spacing = 6

        codingStrip.axis = .horizontal
        codingStrip.distribution = .fillEqually
        codingStrip.spacing = 5
        codingStrip.isLayoutMarginsRelativeArrangement = true
        codingStrip.layoutMargins = UIEdgeInsets(top: 2, left: 8, bottom: 2, right: 8)
        codingStrip.heightAnchor.constraint(equalToConstant: 34).isActive = true

        drawerScroll.isHidden = true
        drawerScroll.heightAnchor.constraint(equalToConstant: 120).isActive = true
        drawerStack.axis = .vertical
        drawerStack.spacing = 4
        drawerStack.translatesAutoresizingMaskIntoConstraints = false
        drawerScroll.addSubview(drawerStack)
        NSLayoutConstraint.activate([
            drawerStack.topAnchor.constraint(equalTo: drawerScroll.topAnchor, constant: 4),
            drawerStack.leadingAnchor.constraint(equalTo: drawerScroll.leadingAnchor, constant: 8),
            drawerStack.trailingAnchor.constraint(equalTo: drawerScroll.trailingAnchor, constant: -8),
            drawerStack.bottomAnchor.constraint(equalTo: drawerScroll.bottomAnchor, constant: -4),
            drawerStack.widthAnchor.constraint(equalTo: drawerScroll.widthAnchor, constant: -16),
        ])

        canvasView.delegate = self

        rootStack.addArrangedSubview(accessoryBar)
        rootStack.addArrangedSubview(codingStrip)
        rootStack.addArrangedSubview(drawerScroll)
        rootStack.addArrangedSubview(canvasView)

        NSLayoutConstraint.activate([
            blurView.topAnchor.constraint(equalTo: view.topAnchor),
            blurView.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            blurView.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            blurView.bottomAnchor.constraint(equalTo: view.bottomAnchor),

            rootStack.topAnchor.constraint(equalTo: view.topAnchor),
            rootStack.leadingAnchor.constraint(equalTo: view.leadingAnchor),
            rootStack.trailingAnchor.constraint(equalTo: view.trailingAnchor),
            rootStack.bottomAnchor.constraint(equalTo: view.bottomAnchor),
        ])
    }

    private func isPadIdiom() -> Bool {
        UIDevice.current.userInterfaceIdiom == .pad
    }

    private func rebuildAll() {
        rebuildAccessoryBar()
        rebuildCodingStrip()
        rebuildDrawer()
        refreshCanvas()
    }

    private func rebuildAccessoryBar() {
        accessoryBar.arrangedSubviews.forEach { $0.removeFromSuperview() }
        suggestionStack.arrangedSubviews.forEach { $0.removeFromSuperview() }

        if let _ = lastVoiceRaw, !isSecureField {
            let lbl = UILabel()
            lbl.text = statusMessage.isEmpty ? "음성 정리 완료" : statusMessage
            lbl.font = .systemFont(ofSize: 12)
            lbl.textColor = .secondaryLabel
            suggestionStack.addArrangedSubview(lbl)

            let revertBtn = makePillButton(title: "원문복원", accent: true) { [weak self] in
                self?.revertLastVoiceToRaw()
            }
            suggestionStack.addArrangedSubview(revertBtn)
        } else if !statusMessage.isEmpty {
            let lbl = UILabel()
            lbl.text = statusMessage
            lbl.font = .systemFont(ofSize: 12.5, weight: .medium)
            lbl.textColor = .systemBlue
            lbl.textAlignment = .center
            suggestionStack.addArrangedSubview(lbl)
        } else if !suggestions.isEmpty && !isSecureField {
            for (idx, cand) in suggestions.prefix(3).enumerated() {
                let btn = makePillButton(title: cand, accent: false) { [weak self] in
                    self?.pickCandidate(idx)
                }
                suggestionStack.addArrangedSubview(btn)
            }
        } else {
            let locName = locales.first(where: { $0.id == currentLocale })?.name ?? currentLocale
            let layName = layouts.first(where: { $0.id == currentLayout })?.name ?? currentLayout
            let lbl = UILabel()
            lbl.text = currentLocale == "ko" ? "\(locName) · \(layName)" : locName
            lbl.font = .systemFont(ofSize: 12.5)
            lbl.textColor = .secondaryLabel
            lbl.textAlignment = .center
            suggestionStack.addArrangedSubview(lbl)
        }
        accessoryBar.addArrangedSubview(suggestionStack)

        // Voice handoff button: strictly hidden when Full Access is off or field is secure (REQ-VOICE-4, REQ-AI-3)
        if hasFullAccess && !isSecureField {
            accessoryBar.addArrangedSubview(
                makeIconButton(title: "🎙", active: false) { [weak self] in
                    self?.requestContainerVoiceHandoff()
                }
            )
        }
        accessoryBar.addArrangedSubview(
            makeIconButton(title: "🌐", active: drawerMode == .locales) { [weak self] in
                guard let self else { return }
                self.drawerMode = self.drawerMode == .locales ? .none : .locales
                self.rebuildAll()
            }
        )
        accessoryBar.addArrangedSubview(
            makeIconButton(title: "⌨", active: drawerMode == .layouts) { [weak self] in
                guard let self else { return }
                self.drawerMode = self.drawerMode == .layouts ? .none : .layouts
                self.rebuildAll()
            }
        )
        if isPadIdiom() {
            accessoryBar.addArrangedSubview(
                makeIconButton(title: "⊟", active: posture == .split) { [weak self] in
                    guard let self else { return }
                    self.posture = self.posture == .docked ? .split : .docked
                    self.rebuildAll()
                }
            )
        }
    }

    private func rebuildCodingStrip() {
        codingStrip.arrangedSubviews.forEach { $0.removeFromSuperview() }
        let show = isPadIdiom()
        codingStrip.isHidden = !show
        guard show else { return }

        let items: [(String, () -> Void)] = [
            ("Esc", { [weak self] in self?.textDocumentProxy.insertText("\u{1B}") }),
            ("Tab", { [weak self] in self?.textDocumentProxy.insertText("\t") }),
            ("←", { [weak self] in self?.textDocumentProxy.adjustTextPosition(byCharacterOffset: -1) }),
            ("↓", { [weak self] in self?.textDocumentProxy.adjustTextPosition(byCharacterOffset: 1) }),
            ("↑", { [weak self] in self?.textDocumentProxy.adjustTextPosition(byCharacterOffset: -1) }),
            ("→", { [weak self] in self?.textDocumentProxy.adjustTextPosition(byCharacterOffset: 1) }),
        ]
        for (title, action) in items {
            codingStrip.addArrangedSubview(makePillButton(title: title, accent: false, action: action))
        }
    }

    private func rebuildDrawer() {
        drawerStack.arrangedSubviews.forEach { $0.removeFromSuperview() }
        drawerScroll.isHidden = (drawerMode == .none)
        guard drawerMode != .none else { return }

        let cols = isPadIdiom() ? 6 : 3
        switch drawerMode {
        case .locales:
            for chunkStart in stride(from: 0, to: locales.count, by: cols) {
                let slice = locales[chunkStart..<min(chunkStart + cols, locales.count)]
                let row = UIStackView()
                row.axis = .horizontal
                row.distribution = .fillEqually
                row.spacing = 4
                for loc in slice {
                    row.addArrangedSubview(
                        makePillButton(title: loc.name, accent: loc.id == currentLocale) { [weak self] in
                            self?.switchLocale(loc.id)
                        }
                    )
                }
                drawerStack.addArrangedSubview(row)
            }
        case .layouts:
            for chunkStart in stride(from: 0, to: layouts.count, by: cols) {
                let slice = layouts[chunkStart..<min(chunkStart + cols, layouts.count)]
                let row = UIStackView()
                row.axis = .horizontal
                row.distribution = .fillEqually
                row.spacing = 4
                for lay in slice {
                    row.addArrangedSubview(
                        makePillButton(title: lay.name, accent: lay.id == currentLayout) { [weak self] in
                            self?.switchLayout(lay.id)
                        }
                    )
                }
                drawerStack.addArrangedSubview(row)
            }
        case .none:
            break
        }
    }

    private func refreshCanvas() {
        var rows: [[GaussKeyboardCanvasView.KeySpec]] = []
        if let engine,
           let json = takeRustString(gauss_mobile_key_rows(engine, shiftState != .off)),
           let data = json.data(using: .utf8),
           let dtoRows = try? JSONDecoder().decode([[KeyCellDTO]].self, from: data) {
            rows = dtoRows.map { row in
                row.map {
                    GaussKeyboardCanvasView.KeySpec(
                        token: $0.token,
                        label: $0.label,
                        sub: $0.sub ?? "",
                        weight: CGFloat($0.weight ?? 1.0),
                        role: $0.role ?? "char"
                    )
                }
            }
        }
        let defaults = UserDefaults(suiteName: Self.appGroupId)
        let haptics = defaults?.object(forKey: "haptics_enabled") as? Bool ?? true
        let flick = defaults?.object(forKey: "flick_sub_labels") as? Bool ?? true
        let swipe = (defaults?.object(forKey: "swipe_enabled") as? Bool ?? true) && !isSecureField

        canvasView.update(
            rows: rows,
            layoutId: currentLayout,
            shift: shiftState,
            symbolLayer: symbolLayer,
            posture: posture,
            isPad: isPadIdiom(),
            showsGlobeKey: needsInputModeSwitchKey,
            haptics: haptics,
            flickSubLabels: flick,
            swipe: swipe
        )
    }

    // MARK: - GaussKeyboardCanvasDelegate

    func canvasDidEmitKeyToken(_ token: String) {
        guard let engine else { return }
        let json = token.withCString { takeRustString(gauss_mobile_key(engine, $0)) }
        applyEngineEvent(json)
        if shiftState == .once {
            shiftState = .off
            refreshCanvas()
        }
    }

    func canvasDidEmitLiteral(_ text: String) {
        clearVoiceRevertState()
        if let engine { applyEngineEvent(takeRustString(gauss_mobile_commit(engine))) }
        textDocumentProxy.insertText(text)
    }

    func canvasDidSwipe(_ path: String) {
        guard let engine else { return }
        let json = path.withCString { takeRustString(gauss_mobile_swipe(engine, $0)) }
        applyEngineEvent(json)
    }

    func canvasDidOpenMoaDrag(consonant: String, dirs: String) {
        guard let engine else { return }
        let json = consonant.withCString { cPtr in
            dirs.withCString { dPtr in
                takeRustString(gauss_mobile_openmoa_drag(engine, cPtr, dPtr))
            }
        }
        applyEngineEvent(json)
    }

    func canvasDidBackspace() {
        guard let engine else { return }
        applyEngineEvent(takeRustString(gauss_mobile_backspace(engine)))
    }

    func canvasDidDeletePreview(_ count: Int) {
        statusMessage = count > 0 ? "단어 \(count)개 삭제 (오른쪽으로 밀면 취소)" : ""
        rebuildAccessoryBar()
    }

    func canvasDidDeleteWords(_ count: Int) {
        if let engine { applyEngineEvent(takeRustString(gauss_mobile_commit(engine))) }
        guard let before = textDocumentProxy.documentContextBeforeInput, !before.isEmpty else { return }
        var chars = Array(before)
        var remaining = count
        var removed = 0
        while remaining > 0 && !chars.isEmpty {
            while let last = chars.last, last.isWhitespace {
                chars.removeLast()
                removed += 1
            }
            while let last = chars.last, !last.isWhitespace {
                chars.removeLast()
                removed += 1
            }
            remaining -= 1
        }
        for _ in 0..<removed {
            textDocumentProxy.deleteBackward()
        }
    }

    func canvasDidMoveCursor(steps: Int, selecting: Bool) {
        if let engine { applyEngineEvent(takeRustString(gauss_mobile_commit(engine))) }
        textDocumentProxy.adjustTextPosition(byCharacterOffset: steps)
    }

    func canvasDidChangeShift(_ state: GaussKeyboardCanvasView.ShiftState) {
        shiftState = state
        refreshCanvas()
    }

    func canvasDidChangeSymbolLayer(_ layer: GaussKeyboardCanvasView.SymbolLayer) {
        symbolLayer = layer
        refreshCanvas()
    }

    func canvasDidTapGlobe() {
        if needsInputModeSwitchKey {
            advanceToNextInputMode()
        } else {
            let next = previousLocale != currentLocale ? previousLocale : (currentLocale == "ko" ? "en" : "ko")
            switchLocale(next)
        }
    }

    func canvasDidLongPressGlobe() {
        drawerMode = .locales
        rebuildAll()
    }

    func canvasDidTapEnter() {
        if let engine { applyEngineEvent(takeRustString(gauss_mobile_commit(engine))) }
        textDocumentProxy.insertText("\n")
    }

    func canvasDidDismissKeyboard() {
        dismissKeyboard()
    }

    // MARK: - Helpers & Voice App Group IPC

    private func switchLocale(_ id: String) {
        if id != currentLocale {
            previousLocale = currentLocale
            currentLocale = id
        }
        drawerMode = .none
        applyLocaleAndLayout()
        rebuildAll()
    }

    private func switchLayout(_ id: String) {
        currentLayout = id
        drawerMode = .none
        applyLocaleAndLayout()
        rebuildAll()
    }

    private func pickCandidate(_ index: Int) {
        guard let engine else { return }
        applyEngineEvent(takeRustString(gauss_mobile_pick_candidate(engine, UInt(index))))
    }

    private func applyEngineEvent(_ json: String?) {
        guard let json,
              let data = json.data(using: .utf8),
              let ev = try? JSONDecoder().decode(EngineEventDTO.self, from: data)
        else { return }

        suggestions = isSecureField ? [] : Array(ev.suggestions.prefix(3))
        if let del = ev.delete_count, del > 0 {
            for _ in 0..<del { textDocumentProxy.deleteBackward() }
        }
        if ev.backspace {
            textDocumentProxy.deleteBackward()
        }
        if !ev.commit.isEmpty {
            clearVoiceRevertState()
            textDocumentProxy.insertText(ev.commit)
        }
        rebuildAccessoryBar()
    }

    private func requestContainerVoiceHandoff() {
        guard hasFullAccess && !isSecureField else { return }
        statusMessage = "Gauss 앱에서 음성 세션 대기 중…"
        rebuildAccessoryBar()
        if let url = URL(string: "gausskeyboard://voice-start?locale=\(currentLocale)") {
            var responder: UIResponder? = self
            while let r = responder {
                if let app = r as? UIApplication {
                    app.open(url)
                    break
                }
                responder = r.next
            }
        }
    }

    private func registerDarwinVoiceObserver() {
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        let observer = Unmanaged.passUnretained(self).toOpaque()
        CFNotificationCenterAddObserver(
            center,
            observer,
            { _, obs, _, _, _ in
                guard let obs else { return }
                let vc = Unmanaged<KeyboardViewController>.fromOpaque(obs).takeUnretainedValue()
                DispatchQueue.main.async { vc.consumeSharedVoiceTranscript() }
            },
            Self.darwinVoiceTranscriptName,
            nil,
            .deliverImmediately
        )
    }

    private func consumeSharedVoiceTranscript() {
        guard hasFullAccess && !isSecureField,
              let engine,
              let defaults = UserDefaults(suiteName: Self.appGroupId),
              let raw = defaults.string(forKey: "pending_voice_transcript"),
              !raw.isEmpty
        else { return }
        defaults.removeObject(forKey: "pending_voice_transcript")

        let reg = defaults.string(forKey: "voice_register") ?? "raw"
        let filler = defaults.object(forKey: "voice_filler_cleanup") as? Bool ?? true

        let resJson = raw.withCString { tPtr in
            reg.withCString { rPtr in
                "inline".withCString { fPtr in
                    takeRustString(gauss_mobile_voice_cleanup(engine, tPtr, rPtr, fPtr, filler))
                }
            }
        }
        guard let resJson,
              let data = resJson.data(using: .utf8),
              let dto = try? JSONDecoder().decode(VoiceCleanupDTO.self, from: data),
              dto.allowed
        else { return }

        let finalText = dto.text.isEmpty ? raw : dto.text
        textDocumentProxy.insertText(finalText)
        if finalText != raw {
            lastVoiceStyled = finalText
            lastVoiceRaw = raw
        } else {
            clearVoiceRevertState()
        }
        statusMessage = dto.feedback
        rebuildAccessoryBar()
    }

    private func revertLastVoiceToRaw() {
        guard !isSecureField, let raw = lastVoiceRaw else {
            clearVoiceRevertState()
            rebuildAccessoryBar()
            return
        }
        if let styled = lastVoiceStyled,
           let before = textDocumentProxy.documentContextBeforeInput,
           before.hasSuffix(styled) {
            for _ in 0..<styled.count {
                textDocumentProxy.deleteBackward()
            }
        }
        textDocumentProxy.insertText(raw)
        clearVoiceRevertState()
        statusMessage = "원문으로 복원됨"
        rebuildAccessoryBar()
    }

    private func clearVoiceRevertState() {
        lastVoiceStyled = nil
        lastVoiceRaw = nil
    }

    private func takeRustString(_ ptr: UnsafeMutablePointer<CChar>?) -> String? {
        guard let ptr else { return nil }
        defer { gauss_mobile_string_free(ptr) }
        return String(cString: ptr)
    }

    private func makePillButton(title: String, accent: Bool, action: @escaping () -> Void) -> UIButton {
        let btn = UIButton(type: .system)
        btn.setTitle(title, for: .normal)
        btn.titleLabel?.font = .systemFont(ofSize: 12.5, weight: .medium)
        btn.setTitleColor(accent ? .white : .label, for: .normal)
        btn.backgroundColor = accent ? .systemBlue : .secondarySystemFill
        btn.layer.cornerRadius = 6
        btn.addAction(UIAction { _ in action() }, for: .touchUpInside)
        return btn
    }

    private func makeIconButton(title: String, active: Bool, action: @escaping () -> Void) -> UIButton {
        let btn = makePillButton(title: title, accent: active, action: action)
        btn.widthAnchor.constraint(equalToConstant: 34).isActive = true
        btn.heightAnchor.constraint(equalToConstant: 30).isActive = true
        return btn
    }
}
