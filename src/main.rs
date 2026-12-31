use clap::{error::ErrorKind, CommandFactory, Parser};
use serde_json::json;
use omnishop::{
    args::{Cli, Command,AccountCommand,CompassCommand,FeigeCommand,KuaishouCommand,PddCommand},
    model::KuaishouRefundBasis,
};
use std::{io::{self, IsTerminal}, process::ExitCode};

// Windows PowerShell 5.1 reads pipes using the active console code page.
fn print_json(value: serde_json::Value) {
    #[cfg(unix)]
    let cp = 65001;
    #[cfg(windows)]
    let cp = unsafe { windows_sys::Win32::System::Console::GetConsoleOutputCP() };
    if io::stdout().is_terminal() || matches!(cp, 0 | 65001) {
        println!("{value}");
        return;
    }
    let mut text = String::new();
    for unit in value.to_string().encode_utf16() {
        if unit < 128 {
            text.push(unit as u8 as char);
        } else {
            use std::fmt::Write;
            write!(&mut text, "\\u{unit:04x}").unwrap();
        }
    }
    println!("{text}");
}

fn failure(exit: u8, code: &str, message: &str) -> ExitCode {
    let diagnostic;
    let message = if code.starts_with("ks_") {
        diagnostic = format!("[快手登录 v2 · {}] {}", chrono::Utc::now().with_timezone(&chrono::FixedOffset::east_opt(28800).unwrap()).format("%m-%d %H:%M:%S"), message);
        diagnostic.as_str()
    } else { message };
    print_json(json!({"status":"error","error":{"code":code,"message":message}}));
    ExitCode::from(exit)
}
fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1).peekable();
    if args.peek().is_none() {
        return ExitCode::from(u8::from(Cli::command().print_help().is_err()));
    }
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            return ExitCode::from(u8::from(e.print().is_err()))
        }
        Err(_) => {
            if args.peek().is_some_and(|s|s=="account") {
                return failure(64,"invalid_arguments","运行 omnishop account add 按提示操作。直接登录可用 account login --platform douyin，复验或重登请提供 --shop 店铺全名 或 --binding 绑定编号。");
            }
            if args.any(|s| {
                matches!(
                    s.to_string_lossy().split('=').next(),
                    Some(
                        "open"
                            | "--browser-only"
                            | "--browser"
                            | "--visible"
                            | "--captcha-wait"
                            | "--page-timeout"
                            | "--auto-relogin"
                            | "--no-auto-relogin"
                            | "--relogin-wait"
                            | "--profile-dir"
                    )
                )
            }) {
                return failure(64, "browser_forbidden", "已移除网页业务参数，请改用 HTTP。");
            }
            return failure(
                64,
                "invalid_arguments",
                "参数不正确，请检查 --help。拼多多用 pdd --help，飞鸽用 feige list，工作台用 douyin list，罗盘用 compass list。",
            );
        }
    };
    let guided=matches!(&cli.command,Command::Account(AccountCommand::Add{..} | AccountCommand::Manage{..} |
        AccountCommand::Login{platform:None,..} | AccountCommand::AddShop{platform:None,..}));
    let human=guided && io::stdout().is_terminal() && io::stderr().is_terminal() && !cli.quiet;
    match &cli.command {
        Command::Collect(c)
            if matches!(
                c.kuaishou_refund_basis,
                Some(KuaishouRefundBasis::PaymentDay)
            ) =>
        {
            failure(64, "refund_basis", "仅支持 refund-day。")
        }
        _ => match omnishop::auth::execute(&cli) {
            Ok(value) if matches!(&cli.command, Command::Kuaishou(KuaishouCommand::Get {..})|Command::Pdd(PddCommand::Get {..}|PddCommand::Sessions {..}|PddCommand::SessionDetail {..}|PddCommand::OrderHistory {..}|PddCommand::InvoiceDetail {..})|Command::Compass(CompassCommand::Get(_))|Command::Douyin(CompassCommand::Get(_))|Command::Feige(FeigeCommand::Report(CompassCommand::Get(_)) | FeigeCommand::Sessions {..} | FeigeCommand::SessionDetail {..})) => {
                let (status,code)=if value["verified"]!=true {("error",1)}else if value["complete"]==true{("ok",0)}else{("partial",2)};
                print_json(json!({"status":status,"data":value}));
                ExitCode::from(code)
            }
            Ok(value) if matches!(&cli.command, Command::Collect(_)) && value["verified"] == false => {
                let reason = value["reason"].as_str().unwrap_or("unverified");
                let message = match reason {
                    "platform_risk" => "罗盘提示当前环境存在风险，未取得经营数据。",
                    "wrong_shop" | "identity_changed" | "page_identity" | "missing_identity" => "罗盘店铺身份未通过核对，已舍弃本次数据。",
                    _ => "罗盘本次查询未通过核对，未采用经营数据。",
                };
                print_json(json!({"status":"error","error":{"code":reason,"message":message},"data":value}));
                ExitCode::from(1)
            }
            Ok(value) if human => {
                ExitCode::from(if value["compassCheck"]["status"]=="error" {2} else {0})
            }
            Ok(value) if value["compassCheck"]["status"]=="error" => {
                print_json(json!({"status":"partial","data":value}));
                ExitCode::from(2)
            }
            Ok(value) => {
                print_json(json!({"status":"ok","data":value}));
                ExitCode::SUCCESS
            }
            Err(code) => {
                let account=matches!(&cli.command,Command::Account(_));
                let message=match code {
                    "cancelled" => "已取消本次操作。",
                    "interactive_required" => "添加向导需在交互终端中运行。脚本请指定 account login --platform 平台，可加 --shop 店铺全名。",
                    "no_saved_binding" => "该平台还没有登录记录。请运行 account add，输入账号和密码后在官网选店。",
                    "account_input_invalid" => "请输入有效的登录账号和密码，不需要填写店铺名称。",
                    "invalid_arguments" if account => "账号参数不匹配。请用 account add 按提示操作，或运行 account --help 查看用法。",
                    "binding_required" if account => "运行 account manage 管理已有绑定，或用 account list 核对平台和绑定编号。",
                    "shop_not_found" if account => "找不到这家店或企业。请用 account manage 查看已有绑定。",
                    "shop_ambiguous" if account => "同名绑定有多条。请运行 account manage，按序号选择已有记录。",
                    "wrong_shop" | "identity_mismatch" if account => "登录的店铺、企业或账号与目标不一致。请重新选择并核对身份，原绑定未替换。",
                    "shop_selector_required" if account => "无法唯一确认已绑定的店铺，已停止自动选择。请核对原店的名称和权限。",
                    "verification_required" if account => "平台要求本人验证。已有绑定请用 account manage 重登，新账号请重新添加并在官方窗口完成验证。",
                    "network_error" if account => "登录页面无法连接，请检查网络后重新登录。",
                    "login_runtime_missing" if account => "缺少登录组件。Windows 运行 pwsh -File .\\scripts\\dev.ps1 -Setup，macOS 和 Linux 运行 bash scripts/dev.sh --setup。",
                    "kuaishou_shop_exists" | "pdd_shop_exists" | "shop_exists" | "wdt_already_bound" if account => "该账号已绑定。请运行 account manage 复验或重登，无需重复添加。",
                    "kuaishou_profile_busy" => "快手登录档案正在使用。请先完成或关闭原登录窗口再试。",
                    "kuaishou_invalid_input" => "请填写完整的快手账号和密码，选店在官网完成。",
                    "kuaishou_http_session_required" => "请先运行 account login --platform kuaishou，已有绑定可用 kuaishou check --binding 绑定编号。",
                    "kuaishou_invalid_credentials" => "快手账号或密码不正确，请重新填写。",
                    "kuaishou_failed" => "快手查询未通过核对，请查看 data 中的 reason 与 failure。",
                    "kuaishou_invalid_target" => "未知的快手查询项，请用 kuaishou list 查看。",
                    "kuaishou_invalid_view" => "未知的快手客服端视图，可选 staff、core、core-trend、efficiency、realtime、examine、sale、consult、task。",
                    "ks_form_changed" => "未识别到唯一的快手登录表单或目标店铺，请核对页面。",
                    "ks_browser" => "快手专用 Chrome 窗口未能启动，请检查 Google Chrome 安装和档案目录权限。",
                    "pdd_http_session_required" => "请先运行 pdd check --shop 店铺全名，业务查询不会自动启动浏览器。",
                    "pdd_permission" => "当前拼多多账号没有该页权限。",
                    "pdd_network" => "拼多多商家后台加载失败，请检查网络和官网状态。",
                    "pdd_invalid_target" => "未知的拼多多查询项，请用 pdd list 查看。all 只能单独使用。",
                    "pdd_login_required" => "拼多多登录已失效，请运行 pdd relogin --binding 绑定编号。",
                    "pdd_invalid_input" => "请填写正确的拼多多账号和密码，或使用官网扫码。",
                    "pdd_external" => "该店来自旧版店铺登记。本项目不会更改其档案，请使用添加账号建立独立登录。",
                    "pdd_registration_invalid" => "无法核对已登记的拼多多店铺，请检查本机店铺表。",
                    "pdd_form" => "未识别到拼多多官方登录表单，未提交账号。",
                    "pdd_browser" => "无法打开指定的拼多多浏览器，请检查浏览器安装和窗口占用。",
                    "pdd_verification" => "拼多多要求人工验证，请在官方窗口操作。",
                    "pdd_interrupted" => "拼多多窗口已中断，请检查原窗口后再手动打开。",
                    "pdd_shop_exists" => "本项目已经有该店铺的登录档案，请使用重新登录。",
                    "pdd_busy" => "该店铺窗口正在使用，请稍后再试。",
                    "pdd_date" => "拼多多历史查询日期不能晚于北京时间今天。",
                    "rate_limited" => "平台提示操作频繁，已停止本轮查询。",
                    "session_ttl_expired" => "本地会话已到 24 小时上限，请复验登录。抖店复验会同时检查已保存的罗盘档案。",
                    "login_required" => "登录已过期，请运行 account relogin --platform 平台 --binding 绑定编号。",
                    "shop_identity_unverified" => "店铺身份未通过核验，请复验登录。",
                    "verification_required" => "平台要求本人验证，请运行 account check --platform 平台 --binding 绑定编号。",
                    "platform_rejected" => "平台限制了本次查询，请先在官方渠道确认账号状态。",
                    "binding_busy" => "该店铺正在登录或查询，请等待当前操作结束。",
                    "invalid_filter_json" => "请给 --filter-json 传入有效的 JSON 对象。",
                    "invalid_arguments" if matches!(&cli.command, Command::Wdt(_)) => "请检查旺店通筛选参数，页码和每页条数必须是正整数。",
                    "invalid_response" if matches!(&cli.command, Command::Wdt(_)) => "旺店通返回的数据格式或数量异常，未采用本次结果。",
                    "platform_error" if matches!(&cli.command, Command::Wdt(_)) => "旺店通接口返回错误，未采用本次结果。",
                    "wdt_login_required" => "旺店通尚未绑定或登录已失效，请运行 account login --platform wangdiantong，已有绑定请用 account relogin。",
                    "wdt_binding_required" => "已绑定多家旺店通企业，请用 account list --platform wangdiantong 查看编号，再用 --binding 指定企业。",
                    "wdt_already_bound" => "该旺店通企业已有绑定，请选择原绑定重新登录。",
                    "wdt_migration_missing" => "没有找到旧版旺店通会话，请运行 wdt login。",
                    "wdt_login_failed" => "旺店通登录未完成，请重新登录。",
                    "wdt_browser" => "无法打开旺店通登录窗口，请确认已安装 Google Chrome 并可用图形桌面。",
                    "account_platform" => "请指定抖店、拼多多、快手或旺店通及正确的绑定编号。",
                    "pdd_cooldown" => "拼多多店铺仍在本地冷却期内，本次未请求平台。",
                    "invalid_target" => "板块名或接口名无效，飞鸽用 feige list，工作台用 douyin list，罗盘用 compass list。all 只能单独使用。",
                    "workbench_login_required" => "尚未保存抖店工作台账号，请运行 account login --platform douyin。",
                    "shop_selector_required" => "请在 --shop 店铺全名、--binding 编号和 --all-shops 中选择一种。",
                    "shop_not_found" => "未找到指定店铺或绑定编号，请用 douyin shops 或 compass shops 核对。",
                    "shop_ambiguous" => "存在同名店铺，请用 --binding 明确指定。",
                    "future_date" => "会话开始日期不能晚于北京时间今天。",
                    "yesterday_only" => "按北京时间昨天采集，请省略 --date 或使用昨天日期。",
                    "output_json_required" => "输出路径请使用 .json 扩展名。",
                    "output_exists" => "输出文件已存在，未覆盖，请更换文件名。",
                    "output_failed" => "无法写入报告，请核对目录是否存在、可写。",
                    "vault_locked" => "凭证库待解锁。仅在本机控制台通过 --unlock 输入独立口令。",
                    "vault_not_initialized" => "请先在本机执行 auth init --unlock。",
                    "vault_already_exists" => "加密库已存在，禁止覆盖。请解锁查看状态。",
                    "vault_recovery_required" => {
                        "目录中存在旧记录，禁止初始化覆盖。请核对完整备份。"
                    }
                    "confirmation_mismatch" => "两次口令不一致，未创建加密库。",
                    "private_directory_required" => "授权目录不属于当前用户或权限不安全，已停止。",
                    "browser_unavailable" => "未找到可使用的 Microsoft Edge。",
                    "login_interrupted" => "登录窗口异常退出，未建立绑定。",
                    "login_runtime_missing" => "登录组件未就绪，请在项目根目录运行 dev.ps1 -Setup。",
                    "windows_key_unavailable" => "此账号库由原 Windows 用户保护，请在原系统使用。",
                    "login_input_invalid" => "请输入正确的抖店邮箱和密码，或 11 位手机号。",
                    "login_form_changed" => "未识别到抖店官方登录表单，已停止填写。",
                    "login_timeout" => "登录超时，请重新登录并在窗口内完成验证、选店。",
                    "login_network_error" => "抖店页面未加载成功，请检查网络后重试。",
                    "session_not_restored" => "独立窗口无法恢复登录状态，请重新登录。",
                    "compass_login_required" => "请先使用该店铺绑定单独登录电商罗盘。",
                    "shop_exists" => "这家店已保存，没有新增或替换任何记录。",
                    "session_new_required" => "请从添加账号重新登录抖店，核对新会话后再移除旧会话。",
                    "session_too_large" => "会话超出加密库限制，未保存。",
                    "invalid_passphrase" => "口令需 16 至 512 字节，首尾不得为空白。",
                    "unlock_failed_or_corrupt" => "口令不匹配或加密库损坏，已停止。",
                    "plaintext_database_rejected" => "拒绝明文数据库。请保留原件。",
                    "sqlcipher_unavailable" => "缺少匹配的 SQLCipher 驱动，已停止。",
                    "provider_not_connected" => {
                        "官方主体核验或 HTTP 接口未接通，未完成绑定或业务操作。"
                    }
                    "binding_required" | "legacy_login_forbidden" => {
                        "旧档待绑定。仅允许独立绑定编号，不按名称、密码或公共目录匹配。"
                    }
                    "identity_mismatch" | "identity_unverified" | "binding_conflict" => {
                        "主体不一致、未核实或绑定冲突，原档不变。"
                    }
                    "authorization_expired" | "authorization_revoked" => "仅需为当前绑定重新授权。",
                    "permission_denied" => "该绑定的 HTTP 权限不足。",
                    "authorization_missing" => "缺少独立 HTTP 授权和已核准的接口绑定，未执行。",
                    "confirmation_required" => "移除本地授权需 --confirm。",
                    "revoked_profile_busy" => "本地授权已失效。请关闭该账号登录窗口再移除目录。",
                    "profile_unverified" => "无法核实原账号目录，停止绑定。请核对完整备份。",
                    "revoked_profile_unverified" => "本地授权已注销，目录归属不明，未删除。",
                    _ => "授权操作未完成，请检查错误码。",
                };
                let exit=match code {
                    "cancelled"=>130,
                    "interactive_required"=>64,
                    _=>1,
                };
                if human {
                    eprintln!("  {message}");
                    if code!="cancelled" { eprintln!("  错误码  {code}"); }
                    ExitCode::from(exit)
                }else{failure(exit,code,message)}
            }
        },
    }
}
