use super::*;

fn loan(method: Method) -> Loan {
    Loan {
        parts: vec![Part {
            kind: Kind::Commercial,
            amount: 1_000_000.0,
            rate: 4.9,
        }],
        months: 360,
        method,
        rate_changes: vec![],
        prepayments: vec![],
    }
}

fn totals(steps: &[Step]) -> (i64, i64) {
    (
        steps.iter().map(|s| s.interest).sum(),
        steps.iter().map(|s| s.principal + s.prepaid).sum(),
    )
}

#[test]
fn equal_payment_matches_the_textbook_figure() {
    // 100 万、30 年、4.9%：月供 5307.27 元
    assert_eq!(level_payment(100_000_000, 4.9 / 1200.0, 360), 530_727);
    let l = loan(Method::EqualPayment);
    let steps = simulate(&l.parts[0], &l);
    assert_eq!(steps.len(), 360);
    assert!(steps[..359].iter().all(|s| s.payment == 530_727));
    let (interest, principal) = totals(&steps);
    assert_eq!(principal, 100_000_000);
    // 理论总利息约 910,616 元；逐月取整后相差不到几元
    assert!((interest - 91_061_619).abs() < 500, "{interest}");
    assert_eq!(steps.last().unwrap().balance, 0);
}

#[test]
fn equal_principal_matches_the_textbook_figure() {
    let l = loan(Method::EqualPrincipal);
    let steps = simulate(&l.parts[0], &l);
    // 首月 2777.78 本金 + 4083.33 利息
    assert_eq!(steps[0].payment, 686_111);
    assert!(steps[1].payment < steps[0].payment);
    let (interest, principal) = totals(&steps);
    assert_eq!(principal, 100_000_000);
    assert!((interest - 73_704_167).abs() < 300, "{interest}");
    assert_eq!(steps.len(), 360);
}

#[test]
fn zero_rates_split_the_principal_evenly() {
    let mut l = loan(Method::EqualPayment);
    l.parts[0].rate = 0.0;
    l.parts[0].amount = 1000.0;
    l.months = 3;
    let steps = simulate(&l.parts[0], &l);
    assert_eq!(
        steps.iter().map(|s| s.payment).collect::<Vec<_>>(),
        vec![33_334, 33_334, 33_332]
    );
}

#[test]
fn shortening_the_term_saves_more_interest_than_reducing_payments() {
    let mut shorten = loan(Method::EqualPayment);
    shorten.prepayments = vec![Prepayment {
        kind: Kind::Commercial,
        month: 12,
        amount: 200_000.0,
        strategy: Strategy::ShortenTerm,
    }];
    let mut reduce = shorten.clone();
    reduce.prepayments[0].strategy = Strategy::ReducePayment;
    let a = simulate(&shorten.parts[0], &shorten);
    let b = simulate(&reduce.parts[0], &reduce);
    // 缩短年限：月供不变，期数减少
    assert_eq!(a[12].payment, 530_727);
    assert!(a.len() < 360);
    // 减少月供：期数不变，月供下降
    assert_eq!(b.len(), 360);
    assert!(b[12].payment < 530_727);
    assert!(totals(&a).0 < totals(&b).0);
    assert_eq!(a[11].prepaid, 20_000_000);
    assert_eq!(totals(&a).1, 100_000_000);
    assert_eq!(totals(&b).1, 100_000_000);
}

#[test]
fn prepaying_everything_ends_the_loan() {
    let mut l = loan(Method::EqualPrincipal);
    l.prepayments = vec![Prepayment {
        kind: Kind::Commercial,
        month: 6,
        amount: 5_000_000.0,
        strategy: Strategy::ShortenTerm,
    }];
    let steps = simulate(&l.parts[0], &l);
    assert_eq!(steps.len(), 6);
    assert_eq!(steps[5].balance, 0);
}

#[test]
fn rate_changes_recompute_the_payment() {
    let mut l = loan(Method::EqualPayment);
    l.rate_changes = vec![RateChange {
        kind: Kind::Commercial,
        month: 13,
        rate: 4.2,
    }];
    let steps = simulate(&l.parts[0], &l);
    assert_eq!(steps[11].payment, 530_727);
    assert!(steps[12].payment < 500_000);
    assert_eq!(steps.len(), 360);
    // 其他种类的贷款不受影响
    l.rate_changes[0].kind = Kind::Fund;
    assert_eq!(simulate(&l.parts[0], &l)[12].payment, 530_727);
}

#[test]
fn validation_rejects_bad_input() {
    let code = |l: &Loan| validate(l).unwrap_err().code;
    let mut l = loan(Method::EqualPayment);
    l.months = 0;
    assert_eq!(code(&l), "loan.bad_term");
    let mut l = loan(Method::EqualPayment);
    l.parts[0].rate = 50.0;
    assert_eq!(code(&l), "loan.bad_rate");
    let mut l = loan(Method::EqualPayment);
    l.parts[0].amount = 0.0;
    assert_eq!(code(&l), "loan.no_amount");
    let mut l = loan(Method::EqualPayment);
    l.parts.push(l.parts[0].clone());
    assert_eq!(code(&l), "loan.duplicate_part");
    let mut l = loan(Method::EqualPayment);
    l.prepayments = vec![Prepayment {
        kind: Kind::Commercial,
        month: 360,
        amount: 1.0,
        strategy: Strategy::ShortenTerm,
    }];
    assert_eq!(code(&l), "loan.bad_month");
    let mut l = loan(Method::EqualPayment);
    l.parts[0].amount = f64::NAN;
    assert_eq!(code(&l), "loan.bad_amount");
    assert!(validate(&loan(Method::EqualPayment)).is_ok());
}

#[test]
fn months_needed_handles_edge_cases() {
    assert_eq!(months_needed(100_000, 0.0, 30_000), Some(4));
    assert_eq!(months_needed(100_000_000, 0.01, 500_000), None);
    assert_eq!(months_needed(100_000_000, 4.9 / 1200.0, 530_727), Some(360));
}
