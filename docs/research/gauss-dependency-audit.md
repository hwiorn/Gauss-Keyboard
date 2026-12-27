# Gauss 의존성·배포 전 감사 — DEV3

2026-12-27 · REQ-BASE-2/3, REQ-VOICE-2/6/8 · 기준 ca1ba96839628b2b0cbdb77f6a91d35c5e8a52bf, Ubuntu 24.04 x86_64, Cargo 1.101.0.

**판정: 제한적 확인.** 기본 및 GUI 빌드의 시작 경로에서 C++ 런타임 의존이 관찰되지 않았다. 실제 렌더러와 ASR을 포함한 출시 적합성은 아직 미확인이다.

## 빌드 그래프

고정 커밋의 임시 워크트리에서 아래 명령을 기본 및 GUI 구성에 실행했다. 루트 포함, 빌드·매크로 포함, 이름·버전·선언 기준 중복 제거 시 각각 27행과 438행이다. Cargo.lock 전체의 라이선스나 실제 번들 구성과 같지는 않다.

```sh
cargo tree --offline --locked --features gui --prefix none -f '{p}|{l}' | sed 's/ (\*)$//' | sort -u
cargo tree --offline --locked --features gui -i option-ext
cargo tree --offline --locked --features gui -i libloading
```

- [Cargo.toml](../../Cargo.toml): Wayland 및 Serde 계열, 선택형 gpui / gpui_platform 0.3.0. GUI → gpui_platform_linux → gpui_renderer_wgpu → zed-font-kit → dirs → dirs-sys → **option-ext 0.2.0 (MPL-2.0)**. 허용적 라이선스만을 기본값으로 둔 정책에서 예외 검토 대상이다. 출시 전 채택 조건·소스 제공·고지 사항을 검토하거나 해당 경로를 제거한 폰트 백엔드를 평가한다.
- self_cell 1.3.0은 Apache-2.0 OR GPL-2.0-only로 Apache 선택 가능성을 검토한다. encoding_rs 및 unicode-ident의 AND 조건, Unicode-3.0 데이터와 포함 폰트·사전은 각각 인벤토리와 고지를 검증한다. MIT 단일 표시만으로 끝내지 않는다.

## 실행 파일 관찰

기존 캐시 ELF를 검사했다. 기준 커밋에서 재빌드한 재현 증거는 아니다. SHA-256으로 대상을 구분한다.

|대상|SHA-256|직접 DT_NEEDED|
|---|---|---|
|기본 release|4ba08bbd2a1d622eaf9f10cf97bb25ab65ccabd72163a49a2c353a1a424c4a21|libgcc_s.so.1, libc.so.6, ld-linux-x86-64.so.2|
|GUI debug|f892475d079e09287a594bfd0678153e1dab745668cf116c3f676bc143d96411|기본 목록과 libxcb.so.1, libxkbcommon.so.0, libxkbcommon-x11.so.0, libm.so.6|

- readelf -d, ldd 및 LD_DEBUG=libs로 --version 실행을 검사했다. GUI의 추가 전이 라이브러리는 libXau, libXdmcp, libxcb-xkb, libbsd, libmd였다. 두 파일 모두 libstdc++/libc++가 관찰되지 않았고 readelf -Ws에서 GLIBCXX, CXXABI, __gxx_personality, __cxa_throw 표식은 0개였다. libgcc_s는 libstdc++와 다르다. 심볼 부재는 정적 C++ 코드 부재의 증명이 아니다.
- libloading 0.8.9 역경로: ash/Vulkan, khronos-egl, wgpu-hal, dlib 경유 wayland-sys·fontconfig. 이들은 동적 로딩의 가능성이지 실제 로드 목록이 아니다. 원격에 실제 그래픽 세션을 붙이지 않았다. 외부 KWin은 다른 프로세스다. 반대로 OS 제공 드라이버라도 Gauss 프로세스 내부로 로드되면 별도 분류 후 C++ 제약을 재검토한다.
- [src/voice.rs](../../src/voice.rs)는 모델 식별자, PCM 버퍼와 세션·인식 이벤트 정책을 제공한다. 이 커밋의 Cargo 그래프에 실추론용 Cohere 또는 Silero 실행기가 확인되지 않았다. ASR에 대한 합격 판정은 불가하다.

## 다음 검사

1. 두 아키텍처의 실제 배포 빌드에서 기능 목록과 해시를 고정하고 링크 맵, 네이티브 정적 라이브러리와 런타임 로드 목록을 비교한다.
2. Bazzite·Surface 실기에서 --preview, --keyboard, --settings의 창 렌더링과 글꼴 사용 후 해당 PID의 /proc/PID/maps에서 공유 객체 이름만 수집한다. Mesa·LLVM 등 드라이버로 인한 런타임 의존도 기록한다. 입력 문자열과 음성은 저장하지 않는다.
3. Rust 전용 CPU 추론 후보를 별도 실험으로 비교한다. 양자화 연산 지원과 CPU 정확도·지연, Silero VAD 구간, 모델 로드 전후 라이브러리를 확인한다. C++를 정적 링크하거나 별도 배포 서비스에 숨기는 방식은 대안이 아니다. 모델 가중치와 실행기 권리·고지는 각각 검토한다.
