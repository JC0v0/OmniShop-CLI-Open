//! Human interaction for account commands. Only the existing platform adapters
//! can change a binding, and only their verified results reach the success view.
use super::*;
use crate::args::AccountCommand as Action;
use std::cell::Cell;
use std::io::{self, BufRead, IsTerminal, Write};

thread_local! { static PROGRESS: Cell<bool> = const { Cell::new(false) }; }
pub(super) fn progress_enabled() -> bool {
    PROGRESS.with(Cell::get)
}

fn stage(code: &[u8]) -> Option<&'static str> {
    Some(match code {
        b"login:opening" => "正在打开官方登录窗口…",
        b"login:manual_login" => "请在官方窗口完成登录，短信、扫码等操作由你本人完成。",
        b"login:manual_challenge" => "需要人工验证。请切回官方窗口完成验证，终端会继续等待。",
        b"login:select_shop" => "首次绑定，请在官方窗口选择要绑定的店铺或企业并确认。",
        b"login:reuse" => "正在核对已绑定的身份，无需手动选店。",
        b"login:restore" => "正在重新打开登录档案，核对店铺身份。窗口会自动切换，请稍候。",
        b"login:identity" => "正在核对身份，核对通过后才会保存。",
        b"login:confirm" => "正在检查快手登录验证，请留意官方窗口。",
        _ => return None,
    })
}

// Never pass through Node diagnostics, URLs, form values or page text.
pub(super) fn relay(mut input: impl io::Read) {
    let mut bytes = [0; 512];
    let mut line = Vec::with_capacity(64);
    let mut last = None;
    while let Ok(n) = input.read(&mut bytes) {
        if n == 0 {
            break;
        }
        for &b in &bytes[..n] {
            if b == b'\n' {
                if let Some(text) = stage(&line) {
                    if last != Some(text) {
                        eprintln!("  · {text}");
                    }
                    last = Some(text);
                }
                line.clear();
            } else if line.len() < 64 {
                line.push(b);
            }
        }
    }
}

fn clean(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .take(128)
        .collect()
}

fn state(row: &Value) -> &'static str {
    match row["httpHealth"]["state"].as_str() {
        Some("ok") => "上次核验通过",
        Some("expired") => "已过期，建议复验",
        Some("verification_required") => "需要重新验证",
        Some("mismatch") => "身份不符",
        Some("restricted") => "平台限制",
        Some("denied") => "权限不足",
        Some("rate_limited") => "操作频繁，请稍后再试",
        Some("network_error") => "上次连接失败",
        Some("missing") => "未建立查询会话",
        _ => "待核验",
    }
}

struct Menu<R, W> {
    input: R,
    out: W,
}
struct Choice {
    command: Action,
    binding: Option<String>,
}

impl<R: BufRead, W: Write> Menu<R, W> {
    fn ask(&mut self, prompt: &str) -> Result<String> {
        write!(self.out, "{prompt} ")
            .and_then(|_| self.out.flush())
            .map_err(|_| IO)?;
        let mut s = String::new();
        if self.input.read_line(&mut s).map_err(|_| IO)? == 0 {
            return Err("cancelled");
        }
        let s = s.trim();
        if s.eq_ignore_ascii_case("q") || s == "退出" {
            return Err("cancelled");
        }
        if s.eq_ignore_ascii_case("b") || s == "返回" {
            return Err("back");
        }
        Ok(s.to_owned())
    }

    fn platform(&mut self) -> Result<Platform> {
        use clap::ValueEnum;
        writeln!(
            self.out,
            "\n  1  抖店（含飞鸽）    2  拼多多\n  3  快手小店          4  旺店通 ERP"
        )
        .map_err(|_| IO)?;
        loop {
            let s = match self.ask("选择平台 [1–4]") {
                Err("back") => continue,
                other => other?,
            };
            if let Some(p) = s
                .parse::<usize>()
                .ok()
                .and_then(|i| i.checked_sub(1))
                .and_then(|i| Platform::value_variants().get(i))
                .copied()
                .or_else(|| Platform::from_str(&s, true).ok())
            {
                return Ok(p);
            }
            writeln!(
                self.out,
                "请输入平台序号、中文名或命令名，例如 2、拼多多、pdd。"
            )
            .map_err(|_| IO)?;
        }
    }

