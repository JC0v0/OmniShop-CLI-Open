//! Thin routing to existing platform-specific login and binding operations.
use super::*;
use crate::args::{AccountCommand, CompassCommand, KuaishouCommand as K, PddCommand as P};

pub(super) fn local(platform: Platform) -> Result<Value> {
    match platform {
        Platform::Douyin => compass::execute(&CompassCommand::Shops, None, true),
        Platform::Pinduoduo => pdd::execute(&P::Shops, None),
        Platform::Kuaishou => kuaishou::execute(&K::Shops, None),
        Platform::Wangdiantong => wdt_account::list(),
    }
}
pub(super) fn execute(cmd: &AccountCommand, key: Option<&str>) -> Result<Value> {
    use AccountCommand::*;
    match cmd {
        List { platform } | Status { platform } => {
            if matches!(cmd, List { .. }) && key.is_some() {
                return Err("invalid_arguments");
            }
            let mut rows = vec![];
            for p in [
                Platform::Douyin,
                Platform::Pinduoduo,
                Platform::Kuaishou,
                Platform::Wangdiantong,
            ] {
                if platform.is_some_and(|wanted| wanted != p) {
                    continue;
                }
                let mut data = local(p)?;
                for row in data["shops"].take().as_array().ok_or(UNKNOWN)? {
                    if key.is_none_or(|id| row["binding"] == id) {
                        rows.push(row.clone())
                    }
                }
            }
            if key.is_some() && rows.len() != 1 {
                return Err(MISSING);
            }
            Ok(json!({"localOnly":true,"accounts":rows}))
        }
        Add { .. }
        | Manage { .. }
        | Login { platform: None, .. }
        | AddShop { platform: None, .. } => Err("invalid_arguments"),
        Login {
            platform: Some(platform),
            shop,
        }
        | AddShop {
            platform: Some(platform),
            shop,
            ..
        } => {
            if *platform == Platform::Wangdiantong {
                if key.is_some() || matches!(cmd, AddShop { next: true, .. }) {
                    return Err("invalid_arguments");
                }
                return wdt_account::login(None, 600, shop.as_deref());
            }
            if *platform == Platform::Douyin {
                let root = crate::runtime::data()?.join("douyin-user-v1");
                return match cmd {
                    AddShop { .. } if key.is_some() => douyin::add_target(
                        &user_vault::open(root, false)?,
                        key.ok_or(MISSING)?,
                        shop.as_deref(),
                    ),
                    Login { .. } | AddShop { next: false, .. } if key.is_none() => {
                        douyin::add_account(root, shop.as_deref())
                    }
                    _ => Err("invalid_arguments"),
                };
            }
            if key.is_some() || matches!(cmd, AddShop { next: true, .. }) {
                return Err("invalid_arguments");
            }
            match platform {
                Platform::Pinduoduo => pdd::login(shop.as_deref(), false, 600, None),
                Platform::Kuaishou => kuaishou::login(shop.as_deref(), false, 600, None),
                _ => Err("account_platform"),
            }
        }
        Check { platform, .. } | Relogin { platform, .. } | Remove { platform, .. } => {
            let selected;
            let id = match cmd {
                Check {
                    shop: Some(name), ..
                }
                | Relogin {
                    shop: Some(name), ..
                } => {
                    if key.is_some() {
                        return Err("invalid_arguments");
                    }
                    selected = local(*platform)?;
                    binding_for(&selected, name)?
                }
                _ => key.ok_or(MISSING)?,
            };
            let remove = matches!(cmd, Remove { confirm: true, .. });
            let check = matches!(cmd, Check { .. });
            let http_only = matches!(
                cmd,
                Check {
                    http_only: true,
                    ..
                }
            );
            let compass_only = matches!(
                cmd,
                Check {
                    compass_only: true,
                    ..
                }
            );
            if (http_only || compass_only)
                && *platform != Platform::Douyin
                && !(http_only && *platform == Platform::Wangdiantong)
            {
                return Err("invalid_arguments");
            }
            if matches!(cmd, Remove { confirm: false, .. }) {
                return Err("confirmation_required");
            }
            match platform {
                Platform::Douyin => {
                    let root = crate::runtime::data()?.join("douyin-user-v1");
                    let v = user_vault::open(root, false)?;
                    if compass_only {
                        douyin::check_compass(&v, id)
                    } else if http_only {
                        douyin::check_http(&v, id)
                    } else if check {
                        douyin::check(&v, id)
                    } else if remove {
                        douyin::remove(&v, id)?.ok_or(MISSING)
                    } else {
                        douyin::relogin(&v, id)
                    }
                }
                Platform::Pinduoduo => pdd::execute(
                    &if check {
                        P::Check { shop: None }
                    } else if remove {
                        P::Remove { confirm: true }
                    } else {
                        P::Relogin
                    },
                    Some(id),
                ),
                Platform::Kuaishou => kuaishou::execute(
                    &if check {
                        K::Check { shop: None }
                    } else if remove {
                        K::Remove { confirm: true }
                    } else {
                        K::Relogin
                    },
                    Some(id),
                ),
                Platform::Wangdiantong if remove => wdt_account::remove(id),
                Platform::Wangdiantong if check => wdt_account::check(id),
                Platform::Wangdiantong => wdt_account::login(Some(id), 600, None),
            }
        }
    }
}

fn binding_for<'a>(data: &'a Value, name: &str) -> Result<&'a str> {
    let mut matches = data["shops"]
        .as_array()
        .ok_or(UNKNOWN)?
        .iter()
        .filter(|row| row["shop"] == name || row["tenantId"] == name);
    let row = matches.next().ok_or("shop_not_found")?;
    if matches.next().is_some() {
        return Err("shop_ambiguous");
    }
    row["binding"]
        .as_str()
        .filter(|id| valid_key(id))
        .ok_or(MISSING)
}

#[test]
fn named_binding_requires_one_exact_identity() {
    let id = "a".repeat(64);
    let data = json!({"shops":[{"shop":"甲店","binding":id},{"shop":"甲店","binding":"b".repeat(64)},
        {"shop":"乙店","binding":id,"tenantId":"12345"}]});
    assert_eq!(binding_for(&data, "甲店"), Err("shop_ambiguous"));
    assert_eq!(binding_for(&data, "店"), Err("shop_not_found"));
    assert_eq!(binding_for(&data, "乙店"), Ok(id.as_str()));
    assert_eq!(binding_for(&data, "12345"), Ok(id.as_str()));
}
