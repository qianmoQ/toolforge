//! GB/T 2260 行政区划代码时间线（民政部数据，截至 2020 年）。身份证的地址码是首次申领时的
//! 区划代码，撤销或改名后号码不变，所以按出生年份取当时的名称，并保留历次名称。

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Serialize;

const DATA: &str = include_str!("../data/divisions.tsv");
/// 数据覆盖到的最后一年
pub const DATA_YEAR: i32 = 2020;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Name {
    pub name: String,
    /// 启用年份；None 表示 1980 年以前就已使用
    pub start: Option<i32>,
    /// 停用年份；None 表示仍在使用
    pub end: Option<i32>,
}

fn table() -> &'static HashMap<u32, Vec<Name>> {
    static TABLE: OnceLock<HashMap<u32, Vec<Name>>> = OnceLock::new();
    TABLE.get_or_init(|| {
        let mut map: HashMap<u32, Vec<Name>> = HashMap::new();
        for line in DATA
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
        {
            let mut parts = line.split('\t');
            let (Some(code), Some(name)) =
                (parts.next().and_then(|c| c.parse().ok()), parts.next())
            else {
                continue;
            };
            let year = |s: Option<&str>| s.and_then(|s| s.parse().ok());
            let entry = Name {
                name: name.to_owned(),
                start: year(parts.next()),
                end: year(parts.next()),
            };
            map.entry(code).or_default().push(entry);
        }
        map
    })
}

pub fn names(code: u32) -> Option<&'static [Name]> {
    table().get(&code).map(Vec::as_slice)
}

/// 某一年在用的名称；那一年没有记录时取最接近的一条
pub fn name_in(code: u32, year: i32) -> Option<&'static str> {
    let list = names(code)?;
    let active = |n: &&Name| n.start.is_none_or(|s| s <= year) && n.end.is_none_or(|e| year < e);
    list.iter()
        .find(active)
        .or_else(|| {
            list.iter()
                .filter(|n| n.start.is_some_and(|s| s > year))
                .min_by_key(|n| n.start)
        })
        .or_else(|| list.last())
        .map(|n| n.name.as_str())
}

/// 代码现在是否仍在使用
pub fn current(code: u32) -> bool {
    names(code).is_some_and(|list| list.iter().any(|n| n.end.is_none()))
}

#[cfg(test)]
pub fn count() -> usize {
    table().len()
}
