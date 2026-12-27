use gauss_keyboard::{
    settings::{Profile, Settings},
    voice::{
        cleanup_deterministic, compile_voice_prompt, sanitize_voice_output, Error, Style, Styler,
        VoiceFormat, VoiceRegister, VoiceStyleConfig,
    },
};

#[test]
fn default_voice_config_is_literal_raw_and_preserves_settings_compatibility() {
    let cfg = VoiceStyleConfig::default();
    assert_eq!(cfg.scope, Style::Literal);
    assert_eq!(cfg.register, VoiceRegister::Raw);
    assert_eq!(cfg.format, VoiceFormat::Inline);
    assert!(!cfg.filler_cleanup);

    let profile = Profile::default();
    assert_eq!(profile.voice_config, cfg);

    // Backwards-compatible cross-device backup/restore without secrets
    let mut settings = Settings::default();
    settings.profiles.insert(
        "mail".into(),
        Profile {
            voice_config: VoiceStyleConfig::for_category("mail", false, true),
            ..Profile::default()
        },
    );
    let json = settings.backup().unwrap();
    let restored = Settings::restore(&json).unwrap();
    let mail = restored.profiles.get("mail").unwrap();
    assert_eq!(mail.voice_config.register, VoiceRegister::Formal);
    assert_eq!(mail.voice_config.format, VoiceFormat::Paragraph);
}

#[test]
fn deterministic_filler_cleanup_preserves_content_words_and_honorifics() {
    let cfg = VoiceStyleConfig {
        scope: Style::Whole,
        register: VoiceRegister::Raw,
        format: VoiceFormat::Inline,
        filler_cleanup: true,
    };

    // Strips standalone fillers and hesitation stutters without touching content words
    assert_eq!(
        cleanup_deterministic("어... 어머니 음악 음악 들으세요 .", cfg),
        "어머니 음악 들으세요."
    );
    assert_eq!(
        cleanup_deterministic("음... 그... 회의는 내일 진행하겠습니다", cfg),
        "회의는 내일 진행하겠습니다"
    );
    assert_eq!(
        cleanup_deterministic("um, uh the the meeting starts now !", cfg),
        "the meeting starts now!"
    );

    // Literal scope never mutates transcript
    let literal = VoiceStyleConfig {
        scope: Style::Literal,
        filler_cleanup: true,
        ..cfg
    };
    assert_eq!(cleanup_deterministic("어... 음...", literal), "어... 음...");
}

#[test]
fn segment_mode_clamps_multiline_formats_to_inline() {
    let seg_bullets = VoiceStyleConfig {
        scope: Style::Segment,
        register: VoiceRegister::Brief,
        format: VoiceFormat::Bullets,
        filler_cleanup: true,
    };
    assert_eq!(seg_bullets.effective().format, VoiceFormat::Inline);
    assert!(!seg_bullets.allows_multiline(false));

    let seg_para = VoiceStyleConfig {
        format: VoiceFormat::Paragraph,
        ..seg_bullets
    };
    assert_eq!(seg_para.effective().format, VoiceFormat::Inline);

    let whole_bullets = VoiceStyleConfig {
        scope: Style::Whole,
        ..seg_bullets
    };
    assert_eq!(whole_bullets.effective().format, VoiceFormat::Bullets);
    assert!(whole_bullets.allows_multiline(false));
    assert!(!whole_bullets.allows_multiline(true));
}

#[test]
fn prompt_compiler_emits_deterministic_minimal_register_and_format_directives() {
    let default_prompt = compile_voice_prompt(VoiceStyleConfig::default());
    assert_eq!(
        default_prompt,
        "Clean the transcript without adding information."
    );

    let polite = compile_voice_prompt(VoiceStyleConfig {
        scope: Style::Whole,
        register: VoiceRegister::Polite,
        format: VoiceFormat::Inline,
        filler_cleanup: true,
    });
    assert!(polite.contains("해요체"));
    assert!(polite.contains("Remove speech fillers"));
    assert!(!polite.contains("bullet"));

    let brief_bullets = compile_voice_prompt(VoiceStyleConfig {
        scope: Style::Whole,
        register: VoiceRegister::Brief,
        format: VoiceFormat::Bullets,
        filler_cleanup: false,
    });
    assert!(brief_bullets.contains("개조식"));
    assert!(brief_bullets.contains("bullet points"));

    let formal_para = compile_voice_prompt(VoiceStyleConfig {
        scope: Style::Whole,
        register: VoiceRegister::Formal,
        format: VoiceFormat::Paragraph,
        filler_cleanup: false,
    });
    assert!(formal_para.contains("합쇼체"));
    assert!(formal_para.contains("paragraphs"));
}

