# Gauss Keyboard | 소스 조사와 의사결정 원장 안내

2026-12-27 · GAUSS-REQ-1 · [인터뷰 71건](../interviews/2026-12-27-gauss.md) · [원장](../requirements/gauss.ledger.json)

**제안: 첫 실험은 Bazzite에서 포커스를 유지한 한글 조합과 Ctrl 조합키를 같은 창에 보내는 것이다.** 화면을 그리는 기능과 OS 입력기로 동작하는 기능은 별개다. 이 경로가 막히면 언어 모델 성능과 무관하게 코딩과 받아쓰기가 모두 막힌다.

원장은 사용자 결정이며 아래 기술 선택은 후보이다. 원장 안의 tests/acceptance 경로·관찰 절차는 미래 검증 설계로, 구현·테스트 통과·라이선스 승인 증거가 아니다. 제품 구현 및 Allium 계약은 이 조사 범위 밖이다.

## 소스를 확인한 7개 프로젝트
고정 커밋의 매니페스트·소스·테스트를 읽었다. 테스트 실행, 전체 전이 의존성의 바이너리 분석, 상용 배포 권리 검토는 하지 않았다.

### 터치·언어 (REQ-LANG-4~11, REQ-LAY-3)
- **wmkeyboard — Rust 이식보다 추출 가능성 우선.** [MIT wm-engine](https://github.com/wasi-master/wmkeyboard/blob/7461887b7834f24eefc0c5cddeca353eba6bdfa0/native/wm-engine/Cargo.toml)은 publish=false이고 JNI가 분리된다. ICU4X·Serde·miniz_oxide와 내장 문법 자원 경계를 확인해야 한다. [디코더](https://github.com/wasi-master/wmkeyboard/blob/7461887b7834f24eefc0c5cddeca353eba6bdfa0/native/wm-engine/src/glide/mod.rs)는 사전 트라이에서 유망 경로를 우선 탐색하며 개인 궤적을 받는다. [빈도 테스트](https://github.com/wasi-master/wmkeyboard/blob/7461887b7834f24eefc0c5cddeca353eba6bdfa0/native/wm-engine/tests/glide_freq_weight.rs)는 QWERTY 기준이다. [FUTO 가중치](https://github.com/wasi-master/wmkeyboard/blob/7461887b7834f24eefc0c5cddeca353eba6bdfa0/app/src/main/assets/licenses/futo-swipe-weights.txt)는 별도 조건이므로 함께 가져오지 않는다.
- **libswipetype — 비교 기준만.** Apache-2.0이지만 [코어](https://github.com/libswipetype/libswipetype/blob/b4d2f26319b3aba6f184c9a9fae0af8d2dcbeeae/swipetype-core/CMakeLists.txt)는 C++17이다. [DTW 거리와 빈도 합산](https://github.com/libswipetype/libswipetype/blob/b4d2f26319b3aba6f184c9a9fae0af8d2dcbeeae/swipetype-core/src/GestureEngine.cpp#L260-L277), [이상 경로의 바이트 단위 순회](https://github.com/libswipetype/libswipetype/blob/b4d2f26319b3aba6f184c9a9fae0af8d2dcbeeae/swipetype-core/src/IdealPathGenerator.cpp#L125-L141)를 구분한다. UTF-8 한글은 자모→키 경로가 별도로 필요하다. [빈 궤적·잡음·배열 변경 테스트](https://github.com/libswipetype/libswipetype/blob/b4d2f26319b3aba6f184c9a9fae0af8d2dcbeeae/swipetype-core/tests/GestureEngineTest.cpp#L87-L201)의 50ms는 Gauss의 종단 지연과 다르다.
- **unim — 한글 코어만 후보.** [Rust MIT 엔진](https://github.com/from104/unim/blob/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/Cargo.toml#L10-L22)과 [3-90 사용자 배열 동등성 검사](https://github.com/from104/unim/blob/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/tests/user_layout_engine.rs#L51)를 참고한다. [한자 BSD·이모지 Unicode 데이터](https://github.com/from104/unim/blob/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/NOTICE#L10-L30)는 별도 고지 대상이다. [선택 ASR 경로](https://github.com/from104/unim/blob/6137fdee8b795bb0b7e8b1594e1ad2a1abac5749/unim-asr/Cargo.toml#L19-L36)의 transcribe-cpp 및 sherpa/ONNX 정적 링크는 제외 검토한다. Fcitx5 없이 내장·편집·복원 배열의 자모 조합 및 삭제 결과를 비교한다.

### Linux와 화면 (REQ-BASE-3~6, REQ-OS-1~6, REQ-VOICE-12)
- **GPUI** [Apache-2.0](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui/Cargo.toml). [KeyboardInteractivity::None](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui/src/platform/layer_shell.rs#L41-L56)은 키보드 포커스를 받지 않는다. 기본은 OnDemand다. [text-input-v3 클라이언트](https://github.com/zed-industries/gpui/blob/dae5f99965b8da7f845223060411f6ad9058de72/crates/gpui_platform_linux/src/linux/wayland/client.rs#L58-L64)는 입력 받는 앱 쪽이지 입력기 등록 증거가 아니다. 레이어 지원과 터치 전달·예약 영역·상단 분할을 따로 검증한다.
- **Plasma Keyboard** [GPL 계열 입력 플러그인](https://github.com/KDE/plasma-keyboard/blob/00cc0fa168743e57b2ae7149367ffd19f47572f3/src/inputplugin.cpp#L50-L100)의 preedit/commit과 [KWin 보조키 경로](https://github.com/KDE/plasma-keyboard/blob/00cc0fa168743e57b2ae7149367ffd19f47572f3/src/kwinfakeinput.cpp#L116-L145)는 구별된다. [한글 테스트](https://github.com/KDE/plasma-keyboard/blob/00cc0fa168743e57b2ae7149367ffd19f47572f3/autotests/textcomposers/hangultextcomposertest.cpp)에서 기본 조합·삭제·Shift 자모·라틴 전환을 비교 항목으로만 가져온다. 소스 복제 제외.
- **wayland-rs** [기본 Rust 백엔드와 client_system](https://github.com/Smithay/wayland-rs/blob/daec126cd569882c96e59b0579bf3bf3de9f221f/wayland-backend/src/lib.rs#L6-L22). [v1](https://github.com/Smithay/wayland-rs/blob/daec126cd569882c96e59b0579bf3bf3de9f221f/wayland-protocols/src/wp.rs#L209), [v2 및 virtual-keyboard](https://github.com/Smithay/wayland-rs/blob/daec126cd569882c96e59b0579bf3bf3de9f221f/wayland-protocols-misc/src/lib.rs#L68-L98), [KWin fake-input](https://github.com/Smithay/wayland-rs/blob/daec126cd569882c96e59b0579bf3bf3de9f221f/wayland-protocols-plasma/src/lib.rs#L54)이 별개다. [전역 객체·버전 테스트](https://github.com/Smithay/wayland-rs/blob/daec126cd569882c96e59b0579bf3bf3de9f221f/wayland-tests/tests/client_globals_helpers.rs#L89-L181)를 참고해 등록·제거·권한 거부 시 실제 기능을 나눠 확인한다.
- **wkeys** [MIT GTK4·Relm4·xkbcommon 의존](https://github.com/ptazithos/wkeys/blob/13ceae730f2433f3ac398224dafa539ae55d3f54/wkeys/Cargo.toml#L13-L29), [seat 등록](https://github.com/ptazithos/wkeys/blob/13ceae730f2433f3ac398224dafa539ae55d3f54/wkeys/src/native/session.rs#L38-L85), [보조키 잠금](https://github.com/ptazithos/wkeys/blob/13ceae730f2433f3ac398224dafa539ae55d3f54/wkeys/src/native/virtual_keyboard.rs#L46-L110). 일반 Rust 테스트 표식을 찾지 못했다. UI 도입 대신 누르는 도중 장치 제거·포커스 이동 시 키 고착 여부를 검증한다.

## 비교 자료와 회귀 시나리오
|근거|원장 연결 및 관찰|
|---|---|
|[Maliit 라이선스](https://github.com/maliit/keyboard/blob/cbb0bbfa67354df76c25dbc3b1ea99a376fd15bb/README.md) · [한글 파서](https://github.com/maliit/keyboard/blob/cbb0bbfa67354df76c25dbc3b1ea99a376fd15bb/plugins/ko/qml/keys/parser.js)|BASE: 결합물 LGPL-3.0-only, 파일별 상이. 포크와 이력·코드 분리.|
|[KDE 525068](https://bugs.kde.org/show_bug.cgi?id=525068) → [519481](https://bugs.kde.org/show_bug.cgi?id=519481)|DIST: 배포판 기본값이 있어도 선택→재로그인→재부팅→복원 동작 확인. 중복 보고이며 현 버전 재현 주장이 아님.|
|Maliit [182](https://github.com/maliit/keyboard/issues/182) · [50](https://github.com/maliit/keyboard/issues/50) · [194](https://github.com/maliit/keyboard/issues/194)|OS·LAY: 숨긴 뒤 수동 호출, 브라우저 포커스, 패널·배율 변경 후 화면 밖 배치 점검.|
|[Squeekboard](https://world.pages.gitlab.gnome.org/Phosh/squeekboard/layouts.html) · [Phosh OSK](https://manpages.debian.org/testing/phosh-osk-stub/phosh-osk-stub.1.en.html) · [wvkbd](https://github.com/jjsullivan5196/wvkbd)|OS: URL·PIN·터미널 힌트와 넓은 배열, 키 전용 경로에서 조합·문맥 손실 점검.|
|[Unexpected](https://github.com/Julow/Unexpected-Keyboard) · [FlorisBoard](https://github.com/florisboard/florisboard) · [AnySoftKeyboard](https://github.com/AnySoftKeyboard/AnySoftKeyboard) · [HeliBoard](https://github.com/HeliBorg/HeliBoard) · [azooKey](https://github.com/azooKey/azooKey)|KEY·UI: 플릭/스와이프 오판, 테마·제스처, 변환 후보 취소를 비교. 외부 플러그인 실행은 제외.|
|[OHI](https://ohi.pat.im/) · [Kotoshu](https://github.com/kotoshu/kotoshu) · [한국어 ET5](https://huggingface.co/j5ng/et5-typos-corrector)|LANG: 옛 배열까지 목록화하고 자모·어절·혼합어 후보를 따로 평가. 한국어 모델만으로 다국어 동등성이 입증되지는 않는다.|
|[Cohere Nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano) · [OpenLess](https://github.com/Open-Less/openless) · [Typeless](https://www.typeless.com/help/quickstart/dictate) · [Omarchy](https://github.com/omacom/omarchy/blob/quattro/manual/11-text-extraction-dictation.md)|VOICE·AI: 450M·14개 언어 모델의 양자화와 순수 Rust CPU 실행은 미확인. 앱별 문체, 단축키와 녹음 표시를 비교한다.|

## 구현 전에 풀 문제 (제품 승인이나 실행 허가 아님)
1. Bazzite KDE Wayland → Surface에서 앱 입력란, 브라우저, 터미널, XWayland별 조합·단축키·포커스 상실을 시험한다. 원래 대상 보장이 없으면 자동 삽입 대신 60초 메모리 복구 규칙을 적용한다.
2. 양자화 음성/VAD·GPUI는 빌드 기능 트리, 정적 링크 지도, 실행 중 로드 라이브러리까지 본다. MIT 표기나 Rust API만으로 C++ 비의존 판정 금지. 언어팩·가중치별 출처와 재배포 조건을 따로 기록한다.
3. 두 장비에서 각각 터치→앱 표시 P95 ≤30ms, 터치→기본 후보 표시 P95 ≤60ms. 화면 주사율·샘플 수·콜드/웜·백그라운드 추론·절전 조건을 나눠 측정한다. 언어별 정답셋·교정 오류 허용치와 Surface 세부 사양은 미정이다.
4. **채널 목표와 출시 조건 구별:** macOS Homebrew 등록은 목표이나 macOS 전체 입력기 범위는 미정. 자체 tap·apt/dnf 저장소와 공식 저장소 승인 중 어디까지 출시 조건인지 미정. 잠금·로그인 지원은 확정, 데스크톱별 시스템 등록 및 권한은 실증 필요. 패키지 등록이나 외부 공개는 하지 않았다.
