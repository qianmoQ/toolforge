//! 中文创意写作预设：藏头诗、对联、节日祝福语。提示词用中文写，采样温度更高，
//! 每次生成结果不同；生成后检查藏头字、句数、字数与上下联字数，结果标注「格律仅供参考」。

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tf_plugin_api::{PluginError, PluginResult};

use crate::prompt::Prompt;

/// 创意写作的采样温度
pub const CREATIVE_TEMPERATURE: f64 = 0.8;
/// 藏头字的数量范围
pub const ACROSTIC_HEADS: std::ops::RangeInclusive<usize> = 2..=8;
/// 上联最长字数
pub const MAX_COUPLET: usize = 30;
/// 祝福语补充信息的最大字数
pub const MAX_DETAILS: usize = 200;

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    Acrostic,
    Couplet,
    Blessing,
    /// 用户自定义的预设：指令 + 可选的内容
    Custom,
}

#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Occasion {
    SpringFestival,
    NewYear,
    LanternFestival,
    DragonBoat,
    MidAutumn,
    Birthday,
    Wedding,
    TeachersDay,
    Graduation,
    Housewarming,
    BusinessOpening,
}

impl Occasion {
    fn name(self) -> &'static str {
        match self {
            Self::SpringFestival => "春节",
            Self::NewYear => "元旦",
            Self::LanternFestival => "元宵节",
            Self::DragonBoat => "端午节",
            Self::MidAutumn => "中秋节",
            Self::Birthday => "生日",
            Self::Wedding => "新婚",
            Self::TeachersDay => "教师节",
            Self::Graduation => "毕业",
            Self::Housewarming => "乔迁新居",
            Self::BusinessOpening => "开业",
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreativeRequest {
    pub preset: Preset,
    /// 藏头字 / 上联 / 祝福语的补充信息（对象、称呼等，可以为空）
    #[serde(default)]
    pub text: String,
    /// 藏头诗每句字数：5 或 7
    #[serde(default)]
    pub line_length: Option<u8>,
    #[serde(default)]
    pub occasion: Option<Occasion>,
    /// 自定义预设的指令
    #[serde(default)]
    pub instruction: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
}

/// 生成结果的检查提示：错误码 + 参数，由界面翻译
#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub code: String,
    pub params: Value,
}

fn check(code: &str, params: Value) -> Check {
    Check {
        code: code.to_owned(),
        params,
    }
}

pub fn is_han(c: char) -> bool {
    matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF)
}

fn han_count(text: &str) -> usize {
    text.chars().filter(|c| is_han(*c)).count()
}

fn heads(text: &str) -> PluginResult<Vec<char>> {
    let chars: Vec<char> = text.chars().filter(|c| !c.is_whitespace()).collect();
    if chars.is_empty() {
        return Err(PluginError::new("ai.creative_empty"));
    }
    if !chars.iter().all(|c| is_han(*c)) || !ACROSTIC_HEADS.contains(&chars.len()) {
        return Err(PluginError::new("ai.acrostic_invalid")
            .with("min", *ACROSTIC_HEADS.start())
            .with("max", *ACROSTIC_HEADS.end()));
    }
    Ok(chars)
}

fn line_length(request: &CreativeRequest) -> PluginResult<usize> {
    match request.line_length.unwrap_or(7) {
        5 => Ok(5),
        7 => Ok(7),
        other => Err(PluginError::new("ai.acrostic_length_invalid").with("length", other)),
    }
}

fn couplet_upper(text: &str) -> PluginResult<String> {
    let upper = text
        .trim()
        .trim_start_matches("上联")
        .trim_start_matches(['：', ':'])
        .trim()
        .to_owned();
    let count = han_count(&upper);
    if count == 0 {
        return Err(PluginError::new("ai.creative_empty"));
    }
    if count > MAX_COUPLET {
        return Err(PluginError::new("ai.couplet_too_long").with("max", MAX_COUPLET));
    }
    Ok(upper)
}

const SYSTEM: &str = "你是一位擅长中文诗词、对联与祝福语创作的写作助手。只输出作品本身，不要标题、解释、注释或客套话。";