    fn choose(&mut self, platform: Platform, rows: &[Value]) -> Result<Choice> {
        let subject = if platform == Platform::Wangdiantong {
            "企业"
        } else {
            "店铺"
        };
        let existing = rows;
        if !existing.is_empty() {
            writeln!(
                self.out,
                "\n{} · 已有{}（本机记录）",
                platform.label(),
                subject
            )
            .map_err(|_| IO)?;
            for (i, r) in existing.iter().enumerate() {
                let shop = clean(r["shop"].as_str().unwrap_or("未命名"));
                let hint = r["accountHint"]
                    .as_str()
                    .filter(|s| !s.is_empty() && *s != "未记录账号")
                    .map(|h| format!(" · {}", clean(h)))
                    .unwrap_or_default();
                let id = r["binding"]
                    .as_str()
                    .filter(|s| valid_key(s))
                    .ok_or(MISSING)?;
                let source = if r["source"] == "registered" {
                    " · 旧登记"
                } else {
                    ""
                };
                writeln!(
                    self.out,
                    "  {}  {shop}{hint}  ·  {}{source}  ·  #{}",
                    i + 1,
                    state(r),
                    &id[..8]
                )
                .map_err(|_| IO)?;
            }
            loop {
                let s = self.ask("输入绑定序号，或按 b 切换平台")?;

                if let Some(row) = s
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| i.checked_sub(1))
                    .and_then(|i| existing.get(i))
                {
                    match self.existing(platform, row) {
                        Err("back") => continue,
                        other => return other,
                    }
                }
                writeln!(self.out, "没有这个序号，请重新选择。").map_err(|_| IO)?;
            }
        }
        Err("no_saved_binding")
    }

    fn existing(&mut self, platform: Platform, row: &Value) -> Result<Choice> {
        let id = row["binding"]
            .as_str()
            .filter(|s| valid_key(s))
            .ok_or(MISSING)?;
        let legacy = row["source"] == "registered";
        writeln!(
            self.out,
            "\n已选 {} · {}\n  1  复验现有登录（只核对身份）\n  2  {}",
            platform.label(),
            clean(row["shop"].as_str().ok_or(UNKNOWN)?),
            if legacy {
                "为这家店建立独立登录，保留旧登记"
            } else {
                "重新登录该绑定"
            }
        )
        .map_err(|_| IO)?;
        if platform == Platform::Douyin {
            writeln!(self.out, "  3  用该抖店账号添加另一家店").map_err(|_| IO)?;
        }
        loop {
            let cmd = match self.ask("选择操作")?.as_str() {
                "1" => Action::Check {
                    platform,
                    shop: None,
                    http_only: false,
                    compass_only: false,
                },
                "2" if legacy => {
                    return Ok(Choice {
                        command: Action::Login {
                            platform: Some(platform),
                            shop: Some(row["shop"].as_str().ok_or(UNKNOWN)?.to_owned()),
                        },
                        binding: None,
                    })
                }
                "2" => Action::Relogin {
                    platform,
                    shop: None,
                },
                "3" if platform == Platform::Douyin => Action::AddShop {
                    platform: Some(platform),
                    next: false,
                    shop: None,
                },
                _ => {
                    writeln!(self.out, "请输入上面列出的操作序号。").map_err(|_| IO)?;
                    continue;
                }
            };
            return Ok(Choice {
                command: cmd,
                binding: Some(id.to_owned()),
            });
        }
    }
}

fn new_account(platform: Platform, shop: Option<&str>) -> Choice {
    Choice {
        command: Action::Login {
            platform: Some(platform),
            shop: shop.map(str::to_owned),
        },
        binding: None,
    }
}

