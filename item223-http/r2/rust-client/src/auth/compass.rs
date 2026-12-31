//! Local read-only Compass and merchant commands. Resolve stores before navigation.
use super::*;
use crate::args::{CompassCommand, CompassGet};
use std::collections::HashSet;

#[derive(Serialize, Deserialize)]
struct Section {
    key: String,
    name: String,
    path: String,
    endpoints: Vec<Endpoint>,
}
#[derive(Serialize, Deserialize)]
struct Endpoint {
    id: String,
    title: String,
    path: String,
}

fn catalog() -> Result<Vec<Section>> {
    serde_json::from_str(include_str!("../../../login/section-catalog.json"))
        .map_err(|_| "invalid_catalog")
}

fn normalize(targets: &[String], sections: &[Section]) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    for input in targets {
        let word = match input.trim() {
            "包裹" | "parcel" | "packages" => "parcels",
            other => other,
        };
        if matches!(word, "all" | "全部") {
            if targets.len() != 1 {
                return Err("invalid_target");
            }
            return Ok(vec!["all".to_owned()]);
        }
        let key = sections
            .iter()
            .find(|s| s.key == word || s.name == word)
            .map(|s| s.key.clone())
            .or_else(|| {
                sections
                    .iter()
                    .flat_map(|s| s.endpoints.iter())
                    .find(|e| e.id == word)
                    .map(|e| e.id.clone())
            })
            .ok_or("invalid_target")?;
        if !keys.contains(&key) {
            keys.push(key)
        }
    }
    if keys.is_empty() {
        return Err("invalid_target");
    }
    Ok(keys)
}

fn scope(opts: &CompassGet, binding: Option<&str>) -> Result<()> {
    if (opts.all_shops as u8) + (!opts.shop.is_empty() as u8) + (binding.is_some() as u8) != 1 {
        return Err("shop_selector_required");
    }
    Ok(())
}
fn resolve_for(
    rows: &[Value],
    opts: &CompassGet,
    binding: Option<&str>,
    workbench: bool,
) -> Result<Vec<(String, String)>> {
    scope(opts, binding)?;
    let mut selected = Vec::new();
    let mut seen = HashSet::new();
    for name in &opts.shop {
        let count = rows.iter().filter(|r| r["shop"] == name.as_str()).count();
        if count == 0 {
            return Err("shop_not_found");
        }
        if count != 1 {
            return Err("shop_ambiguous");
        }
    }
    for row in rows {
        let key = row["binding"]
            .as_str()
            .filter(|s| valid_key(s))
            .ok_or(MISSING)?;
        let name = row["shop"].as_str().ok_or(UNKNOWN)?;
        if !(opts.all_shops || binding == Some(key) || opts.shop.iter().any(|s| s == name)) {
            continue;
        }
        if !workbench && row["compass_saved"] != true {
            if opts.all_shops {
                continue;
            }
            return Err("compass_login_required");
        }
        if !seen.insert(name) {
            return Err("shop_ambiguous");
        }
        selected.push((name.to_owned(), key.to_owned()))
    }
    if selected.is_empty() {
        return Err(if binding.is_some() {
            "shop_not_found"
        } else if workbench {
            "workbench_login_required"
        } else {
            "compass_login_required"
        });
    }
    selected.sort();
    Ok(selected)
}
pub(super) fn prepare_output(path: &Path) -> Result<tempfile::NamedTempFile> {
    if path
        .extension()
        .is_none_or(|s| !s.eq_ignore_ascii_case("json"))
    {
        return Err("output_json_required");
    }
    if path.try_exists().map_err(|_| "output_failed")? {
        return Err("output_exists");
    }
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    tempfile::NamedTempFile::new_in(dir).map_err(|_| "output_failed")
}

