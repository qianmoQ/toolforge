//! AI 处理结果与原文的对比：按词（英文单词、数字）、单个汉字、空白与标点切分后做差异，
//! 相邻的同类片段合并，界面直接按片段着色显示。

use serde::{Deserialize, Serialize};
use similar::{Algorithm, ChangeTag, utils::diff_slices};
use tf_plugin_api::{PluginError, PluginResult};

/// 对比的文本上限（字符数，两段各自计算）
pub const MAX_CHARS: usize = 20_000;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffArgs {
    pub before: String,
    pub after: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Equal,
    Delete,
    Insert,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    pub kind: Kind,
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub segments: Vec<Segment>,
    /// 删除与新增的字符数
    pub deleted: usize,
    pub inserted: usize,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum Class {
    Word,
    Space,
    Single,
}

fn class(c: char) -> Class {
    if c.is_whitespace() {
        Class::Space
    } else if c.is_alphanumeric() && (c.is_ascii() || !is_wide(c)) {
        Class::Word
    } else {
        // 汉字、假名、谚文与标点各自成为一个片段
        Class::Single
    }
}

fn is_wide(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

pub fn tokens(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut current: Option<Class> = None;
    for (i, c) in text.char_indices() {
        let kind = class(c);
        let joins = current == Some(kind) && kind != Class::Single;
        if !joins && i > start {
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

pub fn diff(args: DiffArgs) -> PluginResult<Diff> {
    for text in [&args.before, &args.after] {
        if text.chars().count() > MAX_CHARS {
            return Err(PluginError::new("md.diff_too_long").with("max", MAX_CHARS));
        }
    }
    let old = tokens(&args.before);
    let new = tokens(&args.after);
    let mut segments: Vec<Segment> = Vec::new();
    let (mut deleted, mut inserted) = (0, 0);
    for (tag, parts) in diff_slices(Algorithm::Myers, &old, &new) {
        let kind = match tag {
            ChangeTag::Equal => Kind::Equal,
            ChangeTag::Delete => Kind::Delete,
            ChangeTag::Insert => Kind::Insert,
        };
        let text: String = parts.concat();
        match kind {
            Kind::Delete => deleted += text.chars().count(),
            Kind::Insert => inserted += text.chars().count(),
            Kind::Equal => {}
        }
        match segments.last_mut() {
            Some(last) if last.kind == kind => last.text.push_str(&text),
            _ => segments.push(Segment { kind, text }),
        }
    }
    Ok(Diff {
        segments,
        deleted,
        inserted,
    })
}

#[cfg(test)]
#[path = "diff_test.rs"]
mod tests;
