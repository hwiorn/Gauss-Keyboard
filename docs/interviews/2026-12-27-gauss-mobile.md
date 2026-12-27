# Gauss Mobile (Android / iOS / iPadOS) Interview Record

- Date: 2026-12-27
- Scope: Gauss Keyboard Mobile (Android Google Play + Apple App Store iOS/iPadOS)
- Core Invariants: Pure-Rust MIT core (`crates/gauss-mobile-ffi`), zero C++ runtime (`libstdc++`/`libc++`), 16 KB Android ELF alignment, offline-first fail-closed privacy (`RequestsOpenAccess = false` default on iOS, `IME_FLAG_NO_PERSONALIZED_LEARNING` & password suppression on Android).

## Confirmed Grill-Me Round 1 Decisions

- **Q1 = A (Native-Grade Custom Canvas UI)**:
  - Render the keyboard surface via native 2D Canvas (`android.view.View.onDraw` on Android, `CoreGraphics` / `UIKit` custom view on iOS/iPadOS) instead of nested button grids.
  - Visual polish: rounded keycaps (`5–7dp` radius), `1dp` bottom shadow bevel, automatic Light/Dark system theme, staggered QWERTY with `1.5×` Shift & Backspace, top-right flick sub-labels, phone key-press magnifier popup, clean icon accessory bar + centered 3-slot suggestion bar, and tactile haptics.
- **Q2 = A (Android / Waydroid First, then iOS/iPadOS Parity)**:
  - Complete and verify Phase 1 end-to-end on Android (Waydroid x86_64 + CI APK), then bring the iOS/iPadOS Swift Canvas host to parity on the identical pure-Rust touch-stroke FFI.
- **Q3 = A (3-Phase Mobile Delivery)**:
  - **Phase 1**: Custom Canvas UI + raw touch-stroke FFI (`touch_down`/`touch_move`/`touch_up` + 4-slot rollover + dynamic hit-target/EMA) + swipe/glide with glowing trail & undo + OpenMoa 8-way drag & Cheonjiin/Naratgul real flick + spacebar trackpad & 2nd-finger selection + backspace drag-delete preview + sticky/hold/lock modifiers & key flick-up + candidate learning + responsive phone/tablet & split/floating/one-hand modes.
  - **Phase 2**: Mobile settings app + clipboard/emoji/snippets drawer + per-app profiles + offline persistence & secret-free cross-device backup/import.
  - **Phase 3**: Android `AudioRecord`/VAD + iOS container-app Live Activity/PiP handoff + `<= 25 MB` iOS extension RSS via App Group `mmap` + mobile P95 (`<= 30ms` tap, `<= 60ms` glide) & store submission readiness.
- **Q4 = A (iOS/iPadOS Voice Handoff)**:
  - Use a pre-activated container-app background audio session + App Group / Darwin Notification IPC + Live Activity/PiP so dictation runs without app-jumping while active, and gracefully hides/falls back when Full Access is off.
- **Q5 = A (iOS Memory Budget <= 25 MB via App Group `mmap`)**:
  - Keep all 43-locale layouts and 28 composers built-in to the lightweight core; load large AOSP/Mozc dictionaries via App Group `mmap` with on-demand per-locale activation so iOS extension RSS stays `<= 25 MB` (well below the 30–60 MB Jetsam ceiling).
- **Q6 = A (Separate Mobile Ledger & Allium Contract)**:
  - Keep the existing 71-ID Linux ledger (`docs/requirements/gauss.ledger.json`) untouched and maintain `docs/requirements/gauss-mobile.ledger.json` + `docs/requirements/2026-12-27-gauss-mobile.allium` as the canonical Mobile SSOT.

## Requirement Anchors

- {#req-mob-1} `REQ-MOB-1`: Native-grade custom Canvas UI, light/dark system theme, staggered QWERTY, flick sub-labels, phone magnifier popup, accessory/suggestion bar, haptics.
- {#req-mob-2} `REQ-MOB-2`: Raw multi-touch stroke FFI (`touch_down`/`touch_move`/`touch_up`), 4-slot rollover, per-key EMA + Bayesian dynamic hit-target expansion, 45% inner-core lock.
- {#req-mob-3} `REQ-MOB-3`: Continuous swipe/glide trajectory decoding with Canvas trail rendering, auto-spacing, and 1-tap backspace undo.
- {#req-mob-4} `REQ-MOB-4`: Native touch gestures for OpenMoa 8-way directional drag and Cheonjiin/Naratgul 1-stroke flicks.
- {#req-mob-5} `REQ-MOB-5`: Spacebar cursor trackpad and 2nd-finger continuous selection (`Shift+Arrow`) without aborting the primary stroke.
- {#req-mob-6} `REQ-MOB-6`: Backspace drag-left word-delete preview with cancel-on-drag-back and commit-on-release.
- {#req-mob-7} `REQ-MOB-7`: Sticky/hold/lock modifiers (`Shift`/`Ctrl`/`Alt`) and key flick-up secondary symbols/digits.
- {#req-mob-8} `REQ-MOB-8`: Centered 3-slot suggestion/conversion bar with candidate selection and personal frequency learning (suppressed in sensitive/private fields).
- {#req-mob-9} `REQ-MOB-9`: Responsive 3-tier form factors (Phone `<600dp`, Landscape `600-839dp`, Tablet/Waydroid `>=840dp` with coding row), Split/Floating/One-Hand postures, 43 locales & 28 layouts.
- {#req-mob-10} `REQ-MOB-10`: Mobile Settings host app (layout/locale preferences, gesture toggles, haptics/theme, voice register/format config).
- {#req-mob-11} `REQ-MOB-11`: In-keyboard Clipboard history, Emoji picker, and Snippets drawer (strictly suppressed in sensitive/password fields).
- {#req-mob-12} `REQ-MOB-12`: Per-app / per-category automatic profiles (`coding`, `url`, `email`, `chat`, `notes`) with manual override.
- {#req-mob-13} `REQ-MOB-13`: Offline local persistence and atomic, secret-free cross-device backup/import compatible with Gauss desktop.
- {#req-mob-14} `REQ-MOB-14`: Android on-device `AudioRecord` + VAD streaming dictation with Gauss-native voice register/format and 1-tap `원문복원`.
- {#req-mob-15} `REQ-MOB-15`: iOS/iPadOS container-app background audio + App Group / Darwin Notification IPC + Live Activity/PiP voice handoff with graceful fallback when Full Access is off.
- {#req-mob-16} `REQ-MOB-16`: Mobile performance, memory, and store compliance (`<= 25 MB` iOS extension RSS via App Group `mmap`, P95 `<= 30ms` tap / `<= 60ms` glide, 16 KB Android ELF alignment, zero C++ runtime, App Store 4.4.1 & Google Play API 35).
