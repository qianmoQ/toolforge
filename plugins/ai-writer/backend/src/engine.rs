//! 本地推理：candle 在 CPU 上运行量化的 Qwen2.5 Instruct（GGUF）。模型加载一次后常驻，
//! 闲置一段时间后自动释放内存；同一时间只运行一个生成任务，其余排队等待。

use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use candle_core::quantized::gguf_file;
use candle_core::{Device, Tensor};
use candle_transformers::generation::{LogitsProcessor, Sampling};
use candle_transformers::models::quantized_qwen2::ModelWeights;
use candle_transformers::utils::apply_repeat_penalty;
use tf_plugin_api::{PluginError, PluginResult, cancelled};

use crate::prompt::Prompt;
use crate::tokenizer::{StreamDecoder, Tokenizer};

/// 提示词的最大长度（编号数）；超出时提示分段处理
pub const MAX_PROMPT_TOKENS: usize = 6144;
/// 预填充分块：每块之间检查取消
const PREFILL_CHUNK: usize = 256;
/// 闲置多久后释放模型
const IDLE_UNLOAD: Duration = Duration::from_secs(5 * 60);
const REPEAT_PENALTY: f32 = 1.1;
const REPEAT_WINDOW: usize = 64;

fn failed(err: impl std::fmt::Display) -> PluginError {
    PluginError::new("ai.inference_failed").with("detail", err.to_string())
}

fn invalid(err: impl std::fmt::Display) -> PluginError {
    PluginError::new("ai.model_invalid").with("detail", err.to_string())
}

struct Loaded {
    id: String,
    model: ModelWeights,
    tokenizer: Tokenizer,
    im_start: u32,
    im_end: u32,
    end_of_text: u32,
}

fn strings(content: &gguf_file::Content, key: &str) -> PluginResult<Vec<String>> {
    let value = content
        .metadata
        .get(key)
        .ok_or_else(|| invalid(format!("missing {key}")))?;
    value
        .to_vec()
        .map_err(invalid)?
        .iter()
        .map(|v| v.to_string().map(|s| s.to_owned()).map_err(invalid))
        .collect()
}

fn load(id: &str, path: &Path) -> PluginResult<Loaded> {
    let mut reader = BufReader::new(
        File::open(path)
            .map_err(|e| PluginError::new("ai.model_invalid").with("detail", e.to_string()))?,
    );
    let content = gguf_file::Content::read(&mut reader).map_err(invalid)?;
    let tokens = strings(&content, "tokenizer.ggml.tokens")?;
    let merges = strings(&content, "tokenizer.ggml.merges")?;
    // token_type 3 为控制符
    let control = match content.metadata.get("tokenizer.ggml.token_type") {
        Some(types) => types
            .to_vec()
            .map_err(invalid)?
            .iter()
            .map(|t| t.to_i32().is_ok_and(|t| t == 3))
            .collect(),
        None => Vec::new(),
    };
    let tokenizer = Tokenizer::new(tokens, control, &merges)?;
    let model = ModelWeights::from_gguf(content, &mut reader, &Device::Cpu).map_err(invalid)?;
    Ok(Loaded {
        id: id.to_owned(),
        im_start: tokenizer.special("<|im_start|>")?,
        im_end: tokenizer.special("<|im_end|>")?,
        end_of_text: tokenizer.special("<|endoftext|>")?,
        tokenizer,
        model,
    })
}

/// Qwen 的对话模板：system、user 两段，之后由模型续写 assistant
fn chat(loaded: &Loaded, prompt: &Prompt) -> Vec<u32> {
    let t = &loaded.tokenizer;
    let mut ids = Vec::new();
    let mut turn = |role: &str, text: Option<&str>| {
        ids.push(loaded.im_start);
        ids.extend(t.encode(&format!("{role}\n")));
        if let Some(text) = text {
            ids.extend(t.encode(text));
            ids.push(loaded.im_end);
            ids.extend(t.encode("\n"));
        }
    };
    turn("system", Some(&prompt.system));
    turn("user", Some(&prompt.user));
    turn("assistant", None);
    ids
}

/// 生成过程中的回调
pub trait Observer {
    fn cancelled(&self) -> bool;
    /// 模型加载完成（是否新加载、用时）
    fn loaded(&self, fresh: bool, elapsed: Duration);
    /// 预填充进度
    fn reading(&self, done: usize, total: usize);
    /// 已生成的文本
    fn partial(&self, generated: usize, max: usize, text: &str);
}

pub struct Generation {
    pub text: String,
    pub prompt_tokens: usize,
    pub tokens: usize,
    pub elapsed_ms: u64,
    /// 是否因达到长度上限而截断
    pub truncated: bool,
}

