use super::*;
use crate::loan::Part;

fn args(parts: Vec<Part>, method: Method) -> PlanArgs {
    PlanArgs {
        loan: Loan {
            parts,
            months: 360,
            method,
            rate_changes: vec![],
            prepayments: vec![],
        },
        start: Some("2026-12".into()),
    }
}

fn combo() -> Vec<Part> {
    vec![
        Part {
            kind: Kind::Commercial,
            amount: 700_000.0,
            rate: 4.9,
        },
        Part {
            kind: Kind::Fund,
            amount: 300_000.0,
            rate: 3.1,
        },
    ]
}

#[test]
fn combined_loans_add_up_month_by_month() {
    let result = plan(args(combo(), Method::EqualPayment)).unwrap();
    let first = &result.rows[0];
    assert_eq!(first.parts.len(), 2);
    let sum: f64 = first.parts.iter().map(|p| p.payment).sum();
    assert!((first.payment - sum).abs() < 0.005);
    assert_eq!(first.date.as_deref(), Some("2026-12"));
    assert_eq!(result.rows[1].date.as_deref(), Some("2027-01"));
    assert_eq!(result.rows.len(), 360);
    assert_eq!(result.rows.last().unwrap().balance, 0.0);
    // 另一种方式（等额本金）总利息更少
    assert!(result.other.total_interest < result.summary.total_interest);
    assert!(result.other.first_payment > result.summary.first_payment);
}

#[test]
fn prepayment_comparison_reports_savings() {
    let result = prepay(PrepayArgs {
        plan: args(combo(), Method::EqualPayment),
        prepayment: Prepayment {
            kind: Kind::Commercial,
            month: 24,
            amount: 100_000.0,
            strategy: Strategy::ShortenTerm,
        },
    })
    .unwrap();
    assert!(result.shorten_term.interest_saved > result.reduce_payment.interest_saved);
    // 组合贷里公积金那笔仍是 30 年，整体期数不变；商贷本身缩短
    assert_eq!(result.shorten_term.months_saved, 0);
    assert!(result.shorten_term.part_months_saved > 0);
    assert_eq!(result.reduce_payment.part_months_saved, 0);
    assert_eq!(result.reduce_payment.months_saved, 0);
    assert!(result.reduce_payment.next_payment.unwrap() < result.baseline.first_payment);
    assert_eq!(result.shorten_term.summary.total_prepaid, 100_000.0);
}

#[test]
fn prepayment_needs_a_matching_loan() {
    let only_fund = vec![Part {
        kind: Kind::Fund,
        amount: 300_000.0,
        rate: 3.1,
    }];
    let error = prepay(PrepayArgs {
        plan: args(only_fund, Method::EqualPayment),
        prepayment: Prepayment {
            kind: Kind::Commercial,
            month: 24,
            amount: 1.0,
            strategy: Strategy::ShortenTerm,
        },
    })
    .unwrap_err();
    assert_eq!(error.code, "loan.no_such_part");
}

#[test]
fn csv_has_one_line_per_month_and_part_columns() {
    let exported = export(args(combo(), Method::EqualPrincipal)).unwrap();
    let lines: Vec<&str> = exported.csv.lines().collect();
    assert_eq!(lines.len(), 361);
    assert!(lines[0].ends_with("fund_payment,fund_principal,fund_interest,fund_balance"));
    assert!(lines[1].starts_with("1,2026-12,"));
}

#[test]
fn month_labels_roll_over_years_and_reject_garbage() {
    assert_eq!(month_label("2026-11", 2).as_deref(), Some("2027-01"));
    assert_eq!(month_label("2026-13", 0), None);
    assert_eq!(month_label("soon", 0), None);
}

#[test]
fn quick_summaries_take_flat_arguments() {
    let result = quick(QuickArgs {
        commercial_amount: 1_000_000.0,
        commercial_rate: 4.9,
        fund_amount: 0.0,
        fund_rate: 0.0,
        years: 30,
        method: Method::EqualPayment,
    })
    .unwrap();
    assert_eq!(result.summary.first_payment, 5307.27);
    assert_eq!(result.other.first_payment, 6861.11);
    let none = quick(QuickArgs {
        commercial_amount: 0.0,
        commercial_rate: 0.0,
        fund_amount: 0.0,
        fund_rate: 0.0,
        years: 30,
        method: Method::EqualPayment,
    });
    assert_eq!(none.unwrap_err().code, "loan.no_amount");
}
