use gauss_keyboard::{
    language::LanguageEngine,
    layouts::{Layout, LayoutComposer},
    platform,
    runtime::Session,
    settings::Settings,
};
use std::{
    env,
    io::{self, Write},
    path::Path,
    process::ExitCode,
};

const USAGE: &str = "Usage: gauss-keyboard <command>
  --keyboard | --settings   Open the keyboard or settings (gui feature)
  --preview                 Open a standalone keyboard preview (gui feature)
  --compose [layout] keys   dubeolsik (default), cheonjiin, naratgul, 3-90
  --type keys               Simulate a focused Korean text field locally
  [--pack file] --suggest text | --swipe keys
  --export-settings         Write settings backup to stdout
  --diagnose                Query Wayland without sending keys
  --version | --help";

#[cfg(feature = "gui")]
fn desktop(mode: &str) -> Result<(), String> {
    if mode == "--preview" {
        gauss_keyboard::desktop::preview()
    } else {
        gauss_keyboard::desktop::run(mode == "--settings")
    }
}
#[cfg(not(feature = "gui"))]
fn desktop(_: &str) -> Result<(), String> {
    Err("This command requires a GUI build (--features gui)".into())
}

fn printable(keys: &str) -> bool {
    !keys.is_empty() && keys.bytes().all(|b| (32..=126).contains(&b))
}

fn compose(layout: Layout, keys: &str) -> String {
    let mut composer = LayoutComposer::new(layout);
    for key in keys.chars() {
        composer.push(key);
    }
    composer.text()
}

fn load_settings() -> Result<Settings, String> {
    Settings::load().map_err(|e| format!("Cannot load settings: {}", e.kind()))
}

fn run(args: &[&str]) -> Result<Option<String>, String> {
    let text = match args {
        ["--help"] => USAGE.to_owned(),
        ["--version"] => concat!("gauss-keyboard ", env!("CARGO_PKG_VERSION")).to_owned(),
        ["--diagnose"] => platform::diagnose().map_err(|err| format!("Wayland: {err}"))?,
        ["--keyboard"] | ["--settings"] | ["--preview"] => return desktop(args[0]).map(|_| None),
        ["--export-settings"] => load_settings()?
            .backup()
            .map_err(|e| format!("Settings: {}", e.kind()))?,
        ["--compose", keys] | ["--compose", _, keys] if printable(keys) => {
            let layout = if args.len() == 3 {
                Layout::parse(args[1]).ok_or(USAGE)?
            } else {
                Layout::Dubeolsik
            };
            compose(layout, keys)
        }
        ["--type", keys] if printable(keys) => {
            let mut session = Session::new(load_settings()?);
            session.focus(1, "gauss-keyboard", "text", false);
            match session.profile().layout.as_str() {
                "default" | "dubeolsik" => session.set_korean(true),
                name => {
                    let layout = Layout::parse(name).ok_or("Unsupported profile layout")?;
                    return Ok(Some(compose(layout, keys)));
                }
            };

            let mut text = String::new();
            for key in keys.chars() {
                text.push_str(&session.push(key).commit);
            }
            text.push_str(&session.commit().commit);
            text
        }
        [op, input] | ["--pack", _, op, input]
            if matches!(*op, "--swipe" | "--suggest")
                && !input.trim().is_empty()
                && !input.chars().any(char::is_control) =>
        {
            let mut engine = LanguageEngine::default();
            if args.len() == 4 {
                engine
                    .load_pack(Path::new(args[1]))
                    .map_err(|e| format!("Language pack: {e}"))?;
            }
            if *op == "--suggest" {
                engine.suggest(input)
            } else {
                engine.swipe(input)
            }
            .join("\n")
        }
        _ => return Err(USAGE.into()),
    };
    Ok(Some(text))
}

fn main() -> ExitCode {
    let Some(args) = env::args_os()
        .skip(1)
        .map(|s| s.into_string().ok())
        .collect::<Option<Vec<_>>>()
    else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match run(&args.iter().map(String::as_str).collect::<Vec<_>>()) {
        Ok(Some(text)) => match writeln!(io::stdout().lock(), "{text}") {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("Cannot write output: {e}");
                ExitCode::FAILURE
            }
        },
        Ok(None) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            if e == USAGE {
                ExitCode::from(2)
            } else {
                ExitCode::FAILURE
            }
        }
    }
}
