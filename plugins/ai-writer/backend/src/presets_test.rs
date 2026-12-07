use super::*;

fn preset(name: &str, instruction: &str) -> CustomPreset {
    CustomPreset {
        name: name.into(),
        instruction: instruction.into(),
    }
}

#[test]
fn export_then_import_round_trips_and_trims() {
    let exported = export(ExportArgs {
        presets: vec![preset(" 打油诗 ", " 写一首打油诗 "), preset("", "x")],
    })
    .unwrap();
    assert!(exported.text.contains(KIND));
    let imported = import(ImportArgs {
        text: exported.text,
    })
    .unwrap();
    assert_eq!(imported.presets, vec![preset("打油诗", "写一首打油诗")]);
    assert_eq!(imported.skipped, 0);
}

#[test]
fn import_skips_bad_and_duplicate_entries() {
    let text = format!(
        r#"{{"schemaVersion":1,"kind":"{KIND}","presets":[
            {{"name":"A","instruction":"one"}},
            {{"name":"A","instruction":"again"}},
            {{"name":"B"}},
            {{"name":"{long}","instruction":"x"}},
            42,
            {{"name":"C","instruction":"three"}}
        ]}}"#,
        long = "名".repeat(MAX_NAME + 1)
    );
    let imported = import(ImportArgs { text }).unwrap();
    assert_eq!(
        imported
            .presets
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        vec!["A", "C"]
    );
    assert_eq!(imported.skipped, 4);
}

#[test]
fn import_rejects_other_files_and_newer_versions() {
    assert_eq!(
        import(ImportArgs {
            text: "nope".into()
        })
        .unwrap_err()
        .code,
        "ai.presets_invalid"
    );
    assert_eq!(
        import(ImportArgs {
            text: r#"{"kind":"other","schemaVersion":1,"presets":[]}"#.into()
        })
        .unwrap_err()
        .code,
        "ai.presets_wrong_kind"
    );
    let newer = format!(r#"{{"kind":"{KIND}","schemaVersion":2,"presets":[]}}"#);
    assert_eq!(
        import(ImportArgs { text: newer }).unwrap_err().code,
        "ai.presets_version"
    );
    let no_list = format!(r#"{{"kind":"{KIND}","schemaVersion":1}}"#);
    assert_eq!(
        import(ImportArgs { text: no_list }).unwrap_err().code,
        "ai.presets_invalid"
    );
}

#[test]
fn export_caps_the_number_of_presets() {
    let presets = (0..=MAX_PRESETS)
        .map(|i| preset(&format!("p{i}"), "x"))
        .collect();
    assert_eq!(
        export(ExportArgs { presets }).unwrap_err().code,
        "ai.presets_too_many"
    );
}
