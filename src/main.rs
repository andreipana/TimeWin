mod measure;

use std::process::ExitCode;
use std::time::Duration;

use measure::Outcome;

/// "1.0.0" is shown as "1.0"; any non-zero patch is shown in full.
fn banner() -> String {
    let v = env!("CARGO_PKG_VERSION");
    let v = v.strip_suffix(".0").unwrap_or(v);
    format!("TimeWin {v} by Andrei Pana. Built on {}", env!("TIMEWIN_BUILD_DATE"))
}

const USAGE: &str = "\
timewin - measure time from process start until its first window is visible

USAGE:
    timewin [OPTIONS] <program> [args...]

OPTIONS:
    -n, --runs <N>        Number of runs (default 1)
    -t, --timeout <MS>    Per-run timeout in milliseconds (default 30000)
        --keep            Leave the program running after a single run
    -h, --help            Show this help

Use `--` before <program> if it starts with a dash.
";

struct Args {
    runs: u32,
    timeout: Duration,
    keep: bool,
    command: Vec<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args {
        runs: 1,
        timeout: Duration::from_millis(30_000),
        keep: false,
        command: Vec::new(),
    };
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{USAGE}");
                std::process::exit(0);
            }
            "-n" | "--runs" => {
                let v = it.next().ok_or("--runs needs a value")?;
                args.runs = v.parse().map_err(|_| format!("invalid --runs value: {v}"))?;
                if args.runs == 0 {
                    return Err("--runs must be at least 1".into());
                }
            }
            "-t" | "--timeout" => {
                let v = it.next().ok_or("--timeout needs a value")?;
                let ms: u64 = v.parse().map_err(|_| format!("invalid --timeout value: {v}"))?;
                args.timeout = Duration::from_millis(ms);
            }
            "--keep" => args.keep = true,
            "--" => {
                args.command.extend(it.by_ref());
            }
            s if s.starts_with('-') => return Err(format!("unknown option: {s}")),
            _ => {
                args.command.push(a);
                args.command.extend(it.by_ref());
            }
        }
    }
    if args.command.is_empty() {
        return Err("no program specified".into());
    }
    if args.keep && args.runs > 1 {
        return Err("--keep can only be used with a single run".into());
    }
    Ok(args)
}

fn main() -> ExitCode {
    println!("{}", banner());
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("error: {e}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };

    let mut times = Vec::new();
    let mut failed = false;
    for run in 1..=args.runs {
        match measure::run(&args.command, args.timeout, !args.keep) {
            Ok(Outcome::Visible(d)) => {
                println!("run {run}: {:.2} ms", d.as_secs_f64() * 1000.0);
                times.push(d);
            }
            Ok(Outcome::Exited(code)) => {
                eprintln!("run {run}: process exited (code {code}) before showing a window");
                failed = true;
            }
            Ok(Outcome::Timeout) => {
                eprintln!("run {run}: timed out waiting for a window");
                failed = true;
            }
            Err(e) => {
                eprintln!("run {run}: error: {e}");
                return ExitCode::from(1);
            }
        }
    }

    if times.len() > 1 {
        times.sort();
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        println!(
            "min {:.2} ms, median {:.2} ms, max {:.2} ms ({} runs)",
            ms(times[0]),
            ms(times[times.len() / 2]),
            ms(*times.last().unwrap()),
            times.len()
        );
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}
