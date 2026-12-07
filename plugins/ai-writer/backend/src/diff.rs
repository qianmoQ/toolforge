//! 结果与原文的对比：按词（英文单词、数字）、单个汉字、空白与标点切分做差异，
//! 再把同一句里相邻的改动合成一处，界面逐处采纳或保留原文；合并后的文本也在这里生成。

use serde::{Deserialize, Serialize};
use similar::{Algorithm, ChangeTag, utils::diff_slices};
use tf_plugin_api::{PluginError, PluginResult};

/// 对比的文本上限（字符数，两段各自计算）
pub const MAX_CHARS: usize = 40_000;
/// 两处改动之间的相同文字不超过这么多字且不含句末标点时，合成一处
const JOIN_GAP: usize = 12;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffArgs {
    pub before: String,
    pub after: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MergeArgs {
    pub before: String,
    pub after: String,
    /// 不采纳（保留原文）的改动编号
    #[serde(default)]
    pub rejected: Vec<usize>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Part {
    Equal {
        text: String,
    },
    Change {
        id: usize,
        removed: String,
        added: String,
    },
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub parts: Vec<Part>,
    pub changes: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Merged {
    pub text: String,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Word,
    Space,
    Single,
}

fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() && !is_wide(c) {
        Class::Word
    } else {
        Class::Single
    }
}

pub fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut current: Option<Class> = None;
    for (i, c) in text.char_indices() {
        let kind = class(c);
        if !(current == Some(kind) && kind != Class::Single) && i > start {
            out.push(&text[start..i]);
            start = i;
        }
        current = Some(kind);
    }
    if start < text.len() {
        out.push(&text[start..]);
    }
    out
}

fn ends_sentence(text: &str) -> bool {
    text.contains(['。', '！', '？', '.', '!', '?', '\n', '；', ';'])
}

fn check(before: &str, after: &str) -> PluginResult<()> {
    for text in [before, after] {
        if text.chars().count() > MAX_CHARS {
            return Err(PluginError::new("ai.diff_too_long").with("max", MAX_CHARS));
        }
    }
    Ok(())
}

pub fn diff(args: DiffArgs) -> PluginResult<Diff> {
    check(&args.before, &args.after)?;
    let old = tokens(&args.before);
    let new = tokens(&args.after);
    // 先得到 相同 / 删除 / 新增 的片段序列
    let mut raw: Vec<(ChangeTag, String)> = Vec::new();
    for (tag, slice) in diff_slices(Algorithm::Myers, &old, &new) {
        let text = slice.concat();
        match raw.last_mut() {
            Some((last, existing)) if *last == tag => existing.push_str(&text),
            _ => raw.push((tag, text)),
        }
    }
    // 再把相邻的改动合成一处；同一句内被很短的相同文字隔开的两处也合并
    let mut parts: Vec<Part> = Vec::new();
    let mut i = 0;
    while i < raw.len() {
        let (tag, text) = &raw[i];
        if *tag == ChangeTag::Equal {
            parts.push(Part::Equal { text: text.clone() });
            i += 1;
            continue;
        }
        let (mut removed, mut added) = (String::new(), String::new());
        while i < raw.len() {
            let (tag, text) = &raw[i];
            match tag {
                ChangeTag::Delete => removed.push_str(text),
                ChangeTag::Insert => added.push_str(text),
                ChangeTag::Equal => {
                    let joins = i + 1 < raw.len()
                        && text.chars().count() <= JOIN_GAP
                        && !ends_sentence(text);
                    if !joins {
                        break;
                    }
                    removed.push_str(text);
                    added.push_str(text);
                }
            }
            i += 1;
        }
        let id = parts
            .iter()
            .filter(|p| matches!(p, Part::Change { .. }))
            .count();
        parts.push(Part::Change { id, removed, added });
    }
    let changes = parts
        .iter()
        .filter(|p| matches!(p, Part::Change { .. }))
        .count();
    Ok(Diff { parts, changes })
}

/// 采纳除 rejected 以外的全部改动后的文本
pub fn merge(args: MergeArgs) -> PluginResult<Merged> {
    let result = diff(DiffArgs {
        before: args.before,
        after: args.after,
    })?;
    let mut text = String::new();
    for part in result.parts {
        match part {
            Part::Equal { text: equal } => text.push_str(&equal),
            Part::Change { id, removed, added } => text.push_str(if args.rejected.contains(&id) {
                &removed
            } else {
                &added
            }),
        }
    }
    Ok(Merged { text })
}

#[cfg(test)]
#[path = "diff_test.rs"]
mod tests;
