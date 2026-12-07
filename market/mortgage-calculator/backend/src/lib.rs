//! 房贷计算器（在线安装插件）：等额本息与等额本金对比、商贷公积金组合贷、利率调整（LPR 重定价）
//! 与提前还款（缩短年限 / 减少月供）方案对比，生成逐月还款计划并导出 CSV。全部在本机计算。

mod loan;
mod plan;

use serde_json::Value;
use tf_plugin_api::{Manifest, PluginResult, ToolPlugin, parse_args, to_value, unknown_function};

const MANIFEST: &str = include_str!("../../manifest.json");

pub struct MortgageCalculator {
    manifest: Manifest,
}

impl Default for MortgageCalculator {
    fn default() -> Self {
        Self {
            manifest: Manifest::from_static(MANIFEST),
        }
    }
}

impl ToolPlugin for MortgageCalculator {
    fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    fn call(&self, function: &str, args: Value) -> PluginResult<Value> {
        match function {
            "plan" => to_value(plan::plan(parse_args(args)?)?),
            "summary" => to_value(plan::quick(parse_args(args)?)?),
            "prepay" => to_value(plan::prepay(parse_args(args)?)?),
            "export" => to_value(plan::export(parse_args(args)?)?),
            other => Err(unknown_function(other)),
        }
    }
}

tf_plugin_guest::export_plugin!(MortgageCalculator);

#[cfg(test)]
#[path = "lib_test.rs"]
mod tests;
