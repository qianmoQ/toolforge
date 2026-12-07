use super::*;
use serde_json::json;

#[test]
fn dispatches_functions() {
    let tool = IdCardParser::default();
    let report = tool
        .call(
            "parse",
            json!({ "input": "11010519491231002X", "today": "2026-12-07" }),
        )
        .unwrap();
    assert_eq!(report["status"], "valid");
    assert_eq!(report["gender"], "female");
    let batch = tool
        .call(
            "batch",
            json!({ "input": "11010519491231002X 12345", "today": "2026-12-07" }),
        )
        .unwrap();
    assert_eq!(batch["summary"]["invalid"], 1);
    let exported = tool
        .call(
            "export",
            json!({ "input": "11010519491231002X", "mask": true }),
        )
        .unwrap();
    assert_eq!(exported["rows"], 1);
    assert_eq!(
        tool.call("nope", json!({})).unwrap_err().code,
        "plugin.function_not_found"
    );
    assert!(divisions::count() > 6000);
}

#[test]
fn declared_interfaces_match_backend_args() {
    let checked =
        tf_plugin_api::interface::check_declared_interfaces(&IdCardParser::default()).unwrap();
    assert_eq!(checked, 1);
}
