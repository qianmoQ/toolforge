//! 身份证号码解析（在线安装插件）：离线解析公民身份号码的地区、出生日期、年龄、性别与校验码，
//! 支持 15 位旧号码与批量解析导出。只解析编码，不查询、不保存任何实名信息。

mod batch;
mod divisions;
mod idcard;

use serde_json::Value;
use tf_plugin_api::{Manifest, PluginResult, ToolPlugin, parse_args, to_value, unknown_function};

const MANIFEST: &str = include_str!("../../manifest.json");

pub struct IdCardParser {
    manifest: Manifest,
}

impl Default for IdCardParser {
    fn default() -> Self {
        Self {
            manifest: Manifest::from_static(MANIFEST),
        }
    }
}

impl ToolPlugin for IdCardParser {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn call(&self, function: &str, args: Value) -> PluginResult<Value> {
        match function {
            "parse" => to_value(batch::parse_one(parse_args(args)?)?),
            "batch" => to_value(batch::batch(parse_args(args)?)?),
            "export" => to_value(batch::export(parse_args(args)?)?),
            other => Err(unknown_function(other)),
        }
    }
}

tf_plugin_guest::export_plugin!(IdCardParser);

#[cfg(test)]
#[path = "lib_test.rs"]
mod tests;