fn guide(platform: Option<Platform>, shop: Option<&str>, manage: bool) -> Result<Choice> {
    let mut menu = Menu {
        input: io::stdin().lock(),
        out: io::stderr().lock(),
    };
    let title = if manage {
        "管理已有登录"
    } else {
        "添加店铺"
    };
    writeln!(menu.out, "\nOmniShop  ·  {title}     q 退出").map_err(|_| IO)?;
    let mut p = match platform {
        Some(p) => p,
        None => menu.platform()?,
    };
    if !manage {
        return Ok(new_account(p, shop));
    }
    drop(menu);
    loop {
        let local = accounts::local(p)?;
        let mut menu = Menu {
            input: io::stdin().lock(),
            out: io::stderr().lock(),
        };
        match menu.choose(p, local["shops"].as_array().ok_or(UNKNOWN)?) {
            Err("back") => p = menu.platform()?,
            other => return other,
        }
    }
}

pub(super) fn run(cmd: &Action, key: Option<&str>, quiet: bool) -> Result<Value> {
    let display = !quiet && io::stderr().is_terminal();
    let guided = match cmd {
        Action::Add { platform, shop } => Some((*platform, shop.as_deref(), false)),
        Action::Manage { platform } => Some((*platform, None, true)),
        Action::Login {
            platform: None,
            shop,
        }
        | Action::AddShop {
            platform: None,
            shop,
            next: false,
        } => Some((None, shop.as_deref(), false)),
        _ => None,
    };
    let choice;
    let (cmd, key) = if let Some((platform, shop, manage)) = guided {
        if key.is_some() {
            return Err("invalid_arguments");
        }
        if !display || !io::stdin().is_terminal() {
            return Err("interactive_required");
        }
        choice = guide(platform, shop, manage)?;
        (&choice.command, choice.binding.as_deref())
    } else {
        (cmd, key)
    };
    let (platform, action) = match cmd {
        Action::Login {
            platform: Some(p), ..
        }
        | Action::AddShop {
            platform: Some(p), ..
        } => (*p, "添加绑定"),
        Action::Relogin { platform, .. } => (*platform, "重新登录"),
        Action::Check { platform, .. } => (*platform, "复验登录"),
        _ => return accounts::execute(cmd, key),
    };
    if !display {
        return accounts::execute(cmd, key);
    }
    eprintln!("\n{} · {action}", platform.label());
    if matches!(cmd, Action::Check { .. }) {
        eprintln!("  · 只核对当前身份，请等待结果。");
    } else {
        let target = match cmd {
            Action::Login { shop, .. }
            | Action::AddShop { shop, .. }
            | Action::Relogin { shop, .. } => shop.as_deref(),
            _ => None,
        };
        if let Some(n) = target {
            eprintln!("  · 目标为「{}」，身份不符时不会覆盖已有绑定。", clean(n));
        }
        if matches!(cmd, Action::Relogin { .. }) {
            eprintln!("  · 只恢复原绑定，不会切换到其他店铺。");
        } else {
            eprintln!("  · 不用输入店名。若官网显示选择页面，请亲自选择要绑定的店铺或企业。");
        }
        if platform != Platform::Wangdiantong {
            eprintln!("  · 继续即同意勾选平台登录协议。账号、密码和会话将加密保存在本机。");
        } else {
            eprintln!("  · 旺店通只保存核验后的企业会话，不保存密码。");
        }
        eprintln!("  · 登录限时 10 分钟，验证码请本人完成。关闭登录窗口可中止操作。");
    }
    let result = PROGRESS.with(|enabled| {
        enabled.set(true);
        let result = accounts::execute(cmd, key);
        enabled.set(false);
        result
    });
    if let Ok(row) = &result {
        let shop = clean(row["shop"].as_str().unwrap_or("未命名"));
        if row["compassCheck"]["status"] == "error" {
            eprintln!("  工作台复验通过 · {shop}。罗盘未通过，请单独核对罗盘授权。");
        } else {
            eprintln!("  ✓ {action}完成 · {} · {shop}", platform.label());
        }
        if let Some(ts) = row["httpHealth"]["expiresAt"]
            .as_u64()
            .and_then(|t| chrono::DateTime::from_timestamp(t as i64, 0))
        {
            eprintln!(
                "  本机核验有效至 {}（本地时间）",
                ts.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
            );
        }
        if let Some(id) = row["binding"].as_str().filter(|s| valid_key(s)) {
            let bin = if cfg!(windows) {
                r".\omnishop.exe"
            } else {
                "./omnishop"
            };
            eprintln!(
                "  绑定标记  #{}    管理此平台  {bin} account manage --platform {}",
                &id[..8],
                platform.key()
            );
            if platform == Platform::Douyin && row["compass_saved"] == false {
                eprintln!("  飞鸽可复用此登录。如需查询电商罗盘，请单独授权。");
            }
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    fn choose(s: &str, p: Platform, rows: &[Value]) -> Result<Choice> {
        Menu {
            input: s.as_bytes(),
            out: Vec::new(),
        }
        .choose(p, rows)
    }
    #[test]
    fn first_login_and_exit() {
        let mut menu = Menu {
            input: "99\npdd\n".as_bytes(),
            out: Vec::new(),
        };
        assert_eq!(menu.platform().unwrap(), Platform::Pinduoduo);
        for p in [
            Platform::Douyin,
            Platform::Pinduoduo,
            Platform::Kuaishou,
            Platform::Wangdiantong,
        ] {
            let plan = new_account(p, None);
            assert!(matches!(plan.command,Action::Login{platform:Some(v),shop:None} if v==p));
            assert!(plan.binding.is_none());
            assert!(matches!(choose("", p, &[]), Err("no_saved_binding")));
        }
    }
    #[test]
    fn manage_only_uses_the_explicit_binding() {
        let rows = [
            json!({"shop":"测试店","binding":"a".repeat(64)}),
            json!({"shop":"测试店","binding":"b".repeat(64)}),
        ];
        let plan = choose("3\n2\n2\n", Platform::Kuaishou, &rows).unwrap();
        assert_eq!(plan.binding, Some("b".repeat(64)));
        assert!(matches!(plan.command, Action::Relogin { .. }));
        let plan = choose("1\n1\n", Platform::Douyin, &rows).unwrap();
        assert!(matches!(plan.command, Action::Check { .. }));
        let plan = choose("1\n3\n", Platform::Douyin, &rows).unwrap();
        assert!(matches!(
            plan.command,
            Action::AddShop {
                shop: None,
                next: false,
                ..
            }
        ));
        assert_eq!(plan.binding, Some("a".repeat(64)));
    }
    #[test]
    fn registered_shop_does_not_replace_old_binding() {
        let rows = [json!({"shop":"原店","binding":"c".repeat(64),"source":"registered"})];
        let plan = choose("1\n2\n", Platform::Pinduoduo, &rows).unwrap();
        assert!(plan.binding.is_none());
        assert!(matches!(plan.command,Action::Login{shop:Some(s),..} if s=="原店"));
    }
    #[test]
    fn back_and_cancel_never_select_a_binding() {
        let rows = [json!({"shop":"测试店","binding":"a".repeat(64)})];
        assert!(matches!(
            choose("1\nb\nq\n", Platform::Douyin, &rows),
            Err("cancelled")
        ));
        assert!(matches!(
            choose("q\n", Platform::Douyin, &rows),
            Err("cancelled")
        ));
        assert!(matches!(
            choose("b\n", Platform::Pinduoduo, &rows),
            Err("back")
        ));
    }
    #[test]
    fn only_fixed_safe_progress_messages() {
        assert!(stage(b"login:identity").is_some());
        assert!(stage(b"login:identity secret").is_none());
        assert!(stage(b"cookie: fixture").is_none());
        assert_eq!(clean("测试\n\x1b店"), "测试店");
    }
}