/// 提示词与生成长度上限
pub fn build(request: &CreativeRequest) -> PluginResult<(Prompt, usize)> {
    let (user, max_new) = match request.preset {
        Preset::Acrostic => {
            let heads = heads(&request.text)?;
            let length = line_length(request)?;
            let list = heads
                .iter()
                .map(|c| format!("「{c}」"))
                .collect::<Vec<_>>()
                .join("");
            let kind = if length == 5 { "五言" } else { "七言" };
            (
                format!(
                    "请写一首{kind}藏头诗：共 {n} 句，每句 {length} 个汉字，第 1 句到第 {n} 句的第一个字依次是{list}。\n\
                     意境连贯、尽量押韵。每句单独一行，句末加逗号或句号，不要写标题。",
                    n = heads.len()
                ),
                heads.len() * 24 + 32,
            )
        }
        Preset::Couplet => {
            let upper = couplet_upper(&request.text)?;
            (
                format!(
                    "请为下面的上联对出下联，并拟一个四字横批。\n上联：{upper}\n\
                     要求：下联与上联字数相同，词性相对、结构对称、意思呼应，下联末字用平声。\n\
                     严格按两行输出：\n下联：……\n横批：……"
                ),
                han_count(&upper) * 3 + 48,
            )
        }
        Preset::Blessing => {
            let occasion = request
                .occasion
                .ok_or_else(|| PluginError::new("ai.no_occasion"))?;
            let details = request.text.trim();
            if details.chars().count() > MAX_DETAILS {
                return Err(PluginError::new("ai.details_too_long").with("max", MAX_DETAILS));
            }
            let extra = if details.is_empty() {
                String::new()
            } else {
                format!("补充信息：{details}\n")
            };
            (
                format!(
                    "请写一段{}祝福语。\n{extra}要求：真诚自然、有画面感，避免套话堆砌，80 字以内，可以带一两个合适的表情符号。",
                    occasion.name()
                ),
                220,
            )
        }
        Preset::Custom => {
            let instruction = request
                .instruction
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| PluginError::new("ai.no_instruction"))?;
            if instruction.chars().count() > crate::presets::MAX_INSTRUCTION {
                return Err(PluginError::new("ai.instruction_too_long")
                    .with("max", crate::presets::MAX_INSTRUCTION));
            }
            let details = request.text.trim();
            if details.chars().count() > MAX_DETAILS {
                return Err(PluginError::new("ai.details_too_long").with("max", MAX_DETAILS));
            }
            let content = if details.is_empty() {
                String::new()
            } else {
                format!("\n内容：{details}")
            };
            (format!("{instruction}{content}"), 400)
        }
    };
    Ok((
        Prompt {
            system: SYSTEM.to_owned(),
            user,
            temperature: CREATIVE_TEMPERATURE,
        },
        max_new,
    ))
}

/// 每行去掉行首的编号与空白
fn lines(output: &str) -> Vec<&str> {
    output
        .lines()
        .map(|line| {
            line.trim()
                .trim_start_matches(|c: char| {
                    c.is_ascii_digit() || matches!(c, '.' | '、' | ')' | '）')
                })
                .trim()
        })
        .filter(|line| !line.is_empty())
        .collect()
}

/// 去掉模型复述的上联，只留下联与横批
pub fn tidy(request: &CreativeRequest, output: &str) -> String {
    if request.preset != Preset::Couplet {
        return output.to_owned();
    }
    let Ok(upper) = couplet_upper(&request.text) else {
        return output.to_owned();
    };
    let han = |text: &str| text.chars().filter(|c| is_han(*c)).collect::<String>();
    let upper = han(&upper);
    output
        .lines()
        .filter(|line| {
            let line = line.trim();
            !line.starts_with("上联") && han(line) != upper
        })
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// 检查生成结果是否符合格式；有问题时给出提示，但不判为失败（格律仅供参考）
pub fn verify(request: &CreativeRequest, output: &str) -> Vec<Check> {
    let mut out = Vec::new();
    match request.preset {
        Preset::Acrostic => {
            let (Ok(heads), Ok(length)) = (heads(&request.text), line_length(request)) else {
                return out;
            };
            let lines = lines(output);
            if lines.len() != heads.len() {
                out.push(check(
                    "acrostic_lines",
                    json!({ "expected": heads.len(), "actual": lines.len() }),
                ));
            }
            for (index, (line, head)) in lines.iter().zip(&heads).enumerate() {
                if line.chars().find(|c| is_han(*c)) != Some(*head) {
                    out.push(check(
                        "acrostic_head",
                        json!({ "line": index + 1, "expected": head.to_string() }),
                    ));
                }
                let count = han_count(line);
                if count != length {
                    out.push(check(
                        "acrostic_length",
                        json!({ "line": index + 1, "expected": length, "actual": count }),
                    ));
                }
            }
        }
        Preset::Couplet => {
            let Ok(upper) = couplet_upper(&request.text) else {
                return out;
            };
            let lower = lines(output).into_iter().find_map(|line| {
                line.strip_prefix("下联")
                    .map(|rest| rest.trim_start_matches(['：', ':']).trim())
            });
            match lower {
                None => out.push(check("couplet_format", json!({}))),
                Some(lower) if han_count(lower) != han_count(&upper) => out.push(check(
                    "couplet_length",
                    json!({ "expected": han_count(&upper), "actual": han_count(lower) }),
                )),
                Some(_) => {}
            }
        }
        Preset::Blessing | Preset::Custom => {}
    }
    out
}

#[cfg(test)]
#[path = "creative_test.rs"]
mod tests;
