use crate::login_state::LoginChallenge;
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

pub type AppResult<T> = Result<T, String>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, clap::ValueEnum)]
#[serde(rename_all = "snake_case")]
pub enum Platform {
    #[value(alias="抖店", alias="doudian")]
    Douyin,
    #[value(alias="拼多多", alias="pdd")]
    Pinduoduo,
    #[value(alias="快手", alias="ks")]
    Kuaishou,
    #[value(alias="旺店通", alias="wdt")]
    Wangdiantong,
}

impl Platform {
    pub fn label(self) -> &'static str {
        match self {
            Self::Douyin => "抖店",
            Self::Pinduoduo => "拼多多",
            Self::Kuaishou => "快手",
            Self::Wangdiantong => "旺店通",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Douyin => "douyin",
            Self::Pinduoduo => "pinduoduo",
            Self::Kuaishou => "kuaishou",
            Self::Wangdiantong => "wangdiantong",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    Partial,
    NotAvailable,
    Error,
    Cancelled,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Ok => "已完成",
            Self::Partial => "部分完成",
            Self::NotAvailable => "暂无数据",
            Self::Error => "失败",
            Self::Cancelled => "已停止",
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShopTarget {
    pub platform: Platform,
    pub shop: String,
    #[serde(default, skip_serializing)]
    pub account: Option<String>,
    #[serde(default, skip_serializing)]
    pub seller_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Serialize, clap::ValueEnum)]
#[serde(rename_all = "kebab-case")]
pub enum KuaishouRefundBasis {
    PaymentDay,
    RefundDay,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    Http,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Section {
    pub label: String,
    pub status: Status,
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transport: Option<Transport>,
    pub available: usize,
    pub requested: usize,
    pub data: Value,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl Section {
    pub fn new(
        label: &str,
        date: Option<String>,
        status: Status,
        available: usize,
        requested: usize,
        data: Value,
    ) -> Self {
        Self {
            label: label.into(),
            status,
            date,
            source: None,
            transport: None,
            available,
            requested,
            data,
            message: None,
        }
    }
    pub fn error(label: &str, reason: impl Into<String>) -> Self {
        let mut value = Self::new(label, None, Status::Error, 0, 0, Value::Null);
        value.message = Some(reason.into());
        value
    }
    pub fn absent(label: &str, reason: impl Into<String>) -> Self {
        let mut value = Self::error(label, reason);
        value.status = Status::NotAvailable;
        value
    }
    pub fn from_source(mut self, source: &str) -> Self {
        self.source = Some(source.to_owned());
        self
    }
    pub fn as_partial(&mut self, message: impl Into<String>) {
        self.status = Status::Partial;
        self.message = Some(message.into());
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ShopResult {
    pub platform: Platform,
    pub shop: String,
    pub date: String,
    pub status: Status,
    #[serde(default, rename = "loginRequired")]
    pub login_required: bool,
    #[serde(
        default,
        rename = "verificationKind",
        skip_serializing_if = "Option::is_none"
    )]
    pub verification_kind: Option<LoginChallenge>,
    pub summary: Map<String, Value>,
    pub sections: BTreeMap<String, Section>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

impl ShopResult {
    pub fn new(target: &ShopTarget, date: &str) -> Self {
        Self {
            platform: target.platform,
            shop: target.shop.clone(),
            date: date.into(),
            status: Status::Error,
            login_required: false,
            verification_kind: None,
            summary: Map::new(),
            sections: BTreeMap::new(),
            message: None,
        }
    }
    pub fn finish(&mut self) {
        if self.status == Status::Cancelled {
            return;
        }
        self.status = overall(self.sections.values().map(|s| s.status));
    }
    pub fn section_counts(&self) -> (usize, usize) {
        (
            self.sections
                .values()
                .filter(|s| s.status == Status::Ok)
                .count(),
            self.sections.len(),
        )
    }
}

pub fn overall(states: impl IntoIterator<Item = Status>) -> Status {
    let states = states.into_iter().collect::<Vec<_>>();
    if states.is_empty() {
        return Status::Error;
    }
    if states.iter().all(|s| *s == Status::Ok) {
        return Status::Ok;
    }
    if states.iter().all(|s| *s == Status::NotAvailable) {
        return Status::NotAvailable;
    }
    if states.iter().all(|s| *s == Status::Cancelled) {
        return Status::Cancelled;
    }
    if states
        .iter()
        .any(|s| matches!(s, Status::Ok | Status::Partial))
    {
        return Status::Partial;
    }
    Status::Error
}

pub fn shanghai() -> FixedOffset {
    FixedOffset::east_opt(8 * 3600).unwrap()
}
pub fn yesterday_at(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&shanghai()).date_naive() - Duration::days(1)
}
pub fn yesterday() -> NaiveDate {
    yesterday_at(Utc::now())
}
pub fn parse_date(date: &str) -> AppResult<NaiveDate> {
    let d = NaiveDate::parse_from_str(date, "%Y-%m-%d")
        .map_err(|_| "请输入有效的日期（YYYY-MM-DD）。".to_owned())?;
    if date.len() != 10 || d.format("%Y-%m-%d").to_string() != date || date.starts_with("0000-") {
        return Err("请输入有效的日期（YYYY-MM-DD）。".into());
    }
    Ok(d)
}
pub fn source_date(value: &Value) -> Option<NaiveDate> {
    let text = value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_i64().map(|x| x.to_string()))?;
    let t = text.trim();
    if let Ok(date) = parse_date(t) {
        return Some(date);
    }
    if t.len() == 8 && t.bytes().all(|c| c.is_ascii_digit()) {
        return NaiveDate::parse_from_str(t, "%Y%m%d").ok();
    }
    if let Some(prefix) = t.get(..10) {
        if t.as_bytes()
            .get(10)
            .is_some_and(|b| *b == b'T' || *b == b' ')
        {
            if let Ok(date) = parse_date(&prefix.replace('/', "-")) {
                return Some(date);
            }
        }
    }
    if (9..=13).contains(&t.len()) && t.bytes().all(|c| c.is_ascii_digit()) {
        let epoch: i64 = t.parse().ok()?;
        let secs = if epoch >= 100_000_000_000 {
            epoch / 1000
        } else {
            epoch
        };
        return shanghai()
            .timestamp_opt(secs, 0)
            .single()
            .map(|x| x.date_naive());
    }
    None
}
pub fn day_epoch(date: NaiveDate) -> (i64, i64) {
    let start = shanghai()
        .from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
        .single()
        .unwrap()
        .timestamp();
    (start, start + 86_399)
}
pub fn numeric(v: &Value) -> Value {
    if v.is_number() {
        v.clone()
    } else {
        Value::Null
    }
}
pub fn numeric_fields(v: &Value, fields: &[(&str, &str)]) -> Map<String, Value> {
    fields
        .iter()
        .map(|(key, _)| (key.to_string(), numeric(&v[*key])))
        .collect()
}
pub fn make_batch(date: &str, shops: Vec<ShopResult>, stopped: bool) -> Value {
    let counts = |want| shops.iter().filter(|s| s.status == want).count();
    let status = if stopped {
        Status::Cancelled
    } else {
        overall(shops.iter().map(|s| s.status))
    };
    json!({ "schemaVersion": 1, "date": date, "capturedAt": Utc::now().to_rfc3339(),
        "status": status, "shopCounts": { "total": shops.len(), "ok": counts(Status::Ok),
        "partial": counts(Status::Partial), "notAvailable": counts(Status::NotAvailable),
        "error": counts(Status::Error), "cancelled": counts(Status::Cancelled) }, "shops": shops })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn date_and_shanghai_boundary() {
        assert!(parse_date("2026-2-1").is_err());
        assert!(parse_date("2026-11-31").is_err());
        assert_eq!(
            source_date(&json!(1795622400)).unwrap().to_string(),
            "2026-11-26"
        );
        assert_eq!(
            source_date(&json!("20261126")).unwrap().to_string(),
            "2026-11-26"
        );
        assert_eq!(
            yesterday_at("2026-11-27T16:10:00Z".parse().unwrap()).to_string(),
            "2026-11-27"
        );
        assert_eq!(
            day_epoch(parse_date("2026-11-27").unwrap()),
            (1795708800, 1795795199)
        );
    }
    #[test]
    fn keeps_zero_and_unavailable() {
        assert_eq!(numeric(&json!(0)), json!(0));
        assert_eq!(numeric(&json!("0")), Value::Null);
        assert_eq!(overall([Status::Ok, Status::NotAvailable]), Status::Partial);
    }
}
