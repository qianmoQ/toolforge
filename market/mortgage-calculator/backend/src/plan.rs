//! 还款计划：各笔贷款按月合并成计划表，并给出汇总、两种还款方式对比、提前还款方案对比与 CSV 导出。
//! 输出金额单位为元（保留两位小数）。

use serde::{Deserialize, Serialize};
use tf_plugin_api::{PluginError, PluginResult};

use crate::loan::{self, Kind, Loan, Method, Prepayment, Step, Strategy};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanArgs {
    #[serde(flatten)]
    pub loan: Loan,
    /// 首次还款月份（YYYY-MM），用于给每一期标日期
    #[serde(default)]
    pub start: Option<String>,
}

fn yuan(cents: i64) -> f64 {
    cents as f64 / 100.0
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartRow {
    pub kind: Kind,
    pub payment: f64,
    pub principal: f64,
    pub interest: f64,
    pub balance: f64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    /// 期数，从 1 开始
    pub n: u32,
    /// 还款月份（YYYY-MM），没有给首次还款月份时为 None
    pub date: Option<String>,
    pub payment: f64,
    pub principal: f64,
    pub interest: f64,
    /// 本期之后提前还款的金额
    pub prepaid: f64,
    pub balance: f64,
    pub parts: Vec<PartRow>,
}

#[derive(Debug, Serialize, PartialEq, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    /// 实际还款期数
    pub months: u32,
    pub total_payment: f64,
    pub total_interest: f64,
    pub total_prepaid: f64,
    pub first_payment: f64,
    pub last_payment: f64,
    pub max_payment: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    pub rows: Vec<Row>,
    pub summary: Summary,
    /// 另一种还款方式的汇总，便于对比
    pub other: Summary,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepayArgs {
    #[serde(flatten)]
    pub plan: PlanArgs,
    /// 要比较的一次提前还款；两种方案都基于它计算
    pub prepayment: Prepayment,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Scenario {
    pub summary: Summary,
    /// 比不提前还款少付的利息
    pub interest_saved: f64,
    /// 比不提前还款少还的期数（组合贷按最晚还清的一笔计算）
    pub months_saved: i64,
    /// 提前还款的那笔贷款本身少还的期数
    pub part_months_saved: i64,
    /// 提前还款后下一期的月供
    pub next_payment: Option<f64>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrepayComparison {
    pub baseline: Summary,
    pub shorten_term: Scenario,
    pub reduce_payment: Scenario,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    pub csv: String,
}

/// YYYY-MM 往后数 offset 个月
fn month_label(start: &str, offset: u32) -> Option<String> {
    let (year, month) = start.trim().split_once('-')?;
    let (year, month): (i64, i64) = (year.parse().ok()?, month.parse().ok()?);
    if !(1..=12).contains(&month) || !(1900..=2200).contains(&year) {
        return None;
    }
    let index = year * 12 + month - 1 + i64::from(offset);
    Some(format!("{:04}-{:02}", index / 12, index % 12 + 1))
}

fn rows(loan: &Loan, start: Option<&str>) -> Vec<Row> {
    let runs: Vec<(Kind, Vec<Step>)> = loan
        .parts
        .iter()
        .filter(|p| p.amount > 0.0)
        .map(|p| (p.kind, loan::simulate(p, loan)))
        .collect();
    let length = runs.iter().map(|(_, steps)| steps.len()).max().unwrap_or(0);
    (0..length)
        .map(|i| {
            let mut total = Step::default();
            let mut parts = Vec::new();
            for (kind, steps) in &runs {
                let step = steps.get(i).copied().unwrap_or_default();
                total.payment += step.payment;
                total.principal += step.principal;
                total.interest += step.interest;
                total.prepaid += step.prepaid;
                total.balance += step.balance;
                parts.push(PartRow {
                    kind: *kind,
                    payment: yuan(step.payment),
                    principal: yuan(step.principal),
                    interest: yuan(step.interest),
                    balance: yuan(step.balance),
                });
            }
            Row {
                n: i as u32 + 1,
                date: start.and_then(|s| month_label(s, i as u32)),
                payment: yuan(total.payment),
                principal: yuan(total.principal),
                interest: yuan(total.interest),
                prepaid: yuan(total.prepaid),
                balance: yuan(total.balance),
                parts,
            }
        })
        .collect()
}

fn summarize(rows: &[Row]) -> Summary {
    // 用分累加，避免浮点误差
    let sum = |f: fn(&Row) -> f64| {
        rows.iter()
            .map(|r| (f(r) * 100.0).round() as i64)
            .sum::<i64>()
    };
    Summary {
        months: rows.len() as u32,
        total_payment: yuan(sum(|r| r.payment) + sum(|r| r.prepaid)),
        total_interest: yuan(sum(|r| r.interest)),
        total_prepaid: yuan(sum(|r| r.prepaid)),
        first_payment: rows.first().map_or(0.0, |r| r.payment),
        last_payment: rows.last().map_or(0.0, |r| r.payment),
        max_payment: rows.iter().map(|r| r.payment).fold(0.0, f64::max),
    }
}

pub fn plan(args: PlanArgs) -> PluginResult<Plan> {
    loan::validate(&args.loan)?;
    let rows = rows(&args.loan, args.start.as_deref());
    let mut other_loan = args.loan.clone();
    other_loan.method = match args.loan.method {
        Method::EqualPayment => Method::EqualPrincipal,
        Method::EqualPrincipal => Method::EqualPayment,
    };
    let other = summarize(&self::rows(&other_loan, None));
    Ok(Plan {
        summary: summarize(&rows),
        other,
        rows,
    })
}

pub fn prepay(args: PrepayArgs) -> PluginResult<PrepayComparison> {
    let mut base = args.plan.loan.clone();
    base.prepayments.clear();
    loan::validate(&base)?;
    if !base
        .parts
        .iter()
        .any(|p| p.kind == args.prepayment.kind && p.amount > 0.0)
    {
        return Err(PluginError::new("loan.no_such_part"));
    }
    let baseline_rows = rows(&base, None);
    let baseline = summarize(&baseline_rows);
    let scenario = |strategy: Strategy| -> PluginResult<Scenario> {
        let mut loan = base.clone();
        loan.prepayments = vec![Prepayment {
            strategy,
            ..args.prepayment.clone()
        }];
        loan::validate(&loan)?;
        let rows = rows(&loan, None);
        let summary = summarize(&rows);
        let part_months = |rows: &[Row]| {
            rows.iter()
                .position(|r| {
                    r.parts
                        .iter()
                        .any(|p| p.kind == args.prepayment.kind && p.balance == 0.0)
                })
                .map_or(rows.len(), |i| i + 1) as i64
        };
        Ok(Scenario {
            part_months_saved: part_months(&baseline_rows) - part_months(&rows),
            interest_saved: yuan(
                ((baseline.total_interest - summary.total_interest) * 100.0).round() as i64,
            ),
            months_saved: i64::from(baseline.months) - i64::from(summary.months),
            next_payment: rows.get(args.prepayment.month as usize).map(|r| r.payment),
            summary,
        })
    };
    Ok(PrepayComparison {
        shorten_term: scenario(Strategy::ShortenTerm)?,
        reduce_payment: scenario(Strategy::ReducePayment)?,
        baseline,
    })
}

/// 命令行与 AI 用的简化入参：商贷和公积金各一笔、年限与还款方式
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QuickArgs {
    #[serde(default)]
    pub commercial_amount: f64,
    #[serde(default)]
    pub commercial_rate: f64,
    #[serde(default)]
    pub fund_amount: f64,
    #[serde(default)]
    pub fund_rate: f64,
    pub years: u32,
    pub method: Method,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Quick {
    pub summary: Summary,
    pub other: Summary,
}

pub fn quick(args: QuickArgs) -> PluginResult<Quick> {
    let mut parts = Vec::new();
    if args.commercial_amount > 0.0 {
        parts.push(crate::loan::Part {
            kind: Kind::Commercial,
            amount: args.commercial_amount,
            rate: args.commercial_rate,
        });
    }
    if args.fund_amount > 0.0 {
        parts.push(crate::loan::Part {
            kind: Kind::Fund,
            amount: args.fund_amount,
            rate: args.fund_rate,
        });
    }
    let months = args.years.saturating_mul(12);
    let result = plan(PlanArgs {
        loan: Loan {
            parts,
            months,
            method: args.method,
            rate_changes: vec![],
            prepayments: vec![],
        },
        start: None,
    })?;
    Ok(Quick {
        summary: result.summary,
        other: result.other,
    })
}

pub fn export(args: PlanArgs) -> PluginResult<Exported> {
    let plan = plan(args)?;
    let kinds: Vec<Kind> = plan
        .rows
        .first()
        .map(|r| r.parts.iter().map(|p| p.kind).collect())
        .unwrap_or_default();
    let mut csv = String::from("n,date,payment,principal,interest,prepaid,balance");
    for kind in &kinds {
        let prefix = match kind {
            Kind::Commercial => "commercial",
            Kind::Fund => "fund",
        };
        csv.push_str(&format!(
            ",{prefix}_payment,{prefix}_principal,{prefix}_interest,{prefix}_balance"
        ));
    }
    csv.push_str("\r\n");
    for row in &plan.rows {
        csv.push_str(&format!(
            "{},{},{:.2},{:.2},{:.2},{:.2},{:.2}",
            row.n,
            row.date.as_deref().unwrap_or(""),
            row.payment,
            row.principal,
            row.interest,
            row.prepaid,
            row.balance
        ));
        for part in &row.parts {
            csv.push_str(&format!(
                ",{:.2},{:.2},{:.2},{:.2}",
                part.payment, part.principal, part.interest, part.balance
            ));
        }
        csv.push_str("\r\n");
    }
    Ok(Exported { csv })
}

#[cfg(test)]
#[path = "plan_test.rs"]
mod tests;