#[test]
fn sanitization_allows_newline_only_for_multiline_formats_and_rejects_control_chars() {
    let inline = VoiceStyleConfig {
        scope: Style::Whole,
        register: VoiceRegister::Polite,
        format: VoiceFormat::Inline,
        filler_cleanup: false,
    };
    let bullets = VoiceStyleConfig {
        format: VoiceFormat::Bullets,
        ..inline
    };

    assert_eq!(
        sanitize_voice_output("- 첫째\n- 둘째", bullets, false).as_deref(),
        Some("- 첫째\n- 둘째")
    );
    // Inline and sensitive fields strictly reject newlines
    assert_eq!(sanitize_voice_output("- 첫째\n- 둘째", inline, false), None);
    assert_eq!(sanitize_voice_output("- 첫째\n- 둘째", bullets, true), None);

    // Other control characters are always rejected even in Bullets
    for bad in ["ok\0bad", "ok\r\nbad", "ok\x1b[31mred"] {
        assert_eq!(sanitize_voice_output(bad, bullets, false), None, "{bad:?}");
    }
}

#[test]
fn provider_error_falls_back_to_tier1_and_sensitive_blocks_llm_and_overrides() {
    let cfg = VoiceStyleConfig {
        scope: Style::Whole,
        register: VoiceRegister::Polite,
        format: VoiceFormat::Inline,
        filler_cleanup: true,
    };

    // Missing grant / provider error falls back cleanly to Tier 1 deterministic cleanup
    let mut styler = Styler::new(Style::Whole);
    let mut calls = 0;
    let out = styler
        .push_with_config("어... 회의 시작합니다", true, cfg, false, |_| {
            calls += 1;
            Err(Error::Blocked)
        })
        .unwrap();
    assert_eq!(calls, 1);
    assert_eq!(out, "회의 시작합니다");

    // Sensitive field skips provider completely and returns raw literal text
    let mut sensitive_styler = Styler::new(Style::Whole);
    let mut sensitive_calls = 0;
    let raw_out = sensitive_styler
        .push_with_config("어... 비밀토큰", true, cfg, true, |_| {
            sensitive_calls += 1;
            Ok("rewritten".into())
        })
        .unwrap();
    assert_eq!(sensitive_calls, 0);
    assert_eq!(raw_out, "어... 비밀토큰");
}

#[test]
fn zero_tap_smart_defaults_and_feedback_labels() {
    // Disabled smart defaults -> always Raw/Literal
    assert_eq!(
        VoiceStyleConfig::for_category("mail", false, false),
        VoiceStyleConfig::default()
    );
    // Coding / terminal -> always Raw/Literal even when smart_enabled = true
    assert_eq!(
        VoiceStyleConfig::for_category("chat", true, true).register,
        VoiceRegister::Raw
    );
    assert_eq!(
        VoiceStyleConfig::for_category("terminal", false, true).register,
        VoiceRegister::Raw
    );
    // Smart defaults per app category
    let chat = VoiceStyleConfig::for_category("chat", false, true);
    assert_eq!(chat.register, VoiceRegister::Polite);
    assert_eq!(chat.feedback(true), "해요체 적용 예정");
    assert_eq!(
        chat.feedback(false),
        "오프라인 정리 (격식 변환은 모델 필요)"
    );

    let mail = VoiceStyleConfig::for_category("email", false, true);
    assert_eq!(mail.register, VoiceRegister::Formal);
    assert_eq!(mail.format, VoiceFormat::Paragraph);

    let notes = VoiceStyleConfig::for_category("notes", false, true);
    assert_eq!(notes.register, VoiceRegister::Brief);
    assert_eq!(notes.format, VoiceFormat::Bullets);
    assert_eq!(notes.feedback(true), "개조식 보고 적용 예정");
}
