//! Libsecret test double restricted to synthetic values in a temporary directory.
use std::{env, fs, io, path::PathBuf, process};

fn main() {
    let args: Vec<_> = env::args().collect();
    assert_eq!(
        args[args.len() - 6..args.len() - 1],
        [
            "application",
            "ydodesk",
            "interface",
            "RemoteDesktop",
            "devices"
        ]
    );
    let mask: u32 = args.last().unwrap().parse().unwrap();
    let path =
        PathBuf::from(env::var_os("XDG_RUNTIME_DIR").unwrap()).join(format!("fixture-{mask}"));
    match args[1].as_str() {
        "lookup" if !path.exists() => process::exit(1),
        "lookup" => print!("{}", fs::read_to_string(path).unwrap()),
        "store" => {
            let token = io::read_to_string(io::stdin()).unwrap();
            assert!(matches!(token.as_str(), "fixture-first" | "fixture-next"));
            fs::write(path, token).unwrap();
        }
        "clear" => fs::remove_file(path).unwrap(),
        _ => process::exit(2),
    }
}
