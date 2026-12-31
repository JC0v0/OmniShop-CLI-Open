use super::*;
use serde_json::value::RawValue;

const METRICS: &str = "invalid_metrics";

#[derive(Deserialize)]
struct Envelope {
    result: Option<i64>,
    code: Option<i64>,
    data: Option<Box<RawValue>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Overview {
    current_start_day: String,
    current_end_day: String,
    seller_id: String,
    item_range: String,
    data: Vec<Card>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Card {
    card_key: String,
    label: Option<String>,
    title: Option<String>,
    value: Box<RawValue>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Cell {
    value_type: String,
    unit: String,
    value: Box<RawValue>,
}

fn number(raw: &str, yuan: bool) -> Checked<i64> {
    let text = if raw.starts_with('"') {
        serde_json::from_str::<String>(raw).map_err(|_| METRICS)?
    } else {
        raw.into()
    };
    let (whole, fraction) = match text.split_once('.') {
        Some((whole, part)) if yuan && (1..=2).contains(&part.len()) => (whole, part),
        Some(_) => return Err(METRICS),
        None => (text.as_str(), ""),
    };
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|byte| byte.is_ascii_digit())
    {
        return Err(METRICS);
    }
    let digits = if yuan {
        format!("{whole}{fraction:0<2}")
    } else {
        whole.to_owned()
    };
    digits.parse::<i64>().map_err(|_| METRICS)
}

fn valid_label(label: &str, key: &str, unit: &str) -> bool {
    let label = label.trim();
    let label = label.strip_prefix("全店").unwrap_or(label);
    let suffixes: &[&str] = match unit {
        "元" | "人民币元" => &["（元）", "(元)", "（人民币元）", "(人民币元)"],
        "分" => &["（分）", "(分)"],
        "单" => &["（单）", "(单)"],
        "笔" => &["（笔）", "(笔)"],
        _ => return false,
    };
    let base = suffixes
        .iter()
        .find_map(|suffix| label.strip_suffix(suffix))
        .unwrap_or(label)
        .trim();
    match key {
        "pay_order_amt" => matches!(base, "成交金额" | "支付金额"),
        "pay_order_num" => matches!(
            base,
            "成交订单数" | "成交订单量" | "成交单量" | "支付订单数" | "支付订单量"
        ),
        "success_refund_order_amt" => matches!(
            base,
            "退款金额" | "成交退款金额" | "成功退款金额" | "退款成功金额"
        ),
        "success_refund_order_num" => matches!(
            base,
            "退款订单数"
                | "退款订单量"
                | "退款单量"
                | "成交退款订单数"
                | "成交退款订单量"
                | "成功退款订单数"
                | "退款成功订单数"
        ),
        _ => false,
    }
}

fn value(cards: &[Card], key: &str, amount: bool) -> Checked<i64> {
    let mut matches = cards.iter().filter(|card| card.card_key == key);
    let card = matches.next().ok_or(METRICS)?;
    if matches.next().is_some() {
        return Err(METRICS);
    }
    let cell: Cell = serde_json::from_str(card.value.get()).map_err(|_| METRICS)?;
    let yuan = match (amount, cell.value_type.as_str(), cell.unit.as_str()) {
        (false, "AMOUNT" | "NORMAL", "单" | "笔") => false,
        (true, "MONEY_CENT", "分") => false,
        (true, "MONEY", "元" | "人民币元") => true,
        _ => return Err(METRICS),
    };
    if (card.label.is_none() && card.title.is_none())
        || card
            .label
            .iter()
            .chain(&card.title)
            .any(|label| !valid_label(label, key, &cell.unit))
    {
        return Err(METRICS);
    }
    number(cell.value.get(), yuan)
}

pub(super) fn decode(bytes: &[u8], section: Section, seller_hash: &str, day: &str) -> Checked<(i64, i64)> {
    let envelope: Envelope = serde_json::from_slice(bytes).map_err(|_| SOURCE_ERROR)?;
    match envelope.result {
        Some(109 | -401 | 6001 | 6002) => return Err("login_required"),
        Some(1 | 200) if envelope.code.is_none() || envelope.code == Some(0) => {}
        None if envelope.code == Some(0) => {}
        _ => return Err(SOURCE_ERROR),
    }
    let data: Overview =
        serde_json::from_str(envelope.data.ok_or(SOURCE_ERROR)?.get()).map_err(|_| SOURCE_ERROR)?;
    if data.current_start_day != day || data.current_end_day != day || data.item_range != "all" {
        return Err(SOURCE_ERROR);
    }
    if data.seller_id.is_empty()
        || !data.seller_id.bytes().all(|byte| byte.is_ascii_digit())
        || hash(&data.seller_id) != seller_hash
    {
        return Err(IDENTITY);
    }
    let (amount, orders) = match section {
        Section::Trade => ("pay_order_amt", "pay_order_num"),
        Section::Refund => ("success_refund_order_amt", "success_refund_order_num"),
    };
    Ok((
        value(&data.data, amount, true)?,
        value(&data.data, orders, false)?,
    ))
}
