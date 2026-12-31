use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let value = |key: &str| &args[args.iter().position(|item| item == key).unwrap() + 1];
    let input = PathBuf::from(value("-d"));
    let output = PathBuf::from(value("-l"));
    assert_eq!(input.parent(), output.parent());
    let text = fs::read_to_string(&input).unwrap();
    let def = input.with_extension("llvm.def");
    if text.trim_start().starts_with("EXPORTS") {
        fs::write(&def, format!("LIBRARY {}\n{text}", value("-D"))).unwrap();
    } else {
        fs::write(&def, text).unwrap();
    }
    let status = Command::new(env::var_os("APP_LLD").unwrap())
        .args(["-flavor", "link", "/lib", "/machine:x64"])
        .arg(format!("/def:{}", def.file_name().unwrap().to_str().unwrap()))
        .arg(format!("/out:{}", output.file_name().unwrap().to_str().unwrap()))
        .current_dir(input.parent().unwrap())
        .status()
        .unwrap();
    std::process::exit(status.code().unwrap_or(1));
}
