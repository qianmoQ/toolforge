use super::*;

fn run(before: &str, after: &str) -> Diff {
    diff(DiffArgs {
        before: before.into(),
        after: after.into(),
    })
    .unwrap()
}

fn merged(before: &str, after: &str, rejected: &[usize]) -> String {
    merge(MergeArgs {
        before: before.into(),
        after: after.into(),
        rejected: rejected.to_vec(),
    })
    .unwrap()
    .text
}

#[test]
fn tokens_split_words_cjk_and_punctuation() {
    assert_eq!(
        tokens("I has 2 apples，好的"),
        vec!["I", " ", "has", " ", "2", " ", "apples", "，", "好", "的"]
    );
}

#[test]
fn nearby_edits_in_one_sentence_become_one_change() {
    let result = run(
        "I has a apple. She have two.",
        "I have an apple. She has two.",
    );
    assert_eq!(result.changes, 2);
    assert_eq!(
        result.parts,
        vec![
            Part::Equal { text: "I ".into() },
            Part::Change {
                id: 0,
                removed: "has a".into(),
                added: "have an".into()
            },
            Part::Equal {
                text: " apple. She ".into()
            },
            Part::Change {
                id: 1,
                removed: "have".into(),
                added: "has".into()
            },
            Part::Equal {
                text: " two.".into()
            },
        ]
    );
}

#[test]
fn sentence_ends_keep_changes_apart() {
    let result = run("天很蓝。水很清。", "天特别蓝。水特别清。");
    assert_eq!(result.changes, 2);
}

#[test]
fn merge_applies_only_accepted_changes() {
    let before = "I has a apple. She have two.";
    let after = "I have an apple. She has two.";
    assert_eq!(merged(before, after, &[]), after);
    assert_eq!(merged(before, after, &[0, 1]), before);
    assert_eq!(
        merged(before, after, &[1]),
        "I have an apple. She have two."
    );
    assert_eq!(merged(before, after, &[0]), "I has a apple. She has two.");
}

#[test]
fn identical_texts_have_no_changes_and_size_is_capped() {
    assert_eq!(run("same", "same").changes, 0);
    let long = "a".repeat(MAX_CHARS + 1);
    assert_eq!(
        diff(DiffArgs {
            before: long,
            after: String::new()
        })
        .unwrap_err()
        .code,
        "ai.diff_too_long"
    );
}
