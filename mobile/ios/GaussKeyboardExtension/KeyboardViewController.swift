import UIKit
import GaussMobileFFI

private struct MobileEvent: Decodable {
    let commit: String
    let preedit: String
    let backspace: Bool
    let suggestions: [String]
}

/// Thin UIKit host for the pure-Rust Gauss mobile keyboard core (iPhone & iPadOS).
/// Operates fully offline with RequestsOpenAccess = false.
final class KeyboardViewController: UIInputViewController {
    private var engine: OpaquePointer?
    private let nextKeyboardButton = UIButton(type: .system)
    private let localeButton = UIButton(type: .system)
    private let codingRowStack = UIStackView()
    private var heightConstraint: NSLayoutConstraint?
    private var currentLocale = "ko"
    private var activePreeditLength = 0
    private var ctrlActive = false
    private var altActive = false

    private var isPad: Bool {
        UIDevice.current.userInterfaceIdiom == .pad
    }

    override func viewDidLoad() {
        super.viewDidLoad()
        engine = gauss_mobile_new()
        _ = currentLocale.withCString { gauss_mobile_set_locale(engine, $0) }
        setupControls()
        updateLayoutForCurrentTraits(targetWidth: view.bounds.width)
    }

    deinit {
        gauss_mobile_free(engine)
        engine = nil
    }

    override func viewWillLayoutSubviews() {
        super.viewWillLayoutSubviews()
        // App Store Guideline 4.4.1: Globe / Next Keyboard button must be gated on needsInputModeSwitchKey.
        nextKeyboardButton.isHidden = !needsInputModeSwitchKey
        updateLayoutForCurrentTraits(targetWidth: view.bounds.width)
    }

    override func traitCollectionDidChange(_ previousTraitCollection: UITraitCollection?) {
        super.traitCollectionDidChange(previousTraitCollection)
        updateLayoutForCurrentTraits(targetWidth: view.bounds.width)
    }

    override func viewWillTransition(
        to size: CGSize,
        with coordinator: UIViewControllerTransitionCoordinator
    ) {
        super.viewWillTransition(to: size, with: coordinator)
        coordinator.animate(alongsideTransition: { [weak self] _ in
            self?.updateLayoutForCurrentTraits(targetWidth: size.width)
        })
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        syncFieldPolicy()
    }

