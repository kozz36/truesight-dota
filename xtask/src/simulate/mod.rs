//! `cargo xtask simulate`: a dev-only GSI client that plays a scripted match against a running
//! TrueSight by POSTing the same JSON Dota 2 sends, so draft, inventory and clock workloads (and
//! their CPU/memory cost) can be reproduced without the game. Synthetic data only; no network access
//! beyond the target address, no real account data.

mod client;
mod data;
mod payload;
mod script;

#[cfg(test)]
mod tests;

pub use script::{Script, ScriptConfig, Step};

use std::process::ExitCode;
use std::time::{Duration, Instant};

const DEFAULT_ADDR: &str = "127.0.0.1:4001";
/// A listener that never answers is not worth hammering for the whole script.
const MAX_CONSECUTIVE_FAILURES: u64 = 5;

pub const USAGE: &str = "\
usage: cargo xtask simulate [options]

Plays a synthetic match against a running TrueSight over its GSI listener
(main menu, draft with picks and bans, strategy time, game in progress, post-game).

options:
  --addr <host:port>   GSI listener (default: 127.0.0.1:4001, same as TRUESIGHT_GSI_ADDR)
  --duration <time>    in-game length of the GAME_IN_PROGRESS phase: 90s, 30m, 1h30m (default: 10m)
  --tick-ms <ms>       real milliseconds between POSTs (default: 100)
  --speed <factor>     in-game seconds advanced per real second (default: 1)
  --seed <n>           picks the local hero, team, draft and item builds (default: 1)
  --no-post-game       stop at the end of the game instead of sending POST_GAME
  --dry-run            print the payload sequence without sending anything";

#[derive(Debug)]
pub struct Options {
    pub addr: String,
    pub dry_run: bool,
    pub config: ScriptConfig,
}

/// Outcome of [`play`].
#[derive(Debug, Default, Clone, Copy)]
pub struct Summary {
    pub sent: u64,
    pub failed: u64,
    /// The run stopped early after [`MAX_CONSECUTIVE_FAILURES`] failures in a row.
    pub aborted: bool,
}

/// Parses `90`, `90s`, `30m`, `2h`, `1h30m` (seconds when no unit) into seconds; zero is rejected.
pub fn parse_duration_secs(raw: &str) -> Result<u64, String> {
    let bad = || format!("invalid duration `{raw}` (examples: 90s, 30m, 1h30m)");
    if let Ok(secs) = raw.parse::<u64>() {
        return if secs > 0 { Ok(secs) } else { Err(bad()) };
    }
    let (mut total, mut digits, mut last_unit) = (0_u64, String::new(), 0_u64);
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        let unit = match ch {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return Err(bad()),
        };
        if digits.is_empty() || (last_unit != 0 && unit >= last_unit) {
            return Err(bad());
        }
        let value: u64 = digits.parse().map_err(|_| bad())?;
        total = value
            .checked_mul(unit)
            .and_then(|v| total.checked_add(v))
            .ok_or_else(bad)?;
        digits.clear();
        last_unit = unit;
    }
    if !digits.is_empty() || total == 0 {
        return Err(bad());
    }
    Ok(total)
}

