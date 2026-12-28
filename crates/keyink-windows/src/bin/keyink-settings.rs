//! Offline settings editor for the current Windows account.
use keyink_windows::settings::{Settings, user_path};
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

fn run() -> Result<(), &'static str> {
    let mut args = std::env::args_os().skip(1);
    let action = args.next();
    let file = args.next();
    if args.next().is_some() {
        return Err("Too many arguments");
    }
    match (action.as_deref().and_then(|s| s.to_str()), file) {
        (Some("show"), None) => print!("{}", Settings::load(&user_path()?)?.json()?),
        (Some("reset"), None) => Settings::default().save(&user_path()?)?,
        (Some("check"), Some(path)) => {
            Settings::read(Path::new(&path))?;
            println!("OK");
        }
        (Some("import"), Some(path)) => Settings::read(Path::new(&path))?.save(&user_path()?)?,
        (Some("export"), Some(path)) => {
            let json = Settings::load(&user_path()?)?.json()?;
            let mut out = File::create_new(path).map_err(|_| "Choose a new file")?;
            out.write_all(json.as_bytes())
                .map_err(|_| "Export failed")?;
        }
        _ => return Err("Expected show, reset, check FILE, import FILE or export FILE"),
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}