pub(super) fn execute_chat(cmd: &crate::args::FeigeCommand, binding: Option<&str>) -> Result<Value> {
    use crate::args::FeigeCommand::*;
    let (scope, chat) = match cmd {
        Sessions {scope, staff, keyword, page, page_size, with_messages} => (
            scope, json!({"page":page, "size":page_size, "staff":staff, "keyword":keyword,
                          "withMessages":with_messages, "offset":0})
        ),
        SessionDetail {scope, conversation_id, offset} => (
            scope, json!({"page":1, "size":1, "conversationId":conversation_id,
                          "withMessages":true, "offset":offset})
        ),
        Report(_) => return Err("invalid_arguments"),
    };
    let yesterday = crate::model::yesterday();
    let day = scope.date.unwrap_or(yesterday);
    if day > yesterday.succ_opt().ok_or("future_date")? {
        return Err("future_date");
    }
    let opts = CompassGet {
        targets: vec!["feige.history".into()],
        shop: scope.shop.iter().cloned().collect(),
        all_shops: false, date: Some(day), output: None,
    };
    let root = std::env::current_exe().map_err(|_| IO)?.with_file_name("douyin-user-v1");
    if !root.try_exists().map_err(|_| IO)? {
        return Err("workbench_login_required");
    }
    let vault = user_vault::open(root, false)?;
    let rows = douyin::list(&vault)?;
    let mut selected = resolve_for(&rows, &opts, binding, true)?;
    let (name, key) = selected.pop().ok_or(MISSING)?;
    let tmp = scope.output.as_deref().map(prepare_output).transpose()?;
    let report = douyin::workbench(&vault, &key, day, &opts.targets, Some(&chat))?;
    if report["verified"] != true {
        return Ok(json!({"verified":false, "complete":false, "target":name, "date":day, "reason":report["reason"]}));
    }
    if report["target"] != name || report["before"]["name"] != name
        || report["before"] != report["after"] || report["before"]["id"].as_str().is_none_or(str::is_empty)
        || !report["sessions"].is_array() {
        return Err(WRONG);
    }
    if let (Some(mut f), Some(path)) = (tmp, &scope.output) {
        serde_json::to_writer_pretty(f.as_file_mut(), &report).map_err(|_| "output_failed")?;
        f.as_file().sync_all().map_err(|_| "output_failed")?;
        f.persist_noclobber(path).map_err(|_| "output_failed")?;
    }
    Ok(report)
}

pub(super) fn execute_feige(cmd: &CompassCommand, binding: Option<&str>) -> Result<Value> {
    let local = match cmd {
        CompassCommand::Shops => CompassCommand::Shops,
        CompassCommand::List { section } => {
            if section
                .as_deref()
                .is_some_and(|s| !matches!(s, "feige" | "飞鸽" | "all"))
            {
                return Err("invalid_target");
            }
            CompassCommand::List {
                section: Some("feige".into()),
            }
        }
        CompassCommand::Get(q) => {
            let mut targets = Vec::new();
            for name in &q.targets {
                let name = name.trim();
                if matches!(name, "all" | "全部" | "飞鸽" | "feige") {
                    if q.targets.len() != 1 {
                        return Err("invalid_target");
                    }
                    targets.push("feige".to_string());
                } else {
                    targets.push(format!(
                        "feige.{}",
                        name.strip_prefix("feige.").unwrap_or(name)
                    ));
                }
            }
            CompassCommand::Get(CompassGet {
                targets,
                shop: q.shop.clone(),
                date: q.date,
                all_shops: q.all_shops,
                output: q.output.clone(),
            })
        }
    };
    execute(&local, binding, true)
}

