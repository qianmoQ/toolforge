//! 写作动作 → 对话提示词。模型只输出结果文本；Markdown 文本保留格式、链接、代码与公式。

use serde::Deserialize;
use tf_plugin_api::{PluginError, PluginResult};

/// 单次输入的最大字符数；更长的文本请分段处理
pub const MAX_INPUT_CHARS: usize = 12_000;
/// 自定义指令的最大字符数
pub const MAX_INSTRUCTION_CHARS: usize = 500;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    /// 润色：更通顺、更自然，意思不变
    Polish,
    /// 纠错：只改错别字、语法与标点
    Proofread,
    /// 改写：换一种说法
    Rewrite,
    /// 精简
    Shorten,
    /// 扩写
    Expand,
    /// 摘要
    Summarize,
    /// 翻译到目标语言
    Translate,
    /// 按自定义指令处理
    Custom,
}

/// 润色与改写的风格
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Style {
    Formal,
    Concise,
    Casual,
}

/// 摘要的形式
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SummaryMode {
    /// 要点列表
    Points,
    /// 一句话
    OneLine,
    /// 一段话（默认）
    Paragraph,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Request {
    pub action: Action,
    pub text: String,
    /// 翻译的目标语言，如「English」「简体中文」
    #[serde(default)]
    pub language: Option<String>,
    /// 自定义动作的指令
    #[serde(default)]
    pub instruction: Option<String>,
    /// 文本是 Markdown，要保留格式
    #[serde(default)]
    pub markdown: bool,
    /// 润色、改写的风格；不填时保持原有语气
    #[serde(default)]
    pub style: Option<Style>,
    /// 摘要形式
    #[serde(default)]
    pub summary: Option<SummaryMode>,
    /// 使用的模型（资源 id）；不填时用已下载的最大模型
    #[serde(default)]
    pub model: Option<String>,
}

#[derive(Debug)]
pub struct Prompt {
    pub system: String,
    pub user: String,
    /// 采样温度：加工文本用低温，创意写作用较高温度
    pub temperature: f64,
}

/// 加工文本的采样温度：结果稳定，又不至于原样复读
pub const EDIT_TEMPERATURE: f64 = 0.3;

fn task(request: &Request) -> PluginResult<String> {
    let base = base_task(request)?;
    Ok(match (request.action, request.style) {
        (Action::Polish | Action::Rewrite, Some(style)) => format!("{base} {}", style_note(style)),
        _ => base,
    })
}

fn style_note(style: Style) -> &'static str {
    match style {
        Style::Formal => "Use a formal, professional register.",
        Style::Concise => "Make it concise: remove filler and redundancy.",
        Style::Casual => "Use a relaxed, conversational register.",
    }
}

fn base_task(request: &Request) -> PluginResult<String> {
    Ok(match request.action {
        Action::Polish => "Polish the text below: make it clearer, smoother and more natural while keeping its meaning, tone and language.".to_owned(),
        Action::Proofread => "Proofread the text below: fix only typos, grammar and punctuation. Do not rephrase sentences that are already correct.".to_owned(),
        Action::Rewrite => "Rewrite the text below in different words, keeping its meaning and language.".to_owned(),
        Action::Shorten => "Make the text below shorter and more concise, keeping the key points and its language.".to_owned(),
        Action::Expand => "Expand the text below with more detail and explanation, keeping its meaning, tone and language.".to_owned(),
        Action::Summarize => match request.summary.unwrap_or(SummaryMode::Paragraph) {
            SummaryMode::Points => "Summarize the text below as a short bulleted list of its key points (one \"- \" line each), in the same language as the text.".to_owned(),
            SummaryMode::OneLine => "Summarize the text below in one sentence, in the same language as the text.".to_owned(),
            SummaryMode::Paragraph => "Summarize the text below in a few sentences, in the same language as the text.".to_owned(),
        },
        Action::Translate => {
            let language = request.language.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| PluginError::new("ai.no_language"))?;
            format!("Translate the text below into {language}. Translate faithfully and naturally.")
        }
        Action::Custom => {
            let instruction = request.instruction.as_deref().map(str::trim).filter(|s| !s.is_empty()).ok_or_else(|| PluginError::new("ai.no_instruction"))?;
            if instruction.chars().count() > MAX_INSTRUCTION_CHARS {
                return Err(PluginError::new("ai.instruction_too_long").with("max", MAX_INSTRUCTION_CHARS));
            }
            format!("Apply this instruction to the text below: {instruction}")
        }
    })
}

pub fn build(request: &Request) -> PluginResult<Prompt> {
    let text = request.text.trim();
    if text.is_empty() {
        return Err(PluginError::new("ai.empty"));
    }
    if text.chars().count() > MAX_INPUT_CHARS {
        return Err(PluginError::new("ai.too_long").with("max", MAX_INPUT_CHARS));
    }
    let mut system = String::from(
        "You are a careful writing assistant. Reply with the resulting text only: no explanations, no preamble, no notes, no surrounding quotes.",
    );
    if request.markdown {
        system.push_str(" The text is Markdown: keep its structure, headings, lists, links, images, code and math unchanged unless the task requires otherwise.");
    }
    Ok(Prompt {
        system,
        user: format!("{}\n\n{text}", task(request)?),
        temperature: EDIT_TEMPERATURE,
    })
}

/// 生成长度上限：摘要较短，扩写较长，其余与原文相当
pub fn max_new_tokens(action: Action, input_tokens: usize) -> usize {
    match action {
        Action::Summarize => 512.min(input_tokens + 64),
        Action::Expand => (input_tokens * 3 + 128).clamp(128, 3072),
        Action::Shorten => (input_tokens + 64).clamp(64, 2048),
        _ => (input_tokens * 2 + 64).clamp(64, 3072),
    }
}

/// 去掉模型偶尔加上的整体代码块围栏与成对引号
pub fn clean(output: &str, input: &str) -> String {
    let mut text = output.trim();
    if !input.trim_start().starts_with("```")
        && let Some(rest) = text.strip_prefix("```")
        && let Some(inner) = rest.strip_suffix("```")
    {
        // 围栏后第一行是语言标记（可能为空）
        text = inner
            .split_once('\n')
            .map_or(inner, |(_, body)| body)
            .trim();
    }
    for (open, close) in [('"', '"'), ('“', '”'), ('「', '」')] {
        let input = input.trim();
        if text.starts_with(open)
            && text.ends_with(close)
            && text.chars().count() > 1
            && !(input.starts_with(open) && input.ends_with(close))
        {
            text = text[open.len_utf8()..text.len() - close.len_utf8()].trim();
        }
    }
    text.to_owned()
}

#[cfg(test)]
#[path = "prompt_test.rs"]
mod tests;
