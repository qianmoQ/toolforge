//! 单个与批量解析、CSV 导出。批量输入按换行、逗号、分号与空白切分，重复号码只解析一次。

use serde::{Deserialize, Serialize};
use tf_plugin_api::{PluginError, PluginResult};

use crate::idcard::{self, Date, Gender, Report, Status};

pub const MAX_NUMBERS: usize = 10_000;
pub const MAX_INPUT: usize = 1024 * 1024;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ParseArgs {
    pub input: String,
    /// 计算年龄用的当天日期（YYYY-MM-DD）；不填时用系统时间
    #[serde(default)]
    pub today: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportArgs {
    pub input: String,
    #[serde(default)]
    pub today: Option<String>,
    /// 导出时只保留地址码与最后 4 位
    #[serde(default)]
    pub mask: bool,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub valid: usize,
    pub unconfirmed: usize,
    pub invalid: usize,
    pub duplicates: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Batch {
    pub reports: Vec<Report>,
    pub summary: Summary,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub csv: String,
    pub rows: usize,
}

pub fn today(text: Option<&str>) -> PluginResult<Date> {
    match text.map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => {
            Date::parse(text).ok_or_else(|| PluginError::new("id.bad_today").with("value", text))
        }
        None => {
            let days = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs() as i64 / 86_400);
            // 按北京时间计算当天（UTC+8）
            Ok(Date::from_unix_days((days * 86_400 + 8 * 3600) / 86_400))
        }
    }
}

pub fn parse_one(args: ParseArgs) -> PluginResult<Report> {
    let today = today(args.today.as_deref())?;
    let input = args.input.trim();
    if input.is_empty() {
        return Err(PluginError::new("id.empty"));
    }
    Ok(idcard::parse(input, today))
}

fn split(input: &str) -> PluginResult<Vec<&str>> {
    if input.len() > MAX_INPUT {
        return Err(PluginError::new("id.too_large").with("mb", 1));
    }
    let items: Vec<&str> = input
        .split(|c: char| {
            c == '\n' || c == ',' || c == ';' || c == '，' || c == '；' || c.is_whitespace()
        })
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if items.is_empty() {
        return Err(PluginError::new("id.empty"));
    }
    if items.len() > MAX_NUMBERS {
        return Err(PluginError::new("id.too_many").with("max", MAX_NUMBERS));
    }
    Ok(items)
}

pub fn batch(args: ParseArgs) -> PluginResult<Batch> {
    let today = today(args.today.as_deref())?;
    let mut seen = std::collections::HashSet::new();
    let mut summary = Summary::default();
    let mut reports = Vec::new();
    for item in split(&args.input)? {
        let report = idcard::parse(item, today);
        // 15 位与升位后的 18 位视为同一个号码
        let key = report
            .normalized
            .clone()
            .unwrap_or_else(|| item.to_ascii_uppercase());
        if !seen.insert(key) {
            summary.duplicates += 1;
            continue;
        }
        match report.status {
            Status::Valid => summary.valid += 1,
            Status::Unconfirmed => summary.unconfirmed += 1,
            Status::Invalid => summary.invalid += 1,
        }
        reports.push(report);
    }
    Ok(Batch { reports, summary })
}

fn field(text: &str) -> String {
    // 防止表格软件把以 = + - @ 开头的值当成公式
    let safe = if text.starts_with(['=', '+', '-', '@']) {
        format!("'{text}")
    } else {
        text.to_owned()
    };
    if safe.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", safe.replace('"', "\"\""))
    } else {
        safe
    }
}

/// 导出 CSV：表头用英文字段名，号码列前加制表符防止表格软件按数字显示
pub fn export(args: ExportArgs) -> PluginResult<Exported> {
    let batch = batch(ParseArgs {
        input: args.input,
        today: args.today,
    })?;
    let mut csv =
        String::from("number,status,province,city,county,birth,age,gender,check,issues\r\n");
    for report in &batch.reports {
        let number = report
            .normalized
            .clone()
            .unwrap_or_else(|| report.input.clone());
        let number = if args.mask {
            idcard::mask(&number)
        } else {
            number
        };
        let region = report.region.as_ref();
        let status = match report.status {
            Status::Valid => "valid",
            Status::Unconfirmed => "unconfirmed",
            Status::Invalid => "invalid",
        };
        let gender = match report.gender {
            Some(Gender::Male) => "male",
            Some(Gender::Female) => "female",
            None => "",
        };
        let check = report.check.as_ref().map_or(String::new(), |c| {
            if c.ok {
                "ok".into()
            } else {
                format!("expected {}", c.expected)
            }
        });
        let issues: Vec<&str> = report.issues.iter().map(|i| i.code.as_str()).collect();
        let cells = [
            format!("\t{number}"),
            status.to_owned(),
            region.and_then(|r| r.province.clone()).unwrap_or_default(),
            region.and_then(|r| r.city.clone()).unwrap_or_default(),
            region.and_then(|r| r.county.clone()).unwrap_or_default(),
            if args.mask {
                String::new()
            } else {
                report.birth.clone().unwrap_or_default()
            },
            report.age.map(|a| a.to_string()).unwrap_or_default(),
            gender.to_owned(),
            check,
            issues.join(" "),
        ];
        csv.push_str(&cells.iter().map(|c| field(c)).collect::<Vec<_>>().join(","));
        csv.push_str("\r\n");
    }
    Ok(Exported {
        csv,
        rows: batch.reports.len(),
    })
}

#[cfg(test)]
#[path = "batch_test.rs"]
mod tests;
