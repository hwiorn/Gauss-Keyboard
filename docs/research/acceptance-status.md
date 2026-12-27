# Gauss DEV7+DEV8 수용 증거 추적표

[결정표](../interviews/2026-12-27-gauss.md)의 71개 항목은 모두 공식 검토 기준에 따라 추적한다. ‘부분’은 관련 자동 테스트 선언과 검증 근거가 연결되었으나 실기·라이브 환경 확인이 남았음을 뜻한다. ‘공백’은 해당 관찰을 뒷받침할 자동 테스트를 아직 연결하지 못했다는 뜻이다. 소스는 출발점이며 완전한 실기 검증을 의미하지 않는다.

DEV7(`28dbbb50`) + DEV8(`2004c2e9`, `a2ab93e4`) 기준. 43개 로케일 라이선스 사전·랭킹·CJK IME 변환·OHI 14종(`3-2011`/`3-2012`)·GlobalShortcuts 포털 동의 게이트·설정 크로스디바이스 무비밀 전송·360×300 소형 경계 수렴(`nested.py compact`)·단조 음성 상태 전이·영어 자동 띄어쓰기·2번째 손가락 선택·V1 단어 삭제/복원·세션 공존/잠금 제한을 자동 테스트로 검증했다. 원격 CPU와 루프백 시험은 실기 검증이 아니다. KWin `edit`/`select` 보조키 전달(`nested.py edit`/`select`), Surface 태블릿 실기, ARM64 실기, 라이브 SDDM/KScreenLocker, 라이브 Fcitx5 물리 데스크톱 공존, GitHub Actions 러너 드라이런, Q8 CPU 무가속 벤치마크(`REQ-PERF-3`), 고속 광학 지연 측정은 남아 있다. 참조 검사는 저장소 루트에서 `python3 -I tests/acceptance_trace.py`로 한다.