pub(super) fn execute(
    cmd: &CompassCommand,
    binding: Option<&str>,
    workbench: bool,
) -> Result<Value> {
    let transport="http";
    if !matches!(cmd, CompassCommand::Get(_)) && binding.is_some() {
        return Err("invalid_arguments");
    }
    let mut sections = if workbench {
        serde_json::from_str(include_str!("../../../login/workbench-catalog.json"))
            .map_err(|_| "invalid_catalog")?
    } else {
        catalog()?
    };
    if let CompassCommand::List { section } = cmd {
        if let Some(input) = section {
            let keys = normalize(std::slice::from_ref(input), &sections)?;
            sections.retain(|s| keys[0] == "all" || s.key == keys[0]);
            if sections.is_empty() {
                return Err("invalid_target");
            }
        }
        let count = sections.iter().map(|s| s.endpoints.len()).sum::<usize>();
        return Ok(
            json!({"transport":transport,"section_count":sections.len(),"endpoint_count":count,"sections":sections}),
        );
    }
    let day = crate::model::yesterday();
    let selection = if let CompassCommand::Get(opts) = cmd {
        scope(opts, binding)?;
        if opts.date.is_some_and(|d| d != day) {
            return Err("yesterday_only");
        }
        normalize(&opts.targets, &sections)?
    } else {
        vec![]
    };
    let root = std::env::current_exe()
        .map_err(|_| IO)?
        .with_file_name("douyin-user-v1");
    if !root.try_exists().map_err(|_| IO)? {
        return if matches!(cmd, CompassCommand::Shops) {
            Ok(json!({"shops":[]}))
        } else {
            Err(if workbench {
                "workbench_login_required"
            } else {
                "compass_login_required"
            })
        };
    }
    let vault = user_vault::open(root, false)?;
    let rows = douyin::list(&vault)?;
    let CompassCommand::Get(opts) = cmd else {
        let mut summaries = rows;
        for row in &mut summaries {
            if let Some(item) = row.as_object_mut() {
                item.remove("http");
            }
        }
        return Ok(json!({"shops":summaries}));
    };
    let selected = resolve_for(&rows, opts, binding, workbench)?;
    let tmp = opts.output.as_deref().map(prepare_output).transpose()?;
    let mut shops = Vec::new();
    let mut ids = HashSet::new();
    let mut stopped=false;
    for (name, key) in selected {
        if stopped{
            shops.push(json!({"target":name,"verified":false,"complete":false,"reason":"not_attempted"}));
            continue
        }
        let result = if workbench {
            douyin::workbench(&vault, &key, day, &selection, None)
        } else {
            douyin::query(
                &vault,
                &key,
                day,
                douyin::ReadOptions {
                    section: Some("all"),
                    selection: Some(&selection),
                    ..Default::default()
                },
            )
        };
        let row = match result {
            Ok(v) if v["verified"] == true => {
                let id = v["before"]["id"].as_str().filter(|x| !x.is_empty());
                if id.is_none() && !workbench {
                    return Err(UNKNOWN);
                }
                if v["target"] != name
                    || v["before"]["name"] != name
                    || v["before"] != v["after"]
                    || id.is_some_and(|s| !ids.insert(s.to_owned()))
                {
                    return Err(WRONG);
                }
                v
            }
            Ok(v) => {
                json!({"target":name,"verified":false,"complete":false,"reason":v["reason"],"sections":v["sections"]})
            }
            Err(code) => json!({"target":name,"verified":false,"complete":false,"reason":code}),
        };
        stopped=lifecycle::stop(&row);
        shops.push(row);
    }
    let verified = shops.iter().filter(|row| row["verified"] == true).count();
    let complete = shops.iter().all(|row| row["complete"] == true);
    let report = json!({"transport":transport,"date":day,"timezone":"Asia/Shanghai","targets":selection,"verified":verified>0,
        "complete":complete,"shop_count":shops.len(),"verified_shops":verified,"shops":shops});
    if let (Some(mut f), Some(path)) = (tmp, &opts.output) {
        serde_json::to_writer_pretty(f.as_file_mut(), &report).map_err(|_| "output_failed")?;
        f.as_file().sync_all().map_err(|_| "output_failed")?;
        f.persist_noclobber(path).map_err(|_| "output_failed")?;
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn resolve(
        rows: &[Value],
        opts: &CompassGet,
        binding: Option<&str>,
    ) -> Result<Vec<(String, String)>> {
        resolve_for(rows, opts, binding, false)
    }
    use clap::Parser;
    fn opts(args: &[&str]) -> CompassGet {
        let cli = Cli::try_parse_from(args).unwrap();
        let Command::Compass(CompassCommand::Get(options)) = cli.command else {
            panic!()
        };
        options
    }
    #[test]
    fn chat_is_explicit_and_single_shop() {
        use crate::args::FeigeCommand;
        let parse = |args: &[&str]| Cli::try_parse_from(
            ["shop-data", "feige"].into_iter().chain(args.iter().copied())
        );
        for invalid in [
            &["sessions"][..],
            &["sessions", "--all-shops"],
            &["sessions", "--shop", "甲", "--shop", "乙"],
            &["sessions", "--shop", "甲", "--binding", "key"],
            &["sessions", "--shop", "甲", "--page-size", "21"],
            &["sessions", "--shop", "甲", "--page", "0"],
            &["chat", "--shop", "甲", "--conversation-id", "1e9"],
            &["get", "all", "--all-shops", "--with-messages"],
        ] {
            assert!(parse(invalid).is_err());
        }
        assert!(matches!(parse(&["sessions", "--shop", "甲"]).unwrap().command,
            Command::Feige(FeigeCommand::Sessions { with_messages: false, .. })));
        assert!(parse(&["session-detail", "--binding", "key", "--conversation-id", "9007199254740993"]).is_ok());
    }
    #[test]
    fn offline_catalog_and_aliases() {
        let groups = catalog().unwrap();
        assert_eq!(groups.len(), 10);
        let ids: HashSet<_> = groups
            .iter()
            .flat_map(|s| s.endpoints.iter().map(|e| e.id.clone()))
            .collect();
        assert_eq!(ids.len(), 26);
        assert!(ids.contains("audience.accounts") && ids.contains("video.authors"));
        for removed in ["达人", "creator", "creator.overview", "creator.search", "creator.audience", "creator.keywords", "audience.core"] {
            assert!(normalize(&[removed.into()], &groups).is_err());
        }
        let q = opts(&[
            "shop-data",
            "compass",
            "get",
            "交易,search.overview",
            "trade",
            "--all-shops",
        ]);
        assert_eq!(
            normalize(&q.targets, &groups).unwrap(),
            ["trade", "search.overview"]
        );
        assert!(normalize(&["首页".into()], &groups).is_err());
        assert!(normalize(&["https://invalid".into()], &groups).is_err());
    }
    #[test]
    fn workbench_does_not_require_compass_login() {
        let cli = Cli::try_parse_from([
            "shop-data",
            "doudian",
            "get",
            "订单,aftersales.returns",
            "--all-shops",
        ])
        .unwrap();
        let Command::Douyin(CompassCommand::Get(options)) = cli.command else {
            panic!()
        };
        let rows = [json!({"binding":"b".repeat(64),"shop":"甲","compass_saved":false})];
        assert_eq!(resolve_for(&rows, &options, None, true).unwrap().len(), 1);
        assert!(resolve_for(&rows, &options, None, false).is_err());
        let list = execute(&CompassCommand::List { section: None }, None, true).unwrap();
        assert_eq!(list["section_count"], 6);
        assert_eq!(list["endpoint_count"], 33);
        let fg = execute_feige(&CompassCommand::List { section: None }, None).unwrap();
        assert_eq!(fg["endpoint_count"], 20);
        assert_eq!(fg["sections"][0]["key"], "feige");
        for alias in ["包裹中心", "包裹", "parcels", "packages"] {
            let subset = execute(
                &CompassCommand::List {
                    section: Some(alias.into()),
                },
                None,
                true,
            )
            .unwrap();
            assert_eq!(subset["endpoint_count"], 2);
            assert_eq!(subset["sections"][0]["key"], "parcels");
        }
    }
    #[test]
    fn scope_and_overwrite_protection() {
        let mut q = opts(&[
            "shop-data",
            "compass",
            "collect",
            "product",
            "--shop",
            "甲店",
        ]);
        let a = "a".repeat(64);
        let rows = [
            json!({"binding":a,"shop":"甲店","compass_saved":true}),
            json!({"binding":"b".repeat(64),"shop":"甲店","compass_saved":true}),
        ];
        assert_eq!(resolve(&rows, &q, None), Err("shop_ambiguous"));
        assert!(resolve(&rows, &q, Some(&a)).is_err());
        q.shop.clear();
        assert!(resolve(&rows, &q, None).is_err());
        assert_eq!(resolve(&rows, &q, Some(&a)).unwrap().len(), 1);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("test.json");
        fs::write(&file, b"old").unwrap();
        assert_eq!(prepare_output(&file).unwrap_err(), "output_exists");
        assert_eq!(fs::read(&file).unwrap(), b"old");
    }
}
