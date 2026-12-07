use super::*;
use serde_json::json;

#[test]
fn dispatches_functions_with_camel_case_args() {
    let tool = MortgageCalculator::default();
    let args = json!({
        "parts": [{ "kind": "commercial", "amount": 1000000, "rate": 4.9 }],
        "months": 360,
        "method": "equalPayment",
        "rateChanges": [],
        "start": "2027-01"
    });
    let plan = tool.call("plan", args.clone()).unwrap();
    assert_eq!(plan["summary"]["firstPayment"], 5307.27);
    let mut prepay = args.clone();
    prepay["prepayment"] =
        json!({ "kind": "commercial", "month": 12, "amount": 100000, "strategy": "shortenTerm" });
    assert!(
        tool.call("prepay", prepay).unwrap()["shortenTerm"]["interestSaved"]
            .as_f64()
            .unwrap()
            > 0.0
    );
    assert!(
        tool.call("export", args).unwrap()["csv"]
            .as_str()
            .unwrap()
            .starts_with("n,date")
    );
    assert_eq!(
        tool.call("nope", json!({})).unwrap_err().code,
        "plugin.function_not_found"
    );
}

#[test]
fn declared_interfaces_match_backend_args() {
    let checked =
        tf_plugin_api::interface::check_declared_interfaces(&MortgageCalculator::default())
            .unwrap();
    assert_eq!(checked, 1);
}
