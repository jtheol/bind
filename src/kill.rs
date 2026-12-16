use crate::scan::{self, Socket};
use crate::ui;
use dialoguer::{Confirm, FuzzySelect, theme::ColorfulTheme};
use owo_colors::{OwoColorize, Stream::Stdout};
use std::collections::BTreeMap;
use std::thread::sleep;
use std::time::{Duration, Instant};

fn alive(pid: u32) -> bool {
    unsafe { libc::kill(pid as i32, 0) == 0 || *libc::__error() == libc::EPERM }
}

fn signal(pid: u32, sig: i32) -> Result<(), String> {
    if unsafe { libc::kill(pid as i32, sig) } == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error().to_string())
    }
}

fn wait_dead(pid: u32, timeout: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < timeout {
        if !alive(pid) {
            return true;
        }
        sleep(Duration::from_millis(50));
    }
    !alive(pid)
}

fn describe(s: &Socket) -> String {
    format!(":{} → {} [pid {}]", s.port, ui::label(s), s.pid)
}

pub fn run(target: Option<&str>, yes: bool, force: bool) -> Result<(), String> {
    let mut socks = scan::scan(true);
    let picked: Vec<Socket> = match target {
        Some(t) => {
            socks.retain(|s| scan::matches(s, t));
            if socks.is_empty() {
                return Err(format!("nothing found matching '{t}'"));
            }
            socks
        }
        None => {
            socks.sort_by_key(|s| (s.port, s.pid));
            if socks.is_empty() {
                return Err("nothing is listening".into());
            }
            let items: Vec<String> = socks.iter().map(describe).collect();
            let idx = FuzzySelect::with_theme(&ColorfulTheme::default())
                .with_prompt("Kill which?")
                .items(&items)
                .default(0)
                .interact_opt()
                .map_err(|e| e.to_string())?;
            match idx {
                Some(i) => vec![socks.swap_remove(i)],
                None => return Ok(()),
            }
        }
    };

    let mut by_pid: BTreeMap<u32, Vec<&Socket>> = BTreeMap::new();
    for s in &picked {
        by_pid.entry(s.pid).or_default().push(s);
    }

    for (pid, ss) in &by_pid {
        let ports: Vec<String> = ss.iter().map(|s| format!(":{}", s.port)).collect();
        println!(
            "{} {} {} {}",
            "•".if_supports_color(Stdout, |t| t.red()),
            ports
                .join(" ")
                .if_supports_color(Stdout, |t| t.cyan().bold().to_string()),
            ui::label(ss[0]).if_supports_color(Stdout, |t| t.bold()),
            format!("(pid {pid})").if_supports_color(Stdout, |t| t.dimmed()),
        );
    }

    let ambiguous = by_pid.len() > 1;
    if !yes && ambiguous {
        let ok = Confirm::with_theme(&ColorfulTheme::default())
            .with_prompt(format!("Kill {} processes?", by_pid.len()))
            .default(false)
            .interact()
            .map_err(|e| e.to_string())?;
        if !ok {
            return Ok(());
        }
    }

    let mut failed = false;
    for (pid, ss) in &by_pid {
        let sig = if force { libc::SIGKILL } else { libc::SIGTERM };
        if let Err(e) = signal(*pid, sig) {
            ui::error(&format!("pid {pid}: {e}"));
            failed = true;
            continue;
        }
        let ok = wait_dead(*pid, Duration::from_secs(3));
        if ok {
            println!(
                "{} killed {}",
                "✓".if_supports_color(Stdout, |t| t.green().bold().to_string()),
                ui::label(ss[0])
            );
        } else {
            println!(
                "{} {} (pid {pid}) ignored SIGTERM — retry with {}",
                "!".if_supports_color(Stdout, |t| t.yellow().bold().to_string()),
                ui::label(ss[0]),
                "bind kill -f".if_supports_color(Stdout, |t| t.bold()),
            );
            failed = true;
        }
    }
    if failed {
        Err("some processes were not killed".into())
    } else {
        Ok(())
    }
}