    private func setupControls() {
        // Gauss top coding function-key row (shown on iPad wide layouts, hidden on compact iPhone).
        codingRowStack.axis = .horizontal
        codingRowStack.distribution = .fillEqually
        codingRowStack.spacing = 6
        codingRowStack.translatesAutoresizingMaskIntoConstraints = false

        let codingKeys: [(String, Selector)] = [
            ("Esc", #selector(handleEscKey)),
            ("Tab", #selector(handleTabKey)),
            ("Ctrl", #selector(toggleCtrlModifier)),
            ("Alt", #selector(toggleAltModifier)),
            ("←", #selector(moveCursorLeft)),
            ("↓", #selector(handleDownArrow)),
            ("↑", #selector(handleUpArrow)),
            ("→", #selector(moveCursorRight)),
        ]
        for (title, action) in codingKeys {
            let button = UIButton(type: .system)
            button.setTitle(title, for: .normal)
            button.layer.cornerRadius = 6
            button.addTarget(self, action: action, for: .touchUpInside)
            codingRowStack.addArrangedSubview(button)
        }

        nextKeyboardButton.setTitle("🌐", for: .normal)
        nextKeyboardButton.translatesAutoresizingMaskIntoConstraints = false
        nextKeyboardButton.addTarget(
            self,
            action: #selector(handleInputModeList(from:with:)),
            for: .allTouchEvents
        )

        localeButton.setTitle("한/EN", for: .normal)
        localeButton.translatesAutoresizingMaskIntoConstraints = false
        localeButton.addTarget(self, action: #selector(toggleLocale), for: .touchUpInside)

        view.addSubview(codingRowStack)
        view.addSubview(nextKeyboardButton)
        view.addSubview(localeButton)

        let height = view.heightAnchor.constraint(equalToConstant: isPad ? 340 : 260)
        height.priority = .defaultHigh
        heightConstraint = height

        NSLayoutConstraint.activate([
            height,
            codingRowStack.topAnchor.constraint(equalTo: view.topAnchor, constant: 6),
            codingRowStack.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 8),
            codingRowStack.trailingAnchor.constraint(equalTo: view.trailingAnchor, constant: -8),
            codingRowStack.heightAnchor.constraint(equalToConstant: 36),
            nextKeyboardButton.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 8),
            nextKeyboardButton.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -8),
            localeButton.leadingAnchor.constraint(equalTo: nextKeyboardButton.trailingAnchor, constant: 12),
            localeButton.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -8),
        ])
    }

    private func updateLayoutForCurrentTraits(targetWidth: CGFloat) {
        let widePad = isPad && (traitCollection.horizontalSizeClass == .regular || targetWidth >= 700)
        codingRowStack.isHidden = !widePad
        heightConstraint?.constant = widePad ? 340 : (isPad ? 300 : 260)
    }

    @objc private func handleEscKey() {
        flushCommit()
        ctrlActive = false
        altActive = false
    }

    @objc private func handleTabKey() {
        flushCommit()
        textDocumentProxy.insertText("\t")
    }

    @objc private func toggleCtrlModifier() {
        ctrlActive.toggle()
    }

    @objc private func toggleAltModifier() {
        altActive.toggle()
    }

    @objc private func moveCursorLeft() {
        flushCommit()
        textDocumentProxy.adjustTextPosition(byCharacterOffset: -1)
    }

    @objc private func moveCursorRight() {
        flushCommit()
        textDocumentProxy.adjustTextPosition(byCharacterOffset: 1)
    }

    @objc private func handleUpArrow() {
        flushCommit()
        textDocumentProxy.adjustTextPosition(byCharacterOffset: -1)
    }

    @objc private func handleDownArrow() {
        flushCommit()
        textDocumentProxy.adjustTextPosition(byCharacterOffset: 1)
    }

    private func syncFieldPolicy() {
        guard let engine else { return }
        let proxy = textDocumentProxy
        let sensitive = proxy.isSecureTextEntry == true
        gauss_mobile_set_sensitive(engine, sensitive)

        let category: String
        switch proxy.keyboardType {
        case .URL:
            category = "url"
        case .emailAddress:
            category = "email"
        case .numberPad, .decimalPad, .phonePad:
            category = "number"
        default:
            category = "text"
        }
        category.withCString { gauss_mobile_set_category(engine, $0) }
    }

    @objc private func toggleLocale() {
        flushCommit()
        currentLocale = (currentLocale == "ko") ? "en" : "ko"
        _ = currentLocale.withCString { gauss_mobile_set_locale(engine, $0) }
    }

    func setLayout(_ layoutId: String) -> Bool {
        guard let engine else { return false }
        flushCommit()
        return layoutId.withCString { gauss_mobile_set_layout(engine, $0) }
    }

    func availableLocalesJSON() -> String? {
        guard let raw = gauss_mobile_list_locales() else { return nil }
        defer { gauss_mobile_string_free(raw) }
        return String(cString: raw)
    }

    func availableLayoutsJSON() -> String? {
        guard let raw = gauss_mobile_list_layouts() else { return nil }
        defer { gauss_mobile_string_free(raw) }
        return String(cString: raw)
    }

    func currentKeyRowsJSON(shifted: Bool) -> String? {
        guard let engine, let raw = gauss_mobile_key_rows(engine, shifted) else { return nil }
        defer { gauss_mobile_string_free(raw) }
        return String(cString: raw)
    }

    func handleTap(at point: CGPoint) {
        guard let engine else { return }
        syncFieldPolicy()
        let raw = gauss_mobile_tap(
            engine,
            Float(point.x),
            Float(point.y),
            Float(view.bounds.width),
            Float(view.bounds.height)
        )
        applyEvent(raw)
    }

    func handleKey(_ key: String) {
        guard let engine else { return }
        syncFieldPolicy()
        let raw = key.withCString { gauss_mobile_key(engine, $0) }
        applyEvent(raw)
    }

    func handleBackspace() {
        guard let engine else { return }
        applyEvent(gauss_mobile_backspace(engine))
    }

    func flushCommit() {
        guard let engine else { return }
        applyEvent(gauss_mobile_commit(engine))
    }

    private func applyEvent(_ raw: UnsafeMutablePointer<CChar>?) {
        guard let raw else { return }
        defer { gauss_mobile_string_free(raw) }
        let data = Data(String(cString: raw).utf8)
        guard let ev = try? JSONDecoder().decode(MobileEvent.self, from: data) else { return }

        let proxy = textDocumentProxy
        // Replace previous uncommitted preedit before inserting new commit/preedit.
        if activePreeditLength > 0 {
            for _ in 0..<activePreeditLength {
                proxy.deleteBackward()
            }
            activePreeditLength = 0
        }
        if ev.backspace {
            proxy.deleteBackward()
        }
        if !ev.commit.isEmpty {
            proxy.insertText(ev.commit)
        }
        if !ev.preedit.isEmpty {
            proxy.insertText(ev.preedit)
            activePreeditLength = ev.preedit.count
        }
    }
}
