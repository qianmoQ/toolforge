use super::*;

const TODAY: Date = Date {
    year: 2026,
    month: 12,
    day: 7,
};

fn codes(report: &Report) -> Vec<&str> {
    report.issues.iter().map(|i| i.code.as_str()).collect()
}

#[test]
fn standard_examples_parse_and_validate() {
    // GB 11643-1999 附录中的示例号码
    let report = parse("11010519491231002X", TODAY);
    assert_eq!(report.status, Status::Valid);
    assert_eq!(report.birth.as_deref(), Some("1949-12-31"));
    assert_eq!(report.age, Some(76));
    assert_eq!(report.gender, Some(Gender::Female));
    assert_eq!(
        report.check,
        Some(Check {
            expected: "X".into(),
            actual: "X".into(),
            ok: true
        })
    );
    let region = report.region.unwrap();
    assert_eq!(
        (
            region.province.as_deref(),
            region.city,
            region.county.as_deref()
        ),
        (Some("北京市"), None, Some("朝阳区"))
    );

    let report = parse("440524188001010014", TODAY);
    assert_eq!(report.status, Status::Valid);
    assert_eq!(report.gender, Some(Gender::Male));
    assert_eq!(report.age, Some(146));
}

#[test]
fn check_digit_follows_iso_7064() {
    assert_eq!(check_digit("11010519491231002"), Some('X'));
    assert_eq!(check_digit("44052418800101001"), Some('4'));
    assert_eq!(check_digit("1101051949123100"), None);
    assert_eq!(check_digit("1101051949123100A"), None);
}

#[test]
fn wrong_check_digits_say_what_was_expected() {
    let report = parse("110105194912310021", TODAY);
    assert_eq!(report.status, Status::Invalid);
    assert_eq!(
        report.issues[0],
        Issue {
            code: "id.check_mismatch".into(),
            params: json!({ "expected": "X", "actual": "1" })
        }
    );
    assert_eq!(report.normalized, None);
    // 生日、性别仍然给出，便于核对是哪一位写错
    assert_eq!(report.birth.as_deref(), Some("1949-12-31"));
}

#[test]
fn fifteen_digit_numbers_are_upgraded() {
    let report = parse("110105491231002", TODAY);
    assert_eq!(report.status, Status::Valid);
    assert_eq!(report.normalized.as_deref(), Some("11010519491231002X"));
    assert_eq!(report.length, 15);
    assert!(report.check.is_none());
    assert_eq!(codes(&report), vec!["id.legacy"]);
}

#[test]
fn separators_and_lowercase_x_are_accepted() {
    assert_eq!(parse(" 110105 19491231 002x ", TODAY).status, Status::Valid);
    assert_eq!(parse("110105-19491231-002X", TODAY).status, Status::Valid);
}

#[test]
fn malformed_numbers_explain_the_problem() {
    assert_eq!(
        parse("12345", TODAY).issues[0],
        Issue {
            code: "id.length".into(),
            params: json!({ "length": 5 })
        }
    );
    assert_eq!(
        parse("1101051949123100AX", TODAY).issues[0],
        Issue {
            code: "id.chars".into(),
            params: json!({ "position": 17 })
        }
    );
    let bad_date = parse(&with_check("11010519490231001"), TODAY);
    assert_eq!(codes(&bad_date), vec!["id.birth_invalid"]);
    let future = parse(&with_check("11010520300101001"), TODAY);
    assert_eq!(codes(&future), vec!["id.birth_future"]);
    assert_eq!(future.status, Status::Invalid);
}

fn with_check(first17: &str) -> String {
    format!("{first17}{}", check_digit(first17).unwrap())
}

#[test]
fn unknown_and_retired_regions() {
    // 990000 不在码表中：编码正确但无法确认地区
    let unknown = parse(&with_check("99010119900101001"), TODAY);
    assert_eq!(unknown.status, Status::Unconfirmed);
    assert_eq!(codes(&unknown), vec!["id.region_unknown"]);
    // 崇文区（110103）2010 年并入东城区：号码仍然有效，提示代码已停用
    let retired = parse(&with_check("11010319800101001"), TODAY);
    assert_eq!(retired.status, Status::Valid);
    assert_eq!(codes(&retired), vec!["id.region_retired"]);
    let region = retired.region.unwrap();
    assert_eq!(region.county.as_deref(), Some("崇文区"));
    assert!(!region.current && region.known);
}

#[test]
fn names_follow_the_birth_year() {
    // 常熟市 1995 年启用 320581 之前的出生年份，取最早的记录
    let report = parse(&with_check("32058119900101001"), TODAY);
    let region = report.region.unwrap();
    assert_eq!(region.city.as_deref(), Some("苏州市"));
    assert_eq!(region.county.as_deref(), Some("常熟市"));
}

#[test]
fn centenarian_sequences_and_ages_around_birthdays() {
    assert!(parse(&with_check("11010519200101996"), TODAY).centenarian);
    let before = parse(&with_check("11010520001208001"), TODAY);
    assert_eq!(before.age, Some(25));
    let on = parse(&with_check("11010520001207001"), TODAY);
    assert_eq!(on.age, Some(26));
}

#[test]
fn leap_days_and_unix_dates() {
    assert_eq!(
        parse(&with_check("11010520000229001"), TODAY).status,
        Status::Valid
    );
    assert_eq!(
        codes(&parse(&with_check("11010519000229001"), TODAY)),
        vec!["id.birth_invalid"]
    );
    assert_eq!(
        Date::from_unix_days(0),
        Date {
            year: 1970,
            month: 1,
            day: 1
        }
    );
    assert_eq!(
        Date::from_unix_days(20_429),
        Date {
            year: 2025,
            month: 12,
            day: 7
        }
    );
    assert_eq!(Date::parse("2026-02-29"), None);
}

#[test]
fn masking_keeps_region_and_last_four() {
    assert_eq!(mask("11010519491231002X"), "110105********002X");
    assert_eq!(mask("123"), "***");
}
