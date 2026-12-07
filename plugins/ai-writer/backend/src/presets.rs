//! 自定义创意写作预设的导入导出。文件格式：
//! `{"schemaVersion": 1, "kind": "toolforge.ai-writer.presets", "presets": [{"name": …, "instruction": …}]}`。
//! 导入时逐条校验，名称重复或内容不合规的条目跳过并计数，不让一条坏数据拖垮整个文件。

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tf_plugin_api::{PluginError, PluginResult};

pub const KIND: &str = "toolforge.ai-writer.presets";
pub const SCHEMA_VERSION: u64 = 1;
pub const MAX_PRESETS: usize = 100;
pub const MAX_NAME: usize = 40;
pub const MAX_INSTRUCTION: usize = 500;
/// 导入文件的大小上限（字符）
const MAX_FILE: usize = 200_000;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CustomPreset {
    pub name: String,
    pub instruction: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportArgs {
    pub presets: Vec<CustomPreset>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub text: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportArgs {
    pub text: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub presets: Vec<CustomPreset>,
    /// 不合规或重名而跳过的条目数
    pub skipped: usize,
}

/// 整理一条预设：去掉首尾空白，名称和指令都不能为空，长度有上限
pub fn normalize(preset: &CustomPreset) -> Option<CustomPreset> {
    let name = preset.name.trim();
    let instruction = preset.instruction.trim();
    let fits = |s: &str, max: usize| !s.is_empty() && s.chars().count() <= max;
    (fits(name, MAX_NAME) && fits(instruction, MAX_INSTRUCTION)).then(|| CustomPreset {
        name: name.to_owned(),
        instruction: instruction.to_owned(),
    })
}

pub fn export(args: ExportArgs) -> PluginResult<Exported> {
    if args.presets.len() > MAX_PRESETS {
        return Err(PluginError::new("ai.presets_too_many").with("max", MAX_PRESETS));
    }
    let presets: Vec<CustomPreset> = args.presets.iter().filter_map(normalize).collect();
    let text = serde_json::to_string_pretty(
        &json!({ "schemaVersion": SCHEMA_VERSION, "kind": KIND, "presets": presets }),
    )
    .map_err(|e| PluginError::new("ai.presets_invalid").with("detail", e.to_string()))?;
    Ok(Exported { text })
}

pub fn import(args: ImportArgs) -> PluginResult<Imported> {
    if args.text.chars().count() > MAX_FILE {
        return Err(PluginError::new("ai.presets_invalid").with("detail", "too large"));
    }
    let value: Value = serde_json::from_str(&args.text)
        .map_err(|e| PluginError::new("ai.presets_invalid").with("detail", e.to_string()))?;
    if value.get("kind").and_then(Value::as_str) != Some(KIND) {
        return Err(PluginError::new("ai.presets_wrong_kind"));
    }
    let version = value
        .get("schemaVersion")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    if version == 0 || version > SCHEMA_VERSION {
        return Err(PluginError::new("ai.presets_version").with("version", version));
    }
    let items = value
        .get("presets")
        .and_then(Value::as_array)
        .ok_or_else(|| PluginError::new("ai.presets_invalid").with("detail", "presets"))?;
    let mut presets: Vec<CustomPreset> = Vec::new();
    let mut skipped = 0;
    for item in items {
        let parsed = serde_json::from_value::<CustomPreset>(item.clone())
            .ok()
            .as_ref()
            .and_then(normalize);
        match parsed {
            Some(preset)
                if presets.len() < MAX_PRESETS
                    && !presets.iter().any(|p| p.name == preset.name) =>
            {
                presets.push(preset)
            }
            _ => skipped += 1,
        }
    }
    Ok(Imported { presets, skipped })
}

#[cfg(test)]
#[path = "presets_test.rs"]
mod tests;