pub fn parse_options(args: &[String]) -> Result<Options, String> {
    let mut opts = Options {
        addr: DEFAULT_ADDR.into(),
        dry_run: false,
        config: ScriptConfig {
            duration_secs: 600,
            ..ScriptConfig::default()
        },
    };
    let mut iter = args.iter();
    while let Some(flag) = iter.next() {
        let mut value = |name: &str| -> Result<String, String> {
            iter.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match flag.as_str() {
            "--addr" => opts.addr = value("--addr")?,
            "--duration" => opts.config.duration_secs = parse_duration_secs(&value("--duration")?)?,
            "--tick-ms" => {
                opts.config.tick_ms = value("--tick-ms")?
                    .parse()
                    .map_err(|e| format!("--tick-ms: {e}"))?;
            }
            "--speed" => {
                opts.config.speed = value("--speed")?
                    .parse()
                    .map_err(|e| format!("--speed: {e}"))?;
            }
            "--seed" => {
                opts.config.seed = value("--seed")?
                    .parse()
                    .map_err(|e| format!("--seed: {e}"))?;
            }
            "--dry-run" => opts.dry_run = true,
            "--no-post-game" => opts.config.post_game = false,
            other => return Err(format!("unknown option `{other}`")),
        }
    }
    // Reject impossible tick/speed/duration combinations before anything is sent.
    opts.config.validate()?;
    Ok(opts)
}

/// One human-readable line per payload for `--dry-run`: `#index phase clock body`.
pub fn dry_run_lines(script: &Script) -> Vec<String> {
    (0..script.len())
        .map(|i| {
            let step = script.step(i);
            let clock = step.clock_ms.map_or("-".to_owned(), |ms| format!("{ms}ms"));
            format!("#{} {:?} {clock} {}", step.index, step.phase, step.body)
        })
        .collect()
}

/// POSTs every step in order. With `pace` it waits until `index * tick_ms` after the start before
/// each POST (drift-free); without it the script is sent as fast as the listener answers.
/// `on_post` sees every step and whether the listener accepted it.
pub fn play(
    script: &Script,
    addr: &str,
    pace: bool,
    on_post: &mut dyn FnMut(&Step, &Result<(), String>),
) -> Summary {
    let tick = Duration::from_millis(script.config().tick_ms);
    let start = Instant::now();
    let (mut summary, mut consecutive) = (Summary::default(), 0_u64);
    for index in 0..script.len() {
        if pace {
            let due = start + tick.saturating_mul(u32::try_from(index).unwrap_or(u32::MAX));
            if let Some(wait) = due.checked_duration_since(Instant::now()) {
                std::thread::sleep(wait);
            }
        }
        let step = script.step(index);
        let result = client::post(addr, &step.body);
        on_post(&step, &result);
        if result.is_ok() {
            summary.sent += 1;
            consecutive = 0;
        } else {
            summary.failed += 1;
            consecutive += 1;
            if consecutive >= MAX_CONSECUTIVE_FAILURES {
                summary.aborted = true;
                break;
            }
        }
    }
    summary
}

fn run(opts: &Options) -> Result<(), String> {
    let data = data::load(&crate::inputs::workspace_root())?;
    let script = Script::new(opts.config.clone(), &data)?;
    let local = script.local();
    eprintln!(
        "simulate: {} payloads, local hero {} ({:?}, ally slot {}), steam32 {}",
        script.len(),
        local.hero_slug,
        local.faction,
        local.ally_slot,
        local.steam32
    );
    if opts.dry_run {
        for line in dry_run_lines(&script) {
            println!("{line}");
        }
        println!("dry run: {} payloads generated, none sent", script.len());
        return Ok(());
    }
    eprintln!("simulate: posting to {}", opts.addr);
    let mut phase = None;
    let started = Instant::now();
    let summary = play(&script, &opts.addr, true, &mut |step, result| {
        if phase != Some(step.phase) {
            phase = Some(step.phase);
            let clock = step.clock_ms.map_or(String::new(), |ms| {
                format!(" clock {}s", ms.div_euclid(1000))
            });
            println!(
                "[{:>7.1}s] {:?}{clock}",
                started.elapsed().as_secs_f64(),
                step.phase
            );
        }
        if let Err(error) = result {
            eprintln!("post #{} failed: {error}", step.index);
        }
    });
    println!(
        "posts sent: {}, failed: {}, elapsed: {:.1}s{}",
        summary.sent,
        summary.failed,
        started.elapsed().as_secs_f64(),
        if summary.aborted {
            " (aborted: is TrueSight running and listening on that address?)"
        } else {
            ""
        }
    );
    if summary.failed == 0 {
        Ok(())
    } else {
        Err(format!("{} of the posts failed", summary.failed))
    }
}

/// Entry point for `cargo xtask simulate ...` (`args` excludes the `simulate` word).
pub fn main(args: &[String]) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let opts = match parse_options(args) {
        Ok(opts) => opts,
        Err(message) => {
            eprintln!("error: {message}\n\n{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match run(&opts) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::FAILURE
        }
    }
}
