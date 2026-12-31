//! Thin routing to existing platform-specific login and binding operations.
use super::*;
use crate::args::{AccountCommand, CompassCommand, KuaishouCommand as K, PddCommand as P};

fn local(platform: Platform) -> Result<Value> {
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
            for p in [Platform::Douyin, Platform::Pinduoduo, Platform::Kuaishou, Platform::Wangdiantong] {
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
        Login { platform, shop } | AddShop { platform, shop, .. } => {
            if *platform == Platform::Wangdiantong {
                if key.is_some() || matches!(cmd, AddShop {next:true,..}) {return Err("invalid_arguments")}
                return wdt_account::login(None,600,shop.as_deref());
            }
            if *platform == Platform::Douyin {
                if shop.is_some() && !matches!(cmd,Login { .. }) {
                    return Err("invalid_arguments");
                }
                let root = std::env::current_exe()
                    .map_err(|_| IO)?
                    .with_file_name("douyin-user-v1");
                return match cmd {
                    AddShop { next: true, .. } => {
                        douyin::add_shop(&user_vault::open(root, false)?, key.ok_or(MISSING)?)
                    }
                    Login { .. } if key.is_none() => {
                        douyin::login(&user_vault::open(root, true)?, None, 600, true, false, shop.as_deref())
                    }
                    _ => Err("invalid_arguments"),
                };
            }
            if key.is_some()
                || matches!(cmd, AddShop { next: true, .. } | AddShop { shop: None, .. })
            {
                return Err("invalid_arguments");
            }
            match platform {
                Platform::Pinduoduo => pdd::login(shop.as_deref(), false, 600, None),
                Platform::Kuaishou => kuaishou::login(shop.as_deref(), false, 600, None),
                _ => Err("account_platform"),
            }
        }
        Check { platform, .. } | Relogin { platform } | Remove { platform, .. } => {
            let id = key.ok_or(MISSING)?;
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
            if (http_only || compass_only) && *platform != Platform::Douyin && !(http_only && *platform==Platform::Wangdiantong) {
                return Err("invalid_arguments");
            }
            if matches!(cmd, Remove { confirm: false, .. }) {
                return Err("confirmation_required");
            }
            match platform {
                Platform::Douyin => {
                    let root = std::env::current_exe()
                        .map_err(|_| IO)?
                        .with_file_name("douyin-user-v1");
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
                    key,
                ),
                Platform::Kuaishou => kuaishou::execute(
                    &if check {
                        K::Check { shop: None }
                    } else if remove {
                        K::Remove { confirm: true }
                    } else {
                        K::Relogin
                    },
                    key,
                ),
                Platform::Wangdiantong if remove => wdt_account::remove(id),
                Platform::Wangdiantong if check => wdt_account::check(id),
                Platform::Wangdiantong => wdt_account::login(Some(id),600,None),
            }
        }
    }
}
