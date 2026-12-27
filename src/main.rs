mod cli;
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
  --keyboard-x11             Open an opt-in XIM keyboard for X11 apps (gui feature)
  --keyboard | --settings   Open the keyboard or settings (gui feature)
  --preview                 Open a standalone keyboard preview (gui feature)
  --languages               List installed input methods and text directions
  --compose --language ID KEYS  QWERTY positions, Shift via uppercase, or IME input
  --dictionary list          Installed user dictionaries only
  --dictionary import ID FILE [--replace] | merge ID FILE  UTF-8 words or word<TAB>count
  --dictionary query ID PREFIX [--starter]  Search active or immutable starter data
  --dictionary delete ID --confirm
  --export-pack ID | --compose-pack FILE keys | --chord-pack FILE keys
  --compose [layout] keys   dubeolsik (default), dubeolsik-mobile, openmoa, cheonjiin(-plus/-bottom/-side/-flick), naratgul(-plus/-flick), sky2, vega, danmoeum, motorola, 3-90, 3-91, 3-2011, 3-2012, qwerty, dvorak, colemak, workman
  [--profile name] --type keys               Simulate a focused Korean text field locally
  [--profile name] [--pack file] --suggest text | --swipe keys
  --voice download | import-nano DIRECTORY
  --voice status | install ID LANG MODEL_FILE | select ID [LANG]
  --voice stream LANG FILE ABSOLUTE_RUNNER
  --voice pcm LANG FILE ABSOLUTE_RUNNER | record LANG SECONDS ABSOLUTE_RUNNER
  --export-settings         Write settings backup to stdout
  --diagnose                Query Wayland without sending keys
  --version | --help";

#[cfg(feature = "gui")]
fn desktop(mode: &str) -> Result<(), String> {
    if mode == "--keyboard-x11" {
        gauss_keyboard::desktop::run_x11()
    } else if mode == "--preview" {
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
    let (manual, args) = match args {
        ["--profile", name, rest @ ..]
            if !name.trim().is_empty()
                && !name.chars().any(char::is_control)
                && matches!(
                    rest.first(),
                    Some(&("--type" | "--pack" | "--suggest" | "--swipe"))
                ) =>
        {
            (Some(*name), rest)
        }
        _ => (None, args),
    };
    let settings = || {
        let config = load_settings()?;
        if manual.is_some_and(|id| !config.profiles.contains_key(id)) {
            return Err("Unknown profile".to_owned());
        }
        Ok(config)
    };
    let text = match args {
        ["--help"] => format!(
            "{USAGE}\ngui: {}",
            if cfg!(feature = "gui") {
                "enabled"
            } else {
                "disabled"
            }
        ),
        ["--languages"] => cli::languages(),
        ["--compose", "--language", id, keys] => cli::compose(id, keys)?,
        ["--compose", "--language", ..] => return Err(USAGE.into()),
        ["--dictionary", rest @ ..] => cli::dictionary(rest)?,
        // These routes bypass the local catalog CLI. Check the switch before
        // opening PCM, installing signal handlers, or staging any model.
        ["--voice", "download" | "import-nano" | "stream", ..]
            if !load_settings()?.voice_enabled =>
        {
            return Err("Voice disabled".into())
        }
        ["--voice", "download"] | ["--voice", "import-nano", _] => {
            let source = args.get(2).map(Path::new);
            let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let flag = cancel.clone();
            ctrlc::set_handler(move || flag.store(true, std::sync::atomic::Ordering::Relaxed))
                .map_err(|_| "Cannot register installation cancellation")?;
            gauss_keyboard::model::install_with_progress(source, &cancel, |pct| {
                eprintln!("install: {pct}%")
            })?;
            format!("installed: {}", gauss_keyboard::model::ID)
        }
        ["--voice", "stream", lang, file, runner] => {
            return gauss_keyboard::voice::stream::cli(lang, file, runner).map(|_| None)
        }
        ["--voice", rest @ ..] => gauss_keyboard::voice::cli(
            &rest.iter().map(|arg| (*arg).to_owned()).collect::<Vec<_>>(),
        )?,
        ["--export-pack", id] => String::from_utf8(
            gauss_keyboard::language::export_builtin(id).map_err(|_| "Invalid language pack")?,
        )
        .map_err(|_| "Invalid language data")?,
        ["--compose-pack" | "--chord-pack", file, keys] if printable(keys) => {
            use std::io::Read;
            let path = Path::new(file);
            if !path.is_file() {
                return Err("Invalid layout file".into());
            }
            let mut buf = Vec::new();
            std::fs::File::open(path)
                .and_then(|f| f.take(262145).read_to_end(&mut buf))
                .map_err(|_| "Cannot read layout file")?;
            let pack = gauss_keyboard::layouts::LayoutPack::from_json(&buf)
                .map_err(|_| "Invalid layout pack")?;
            if args[0] == "--compose-pack" {
                pack.compose(keys)
            } else {
                pack.compose_chord(keys).ok_or("Unknown chord")?
            }
        }
        ["--version"] => concat!("gauss-keyboard ", env!("CARGO_PKG_VERSION")).to_owned(),
        ["--diagnose"] => platform::diagnose().map_err(|err| format!("Wayland: {err}"))?,
        ["--keyboard"] | ["--keyboard-x11"] | ["--settings"] | ["--preview"] => {
            return desktop(args[0]).map(|_| None)
        }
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
            let mut session = Session::new(settings()?);
            session.focus(1, "gauss-keyboard", "text", false);
            session.select_profile(manual);
            match session.profile().layout.as_str() {
                "default" | "dubeolsik" => session.set_korean(!session.profile().coding),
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
            let config = settings()?;
            let profile = config.profile("gauss-keyboard", "text", manual);
            let mut engine = LanguageEngine::default();
            if args.len() == 4 {
                engine
                    .load_pack(Path::new(args[1]))
                    .map_err(|e| format!("Language pack: {}", e.kind()))?;
            }
            for word in config.dictionary.iter().chain(&profile.dictionary) {
                engine.learn(word, false);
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
