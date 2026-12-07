use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;

use super::*;
use serde_json::json;

#[derive(Default)]
struct Ctx {
    resources: HashMap<String, PathBuf>,
    logs: Mutex<Vec<(String, Value)>>,
    stages: Mutex<Vec<String>>,
}

impl TaskContext for Ctx {
    fn log(&self, _level: LogLevel, code: &str, params: Value) {
        self.logs.lock().unwrap().push((code.to_owned(), params));
    }
    fn progress(&self, _done: u64, _total: u64) {}
    fn stage(&self, code: &str) {
        self.stages.lock().unwrap().push(code.to_owned());
    }
    fn is_cancelled(&self) -> bool {
        false
    }
    fn open_file(&self, _path: &str) -> PluginResult<Box<dyn std::io::Read + Send>> {
        unreachable!()
    }
    fn file_size(&self, _path: &str) -> PluginResult<u64> {
        unreachable!()
    }
    fn resource_path(&self, id: &str) -> PluginResult<PathBuf> {
        self.resources
            .get(id)
            .cloned()
            .ok_or_else(|| PluginError::new("resource.missing").with("id", id))
    }
}

fn with(ids: &[&str]) -> Ctx {
    Ctx {
        resources: ids
            .iter()
            .map(|id| (id.to_string(), PathBuf::from(format!("/models/{id}"))))
            .collect(),
        ..Ctx::default()
    }
}

#[test]
fn manifest_declares_the_models_in_quality_order() {
    let tool = AiWriter::default();
    assert!(tool.manifest().functions["generate"].task);
    let ids: Vec<&str> = tool
        .manifest()
        .resources
        .iter()
        .map(|r| r.id.as_str())
        .collect();
    for model in MODELS {
        assert!(ids.contains(&model), "{model}");
    }
    assert_eq!(
        tool.call("generate", json!({})).unwrap_err().code,
        "plugin.function_not_found"
    );
}

#[test]
fn picks_the_best_downloaded_model_unless_one_is_requested() {
    assert_eq!(
        pick_model(None, &with(&[])).unwrap_err().code,
        "ai.no_model"
    );
    assert_eq!(
        pick_model(None, &with(&["qwen2.5-0.5b-instruct"]))
            .unwrap()
            .0,
        "qwen2.5-0.5b-instruct"
    );
    let both = with(&MODELS);
    assert_eq!(pick_model(None, &both).unwrap().0, "qwen2.5-1.5b-instruct");
    assert_eq!(
        pick_model(Some("qwen2.5-0.5b-instruct"), &both).unwrap().0,
        "qwen2.5-0.5b-instruct"
    );
    assert_eq!(
        pick_model(
            Some("qwen2.5-1.5b-instruct"),
            &with(&["qwen2.5-0.5b-instruct"])
        )
        .unwrap_err()
        .code,
        "ai.no_model"
    );
    assert_eq!(
        pick_model(Some("gpt"), &both).unwrap_err().code,
        "ai.unknown_model"
    );
}

#[test]
fn validates_requests_before_loading_a_model() {
    let tool = AiWriter::default();
    let ctx = with(&[]);
    let error = tool
        .run_task("generate", json!({ "action": "polish", "text": "" }), &ctx)
        .unwrap_err();
    assert_eq!(error.code, "ai.empty");
    let error = tool
        .run_task(
            "generate",
            json!({ "action": "polish", "text": "hi" }),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code, "ai.no_model");
    assert!(
        tool.run_task("generate", json!({ "action": "dance", "text": "hi" }), &ctx)
            .is_err()
    );
}

#[test]
fn validates_creative_requests_before_loading_a_model() {
    let tool = AiWriter::default();
    let ctx = with(&[]);
    let error = tool
        .run_task("create", json!({ "preset": "acrostic", "text": "" }), &ctx)
        .unwrap_err();
    assert_eq!(error.code, "ai.creative_empty");
    let error = tool
        .run_task(
            "create",
            json!({ "preset": "blessing", "occasion": "birthday" }),
            &ctx,
        )
        .unwrap_err();
    assert_eq!(error.code, "ai.no_model");
}

/// 用真实模型跑一遍：`TF_AI_MODEL=/path/to/qwen2.5-0.5b-instruct-q4_k_m.gguf cargo test -p tfp-ai-writer -- --ignored`
#[test]
#[ignore = "needs a downloaded model"]
fn generates_with_a_real_model() {
    let path = PathBuf::from(std::env::var("TF_AI_MODEL").expect("TF_AI_MODEL"));
    let ctx = Ctx {
        resources: HashMap::from([("qwen2.5-0.5b-instruct".to_owned(), path)]),
        ..Ctx::default()
    };
    let tool = AiWriter::default();
    for (args, check) in [
        (
            json!({ "action": "translate", "text": "今天天气很好，我们去公园散步吧。", "language": "English" }),
            "park",
        ),
        (
            json!({ "action": "proofread", "text": "I has a apple and she have two.", "markdown": true }),
            // 0.5B 模型不一定改对语法，这里只检查输出是同一句话
            "apple",
        ),
    ] {
        let output: Value = tool.run_task("generate", args, &ctx).unwrap();
        let text = output["text"].as_str().unwrap();
        eprintln!("{output}");
        assert!(text.to_lowercase().contains(check), "{text}");
    }
    let poem: Value = tool
        .run_task(
            "create",
            json!({ "preset": "acrostic", "text": "新年快乐", "lineLength": 7 }),
            &ctx,
        )
        .unwrap();
    eprintln!("{poem}");
    assert!(!poem["text"].as_str().unwrap().is_empty());
    let couplet: Value = tool
        .run_task(
            "create",
            json!({ "preset": "couplet", "text": "春回大地千山秀" }),
            &ctx,
        )
        .unwrap();
    eprintln!("{couplet}");
    let stages = ctx.stages.lock().unwrap();
    assert_eq!(stages.first().map(String::as_str), Some("ai.load"));
    assert!(stages.contains(&"ai.write".to_owned()));
    assert!(
        ctx.logs
            .lock()
            .unwrap()
            .iter()
            .any(|(code, _)| code == "ai.partial")
    );
}
