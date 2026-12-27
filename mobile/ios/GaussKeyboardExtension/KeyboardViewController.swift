import UIKit
import GaussMobileFFI

private struct MobileEvent: Decodable {
    let commit: String
    let preedit: String
    let backspace: Bool
    let suggestions: [String]
}

/// Thin UIKit host for the pure-Rust Gauss mobile keyboard core.
/// Operates fully offline with RequestsOpenAccess = false.
final class KeyboardViewController: UIInputViewController {
    private var engine: OpaquePointer?
    private let nextKeyboardButton = UIButton(type: .system)
    private let localeButton = UIButton(type: .system)
    private var currentLocale = "ko"
    private var activePreeditLength = 0

    override func viewDidLoad() {
        super.viewDidLoad()
        engine = gauss_mobile_new()
        _ = currentLocale.withCString { gauss_mobile_set_locale(engine, $0) }
        setupControls()
    }

    deinit {
        gauss_mobile_free(engine)
        engine = nil
    }

    override func viewWillLayoutSubviews() {
        super.viewWillLayoutSubviews()
        // App Store Guideline 4.4.1: Globe / Next Keyboard button must be gated on needsInputModeSwitchKey.
        nextKeyboardButton.isHidden = !needsInputModeSwitchKey
    }

    override func textDidChange(_ textInput: UITextInput?) {
        super.textDidChange(textInput)
        syncFieldPolicy()
    }

    private func setupControls() {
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

        view.addSubview(nextKeyboardButton)
        view.addSubview(localeButton)
        NSLayoutConstraint.activate([
            nextKeyboardButton.leadingAnchor.constraint(equalTo: view.leadingAnchor, constant: 8),
            nextKeyboardButton.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -8),
            localeButton.leadingAnchor.constraint(equalTo: nextKeyboardButton.trailingAnchor, constant: 12),
            localeButton.bottomAnchor.constraint(equalTo: view.bottomAnchor, constant: -8),
        ])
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
