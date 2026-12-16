use crate::scan::{self, Protocol, Scope, Socket};
use owo_colors::{OwoColorize, Stream::Stdout};
use std::collections::BTreeSet;
use std::io::IsTerminal;

pub fn init_colors() {
    let on = std::env::var_os("NO_COLOR").is_none() && std::io::stdout().is_terminal();
    owo_colors::set_override(on);
}

pub fn error(msg: &str) {
    eprintln!(
        "{} {msg}",
        "error:".if_supports_color(owo_colors::Stream::Stderr, |t| t.red().bold().to_string())
    );
}

pub fn label(s: &Socket) -> String {
    match &s.repo {
        Some(r) => format!("{} ({r})", s.name),
        None => s.name.clone(),
    }
}

fn home_short(p: &std::path::Path) -> String {
    let s = p.to_string_lossy();
    match std::env::var("HOME") {
        Ok(h) if s.starts_with(&h) => format!("~{}", &s[h.len()..]),
        _ => s.into_owned(),
    }
}

pub fn list(filter: Option<&str>, udp: bool) -> Result<(), String> {
    let mut socks = scan::scan(udp);
    if let Some(f) = filter {
        socks.retain(|s| scan::matches(s, f));
    }
    if socks.is_empty() {
        println!(
            "{}",
            "nothing listening".if_supports_color(Stdout, |t| t.dimmed())
        );
        return Ok(());
    }
    socks.sort_by_key(|s| (s.port, s.proto, s.pid));

    let w_proc = socks
        .iter()
        .map(|s| s.name.chars().count())
        .max()
        .unwrap_or(0)
        .max(7);
    let w_repo = socks
        .iter()
        .map(|s| s.repo.as_deref().map_or(1, |r| r.chars().count() + 2))
        .max()
        .unwrap_or(0)
        .max(4);

    let hdr = format!(
        "{:<6} {:<5} {:<9} {:<7} {:<w_proc$} {:<w_repo$} {}",
        "PORT", "PROTO", "BIND", "PID", "PROCESS", "REPO", "PATH / TREE"
    );
    println!(
        "{}",
        hdr.if_supports_color(Stdout, |t| t.bold().underline().to_string())
    );

    for s in &socks {
        let port = format!("{:<6}", s.port);
        let proto = format!("{:<5}", if s.proto == Protocol::Tcp { "tcp" } else { "udp" });
        let scope = match s.scope {
            Scope::Local => format!("{:<9}", "localhost")
                .if_supports_color(Stdout, |t| t.green())
                .to_string(),
            Scope::Exposed => format!("{:<9}", "exposed")
                .if_supports_color(Stdout, |t| t.yellow())
                .to_string(),
        };
        let pid = format!("{:<7}", s.pid);
        let name = format!("{:<w_proc$}", s.name);
        let repo = match &s.repo {
            Some(r) => format!("{:<w_repo$}", format!("({r})"))
                .if_supports_color(Stdout, |t| t.magenta())
                .to_string(),
            None => format!("{:<w_repo$}", "-")
                .if_supports_color(Stdout, |t| t.dimmed())
                .to_string(),
        };
        let mut tail = s
            .cwd
            .as_deref()
            .filter(|p| p.parent().is_some())
            .map(home_short)
            .unwrap_or_default();
        if !s.ancestors.is_empty() {
            let tree = s.ancestors.join(" ← ");
            tail = format!("{tail}  ⟵ {tree}");
        }
        println!(
            "{} {} {} {} {} {} {}",
            port.if_supports_color(Stdout, |t| t.cyan().bold().to_string()),
            proto.if_supports_color(Stdout, |t| t.blue()),
            scope,
            pid.if_supports_color(Stdout, |t| t.dimmed()),
            name.if_supports_color(Stdout, |t| t.bold()),
            repo,
            tail.if_supports_color(Stdout, |t| t.dimmed()),
        );
    }

    let procs: BTreeSet<u32> = socks.iter().map(|s| s.pid).collect();
    println!(
        "\n{}",
        format!(
            "{} socket{} · {} process{}",
            socks.len(),
            if socks.len() == 1 { "" } else { "s" },
            procs.len(),
            if procs.len() == 1 { "" } else { "es" }
        )
        .if_supports_color(Stdout, |t| t.dimmed())
    );
    Ok(())
}
