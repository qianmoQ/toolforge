//! 公民身份号码（GB 11643-1999）：6 位地址码、8 位出生日期、3 位顺序码（奇数为男、偶数为女，
//! 996–999 留给百岁以上老人）、1 位 ISO 7064 MOD 11-2 校验码。15 位旧号码补上世纪「19」并计算校验码。
//! 只解析号码本身的编码，不涉及任何实名信息。

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::divisions;

const WEIGHTS: [u32; 17] = [7, 9, 10, 5, 8, 4, 2, 1, 6, 3, 7, 9, 10, 5, 8, 4, 2];
const CHECK: [char; 11] = ['1', '0', 'X', '9', '8', '7', '6', '5', '4', '3', '2'];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Date {
    pub year: i32,
    pub month: u32,
    pub day: u32,
}

impl Date {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(3, '-');
        let date = Date {
            year: parts.next()?.parse().ok()?,
            month: parts.next()?.parse().ok()?,
            day: parts.next()?.parse().ok()?,
        };
        date.valid().then_some(date)
    }

    fn valid(&self) -> bool {
        (1..=12).contains(&self.month)
            && self.day >= 1
            && self.day <= days_in_month(self.year, self.month)
    }

    fn format(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }

    /// 从 1970-01-01 起的天数换算日期（Howard Hinnant 的 civil_from_days）
    pub fn from_unix_days(days: i64) -> Self {
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
        let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
        let year = (yoe + era * 400) as i32 + i32::from(month <= 2);
        Date { year, month, day }
    }
}

fn leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        2 if leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 周岁：今年生日还没到就减一
fn age(birth: Date, today: Date) -> i32 {
    let had_birthday = (today.month, today.day) >= (birth.month, birth.day);
    today.year - birth.year - i32::from(!had_birthday)
}

