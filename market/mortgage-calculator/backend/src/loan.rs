//! 房贷计算：商业贷款与公积金贷款各自独立计息，按月合并。金额一律用「分」做整数运算，
//! 每月利息四舍五入到分，最后一期把剩余本金一次还清，避免累计误差。
//!
//! - 等额本息：月供固定；利率调整或提前还款后按剩余本金与剩余期数重算月供
//! - 等额本金：每月本金固定、利息逐月减少
//! - 提前还款：在某一期正常还款之后另外偿还一笔本金，之后「缩短年限」保持月供（或每月本金）
//!   不变、减少期数，「减少月供」保持期数不变、重算月供

use serde::{Deserialize, Serialize};
use tf_plugin_api::{PluginError, PluginResult};

/// 最长期限（月）
pub const MAX_MONTHS: u32 = 600;
/// 单笔贷款金额上限（元）
pub const MAX_AMOUNT: f64 = 1e9;
/// 年利率上限（%）
pub const MAX_RATE: f64 = 36.0;

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Commercial,
    Fund,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Method {
    /// 等额本息
    EqualPayment,
    /// 等额本金
    EqualPrincipal,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Strategy {
    /// 月供不变，缩短期数
    ShortenTerm,
    /// 期数不变，减少月供
    ReducePayment,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub kind: Kind,
    /// 贷款金额（元）
    pub amount: f64,
    /// 年利率（%）
    pub rate: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RateChange {
    pub kind: Kind,
    /// 从第几期开始使用新利率
    pub month: u32,
    pub rate: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Prepayment {
    pub kind: Kind,
    /// 在第几期正常还款之后提前还款
    pub month: u32,
    /// 金额（元）；超过剩余本金时按剩余本金
    pub amount: f64,
    pub strategy: Strategy,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Loan {
    pub parts: Vec<Part>,
    /// 期限（月）
    pub months: u32,
    pub method: Method,
    #[serde(default)]
    pub rate_changes: Vec<RateChange>,
    #[serde(default)]
    pub prepayments: Vec<Prepayment>,
}

/// 一笔贷款在某一期的情况（单位：分）
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Step {
    pub payment: i64,
    pub principal: i64,
    pub interest: i64,
    pub prepaid: i64,
    pub balance: i64,
}

fn cents(yuan: f64) -> i64 {
    (yuan * 100.0).round() as i64
}

/// 等额本息月供：B·r·(1+r)^n / ((1+r)^n − 1)
pub fn level_payment(balance: i64, monthly_rate: f64, months: u32) -> i64 {
    if months == 0 {
        return balance;
    }
    if monthly_rate == 0.0 {
        return (balance as f64 / f64::from(months)).ceil() as i64;
    }
    let growth = (1.0 + monthly_rate).powi(months as i32);
    (balance as f64 * monthly_rate * growth / (growth - 1.0)).round() as i64
}

/// 月供固定时还清剩余本金需要的期数；月供不够付利息时返回 None
pub fn months_needed(balance: i64, monthly_rate: f64, payment: i64) -> Option<u32> {
    if payment <= 0 {
        return None;
    }
    if monthly_rate == 0.0 {
        return Some((balance as f64 / payment as f64).ceil() as u32);
    }
    let ratio = 1.0 - balance as f64 * monthly_rate / payment as f64;
    (ratio > 0.0).then(|| (-ratio.ln() / (1.0 + monthly_rate).ln()).ceil().max(1.0) as u32)
}

pub fn validate(loan: &Loan) -> PluginResult<()> {
    if loan.parts.is_empty() || loan.parts.iter().all(|p| p.amount <= 0.0) {
        return Err(PluginError::new("loan.no_amount"));
    }
    if loan.months == 0 || loan.months > MAX_MONTHS {
        return Err(PluginError::new("loan.bad_term").with("max", MAX_MONTHS / 12));
    }
    let rate_ok = |rate: f64| rate.is_finite() && (0.0..=MAX_RATE).contains(&rate);
    for part in &loan.parts {
        if !part.amount.is_finite() || part.amount < 0.0 || part.amount > MAX_AMOUNT {
            return Err(PluginError::new("loan.bad_amount"));
        }
        if !rate_ok(part.rate) {
            return Err(PluginError::new("loan.bad_rate").with("max", MAX_RATE));
        }
    }
    if loan
        .parts
        .iter()
        .filter(|p| p.kind == Kind::Commercial)
        .count()
        > 1
        || loan.parts.iter().filter(|p| p.kind == Kind::Fund).count() > 1
    {
        return Err(PluginError::new("loan.duplicate_part"));
    }
    for change in &loan.rate_changes {
        if !rate_ok(change.rate) {
            return Err(PluginError::new("loan.bad_rate").with("max", MAX_RATE));
        }
        if change.month < 1 || change.month > loan.months {
            return Err(PluginError::new("loan.bad_month").with("max", loan.months));
        }
    }
    for prepayment in &loan.prepayments {
        if !prepayment.amount.is_finite() || prepayment.amount <= 0.0 {
            return Err(PluginError::new("loan.bad_prepayment"));
        }
        if prepayment.month < 1 || prepayment.month >= loan.months {
            return Err(PluginError::new("loan.bad_month").with("max", loan.months - 1));
        }
    }
    Ok(())
}

/// 模拟一笔贷款直到还清；返回每一期的情况
pub fn simulate(part: &Part, loan: &Loan) -> Vec<Step> {
    let mut balance = cents(part.amount);
    let mut rate = part.rate / 1200.0;
    let mut remaining = loan.months;
    let mut payment = level_payment(balance, rate, remaining);
    let mut principal_each = (balance as f64 / f64::from(remaining)).round() as i64;
    let mut steps = Vec::new();
    let mut month = 0u32;
    // 期数可能因提前还款缩短，也可能因利率上调后月供不变而延长；设上限防止死循环
    while balance > 0 && month < MAX_MONTHS * 2 {
        month += 1;
        if let Some(change) = loan
            .rate_changes
            .iter()
            .rfind(|c| c.kind == part.kind && c.month == month)
        {
            rate = change.rate / 1200.0;
            if loan.method == Method::EqualPayment {
                payment = level_payment(balance, rate, remaining.max(1));
            }
        }
        let interest = (balance as f64 * rate).round() as i64;
        let last = remaining <= 1;
        let principal = match loan.method {
            Method::EqualPayment if last => balance,
            Method::EqualPayment => (payment - interest).clamp(0, balance),
            Method::EqualPrincipal if last => balance,
            Method::EqualPrincipal => principal_each.min(balance),
        };
        balance -= principal;
        remaining = remaining.saturating_sub(1);

        let extra: i64 = loan
            .prepayments
            .iter()
            .filter(|p| p.kind == part.kind && p.month == month)
            .map(|p| cents(p.amount))
            .sum();
        let prepaid = extra.min(balance);
        balance -= prepaid;
        if prepaid > 0 && balance > 0 {
            let strategy = loan
                .prepayments
                .iter()
                .rfind(|p| p.kind == part.kind && p.month == month)
                .map(|p| p.strategy);
            match (strategy, loan.method) {
                (Some(Strategy::ShortenTerm), Method::EqualPayment) => {
                    remaining = months_needed(balance, rate, payment).unwrap_or(remaining);
                }
                (Some(Strategy::ShortenTerm), Method::EqualPrincipal) => {
                    remaining = (balance as f64 / principal_each.max(1) as f64).ceil() as u32;
                }
                (_, Method::EqualPayment) => {
                    payment = level_payment(balance, rate, remaining.max(1))
                }
                (_, Method::EqualPrincipal) => {
                    principal_each = (balance as f64 / f64::from(remaining.max(1))).round() as i64
                }
            }
        }
        steps.push(Step {
            payment: principal + interest,
            principal,
            interest,
            prepaid,
            balance,
        });
    }
    steps
}

#[cfg(test)]
#[path = "loan_test.rs"]
mod tests;
