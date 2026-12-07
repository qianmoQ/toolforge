use super::*;

fn request(action: Action, text: &str) -> Request {
    Request {
        action,
        text: text.into(),
        language: None,
        instruction: None,
        markdown: false,
        style: None,
        summary: None,
        model: None,
    }
}

#[test]
fn builds_prompts_for_each_action() {
    let prompt = build(&request(Action::Polish, "  hello  ")).unwrap();
    assert!(prompt.user.starts_with("Polish"));
    assert!(prompt.user.ends_with("\n\nhello"));
    assert!(!prompt.system.contains("Markdown"));

    let mut translate = request(Action::Translate, "你好");
    assert_eq!(build(&translate).unwrap_err().code, "ai.no_language");
    translate.language = Some("English".into());
    assert!(build(&translate).unwrap().user.contains("into English"));

    let mut custom = request(Action::Custom, "text");
    assert_eq!(build(&custom).unwrap_err().code, "ai.no_instruction");
    custom.instruction = Some("x".repeat(MAX_INSTRUCTION_CHARS + 1));
    assert_eq!(build(&custom).unwrap_err().code, "ai.instruction_too_long");
    custom.instruction = Some("make it formal".into());
    assert!(build(&custom).unwrap().user.contains("make it formal"));

    let mut markdown = request(Action::Proofread, "# Title");
    markdown.markdown = true;
    assert!(build(&markdown).unwrap().system.contains("Markdown"));
}

#[test]
fn rejects_empty_and_oversized_input() {
    assert_eq!(
        build(&request(Action::Polish, " \n ")).unwrap_err().code,
        "ai.empty"
    );
    let long = "字".repeat(MAX_INPUT_CHARS + 1);
    let error = build(&request(Action::Polish, &long)).unwrap_err();
    assert_eq!(error.code, "ai.too_long");
    assert_eq!(error.params["max"], MAX_INPUT_CHARS);
}

#[test]
fn output_budgets_follow_the_action() {
    assert_eq!(max_new_tokens(Action::Summarize, 5000), 512);
    assert_eq!(max_new_tokens(Action::Summarize, 10), 74);
    assert_eq!(max_new_tokens(Action::Polish, 10), 84);
    assert_eq!(max_new_tokens(Action::Polish, 5000), 3072);
    assert_eq!(max_new_tokens(Action::Expand, 10), 158);
    assert_eq!(max_new_tokens(Action::Shorten, 1), 65);
}

#[test]
fn cleans_wrapping_fences_and_quotes_the_input_did_not_have() {
    assert_eq!(clean("```markdown\n# Hi\n```", "# Hi"), "# Hi");
    assert_eq!(clean("```\nplain\n```", "plain"), "plain");
    assert_eq!(
        clean("```rust\nfn x() {}\n```", "```rust\nfn x() {}\n```"),
        "```rust\nfn x() {}\n```"
    );
    assert_eq!(clean("\"Hello\"", "hello"), "Hello");
    assert_eq!(clean("“你好”", "你好"), "你好");
    assert_eq!(clean("\"quoted\"", "\"quoted\""), "\"quoted\"");
    assert_eq!(clean("  spaced  ", "x"), "spaced");
}

#[test]
fn styles_apply_to_polish_and_rewrite_only() {
    let mut polish = request(Action::Polish, "text");
    polish.style = Some(Style::Formal);
    assert!(build(&polish).unwrap().user.contains("formal"));
    let mut proofread = request(Action::Proofread, "text");
    proofread.style = Some(Style::Casual);
    assert!(!build(&proofread).unwrap().user.contains("conversational"));
    let mut rewrite = request(Action::Rewrite, "text");
    rewrite.style = Some(Style::Concise);
    assert!(build(&rewrite).unwrap().user.contains("concise"));
}

#[test]
fn summary_modes_change_the_instruction() {
    let mut summary = request(Action::Summarize, "text");
    assert!(build(&summary).unwrap().user.contains("a few sentences"));
    summary.summary = Some(SummaryMode::Points);
    assert!(build(&summary).unwrap().user.contains("bulleted list"));
    summary.summary = Some(SummaryMode::OneLine);
    assert!(build(&summary).unwrap().user.contains("one sentence"));
}