/// 每次生成换一个随机种子：创意写作重新生成时能得到不同的结果
fn seed() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(42, |d| d.as_nanos() as u64)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Default)]
pub struct Engine {
    slot: Arc<Mutex<Option<Loaded>>>,
    last_used: Arc<AtomicU64>,
    janitor: OnceLock<()>,
}

impl Engine {
    /// 后台线程定期检查：闲置超过 IDLE_UNLOAD 且没有任务在用时释放模型
    fn start_janitor(&self) {
        let slot = Arc::downgrade(&self.slot);
        let last_used = self.last_used.clone();
        self.janitor.get_or_init(|| {
            std::thread::Builder::new()
                .name("ai-writer-idle".into())
                .spawn(move || {
                    while let Some(slot) = slot.upgrade() {
                        std::thread::sleep(Duration::from_secs(30));
                        let idle = now_secs().saturating_sub(last_used.load(Ordering::Relaxed));
                        if idle >= IDLE_UNLOAD.as_secs()
                            && let Ok(mut guard) = slot.try_lock()
                        {
                            *guard = None;
                        }
                    }
                })
                .ok();
        });
    }

    pub fn generate(
        &self,
        model_id: &str,
        model_path: &Path,
        prompt: &Prompt,
        max_new: impl Fn(usize) -> usize,
        observer: &dyn Observer,
    ) -> PluginResult<Generation> {
        self.start_janitor();
        let mut guard = self.slot.lock().unwrap_or_else(|e| e.into_inner());
        if observer.cancelled() {
            return Err(cancelled());
        }
        let started = Instant::now();
        let fresh = guard.as_ref().is_none_or(|l| l.id != model_id);
        if fresh {
            *guard = None;
            *guard = Some(load(model_id, model_path)?);
        }
        observer.loaded(fresh, started.elapsed());
        let result = run(
            guard.as_mut().expect("model loaded"),
            prompt,
            &max_new,
            observer,
        );
        self.last_used.store(now_secs(), Ordering::Relaxed);
        if let Some(loaded) = guard.as_mut() {
            loaded.model.clear_kv_cache();
        }
        result.map(|mut g| {
            g.elapsed_ms = started.elapsed().as_millis() as u64;
            g
        })
    }
}

fn run(
    loaded: &mut Loaded,
    prompt: &Prompt,
    max_new: &dyn Fn(usize) -> usize,
    observer: &dyn Observer,
) -> PluginResult<Generation> {
    let input = chat(loaded, prompt);
    if input.len() > MAX_PROMPT_TOKENS {
        return Err(PluginError::new("ai.too_long_tokens").with("max", MAX_PROMPT_TOKENS));
    }
    // 输入文本的编号数（去掉模板开销）决定生成上限
    let user_tokens = loaded.tokenizer.encode(&prompt.user).len();
    let max_new = max_new(user_tokens);
    loaded.model.clear_kv_cache();

    let mut logits = None;
    for (index, chunk) in input.chunks(PREFILL_CHUNK).enumerate() {
        if observer.cancelled() {
            return Err(cancelled());
        }
        let position = index * PREFILL_CHUNK;
        let tensor = Tensor::new(chunk, &Device::Cpu)
            .and_then(|t| t.unsqueeze(0))
            .map_err(failed)?;
        logits = Some(loaded.model.forward(&tensor, position).map_err(failed)?);
        observer.reading((position + chunk.len()).min(input.len()), input.len());
    }
    let mut logits = logits.ok_or_else(|| failed("empty prompt"))?;

    let mut sampler = LogitsProcessor::from_sampling(
        seed(),
        Sampling::TopP {
            p: 0.9,
            temperature: prompt.temperature,
        },
    );
    let mut generated: Vec<u32> = Vec::new();
    let mut decoder = StreamDecoder::default();
    let mut truncated = true;
    for step in 0..max_new {
        if observer.cancelled() {
            return Err(cancelled());
        }
        let squeezed = logits.squeeze(0).map_err(failed)?;
        let start = generated.len().saturating_sub(REPEAT_WINDOW);
        let penalized =
            apply_repeat_penalty(&squeezed, REPEAT_PENALTY, &generated[start..]).map_err(failed)?;
        let next = sampler.sample(&penalized).map_err(failed)?;
        if next == loaded.im_end || next == loaded.end_of_text {
            truncated = false;
            break;
        }
        generated.push(next);
        decoder.push(&loaded.tokenizer.bytes(next));
        observer.partial(step + 1, max_new, &decoder.text);
        let tensor = Tensor::new(&[next], &Device::Cpu)
            .and_then(|t| t.unsqueeze(0))
            .map_err(failed)?;
        logits = loaded
            .model
            .forward(&tensor, input.len() + step)
            .map_err(failed)?;
    }
    Ok(Generation {
        text: decoder.finish(),
        prompt_tokens: input.len(),
        tokens: generated.len(),
        elapsed_ms: 0,
        truncated,
    })
}
