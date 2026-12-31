//! Offline validation of normalized parcel records. The adapter must supply a
//! stable shop ID, a stable ID per physical parcel and the actual ship time.
//! Coverage describes the requested shipment day, including all result pages.

use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone};
use serde::Serialize;
use std::collections::HashMap;

pub struct Parcel<'a> {
    pub shop_id: Option<&'a str>,
    pub parcel_id: Option<&'a str>,
    pub shipped_at: Option<DateTime<FixedOffset>>,
}

/// Set `complete` only after verifying the full shipment-time query and all pages.
/// A successful request or an empty page alone does not establish completeness.
pub struct Coverage<'a> {
    pub shop_id: &'a str,
    pub shipment_day: NaiveDate,
    pub complete: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum ValidationError {
    ShopUnverified,
    DayMismatch,
    UnrepresentableDay,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IncompleteReason {
    CoverageIncomplete,
    MissingParcelId,
    MissingShipmentTime,
    ConflictingShipmentTime,
}

/// Safe to serialize: shop IDs, parcel IDs and exact timestamps stay in the input.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyProjection {
    pub shipment_day: NaiveDate,
    pub shipped_parcels: Option<usize>,
    pub incomplete_reasons: Vec<IncompleteReason>,
}

/// Count unique parcels shipped in the China Standard Time day [00:00, next 00:00).
/// Any unverified row identity invalidates the batch, including out-of-day rows.
pub fn validate_day(
    expected_shop_id: &str,
    shipment_day: NaiveDate,
    coverage: Coverage<'_>,
    parcels: &[Parcel<'_>],
) -> Result<DailyProjection, ValidationError> {
    if expected_shop_id.trim().is_empty()
        || coverage.shop_id != expected_shop_id
        || parcels.iter().any(|row| row.shop_id != Some(expected_shop_id))
    {
        return Err(ValidationError::ShopUnverified);
    }
    if coverage.shipment_day != shipment_day {
        return Err(ValidationError::DayMismatch);
    }

    let china = FixedOffset::east_opt(8 * 3600).expect("UTC+08:00 is valid");
    let midnight = |day: NaiveDate| {
        let local = day.and_hms_opt(0, 0, 0)?;
        china.from_local_datetime(&local).single()
    };
    let start = midnight(shipment_day).ok_or(ValidationError::UnrepresentableDay)?;
    let end = shipment_day
        .succ_opt()
        .and_then(midnight)
        .ok_or(ValidationError::UnrepresentableDay)?;

    let mut unique_shipments = HashMap::new();
    let mut missing_id = false;
    let mut missing_time = false;
    let mut conflicting_time = false;
    for row in parcels {
        let id = row.parcel_id.filter(|id| !id.trim().is_empty());
        missing_id |= id.is_none();
        missing_time |= row.shipped_at.is_none();
        if let (Some(id), Some(shipped_at)) = (id, row.shipped_at) {
            let first = unique_shipments.entry(id).or_insert(shipped_at);
            conflicting_time |= *first != shipped_at;
        }
    }

    let incomplete_reasons: Vec<_> = [
        (!coverage.complete, IncompleteReason::CoverageIncomplete),
        (missing_id, IncompleteReason::MissingParcelId),
        (missing_time, IncompleteReason::MissingShipmentTime),
        (conflicting_time, IncompleteReason::ConflictingShipmentTime),
    ]
    .into_iter()
    .filter_map(|(present, reason)| present.then_some(reason))
    .collect();
    let shipped_parcels = incomplete_reasons.is_empty().then(|| {
        unique_shipments
            .values()
            .filter(|&&time| start <= time && time < end)
            .count()
    });
    Ok(DailyProjection {
        shipment_day,
        shipped_parcels,
        incomplete_reasons,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{json, to_value};

    const SHOP: &str = "fixture-shop";

    fn coverage(complete: bool) -> Coverage<'static> {
        Coverage {
            shop_id: SHOP,
            shipment_day: NaiveDate::from_ymd_opt(2026, 12, 28).unwrap(),
            complete,
        }
    }

    fn parcel(id: &'static str, time: &str) -> Parcel<'static> {
        Parcel {
            shop_id: Some(SHOP),
            parcel_id: Some(id),
            shipped_at: Some(DateTime::parse_from_rfc3339(time).unwrap()),
        }
    }

    fn project(complete: bool, rows: &[Parcel<'_>]) -> Result<DailyProjection, ValidationError> {
        let coverage = coverage(complete);
        validate_day(SHOP, coverage.shipment_day, coverage, rows)
    }

    #[test]
    fn split_parcels_count_by_their_own_ship_time_and_deduplicate() {
        let rows = [
            parcel("order-a/parcel-1", "2026-12-27T16:00:00Z"),
            parcel("order-a/parcel-1", "2026-12-28T00:00:00+08:00"),
            parcel("order-a/parcel-2", "2026-12-28T23:59:59+08:00"),
            parcel("order-a/parcel-3", "2026-12-28T16:00:00Z"),
            parcel("order-b/parcel-1", "2026-12-27T15:59:59Z"),
        ];
        assert_eq!(
            to_value(project(true, &rows).unwrap()).unwrap(),
            json!({"shipmentDay": "2026-12-28", "shippedParcels": 2, "incompleteReasons": []})
        );
    }

    #[test]
    fn incomplete_coverage_and_missing_values_have_no_count() {
        let mut row = parcel("order-a/parcel-1", "2026-12-28T07:00:00Z");
        row.parcel_id = None;
        row.shipped_at = None;
        assert_eq!(
            to_value(project(false, &[row]).unwrap()).unwrap(),
            json!({"shipmentDay": "2026-12-28", "shippedParcels": null,
                "incompleteReasons": ["coverage_incomplete", "missing_parcel_id", "missing_shipment_time"]})
        );
        assert_eq!(project(false, &[]).unwrap().shipped_parcels, None);
        assert_eq!(project(true, &[]).unwrap().shipped_parcels, Some(0));
    }

    #[test]
    fn conflicting_duplicate_across_days_invalidates_the_count() {
        let rows = [
            parcel("parcel-a", "2026-12-28T15:59:59Z"),
            parcel("parcel-a", "2026-12-28T16:00:00Z"),
        ];
        let output = project(true, &rows).unwrap();
        assert_eq!(output.shipped_parcels, None);
        assert_eq!(output.incomplete_reasons, [IncompleteReason::ConflictingShipmentTime]);
    }

    #[test]
    fn identity_and_coverage_day_must_match() {
        for shop_id in [None, Some("other-shop")] {
            let mut row = parcel("parcel-a", "2026-12-29T17:00:00Z");
            row.shop_id = shop_id;
            assert_eq!(project(true, &[row]), Err(ValidationError::ShopUnverified));
        }
        let mut wrong_shop = coverage(true);
        wrong_shop.shop_id = "other-shop";
        assert_eq!(
            validate_day(SHOP, wrong_shop.shipment_day, wrong_shop, &[]),
            Err(ValidationError::ShopUnverified)
        );
        let wrong_day = coverage(true);
        assert_eq!(
            validate_day(SHOP, wrong_day.shipment_day.succ_opt().unwrap(), wrong_day, &[]),
            Err(ValidationError::DayMismatch)
        );
    }
}
