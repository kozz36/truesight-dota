//! `cargo xtask snapshots ...` regenerates the embedded OpenDota snapshots of `truesight-adapters`;
//! `cargo xtask simulate ...` drives a running TrueSight through a scripted match over GSI.
//!
//! Developer tooling only: it is a workspace member but neither the Hexagon core nor the release
//! binary depends on it, so `truesight-core` stays free of I/O and external crates.

mod catalog;
mod fetch;
mod generate;
mod heroes;
mod inputs;
mod pairs;
mod simulate;

#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
usage: cargo xtask snapshots <command> [options]
       cargo xtask simulate [options]        (synthetic GSI match; `cargo xtask simulate --help`)

commands:
  fetch      download public OpenDota data (sequential, ~1 s apart) into data/ and xtask/data/
  generate   regenerate the embedded .rs tables from the committed inputs
  check      fail when the committed .rs tables differ from what `generate` would write
  all        fetch, then generate
  recover    restore the previous inputs after an interrupted or failed `fetch` publication
             (while data/.snapshot-publish-incomplete exists, generate and check refuse to run;
             never run it while a fetch is still publishing)

options:
  --root <dir>      repository root (default: the workspace root)
  --date <Y-M-D>    fetch date recorded in the generated headers (default: today, UTC)
  --delay-ms <ms>   pause between OpenDota requests (default: 1000)
  --raw-dir <dir>   keep a copy of every raw API response in <dir>; responses already there are reused";

struct Options {
    command: String,
    root: PathBuf,
    date: Option<String>,
    delay_ms: u64,
    raw_dir: Option<PathBuf>,
}

fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut iter = args.iter();
    if iter.next().map(String::as_str) != Some("snapshots") {
        return Err("expected the `snapshots` task".into());
    }
    let command = iter.next().ok_or("missing command")?.clone();
    let mut opts = Options {
        command,
        root: inputs::workspace_root(),
        date: None,
        delay_ms: 1000,
        raw_dir: None,
    };
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| -> Result<String, String> {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match flag.as_str() {
            "--root" => opts.root = PathBuf::from(value("--root")?),
            "--date" => opts.date = Some(value("--date")?),
            "--raw-dir" => opts.raw_dir = Some(PathBuf::from(value("--raw-dir")?)),
            "--delay-ms" => {
                opts.delay_ms = value("--delay-ms")?
                    .parse()
                    .map_err(|e| format!("--delay-ms: {e}"))?;
            }
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    Ok(opts)
}

fn run(opts: &Options) -> Result<(), String> {
    match opts.command.as_str() {
        "fetch" => fetch::run(
            opts.root.as_path(),
            opts.date.as_deref(),
            opts.delay_ms,
            opts.raw_dir.as_deref(),
        ),
        "recover" => fetch::recover(&opts.root),
        "generate" => generate::write_all(&opts.root),
        "check" => generate::check_all(&opts.root),
        "all" => {
            fetch::run(
                opts.root.as_path(),
                opts.date.as_deref(),
                opts.delay_ms,
                opts.raw_dir.as_deref(),
            )?;
            generate::write_all(&opts.root)
        }
        other => Err(format!("unknown command `{other}`")),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("simulate") {
        return simulate::main(&args[1..]);
    }
    let result = parse_args(&args).and_then(|opts| run(&opts));
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            ExitCode::FAILURE
        }
    }
}
