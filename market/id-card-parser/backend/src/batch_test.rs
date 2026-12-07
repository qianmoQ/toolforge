use super::*;

fn args(input: &str) -> ParseArgs {
    ParseArgs {
        input: input.into(),
        today: Some("2026-12-07".into()),
    }
}

#[test]
fn batches_split_count_and_skip_duplicates() {
    let result = batch(args(
        "11010519491231002X\n110105491231002, 110105194912310021；12345\n11010519491231002x",
    ))
    .unwrap();
    assert_eq!(result.reports.len(), 3);
    assert_eq!(result.summary.valid, 1);
    assert_eq!(result.summary.invalid, 2);
    // 15 位号码升位后与第一条相同，小写 x 也是同一个号码
    assert_eq!(result.summary.duplicates, 2);
}

#[test]
fn rejects_empty_huge_and_bad_dates() {
    assert_eq!(batch(args(" \n ")).unwrap_err().code, "id.empty");
    let many = vec!["1"; MAX_NUMBERS + 1].join("\n");
    assert_eq!(batch(args(&many)).unwrap_err().code, "id.too_many");
    let bad = ParseArgs {
        input: "1".into(),
        today: Some("2026-13-01".into()),
    };
    assert_eq!(batch(bad).unwrap_err().code, "id.bad_today");
    assert_eq!(parse_one(args("  ")).unwrap_err().code, "id.empty");
}

#[test]
fn exports_csv_with_optional_masking() {
    let plain = export(ExportArgs {
        input: "11010519491231002X\n12345".into(),
        today: Some("2026-12-07".into()),
        mask: false,
    })
    .unwrap();
    let lines: Vec<&str> = plain.csv.lines().collect();
    assert_eq!(
        lines[0],
        "number,status,province,city,county,birth,age,gender,check,issues"
    );
    assert_eq!(
        lines[1],
        "\t11010519491231002X,valid,北京市,,朝阳区,1949-12-31,76,female,ok,"
    );
    assert_eq!(lines[2], "\t12345,invalid,,,,,,,,id.length");
    let masked = export(ExportArgs {
        input: "11010519491231002X".into(),
        today: Some("2026-12-07".into()),
        mask: true,
    })
    .unwrap();
    assert!(
        masked
            .csv
            .contains("\t110105********002X,valid,北京市,,朝阳区,,76,")
    );
    assert_eq!(field("=1+1"), "'=1+1");
    assert_eq!(field("a,b"), "\"a,b\"");
}

#[test]
fn today_defaults_to_the_system_clock() {
    assert!(today(None).unwrap().year >= 2026);
}
