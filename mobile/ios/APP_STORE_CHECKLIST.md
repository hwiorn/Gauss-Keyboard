# Apple App Store (iOS / iPadOS) Checklist for Gauss Keyboard

## App Store Review Guideline 4.4.1 (Custom Keyboards)
- [x] **Globe / Next Keyboard button** wired to `advanceToNextInputMode()` and gated on `needsInputModeSwitchKey` (`GaussKeyboardCanvasView.swift` + `KeyboardViewController.swift`).
- [x] **Works without Full Access** (`RequestsOpenAccess = false` in `GaussKeyboardExtension/Info.plist`): all 43 locales, 28 layouts, Hangul/CJK composition, swipe decoding, OpenMoa 8-way drag, Spacebar cursor trackpad, and dynamic hit-target expansion run offline inside the extension.
- [x] **Secure text fields respected**: `textDocumentProxy.isSecureTextEntry == true` calls `gauss_mobile_set_sensitive(engine, true)`, disabling LM hit expansion, suggestions, personal learning, and voice handoff.
- [x] **iPhone & iPadOS adaptive UI**: `GaussKeyboardCanvasView` adapts row heights (42pt iPhone / 56pt iPad), staggered QWERTY rows, left/right Shift, iPad coding strip (`Esc`, `Tab`, arrows), and Docked/Split thumb islands.
- [x] **Zero C++ runtime**: `libgauss_mobile_ffi.a` is 100% pure Rust (MIT), zero `libc++` / `libstdc++` dependencies.

## Jetsam Memory Budget & App Group IPC
- [x] **App Group container (`group.com.gausskeyboard.shared`)**: `KeyboardViewController` wires the shared container path into `gauss_mobile_set_data_dir` so large dictionaries and personal data stay outside the extension heap (target `<= 25 MB` RSS to stay well under iOS's 30–60 MB Jetsam ceiling).
- [x] **Container-app voice handoff (`GaussApp/GaussApp.swift`)**: `AVAudioEngine` capture runs inside the container app (with `NSMicrophoneUsageDescription` and `UIBackgroundModes = audio`), delivering transcripts to the extension via App Group + Darwin Notification IPC (`com.gausskeyboard.voice.transcript`), strictly hidden when `!hasFullAccess || isSecureTextEntry`.

## Required on Apple Hardware (macOS + Xcode)
> **Note**: Linux cannot compile UIKit/SwiftUI frameworks or sign iOS IPA bundles. The following steps **must** be executed on macOS with Xcode installed before App Store submission:
- [ ] Run `mobile/ios/scripts/build-xcframework.sh` to build `GaussMobileFFI.xcframework` (`aarch64-apple-ios` + `aarch64-apple-ios-sim`).
- [ ] Open/create the Xcode workspace linking `GaussApp` + `GaussKeyboardExtension` + `GaussMobileFFI.xcframework` with App Group entitlement `group.com.gausskeyboard.shared`.
- [ ] Verify Swift compilation (`xcodebuild`), iPhone/iPad Simulator rendering (Light/Dark + Split/Docked), and real-device Instruments RSS (`<= 25 MB`).
- [ ] Configure App Privacy nutrition labels ("Data Not Collected"), archive, sign, and submit via TestFlight / App Store Connect.
