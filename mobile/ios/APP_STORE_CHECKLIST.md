# Gauss Keyboard — Apple App Store Checklist (iOS / iPadOS)

## 1. App Store Review Guideline 4.4.1 (Keyboard Extensions)
- **Next Keyboard (Globe) button**: `KeyboardViewController` gates `nextKeyboardButton.isHidden = !needsInputModeSwitchKey` and wires `handleInputModeList(from:with:)`.
- **Full functionality without Open Access**: `Info.plist` sets `RequestsOpenAccess = false` and `IsASCIICapable = true`. All 43 locales, Hangul/OHI composition, dynamic hit-target expansion, and CJK conversion run 100% offline inside the extension.
- **No network or private-field leakage**: `isSecureTextEntry == true` immediately calls `gauss_mobile_set_sensitive(engine, true)`, disabling LM hit-target expansion, suggestions, and per-key calibration.

## 2. Memory Budget (iOS Jetsam: 30–60 MB Extension Cap)
- `gauss-mobile-ffi` compiles with `default-features = false` (zero GPUI, zero Wayland/X11, zero C++ runtime).
- Dictionaries are lazy-loaded per active locale only (`LanguageEngine::for_locale`), keeping active extension RSS well below the iOS keyboard extension Jetsam limit.
- Verify peak memory in Xcode Instruments (Allocations & VM Tracker) on physical iPhone/iPad before submission.

## 3. Voice Dictation Handoff (Container App)
- iOS keyboard extensions cannot access the microphone directly without container-app handoff.
- When voice dictation is requested, hand off to the containing Gauss Keyboard app via App Group + URL scheme (only after explicit user consent and never in `isSecureTextEntry` fields).

## 4. Build & Submission
- Run `mobile/ios/scripts/build-xcframework.sh` on macOS with Xcode to generate `GaussMobileFFI.xcframework` (`aarch64-apple-ios` + `aarch64-apple-ios-sim`).
- Include `LICENSE` (MIT) and `LEXICON_NOTICES` (CLDR, Tatoeba, IPAdic, Mozc BSD-3-Clause, AOSP LatinIME Apache-2.0) in the container app's About/Licenses screen.
