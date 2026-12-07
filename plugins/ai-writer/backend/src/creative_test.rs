use super::*;

fn request(preset: Preset, text: &str) -> CreativeRequest {
    CreativeRequest {
        preset,
        text: text.into(),
        line_length: None,
        occasion: None,
        instruction: None,
        model: None,
    }
}

#[test]
fn acrostic_prompts_list_the_heads_in_order() {
    let mut r = request(Preset::Acrostic, " 新 年 快 乐 ");
    let (prompt, max_new) = build(&r).unwrap();
    assert!(prompt.user.contains("七言藏头诗"));
    assert!(prompt.user.contains("「新」「年」「快」「乐」"));
    assert_eq!(prompt.temperature, CREATIVE_TEMPERATURE);
    assert_eq!(max_new, 4 * 24 + 32);
    r.line_length = Some(5);
    assert!(build(&r).unwrap().0.user.contains("五言"));
    r.line_length = Some(6);
    assert_eq!(build(&r).unwrap_err().code, "ai.acrostic_length_invalid");
}

#[test]
fn acrostic_heads_must_be_two_to_eight_han_characters() {
    assert_eq!(
        build(&request(Preset::Acrostic, "")).unwrap_err().code,
        "ai.creative_empty"
    );
    assert_eq!(
        build(&request(Preset::Acrostic, "新")).unwrap_err().code,
        "ai.acrostic_invalid"
    );
    assert_eq!(
        build(&request(Preset::Acrostic, "Happy")).unwrap_err().code,
        "ai.acrostic_invalid"
    );
    assert_eq!(
        build(&request(Preset::Acrostic, "一二三四五六七八九"))
            .unwrap_err()
            .code,
        "ai.acrostic_invalid"
    );
}

#[test]
fn couplets_accept_a_labelled_upper_line_and_cap_its_length() {
    let (prompt, _) = build(&request(Preset::Couplet, "上联：春回大地千山秀")).unwrap();
    assert!(prompt.user.contains("上联：春回大地千山秀\n"));
    assert_eq!(
        build(&request(Preset::Couplet, "  ")).unwrap_err().code,
        "ai.creative_empty"
    );
    let long = "春".repeat(MAX_COUPLET + 1);
    assert_eq!(
        build(&request(Preset::Couplet, &long)).unwrap_err().code,
        "ai.couplet_too_long"
    );
}

#[test]
fn blessings_need_an_occasion_and_take_optional_details() {
    assert_eq!(
        build(&request(Preset::Blessing, "")).unwrap_err().code,
        "ai.no_occasion"
    );
    let mut r = request(Preset::Blessing, "");
    r.occasion = Some(Occasion::MidAutumn);
    let (prompt, _) = build(&r).unwrap();
    assert!(prompt.user.contains("中秋节祝福语"));
    assert!(!prompt.user.contains("补充信息"));
    r.text = "给爸妈".into();
    assert!(build(&r).unwrap().0.user.contains("补充信息：给爸妈"));
    r.text = "字".repeat(MAX_DETAILS + 1);
    assert_eq!(build(&r).unwrap_err().code, "ai.details_too_long");
}

#[test]
fn verifies_acrostic_heads_lines_and_lengths() {
    let r = request(Preset::Acrostic, "新年");
    assert!(verify(&r, "新春佳节喜洋洋，\n年年有余福满堂。").is_empty());
    // 编号会被去掉再检查
    assert!(verify(&r, "1. 新春佳节喜洋洋，\n2. 年年有余福满堂。").is_empty());
    let checks = verify(&r, "春风送暖入屠苏，\n年年有余。");
    assert_eq!(
        checks[0],
        check("acrostic_head", json!({ "line": 1, "expected": "新" }))
    );
    assert_eq!(
        checks[1],
        check(
            "acrostic_length",
            json!({ "line": 2, "expected": 7, "actual": 4 })
        )
    );
    let checks = verify(&r, "新春佳节喜洋洋，");
    assert_eq!(
        checks[0],
        check("acrostic_lines", json!({ "expected": 2, "actual": 1 }))
    );
}

#[test]
fn verifies_couplet_format_and_length() {
    let r = request(Preset::Couplet, "春回大地千山秀");
    assert!(verify(&r, "下联：福满人间万户春\n横批：万象更新").is_empty());
    assert_eq!(
        verify(&r, "下联：福满人间\n横批：万象更新")[0].code,
        "couplet_length"
    );
    assert_eq!(verify(&r, "福满人间万户春")[0].code, "couplet_format");
    assert!(verify(&request(Preset::Blessing, ""), "anything").is_empty());
}

#[test]
fn tidy_drops_an_echoed_upper_line() {
    let r = request(Preset::Couplet, "春回大地千山秀");
    assert_eq!(
        tidy(&r, "春回大地千山秀\n下联：四时花开万树红\n横批：万物复苏"),
        "下联：四时花开万树红\n横批：万物复苏"
    );
    assert_eq!(
        tidy(&r, "上联：春回大地千山秀，\n下联：四时花开万树红"),
        "下联：四时花开万树红"
    );
    let blessing = request(Preset::Blessing, "");
    assert_eq!(tidy(&blessing, "春回大地千山秀"), "春回大地千山秀");
}

#[test]
fn custom_presets_use_their_instruction_and_optional_content() {
    let mut r = request(Preset::Custom, "");
    assert_eq!(build(&r).unwrap_err().code, "ai.no_instruction");
    r.instruction = Some("写一首关于猫的打油诗".into());
    let (prompt, _) = build(&r).unwrap();
    assert_eq!(prompt.user, "写一首关于猫的打油诗");
    r.text = "猫叫小白".into();
    assert_eq!(
        build(&r).unwrap().0.user,
        "写一首关于猫的打油诗\n内容：猫叫小白"
    );
    r.instruction = Some("x".repeat(crate::presets::MAX_INSTRUCTION + 1));
    assert_eq!(build(&r).unwrap_err().code, "ai.instruction_too_long");
}