/// 前 17 位对应的校验码
pub fn check_digit(first17: &str) -> Option<char> {
    let digits: Vec<u32> = first17
        .chars()
        .map(|c| c.to_digit(10))
        .collect::<Option<_>>()?;
    if digits.len() != 17 {
        return None;
    }
    let sum: u32 = digits.iter().zip(WEIGHTS).map(|(d, w)| d * w).sum();
    Some(CHECK[(sum % 11) as usize])
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// 编码完全正确
    Valid,
    /// 编码正确，但地址码不在内置码表中（可能是更新的区划），无法确认
    Unconfirmed,
    Invalid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Gender {
    Male,
    Female,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub code: String,
    pub params: Value,
}

fn issue(code: &str, params: Value) -> Issue {
    Issue {
        code: code.to_owned(),
        params,
    }
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Region {
    pub code: String,
    pub province: Option<String>,
    pub city: Option<String>,
    pub county: Option<String>,
    /// 地址码在码表中有记录
    pub known: bool,
    /// 地址码现在仍在使用（已撤销的旧代码为 false，号码本身仍然有效）
    pub current: bool,
    /// 这个地址码的历次名称
    pub history: Vec<divisions::Name>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    pub expected: String,
    pub actual: String,
    pub ok: bool,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub input: String,
    pub status: Status,
    /// 规范化的 18 位号码（15 位号码升位后）；格式不对时为 None
    pub normalized: Option<String>,
    /// 原号码位数：18 或 15
    pub length: usize,
    pub region: Option<Region>,
    pub birth: Option<String>,
    pub age: Option<i32>,
    pub gender: Option<Gender>,
    pub sequence: Option<String>,
    /// 顺序码 996–999：百岁老人专用
    pub centenarian: bool,
    /// 18 位号码的校验结果；15 位号码没有校验码
    pub check: Option<Check>,
    pub issues: Vec<Issue>,
}

fn region(code: &str, year: i32) -> Region {
    let number: u32 = code.parse().unwrap_or(0);
    let name = |c: u32| divisions::name_in(c, year).map(str::to_owned);
    // 直辖市下的「市辖区」「县」只是分组，不是真正的地级名称
    let city = (!(number / 100).is_multiple_of(100))
        .then(|| name(number / 100 * 100))
        .flatten()
        .filter(|n| {
            n != "市辖区" && n != "县" && n != "省直辖县级行政区划" && n != "自治区直辖县级行政区划"
        });
    Region {
        code: code.to_owned(),
        province: name(number / 10_000 * 10_000),
        city,
        county: (!number.is_multiple_of(100))
            .then(|| name(number))
            .flatten(),
        known: divisions::names(number).is_some(),
        current: divisions::current(number),
        history: divisions::names(number)
            .map(<[_]>::to_vec)
            .unwrap_or_default(),
    }
}

/// 输入中的空白、连字符等分隔符去掉，小写 x 视为 X
fn clean(input: &str) -> String {
    input
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

pub fn parse(input: &str, today: Date) -> Report {
    let text = clean(input);
    let mut report = Report {
        input: input.trim().to_owned(),
        status: Status::Invalid,
        normalized: None,
        length: text.chars().count(),
        region: None,
        birth: None,
        age: None,
        gender: None,
        sequence: None,
        centenarian: false,
        check: None,
        issues: Vec::new(),
    };
    let well_formed = match report.length {
        18 => {
            text[..17].bytes().all(|b| b.is_ascii_digit())
                && matches!(text.as_bytes()[17], b'0'..=b'9' | b'X')
        }
        15 => text.bytes().all(|b| b.is_ascii_digit()),
        _ => {
            report
                .issues
                .push(issue("id.length", json!({ "length": report.length })));
            return report;
        }
    };
    if !well_formed {
        // 指出第一个不合规的位置（从 1 开始）
        let position = text
            .chars()
            .position(|c| !c.is_ascii_digit())
            .map_or(0, |p| p + 1);
        report
            .issues
            .push(issue("id.chars", json!({ "position": position })));
        return report;
    }
    let first17 = if report.length == 15 {
        format!("{}19{}", &text[..6], &text[6..15])
    } else {
        text[..17].to_owned()
    };
    let birth = Date {
        year: first17[6..10].parse().unwrap_or(0),
        month: first17[10..12].parse().unwrap_or(0),
        day: first17[12..14].parse().unwrap_or(0),
    };
    let sequence = &first17[14..17];
    let expected = check_digit(&first17).unwrap_or('?');

    report.region = Some(region(&first17[..6], birth.year.max(1980)));
    report.sequence = Some(sequence.to_owned());
    report.centenarian = matches!(sequence, "996" | "997" | "998" | "999");
    report.gender = Some(if sequence.as_bytes()[2] % 2 == 1 {
        Gender::Male
    } else {
        Gender::Female
    });

    let mut invalid = false;
    if !birth.valid() || birth.year < 1800 {
        report.issues.push(issue(
            "id.birth_invalid",
            json!({ "value": &first17[6..14] }),
        ));
        invalid = true;
    } else if birth > today {
        report
            .issues
            .push(issue("id.birth_future", json!({ "date": birth.format() })));
        invalid = true;
    } else {
        report.birth = Some(birth.format());
        report.age = Some(age(birth, today));
    }
    if report.length == 18 {
        let actual = text.chars().nth(17).unwrap_or('?');
        let ok = actual == expected;
        if !ok {
            report.issues.push(issue(
                "id.check_mismatch",
                json!({ "expected": expected.to_string(), "actual": actual.to_string() }),
            ));
            invalid = true;
        }
        report.check = Some(Check {
            expected: expected.to_string(),
            actual: actual.to_string(),
            ok,
        });
    } else {
        report.issues.push(issue("id.legacy", json!({})));
    }
    let known = report.region.as_ref().is_some_and(|r| r.known);
    if !known {
        report.issues.push(issue(
            "id.region_unknown",
            json!({ "code": &first17[..6], "year": divisions::DATA_YEAR }),
        ));
    } else if report.region.as_ref().is_some_and(|r| !r.current) {
        report.issues.push(issue("id.region_retired", json!({})));
    }
    report.normalized = (!invalid).then(|| format!("{first17}{expected}"));
    report.status = if invalid {
        Status::Invalid
    } else if known {
        Status::Valid
    } else {
        Status::Unconfirmed
    };
    report
}

/// 只显示地址码与最后 4 位，用于导出与分享
pub fn mask(number: &str) -> String {
    let chars: Vec<char> = number.chars().collect();
    if chars.len() <= 10 {
        return "*".repeat(chars.len());
    }
    let keep_end = 4;
    chars[..6].iter().collect::<String>()
        + &"*".repeat(chars.len() - 6 - keep_end)
        + &chars[chars.len() - keep_end..].iter().collect::<String>()
}

#[cfg(test)]
#[path = "idcard_test.rs"]
mod tests;
