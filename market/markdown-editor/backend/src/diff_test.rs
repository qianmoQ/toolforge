use super::*;

fn run(before: &str, after: &str) -> Diff {
    diff(DiffArgs {
        before: before.into(),
        after: after.into(),
    })
    .unwrap()
}

fn segment(kind: Kind, text: &str) -> Segment {
    Segment {
        kind,
        text: text.into(),
    }
}

#[test]
fn splits_words_cjk_characters_spaces_and_punctuation() {
    assert_eq!(
        tokens("I has an apple."),
        vec!["I", " ", "has", " ", "an", " ", "apple", "."]
    );
    assert_eq!(
        tokens("今天天气 good，2026"),
        vec!["今", "天", "天", "气", " ", "good", "，", "2026"]
    );
    assert_eq!(tokens("café  naïve"), vec!["café", "  ", "naïve"]);
    assert!(tokens("").is_empty());
}

#[test]
fn marks_changed_words_only() {
    let result = run("I has an apple.", "I have an apple.");
    assert_eq!(
        result.segments,
        vec![
            segment(Kind::Equal, "I "),
            segment(Kind::Delete, "has"),
            segment(Kind::Insert, "have"),
            segment(Kind::Equal, " an apple.")
        ]
    );
    assert_eq!((result.deleted, result.inserted), (3, 4));
}

#[test]
fn chinese_changes_are_per_character() {
    let result = run("我们去公园散步吧", "我们去公园走走吧");
    assert_eq!(
        result.segments,
        vec![
            segment(Kind::Equal, "我们去公园"),
            segment(Kind::Delete, "散步"),
            segment(Kind::Insert, "走走"),
            segment(Kind::Equal, "吧")
        ]
    );
}

#[test]
fn identical_and_empty_texts() {
    assert_eq!(
        run("same", "same").segments,
        vec![segment(Kind::Equal, "same")]
    );
    assert_eq!(run("", "new").segments, vec![segment(Kind::Insert, "new")]);
    assert!(run("", "").segments.is_empty());
}

#[test]
fn rejects_oversized_input() {
    let long = "a".repeat(MAX_CHARS + 1);
    let error = diff(DiffArgs {
        before: long,
        after: String::new(),
    })
    .unwrap_err();
    assert_eq!(error.code, "md.diff_too_long");
}
