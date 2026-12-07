//! AI 写作助手：在本机运行小型语言模型（Qwen2.5 Instruct，GGUF 量化），提供润色、纠错、改写、
//! 精简、扩写、摘要、翻译与自定义指令。模型作为资源按需下载，资源列表就是模型管理器；
//! 文本不离开本机。其他工具（如 Markdown 编辑器）以任务方式调用 `generate`。

mod creative;
mod diff;
mod engine;
mod presets;
mod prompt;
mod tokenizer;

use std::cell::Cell;
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::{Value, json};
use tf_plugin_api::{
    LogLevel, Manifest, PluginError, PluginResult, TaskContext, ToolPlugin, parse_args, to_value,
    unknown_function,
};

const MANIFEST: &str = include_str!("../../manifest.json");

/// 模型资源 id，按质量从高到低：没有指定模型时用已下载的第一个
pub const MODELS: [&str; 2] = ["qwen2.5-1.5b-instruct", "qwen2.5-0.5b-instruct"];

/// 生成中的文本最多每隔这么久推送一次
const PARTIAL_INTERVAL: Duration = Duration::from_millis(250);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Output {
    pub text: String,
    /// 创意写作的格式检查提示（藏头字、字数等）；加工文本时为空
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<creative::Check>,
    pub model: String,
    pub prompt_tokens: usize,
    pub tokens: usize,
    pub elapsed_ms: u64,
    pub truncated: bool,
}

pub struct AiWriter {
    manifest: Manifest,
    engine: engine::Engine,
}

impl Default for AiWriter {
    fn default() -> Self {
        Self {
            manifest: Manifest::from_static(MANIFEST),
            engine: engine::Engine::default(),
        }
    }
}

/// 选择模型：指定了就必须已下载；否则用已下载的最好的一个
fn pick_model(
    requested: Option<&str>,
    ctx: &dyn TaskContext,
) -> PluginResult<(String, std::path::PathBuf)> {
    if let Some(id) = requested.filter(|id| !id.is_empty()) {
        if !MODELS.contains(&id) {
            return Err(PluginError::new("ai.unknown_model").with("id", id));
        }
        let path = ctx
            .resource_path(id)
            .map_err(|_| PluginError::new("ai.no_model"))?;
        return Ok((id.to_owned(), path));
    }
    MODELS
        .iter()
        .find_map(|id| {
            ctx.resource_path(id)
                .ok()
                .map(|path| ((*id).to_owned(), path))
        })
        .ok_or_else(|| PluginError::new("ai.no_model"))
}

struct TaskObserver<'a> {
    ctx: &'a dyn TaskContext,
    last_partial: Cell<Option<Instant>>,
    writing: Cell<bool>,
}

impl engine::Observer for TaskObserver<'_> {
    fn cancelled(&self) -> bool {
        self.ctx.is_cancelled()
    }

    fn loaded(&self, fresh: bool, elapsed: Duration) {
        if fresh {
            self.ctx.log(
                LogLevel::Info,
                "ai.model_loaded",
                json!({ "ms": elapsed.as_millis() as u64 }),
            );
        }
        self.ctx.stage("ai.read");
    }

    fn reading(&self, done: usize, total: usize) {
        self.ctx.progress(done as u64, total as u64);
    }

    fn partial(&self, generated: usize, max: usize, text: &str) {
        if !self.writing.replace(true) {
            self.ctx.stage("ai.write");
        }
        self.ctx.progress(generated as u64, max as u64);
        let due = self
            .last_partial
            .get()
            .is_none_or(|at| at.elapsed() >= PARTIAL_INTERVAL);
        if due {
            self.last_partial.set(Some(Instant::now()));
            self.ctx
                .log(LogLevel::Debug, "ai.partial", json!({ "text": text }));
        }
    }
}

/// 运行一次生成：选模型、加载、流式输出，返回去掉多余包装的文本
fn run(
    engine: &engine::Engine,
    built: &prompt::Prompt,
    model: Option<&str>,
    max_new: impl Fn(usize) -> usize,
    input: &str,
    ctx: &dyn TaskContext,
) -> PluginResult<Output> {
    let (model, path) = pick_model(model, ctx)?;
    ctx.stage("ai.load");
    let observer = TaskObserver {
        ctx,
        last_partial: Cell::new(None),
        writing: Cell::new(false),
    };
    let generation = engine.generate(&model, &path, built, max_new, &observer)?;
    let text = prompt::clean(&generation.text, input);
    ctx.log(
        LogLevel::Info,
        "ai.done",
        json!({ "tokens": generation.tokens, "ms": generation.elapsed_ms, "model": model }),
    );
    if text.is_empty() {
        return Err(PluginError::new("ai.empty_output"));
    }
    Ok(Output {
        text,
        checks: Vec::new(),
        model,
        prompt_tokens: generation.prompt_tokens,
        tokens: generation.tokens,
        elapsed_ms: generation.elapsed_ms,
        truncated: generation.truncated,
    })
}

fn generate(engine: &engine::Engine, args: Value, ctx: &dyn TaskContext) -> PluginResult<Output> {
    let request: prompt::Request = parse_args(args)?;
    let built = prompt::build(&request)?;
    let action = request.action;
    run(
        engine,
        &built,
        request.model.as_deref(),
        |input| prompt::max_new_tokens(action, input),
        &request.text,
        ctx,
    )
}

fn create(engine: &engine::Engine, args: Value, ctx: &dyn TaskContext) -> PluginResult<Output> {
    let request: creative::CreativeRequest = parse_args(args)?;
    let (built, max_new) = creative::build(&request)?;
    let mut output = run(
        engine,
        &built,
        request.model.as_deref(),
        |_| max_new,
        "",
        ctx,
    )?;
    output.text = creative::tidy(&request, &output.text);
    output.checks = creative::verify(&request, &output.text);
    Ok(output)
}

impl ToolPlugin for AiWriter {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn call(&self, function: &str, args: Value) -> PluginResult<Value> {
        match function {
            "diff" => to_value(diff::diff(parse_args(args)?)?),
            "merge" => to_value(diff::merge(parse_args(args)?)?),
            "presets_export" => to_value(presets::export(parse_args(args)?)?),
            "presets_import" => to_value(presets::import(parse_args(args)?)?),
            other => Err(unknown_function(other)),
        }
    }

    fn run_task(&self, function: &str, args: Value, ctx: &dyn TaskContext) -> PluginResult<Value> {
        match function {
            "generate" => to_value(generate(&self.engine, args, ctx)?),
            "create" => to_value(create(&self.engine, args, ctx)?),
            _ => self.call(function, args),
        }
    }
}

#[cfg(test)]
#[path = "lib_test.rs"]
mod tests;
