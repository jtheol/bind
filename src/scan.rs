use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Scope {
    Local,
    Exposed,
}

#[derive(Clone, Debug)]
pub struct Socket {
    pub port: u16,
    pub proto: Protocol,
    pub scope: Scope,
    pub pid: u32,
    pub name: String,
    pub cwd: Option<PathBuf>,
    pub repo: Option<String>,
    pub ancestors: Vec<String>,
}

fn run(cmd: &str, args: &[&str]) -> String {
    Command::new(cmd)
        .args(args)
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

struct Raw {
    pid: u32,
    name: String,
    proto: Protocol,
    port: u16,
    scope: Scope,
}

fn parse_lsof(out: &str, proto: Protocol, into: &mut Vec<Raw>) {
    let (mut pid, mut name) = (0u32, String::new());
    for line in out.lines() {
        let (tag, val) = line.split_at(1);
        match tag {
            "p" => pid = val.parse().unwrap_or(0),
            "c" => name = val.to_string(),
            "n" if !val.contains("->") => {
                let Some((host, port)) = val.rsplit_once(':') else {
                    continue;
                };
                let Ok(port) = port.parse() else { continue };
                let host = host.trim_matches(|c| c == '[' || c == ']');
                let scope = if host == "127.0.0.1" || host == "::1" || host == "localhost" {
                    Scope::Local
                } else {
                    Scope::Exposed
                };
                into.push(Raw {
                    pid,
                    name: name.clone(),
                    proto,
                    port,
                    scope,
                });
            }
            _ => {}
        }
    }
}

fn cwds(pids: &[u32]) -> HashMap<u32, PathBuf> {
    let list = pids
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let out = run("lsof", &["-a", "-d", "cwd", "-Fpn", "-p", &list]);
    let mut map = HashMap::new();
    let mut pid = 0;
    for line in out.lines() {
        match line.split_at(1) {
            ("p", v) => pid = v.parse().unwrap_or(0),
            ("n", v) => {
                map.insert(pid, PathBuf::from(v));
            }
            _ => {}
        }
    }
    map
}

fn process_table() -> HashMap<u32, (u32, String)> {
    run("ps", &["-A", "-o", "pid=,ppid=,comm="])
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let pid = it.next()?.parse().ok()?;
            let ppid = it.next()?.parse().ok()?;
            let comm = it.collect::<Vec<_>>().join(" ");
            let base = if comm.starts_with('/') {
                comm.rsplit('/').next().unwrap_or(&comm).to_string()
            } else {
                comm.split(" (").next().unwrap_or(&comm).to_string()
            };
            Some((pid, (ppid, base)))
        })
        .collect()
}

pub fn git_repo(cwd: &Path) -> Option<String> {
    cwd.ancestors()
        .find(|d| d.join(".git").exists())
        .and_then(|d| d.file_name())
        .map(|n| n.to_string_lossy().into_owned())
}

pub fn scan(include_udp: bool) -> Vec<Socket> {
    let mut raw = Vec::new();
    parse_lsof(
        &run("lsof", &["-nP", "-iTCP", "-sTCP:LISTEN", "-FpcnT"]),
        Protocol::Tcp,
        &mut raw,
    );
    if include_udp {
        parse_lsof(
            &run("lsof", &["-nP", "-iUDP", "-FpcnT"]),
            Protocol::Udp,
            &mut raw,
        );
    }

    let pids: Vec<u32> = raw
        .iter()
        .map(|r| r.pid)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    if pids.is_empty() {
        return Vec::new();
    }
    let cwd_map = cwds(&pids);
    let procs = process_table();

    let mut merged: BTreeMap<(u16, Protocol, u32), Raw> = BTreeMap::new();
    for r in raw {
        merged
            .entry((r.port, r.proto, r.pid))
            .and_modify(|e| {
                if r.scope == Scope::Exposed {
                    e.scope = Scope::Exposed;
                }
            })
            .or_insert(r);
    }

    merged
        .into_values()
        .map(|r| {
            let cwd = cwd_map.get(&r.pid).cloned();
            let repo = cwd.as_deref().and_then(git_repo);
            let mut ancestors = Vec::new();
            let mut cur = procs.get(&r.pid).map(|p| p.0);
            while let Some(ppid) = cur {
                if ppid <= 1 || ancestors.len() >= 4 {
                    break;
                }
                let Some((next, name)) = procs.get(&ppid) else {
                    break;
                };
                ancestors.push(name.clone());
                cur = Some(*next);
            }
            Socket {
                port: r.port,
                proto: r.proto,
                scope: r.scope,
                pid: r.pid,
                name: r.name,
                cwd,
                repo,
                ancestors,
            }
        })
        .collect()
}

pub fn matches(s: &Socket, filter: &str) -> bool {
    if let Ok(port) = filter.parse::<u16>() {
        return s.port == port;
    }
    let f = filter.to_lowercase();
    s.name.to_lowercase().contains(&f)
        || s.repo
            .as_deref()
            .is_some_and(|r| r.to_lowercase().contains(&f))
}
