//! Validation and aggregation for already-decoded order rows from one verified shop.
//! Callers must derive both dates in the same business timezone and establish
//! source identity and completeness before interpreting a rollup as a shop total.

use chrono::NaiveDate;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Payment {
    Unpaid,
    Paid {
        day: NaiveDate,
        // None means that the paid amount was unavailable.
        amount_cents: Option<u64>,
    },
    Unknown,
}

#[derive(Debug)]
pub(crate) struct OrderRow<'a> {
    pub(crate) shop_id: &'a str,
    pub(crate) order_id: &'a str,
    pub(crate) created_day: NaiveDate,
    pub(crate) payment: Payment,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct PaidDay {
    pub(crate) order_count: usize,
    pub(crate) amount_cents: Option<u64>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct OrderRollup {
    pub(crate) created_by_day: BTreeMap<NaiveDate, usize>,
    pub(crate) paid_by_day: BTreeMap<NaiveDate, PaidDay>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum OrderError {
    InvalidShop,
    ShopMismatch { row: usize },
    InvalidOrderId { row: usize },
    DuplicateOrder { row: usize },
    UnknownPayment { row: usize },
    PaymentBeforeCreation { row: usize },
    AmountOverflow { day: NaiveDate },
}

/// Rolls up only the supplied rows. Errors discard the batch, and a day with
/// any missing paid amount has no amount total. Error row indices are zero-based.
pub(crate) fn rollup_orders(
    expected_shop_id: &str,
    rows: &[OrderRow<'_>],
) -> Result<OrderRollup, OrderError> {
    if expected_shop_id.is_empty() || expected_shop_id.trim() != expected_shop_id {
        return Err(OrderError::InvalidShop);
    }

    let mut seen = HashSet::with_capacity(rows.len());
    let mut result = OrderRollup::default();
    let mut known_amounts = BTreeMap::<NaiveDate, u128>::new();
    for (row, order) in rows.iter().enumerate() {
        if order.shop_id != expected_shop_id {
            return Err(OrderError::ShopMismatch { row });
        }
        if order.order_id.is_empty() || order.order_id.trim() != order.order_id {
            return Err(OrderError::InvalidOrderId { row });
        }
        if !seen.insert(order.order_id) {
            return Err(OrderError::DuplicateOrder { row });
        }

        *result.created_by_day.entry(order.created_day).or_default() += 1;
        match order.payment {
            Payment::Unpaid => {}
            Payment::Unknown => return Err(OrderError::UnknownPayment { row }),
            Payment::Paid { day, amount_cents } => {
                if day < order.created_day {
                    return Err(OrderError::PaymentBeforeCreation { row });
                }
                let paid = result.paid_by_day.entry(day).or_insert(PaidDay {
                    order_count: 0,
                    amount_cents: Some(0),
                });
                paid.order_count += 1;
                if let Some(amount) = amount_cents {
                    *known_amounts.entry(day).or_default() += u128::from(amount);
                } else {
                    paid.amount_cents = None;
                }
            }
        }
    }

    for (day, amount) in known_amounts {
        let paid = result.paid_by_day.get_mut(&day).expect("paid day exists");
        if paid.amount_cents.is_some() {
            paid.amount_cents = Some(
                u64::try_from(amount).map_err(|_| OrderError::AmountOverflow { day })?,
            );
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 12, day).unwrap()
    }

    fn order(order_id: &str, payment: Payment) -> OrderRow<'_> {
        OrderRow {
            shop_id: "merchant-a",
            order_id,
            created_day: day(28),
            payment,
        }
    }

    fn paid_on(date: u32, amount_cents: Option<u64>) -> Payment {
        Payment::Paid {
            day: day(date),
            amount_cents,
        }
    }

    #[test]
    fn creation_and_payment_use_distinct_days() {
        let rows = [
            order("001", paid_on(29, Some(125))),
            order("002", Payment::Unpaid),
            order("003", paid_on(28, Some(0))),
            order("004", paid_on(29, Some(75))),
        ];
        let result = rollup_orders("merchant-a", &rows).unwrap();
        assert_eq!(result.created_by_day, BTreeMap::from([(day(28), 4)]));
        assert_eq!(result.paid_by_day[&day(28)], PaidDay { order_count: 1, amount_cents: Some(0) });
        assert_eq!(result.paid_by_day[&day(29)], PaidDay { order_count: 2, amount_cents: Some(200) });
    }

    #[test]
    fn missing_amount_is_unknown_independent_of_order() {
        let mut rows = [
            order("1", paid_on(29, Some(u64::MAX))),
            order("2", paid_on(29, Some(1))),
            order("3", paid_on(29, None)),
        ];
        let expected = PaidDay { order_count: 3, amount_cents: None };
        assert_eq!(rollup_orders("merchant-a", &rows).unwrap().paid_by_day[&day(29)], expected);
        rows.reverse();
        assert_eq!(rollup_orders("merchant-a", &rows).unwrap().paid_by_day[&day(29)], expected);
    }

    #[test]
    fn rejects_overflow_of_complete_paid_total() {
        let rows = [order("1", paid_on(29, Some(u64::MAX))), order("2", paid_on(29, Some(1)))];
        assert_eq!(rollup_orders("merchant-a", &rows), Err(OrderError::AmountOverflow { day: day(29) }));
    }

    #[test]
    fn rejects_invalid_rows_and_shop_mismatch() {
        let foreign = OrderRow { shop_id: "merchant-b", ..order("2", Payment::Unpaid) };
        for (row, error) in [
            (foreign, OrderError::ShopMismatch { row: 1 }),
            (order("1", Payment::Unpaid), OrderError::DuplicateOrder { row: 1 }),
            (order(" ", Payment::Unpaid), OrderError::InvalidOrderId { row: 1 }),
            (order("2", Payment::Unknown), OrderError::UnknownPayment { row: 1 }),
            (order("2", paid_on(27, Some(1))), OrderError::PaymentBeforeCreation { row: 1 }),
        ] {
            assert_eq!(rollup_orders("merchant-a", &[order("1", Payment::Unpaid), row]), Err(error));
        }
        assert_eq!(rollup_orders(" ", &[]), Err(OrderError::InvalidShop));
        assert_eq!(rollup_orders("merchant-a", &[]), Ok(OrderRollup::default()));
    }
}
