use gauss_keyboard::{hangul::Composer, platform};
use std::{
    env,
    io::{self, Write},
    process::ExitCode,
};

const USAGE: &str =
    "Usage: gauss-keyboard --version | --diagnose | --compose <printable ASCII Dubeolsik keys>";

fn main() -> ExitCode {
    let mut args = env::args_os().skip(1);
    let command = args.next();
    let sequence = args.next();
    let output = match (
        command.as_deref().and_then(|s| s.to_str()),
        sequence.as_deref(),
        args.next(),
    ) {
        (Some("--version"), None, None) => {
            concat!("gauss-keyboard ", env!("CARGO_PKG_VERSION")).to_owned()
        }
        (Some("--diagnose"), None, None) => match platform::diagnose() {
            Ok(report) => report,
            Err(error) => {
                eprintln!("Wayland: {error}");
                return ExitCode::FAILURE;
            }
        },
        (Some("--compose"), Some(keys), None) => {
            let Some(keys) = keys
                .to_str()
                .filter(|s| !s.is_empty() && s.bytes().all(|b| (32..=126).contains(&b)))
            else {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            };
            let mut composer = Composer::default();
            for key in keys.chars() {
                composer.push(key);
            }
            composer.text()
        }
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = writeln!(io::stdout().lock(), "{output}") {
        eprintln!("Cannot write output: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