|ID|상태|소스|테스트 선언|관찰 범위|남은 확인|
|---|---|---|---|---|---|
|REQ-BASE-1|부분|Cargo.toml|tests/distribution_audit.py::test_independent_mit|독립 MIT 검사|포크 이력 검토|
|REQ-BASE-2|부분|LICENSE|tests/release_workflow.py::test_attribution_files_follow_vendor|고지 포함 검사|의존 데이터 전체 감사|
|REQ-BASE-3|부분|scripts/audit-distribution.py|tests/distribution_audit.py::test_no_cpp|의존성 거부 정책|정적·동적 전체 바이너리|
|REQ-BASE-4|부분|src/desktop.rs|src/desktop.rs::keyboard_does_not_take_focus|포커스 옵션|Surface 실측|
|REQ-BASE-5|부분|src/runtime.rs|src/runtime/flow.rs::physical_key_flushes_pending_composition_and_hides_unless_pinned|독립 한글 조합·물리키 조합 비움|라이브 Fcitx5 물리 데스크톱 공존|
|REQ-BASE-6|공백|src/desktop.rs|-|KWrite에서 q 확인|Surface 실기·코드 편집 전 과정|
|REQ-OS-1|부분|src/platform.rs|src/platform.rs::reports_protocols_independently_and_only_by_exact_name|프로토콜 구분|다른 셸 실증|
|REQ-OS-2|부분|src/runtime.rs|src/runtime/flow.rs::physical_key_flushes_pending_composition_and_hides_unless_pinned|물리키 숨김·조합 비움·고정 예외|물리 장치 실기 검증|
|REQ-OS-3|부분|src/runtime.rs|src/runtime/system_tests.rs::hide_when_attached_propagates_immediately_while_manual_show_works|연결 억제 즉시 반영·수동 호출|실제 데스크톱 핫플러그|
|REQ-OS-4|부분|src/settings.rs|tests/cli.rs::explicit_profile_scopes_layout_dictionary_and_pack|프로필 범위|자동 감지|
|REQ-OS-5|부분|src/runtime.rs|src/runtime.rs::code_and_private_fields_do_not_rewrite_literals|원문 유지|들여쓰기 실기|
|REQ-OS-6|부분|src/runtime/system.rs|src/runtime/system_tests.rs::greeter_locked_session_allows_basic_typing_and_blocks_personal_state|잠금 기본 입력 허용·개인화/디스크 차단|라이브 SDDM/KScreenLocker|
|REQ-KEY-1|부분|src/keyboard.rs|src/keyboard.rs::independent_top_rows_and_suggestion|행 분리|회전 시 위치|
|REQ-KEY-2|부분|src/desktop.rs|src/desktop.rs::compact_layer_bounds_retry_until_converged|360×300 소형 경계 수렴·제출 제한|실제 단축키·Surface 실기|
|REQ-KEY-3|부분|src/keyboard.rs|src/keyboard.rs::modifiers_and_drag_have_bounded_lifetimes|상태 수명|KWin `nested.py edit` 보조키 전달 제한|
|REQ-KEY-4|부분|src/keyboard/pointer.rs|src/keyboard/pointer.rs::space_moves_are_incremental_and_dragged_chord_is_transient|드래그|KWin `nested.py edit`/`select` 보조키 전달|
|REQ-KEY-5|부분|src/keyboard/pointer.rs|src/keyboard/pointer.rs::tap_flick_and_long_press_are_exclusive|길게 누르기|플릭 오판율|
|REQ-KEY-6|부분|src/keyboard/pointer.rs|src/keyboard/pointer.rs::secondary_touch_on_spacebar_selects_continuously_without_aborting_stroke|2번째 접촉 연속 Shift+Arrow 선택 단위 검증|KWin `nested.py select`·멀티터치 실기|
|REQ-KEY-7|부분|tests/wayland_v1.rs|tests/wayland_v1.rs::v1_word_delete_undo_and_fail_closed_modifier_boundary|V1 단어 삭제·미리보기·Undo 및 fail-closed 경계|실제 편집기 장기 실증|
|REQ-KEY-8|부분|src/settings.rs|src/settings/tests.rs::space_and_theme_roundtrip|스페이스 설정 왕복|다른 제스처 실기|
|REQ-LAY-1|부분|src/desktop.rs|src/desktop.rs::compact_layer_bounds_retry_until_converged|360×300 소형 경계·배치 비겹침(`nested.py compact`)|전환 버튼·회전 실기|
|REQ-LAY-2|부분|src/keyboard.rs|src/keyboard.rs::split_panels_move_resize_and_return|분할 이동|상단 독립 터치|
|REQ-LAY-3|부분|src/keyboard.rs|src/keyboard.rs::split_panels_move_resize_and_return|모드 복귀|통합 패드 글라이드|
|REQ-LANG-1|부분|src/dictionary.rs|tests/ranking.rs::isolated_nfc_and_swipe|43개 로케일 라이선스 사전·랭킹·CLDR(`tests/cldr_lexicons.py`)|언어별 실기 품질|
|REQ-LANG-2|부분|src/language.rs|tests/cli_languages.rs::importing_merging_and_deleting_require_explicit_destructive_intent|오프라인 사전 가져오기/병합/삭제·원자성|실기 오프라인 배포|
|REQ-LANG-3|부분|src/conversion.rs|tests/conversion_ime.rs::lexical_selection|일본어·중국어(Pinyin/Chewing) 정적 변환 IME|장문 문맥 실기|
|REQ-LANG-4|부분|src/layouts.rs|tests/layouts_ohi8.rs::modern_designs_distinguish_vowels_and_finals|OHI 14종(`3-2011`/`3-2012`)·선언형 팩 검증|나머지 OHI 변형 실기|
|REQ-LANG-5|부분|src/language.rs|src/language.rs::swipe_supports_eojeol_repetition_and_noise|어절 인식|조사·어미 확장|
|REQ-LANG-6|부분|src/language.rs|tests/ranking.rs::localized_case_and_punctuation|다국어 대소문자·문장부호·식별자 억제|전체 언어쌍 실기|
|REQ-LANG-7|부분|src/runtime/dispatch.rs|src/runtime/flow.rs::english_auto_spacing_punctuation_collapse_and_non_spaced_suppression|영어 자동 띄어쓰기·문장부호 정리·글라이드 복원|실제 편집기 실증|
|REQ-LANG-8|부분|src/runtime.rs|src/runtime.rs::stale_corrections_never_modify_the_next_word_or_another_field|지연 교정|즉시 취소 실기|
|REQ-LANG-9|부분|src/keyboard/touch.rs|src/keyboard/touch.rs::learning_is_bounded_and_does_not_overwrite_geometry|판정 보정|기기별 분리|
|REQ-LANG-10|부분|src/language.rs|src/language.rs::personal_frequency_and_private_suppression|빈도 억제|저장 최소화|
|REQ-LANG-11|부분|src/language/correction.rs|tests/language_models.rs::profile_selects_only_local_confident_model_and_fails_back_to_baseline|로컬 모델과 기본 경로|언어별 품질|
|REQ-VOICE-1|부분|src/desktop/dictation.rs|src/desktop/dictation.rs::setup_and_preview_never_record|첫 녹음 금지|다운로드 GUI|
|REQ-VOICE-2|부분|src/voice/local.rs|tests/cli.rs::corrupt_model_import_fails_without_exposing_path|손상 모델 거부|기본 모델 교체|
|REQ-VOICE-3|부분|src/runtime/shortcut.rs|tests/shortcut_portal.rs::session_hotkey_consent_revoke_disable_and_voice_off|GlobalShortcuts 포털 동의/철회/비활성화 및 private D-Bus 검증|실제 데스크톱 포털 실기|
|REQ-VOICE-4|부분|src/runtime/shortcut.rs|tests/shortcut_portal.rs::session_hotkey_consent_revoke_disable_and_voice_off|마스터 음성 끄기(진입점·단축키·활성 캡처 취소)|실제 마이크 녹음 중단 실기|
|REQ-VOICE-5|부분|src/voice/worker.rs|src/voice/worker_tests.rs::poll_enforces_monotonic_phases_and_resets_on_completion|단조 음성 단계(Loading→Recording→Recognizing)·취소|실제 로딩 UI 실기|
|REQ-VOICE-6|부분|src/voice.rs|src/voice/tests.rs::cold_audio_cancel_and_unload|메모리 해제|양자화 모델 RSS|
|REQ-VOICE-7|부분|src/desktop/dictation.rs|src/desktop/dictation.rs::stage_transitions_never_regress|지연 Recording/Loading 역행 차단·확정 중복 억제|실시간 마이크 실기|
|REQ-VOICE-8|부분|src/voice.rs|src/voice/tests.rs::segmented_and_simulated|구간 분리|실제 음성 VAD|
|REQ-VOICE-9|부분|src/voice.rs|src/voice/tests.rs::segmented_and_simulated|모의 인식|미확정 표시|
|REQ-VOICE-10|부분|src/voice.rs|src/voice/tests.rs::scoped_memory_and_style|교정 범위|자동 수정 기억|
|REQ-VOICE-11|부분|src/voice.rs|src/voice/tests.rs::scoped_memory_and_style|문체 정책|장문 처리|
|REQ-VOICE-12|부분|src/voice.rs|src/voice/tests.rs::focus_change_never_retargets|대상 보존|원래 앱 마지막 삽입|
|REQ-VOICE-13|부분|src/voice/worker.rs|src/voice/worker_tests.rs::recovery_and_privacy|복구 정책|실제 잠금과 만료|
|REQ-AI-1|부분|src/voice.rs|src/voice/provider_tests.rs::endpoint_policy|제공자 제한|기능별 동의|
|REQ-AI-2|부분|src/voice.rs|src/voice/provider_tests.rs::payload_context_and_abort|문맥 취소|전체 입력란 허용 경계|
|REQ-AI-3|부분|src/backend.rs|src/backend.rs::unknown_or_private_content_is_sensitive|민감 분기|OTP 실제 전송 금지|
|REQ-AI-4|부분|src/voice.rs|src/voice/provider_tests.rs::local_only_no_redirect_or_retry|루프백 재시도 금지|실패 경로 추가|
|REQ-UI-1|부분|src/desktop/prefs.rs|src/desktop/prefs.rs::profile_restore_and_voice_navigation|설정 이동|독립 창 연동|
|REQ-UI-2|부분|src/settings.rs|src/settings/tests.rs::editor_round_trip_and_private_backup|편집 왕복|시각 편집|
|REQ-UI-3|부분|src/settings.rs|src/settings/tests.rs::declarative_pack_is_validated_before_mutation|팩 검증|전체 유형|
|REQ-UI-4|부분|src/settings.rs|src/settings/tests.rs::space_and_theme_roundtrip|테마 저장|시스템 동기화|
|REQ-UI-5|부분|src/settings.rs|src/settings/tests.rs::history_opt_in_pin_and_expiry|고정·만료|민감 필드|
|REQ-UI-6|부분|src/settings.rs|src/settings/tests.rs::private_atomic_files_and_recent_tools|최근 항목|기호 검색|
|REQ-UI-7|부분|src/settings.rs|tests/settings_transfer.rs::cross_device_backup_roundtrip_and_dictionary_scope|크로스디바이스 백업·복원·비밀/동의 제거·원자적 거부|실기 기기 간 전송|
|REQ-PERF-1|부분|scripts/measure_display.py|tests/display_gate.py::test_limit_and_nearest_rank|임계치 판정·CLI P95 3.3ms(합성)|고속 광학 지연 측정(두 장비 P95 30ms)|
|REQ-PERF-2|부분|scripts/measure_display.py|tests/display_gate.py::test_missing_trial_above_minimum|누락 시험 거부·CLI P95 5.9ms(제안)|고속 광학 후보 지연 측정(P95 60ms)|
|REQ-PERF-3|공백|Cargo.toml|-|Q8 CPU 샘플|Q8 CPU 무가속 벤치마크|
|REQ-PERF-4|부분|src/runtime/power.rs|src/runtime/system_tests.rs::configured_correction_model_obeys_privacy_and_power|절전 정책|실측 소비전력|
|REQ-DIST-1|부분|.github/workflows/release.yml|tests/release_workflow.py::test_release_policy|태그 정책|GitHub Actions 러너 드라이런·실제 등록|
|REQ-DIST-2|부분|scripts/audit-distribution.py|tests/distribution_audit.py::test_exclusions|제외 정책·`ldd` C++ 런타임 무의존 확인|릴리스 산출물 최종 감사|
|REQ-DIST-3|부분|scripts/install.sh|tests/packaging.py::test_roundtrip|설치 왕복|Bazzite 통합|
|REQ-DIST-4|부분|scripts/uninstall.sh|tests/packaging_delivery.py::test_restore|설정 복원|기존 입력기 실증|
|REQ-DIST-5|부분|.github/workflows/release.yml|tests/release_workflow.py::test_native_target_gate|대상 제한|ARM64 실기|
|REQ-DIST-6|부분|packaging/build.sh|tests/packaging.py::test_deb_and_archive|DEB·압축|RPM·Arch 실기|
|REQ-DIST-7|부분|packaging/recipes.py|tests/release_workflow.py::test_offline_indices_and_delivery|오프라인 배포물|실제 채널 승인|
|REQ-DIST-8|부분|packaging/gauss-update|tests/packaging_update.py::test_non_standalone_never_requests|비독립 설치 요청 제한|실제 배포 경로|
|REQ-DIST-9|부분|src/x11_input.rs|tests/x11_input.rs::xim_wire_text_and_reactivation|XIM 전송과 재활성화|Surface와 타 셸|
