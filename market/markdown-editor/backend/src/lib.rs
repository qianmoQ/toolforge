//! Markdown 编辑器插件后端：GFM 渲染、安全过滤、目录与统计，导出独立 HTML 与保存长图，以及 AI 处理结果与原文的对比。

mod diff;
mod export;
mod image;
mod math;
mod mermaid;
mod render;
mod styled;
mod toc;

use serde_json::Value;
use tf_plugin_api::{Manifest, PluginResult, ToolPlugin, parse_args, to_value, unknown_function};

const MANIFEST: &str = include_str!("../../manifest.json");

pub struct MarkdownEditor {
    manifest: Manifest,
}

impl Default for MarkdownEditor {
    fn default() -> Self {
        Self {
            manifest: Manifest::from_static(MANIFEST),
        }
    }
}

impl ToolPlugin for MarkdownEditor {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn call(&self, function: &str, args: Value) -> PluginResult<Value> {
        match function {
            "render" => to_value(render::render(parse_args(args)?)?),
            "export_html" => to_value(export::export_html(parse_args(args)?)?),
            "export_styled" => to_value(styled::styled_html(parse_args(args)?)?),
            "diff" => to_value(diff::diff(parse_args(args)?)?),
            "toc" => to_value(toc::toc(parse_args(args)?)?),
            "save_image" => to_value(image::save_image(parse_args(args)?)?),
            other => Err(unknown_function(other)),
        }
    }
}

tf_plugin_guest::export_plugin!(MarkdownEditor);

#[cfg(test)]
#[path = "lib_test.rs"]
mod tests;
