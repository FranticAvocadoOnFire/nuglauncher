use std::{collections::HashSet, os::unix::process::CommandExt, process::Command};

use gtk::{gio, glib, prelude::*};

pub struct App {
    /// Desktop-file id, e.g. `firefox.desktop`. Used for favorites.
    pub id: String,
    pub name: String,
    pub name_lc: String,
    /// Lower-cased generic name + keywords, searched with lower priority.
    pub extra_lc: String,
    pub icon: Option<gio::Icon>,
    pub info: gio::DesktopAppInfo,
    pub terminal: bool,
}

/// All launchable desktop entries, sorted by name.
pub fn load() -> Vec<App> {
    let mut seen = HashSet::new();
    let mut apps = Vec::new();

    for info in gio::AppInfo::all() {
        if !info.should_show() {
            continue;
        }
        let Ok(d) = info.downcast::<gio::DesktopAppInfo>() else { continue };
        let Some(id) = d.id() else { continue };
        let name = d.name().to_string();
        if !seen.insert(name.to_lowercase()) {
            continue;
        }

        let mut extra = String::new();
        if let Some(g) = d.generic_name() {
            extra.push_str(&g);
            extra.push(' ');
        }
        for k in d.keywords() {
            extra.push_str(&k);
            extra.push(' ');
        }

        apps.push(App {
            id: id.to_string(),
            name_lc: name.to_lowercase(),
            name,
            extra_lc: extra.to_lowercase(),
            icon: d.icon(),
            terminal: d.boolean("Terminal"),
            info: d,
        });
    }

    apps.sort_by(|a, b| a.name_lc.cmp(&b.name_lc));
    apps
}

/// Higher is better; `None` means no match. `q` must already be lower-case.
pub fn score(app: &App, q: &str) -> Option<i32> {
    if q.is_empty() {
        return Some(0);
    }
    let n = app.name_lc.as_str();
    if n.starts_with(q) {
        return Some(1000 - n.len() as i32);
    }
    if let Some(pos) = n.find(q) {
        // Matches at the start of a later word beat mid-word matches.
        let word_start = n[..pos].ends_with(' ') || n[..pos].ends_with('-');
        return Some(if word_start { 900 } else { 800 } - pos as i32);
    }
    if let Some(s) = subsequence(n, q) {
        return Some(400 + s);
    }
    if app.extra_lc.contains(q) {
        return Some(200);
    }
    None
}

/// Fuzzy match: every char of `needle` appears in order in `hay`.
/// The score drops for each skipped character between matches.
fn subsequence(hay: &str, needle: &str) -> Option<i32> {
    let mut score = 100;
    let mut last: Option<usize> = None;
    let mut it = hay.chars().enumerate();
    for nc in needle.chars() {
        let (i, _) = it.by_ref().find(|&(_, hc)| hc == nc)?;
        if let Some(l) = last {
            score -= (i - l - 1) as i32;
        }
        last = Some(i);
    }
    Some(score.max(0))
}

/// Launch an app detached from the launcher process.
pub fn launch(app: &App, terminal: &str) -> Result<(), String> {
    if app.terminal {
        let exec = app.info.string("Exec").ok_or("no Exec line")?;
        let argv = glib::shell_parse_argv(exec.as_str()).map_err(|e| e.to_string())?;
        let argv: Vec<_> = argv
            .into_iter()
            .filter(|a| {
                // Drop desktop-entry field codes like %U, %f, %i
                let s = a.to_string_lossy();
                !(s.len() == 2 && s.starts_with('%'))
            })
            .collect();
        return Command::new(terminal)
            .arg("-e")
            .args(argv)
            .process_group(0)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("{terminal}: {e}"));
    }
    app.info
        .launch(&[], None::<&gio::AppLaunchContext>)
        .map_err(|e| e.to_string())
}

/// Run an arbitrary shell command (power buttons) detached from us.
pub fn run_shell(cmd: &str) -> Result<(), String> {
    Command::new("sh")
        .arg("-c")
        .arg(cmd)
        .process_group(0)
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
