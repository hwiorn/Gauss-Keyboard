# Gauss Keyboard — Google Play Checklist (Android)

## 1. Target API & 16 KB ELF Page-Size Requirement
- `build.gradle.kts` targets `compileSdk = 35`, `targetSdk = 35`, `minSdk = 26`, and sets `jniLibs.useLegacyPackaging = false`.
- `mobile/android/scripts/build-android-libs.sh` enforces `-C link-arg=-Wl,-z,max-page-size=16384` for both `arm64-v8a` and `x86_64` to meet Google Play's mandatory 16 KB page-size alignment policy.
- Verify alignment with `readelf -l libgauss_mobile_ffi.so | grep LOAD` (`Align 0x4000` / 16384).

## 2. Privacy & Incognito / Password Compliance
- `GaussInputMethodService.onStartInputView` inspects `EditorInfo.inputType` (all password variations) and `EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING` and calls `GaussNative.setSensitive(handle, true)`, disabling LM hit-target expansion, suggestions, and per-key calibration.
- `android:allowBackup="false"` prevents Android cloud backup from copying local user dictionaries or settings without explicit user action.
- Zero `INTERNET` permission required for core offline typing.

## 3. Zero C++ Runtime & Attribution
- `libgauss_mobile_ffi.so` is pure Rust (no `libc++_shared.so` or `libstdc++`).
- Bundle `LICENSE` (MIT) and `LEXICON_NOTICES` (CLDR, Tatoeba, IPAdic, Mozc BSD-3-Clause, AOSP LatinIME Apache-2.0) in the app's Settings → Licenses screen.
