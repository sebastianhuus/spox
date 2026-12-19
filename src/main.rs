use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use serde_json::{json, Value};

const SKILL_MD: &str = include_str!("../skills/spox/SKILL.md");
const SDD_MD: &str = include_str!("../skills/spox/sdd.md");
const SPEC_TEMPLATE_MD: &str = include_str!("../skills/spox/spec-template.md");
const CHECK_CHAIN_SH: &str = include_str!("../skills/spox/check-chain.sh");
const NEW_SPEC_SKILL_MD: &str = include_str!("../skills/new-spec/SKILL.md");
// Installed skills are managed (and self-updated) by spox, so each skill
// folder ignores its own contents rather than touching the project's
// .gitignore or the shared .claude/skills/ folder.
const SKILL_GITIGNORE: &str = "*\n";
const FORMAT_MD: &str = include_str!("../format.md");

const VALID_STATUSES: [&str; 5] = ["draft", "ongoing", "pending-verification", "completed", "discarded"];

struct Spec {
    name: String,
    status: String,
    date: String,
    tagline: Option<String>,
    open_criteria: Vec<String>,
}

// How far below the git root to look for a nested `.spox` (the project dir
// containing it may be at most this many levels down).
const MAX_SEARCH_DEPTH: usize = 5;
const SKIP_DIRS: [&str; 2] = ["node_modules", "target"];

enum Discovery {
    Above(PathBuf),
    Below(PathBuf),
    Ambiguous(Vec<PathBuf>),
    NotFound,
}

fn git_root_of(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        if dir.join(".git").exists() {
            return Some(dir);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn find_spox_above(start: &Path) -> Option<PathBuf> {
    let mut dir = start.to_path_buf();
    loop {
        let candidate = dir.join(".spox");
        if candidate.is_dir() {
            return Some(candidate);
        }
        if !dir.pop() {
            return None;
        }
    }
}

fn collect_spox_below(dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        // file_type() does not follow symlinks, so linked dirs are skipped.
        let Ok(file_type) = entry.file_type() else { continue };
        if !file_type.is_dir() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref()) {
            continue;
        }
        let path = entry.path();
        let spox = path.join(".spox");
        if spox.is_dir() {
            found.push(spox);
        } else if depth < MAX_SEARCH_DEPTH {
            collect_spox_below(&path, depth + 1, found);
        }
    }
}

fn find_spox_below(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    collect_spox_below(root, 1, &mut found);
    found.sort();
    found
}

// Nearest `.spox` at or above `start` wins, exactly as git finds `.git`. Only
// if there is none, look for nested ones below the git root. Outside a git
// repo there is no downward search: crawling an arbitrary directory (e.g. the
// home folder) is slow and can trip OS privacy prompts; use -C there.
fn discover(start: &Path) -> Discovery {
    if let Some(dir) = find_spox_above(start) {
        return Discovery::Above(dir);
    }
    let Some(root) = git_root_of(start) else { return Discovery::NotFound };
    let mut found = find_spox_below(&root);
    match found.len() {
        0 => Discovery::NotFound,
        1 => Discovery::Below(found.remove(0)),
        _ => Discovery::Ambiguous(found),
    }
}

fn find_project_root() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    git_root_of(&cwd).unwrap_or(cwd)
}

enum SkillStatus {
    Current,
    Outdated,
    NotInstalled,
}

fn skill_status() -> SkillStatus {
    let root = find_project_root();
    let skill_dir = root.join(".claude").join("skills").join("spox");
    let new_path = skill_dir.join("SKILL.md");
    let old_path = skill_dir.join("SPOX.md");
    match fs::read_to_string(&new_path) {
        Ok(installed) if installed == SKILL_MD => {
            let supporting = [
                ("sdd.md", SDD_MD),
                ("spec-template.md", SPEC_TEMPLATE_MD),
                ("check-chain.sh", CHECK_CHAIN_SH),
            ];
            let all_current = supporting.iter().all(|(name, expected)| {
                fs::read_to_string(skill_dir.join(name))
                    .map(|s| s == *expected)
                    .unwrap_or(false)
            });
            let new_spec_current = fs::read_to_string(
                root.join(".claude").join("skills").join("new-spec").join("SKILL.md"),
            )
            .map(|s| s == NEW_SPEC_SKILL_MD)
            .unwrap_or(false);
            if all_current && new_spec_current { SkillStatus::Current } else { SkillStatus::Outdated }
        }
        Ok(_) => SkillStatus::Outdated,
        Err(_) if old_path.exists() => SkillStatus::Outdated,
        Err(_) => SkillStatus::NotInstalled,
    }
}

fn maybe_update_skill(verbose: bool) {
    match skill_status() {
        SkillStatus::Current => {
            if verbose {
                eprintln!("spox: skills already up to date");
            }
        }
        SkillStatus::NotInstalled => {}
        SkillStatus::Outdated => {
            cmd_skill_install();
        }
    }
}

fn parse_spec(path: &std::path::Path) -> Option<Spec> {
    let name = path.file_stem()?.to_string_lossy().into_owned();
    let content = fs::read_to_string(path).ok()?;

    let mut status = "(no status)".to_string();
    let mut date = String::new();
    let mut tagline = None;
    let mut status_seen = false;
    for line in content.lines() {
        if line.is_empty() || line.starts_with('#') {
            break;
        }
        if let Some(v) = line.strip_prefix("status: ") {
            status = v.trim().to_string();
            status_seen = true;
        } else if let Some(v) = line.strip_prefix("date: ") {
            date = v.trim().to_string();
        } else if let Some(v) = line.strip_prefix("tagline: ") {
            tagline = Some(v.trim().to_string());
        } else if !status_seen {
            break;
        }
    }

    let open_criteria = content
        .lines()
        .filter_map(|line| line.strip_prefix("- [ ] ").map(str::to_string))
        .collect();
    Some(Spec { name, status, date, tagline, open_criteria })
}

fn sync_format_md(spox_dir: &std::path::Path) {
    let path = spox_dir.join(".format.md");
    let root = spox_dir.parent().unwrap_or(spox_dir);
    let rel = path.strip_prefix(root).unwrap_or(&path);
    let status = match fs::read_to_string(&path) {
        Ok(s) if s == FORMAT_MD => None,
        Ok(_) => Some("updated"),
        Err(_) => Some("created"),
    };
    if let Some(status) = status {
        fs::write(&path, FORMAT_MD).unwrap_or_else(|e| {
            eprintln!("error: could not write {}: {}", path.display(), e);
            std::process::exit(1);
        });
        eprintln!("spox: {} {}", status, rel.display());
    }
}

fn display_path(path: &Path, cwd: &Path) -> String {
    path.strip_prefix(cwd).unwrap_or(path).display().to_string()
}

fn require_spox_dir() -> PathBuf {
    let cwd = env::current_dir().unwrap_or_else(|e| {
        eprintln!("error: {}", e);
        std::process::exit(1);
    });
    let dir = match discover(&cwd) {
        Discovery::Above(dir) => dir,
        Discovery::Below(dir) => {
            eprintln!(
                "spox: no .spox above the current directory; using {}",
                display_path(&dir, &cwd)
            );
            dir
        }
        Discovery::Ambiguous(dirs) => {
            eprintln!("error: multiple spox projects found:");
            for dir in &dirs {
                let project = dir.parent().unwrap_or(dir);
                eprintln!("  {}", display_path(project, &cwd));
            }
            eprintln!("pick one with `spox -C <dir> <command>` or set SPOX_PROJECT=<dir>");
            std::process::exit(1);
        }
        Discovery::NotFound => {
            eprintln!("error: no .spox directory found in this or any parent directory");
            std::process::exit(1);
        }
    };
    sync_format_md(&dir);
    dir
}

// Behave as if spox had been started in `dir`, like `git -C`. `dir` may be a
// project dir, any dir inside it, or the `.spox` dir itself.
fn change_project_dir(dir: &str, origin: &str) {
    fn fail(origin: &str, msg: String) -> ! {
        eprintln!("error: {}: {}", origin, msg);
        std::process::exit(1);
    }
    let mut path = fs::canonicalize(dir)
        .unwrap_or_else(|e| fail(origin, format!("cannot use '{}': {}", dir, e)));
    if !path.is_dir() {
        fail(origin, format!("'{}' is not a directory", dir));
    }
    if path.file_name().map(|n| n == ".spox").unwrap_or(false) {
        path.pop();
    }
    env::set_current_dir(&path)
        .unwrap_or_else(|e| fail(origin, format!("cannot change to '{}': {}", dir, e)));
}

// Handle the global `-C <dir>` option (first argument) and the SPOX_PROJECT
// env var, which `-C` overrides. Returns the remaining arguments.
fn apply_project_option(args: Vec<String>) -> Vec<String> {
    if args.first().map(String::as_str) == Some("-C") {
        let Some(dir) = args.get(1) else {
            eprintln!("error: -C requires a directory");
            std::process::exit(1);
        };
        change_project_dir(dir, "-C");
        return args[2..].to_vec();
    }
    if let Some(dir) = env::var("SPOX_PROJECT").ok().filter(|d| !d.is_empty()) {
        change_project_dir(&dir, "SPOX_PROJECT");
    }
    args
}

fn cmd_path() {
    println!("{}", require_spox_dir().display());
}

fn cmd_format() {
    let spox_dir = require_spox_dir();
    print!("{}", read_spec_content(&spox_dir.join(".format.md")));
}

fn find_spec_path(spox_dir: &std::path::Path, spec_name: &str) -> PathBuf {
    let path = spox_dir.join(format!("{}.md", spec_name));
    if !path.exists() {
        eprintln!("error: spec '{}' not found in {}", spec_name, spox_dir.display());
        std::process::exit(1);
    }
    path
}

fn read_spec_content(path: &std::path::Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| {
        eprintln!("error: {}", e);
        std::process::exit(1);
    })
}

fn write_spec_content(path: &std::path::Path, content: &str) {
    fs::write(path, content).unwrap_or_else(|e| {
        eprintln!("error: {}", e);
        std::process::exit(1);
    });
}

fn criterion_label(text: &str) -> String {
    // FNV-1a 32-bit, XOR-folded to 16 bits → 4 lowercase hex chars.
    // Stable as long as criterion text doesn't change; survives reordering and partial checks.
    let mut h: u32 = 2166136261;
    for b in text.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    let folded = ((h >> 16) ^ (h & 0xFFFF)) as u16;
    format!("{:04x}", folded)
}

fn is_hex_label(s: &str) -> bool {
    s.len() == 4 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn spec_mtime(path: &std::path::Path) -> Option<u128> {
    fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()
        .map(|d| d.as_nanos())
}

fn cache_path(spox_dir: &std::path::Path, spec_name: &str) -> std::path::PathBuf {
    spox_dir.join(".cache").join(spec_name)
}

fn store_mtime_cache(spox_dir: &std::path::Path, spec_name: &str, spec_path: &std::path::Path) {
    let cache_dir = spox_dir.join(".cache");
    let _ = fs::create_dir_all(&cache_dir);
    if let Some(t) = spec_mtime(spec_path) {
        let _ = fs::write(cache_path(spox_dir, spec_name), t.to_string());
    }
}

enum CacheCheck { Valid, Missing, Stale }

fn check_mtime_cache(spox_dir: &std::path::Path, spec_name: &str, spec_path: &std::path::Path) -> CacheCheck {
    let stored = fs::read_to_string(cache_path(spox_dir, spec_name))
        .ok()
        .and_then(|s| s.trim().parse::<u128>().ok());
    match stored {
        None => CacheCheck::Missing,
        Some(stored_t) => match spec_mtime(spec_path) {
            Some(current_t) if current_t == stored_t => CacheCheck::Valid,
            _ => CacheCheck::Stale,
        },
    }
}

fn invalidate_cache(spox_dir: &std::path::Path, spec_name: &str) {
    let _ = fs::remove_file(cache_path(spox_dir, spec_name));
}

// Exit unless the spec is unchanged since it was last read. `view_flag` and
// `action` only shape the error message.
fn require_fresh_read(spox_dir: &Path, spec_name: &str, spec_path: &Path, view_flag: &str, action: &str) {
    match check_mtime_cache(spox_dir, spec_name, spec_path) {
        CacheCheck::Missing => {
            eprintln!("error: run `spox view {} {}` before {} — spec has not been read yet", view_flag, spec_name, action);
            std::process::exit(1);
        }
        CacheCheck::Stale => {
            eprintln!("error: '{}' has changed since you last read it — run `spox view {} {}` to refresh", spec_name, view_flag, spec_name);
            std::process::exit(1);
        }
        CacheCheck::Valid => {}
    }
}

fn terminal_width() -> usize {
    use terminal_size::{Width, terminal_size};
    terminal_size().map(|(Width(w), _)| w as usize).unwrap_or(80)
}

fn glow_available() -> bool {
    env::var_os("PATH")
        .map(|p| env::split_paths(&p).any(|dir| dir.join("glow").is_file()))
        .unwrap_or(false)
}

fn use_glow() -> bool {
    use std::io::IsTerminal;
    env::var_os("SPOX_NO_GLOW").is_none()
        && std::io::stdout().is_terminal()
        && glow_available()
}

fn print_via_glow(content: &str) -> bool {
    use std::io::Write;
    let width = terminal_width();
    let mut child = match std::process::Command::new("glow")
        .args(["--width", &width.to_string(), "-"])
        .stdin(std::process::Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(_) => return false,
    };
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(content.as_bytes());
    }
    child.wait().map(|s| s.success()).unwrap_or(false)
}

fn print_criteria(open_criteria: &[String]) {
    let n = open_criteria.len();
    let labels: Vec<String> = open_criteria.iter().map(|c| criterion_label(c)).collect();
    let has_collision = {
        let mut seen = std::collections::HashSet::new();
        labels.iter().any(|l| !seen.insert(l.clone()))
    };
    let term_width = terminal_width();
    for (i, criterion) in open_criteria.iter().enumerate() {
        let is_last = i + 1 == n;
        let branch = if is_last { "  ┗━" } else { "  ┣━" };
        let prefix = if has_collision {
            format!("{} {}. [{}] ", branch, i + 1, labels[i])
        } else {
            format!("{} [{}] ", branch, labels[i])
        };
        // Continuation lines: ┃ at the branch column for non-last items, spaces for last
        let indent: String = if is_last {
            " ".repeat(prefix.chars().count())
        } else {
            format!("  ┃{}", " ".repeat(prefix.chars().count().saturating_sub(3)))
        };
        let text_width = term_width.saturating_sub(prefix.chars().count());
        let words: Vec<&str> = criterion.split_whitespace().collect();
        let mut line = String::new();
        let mut first = true;
        for word in &words {
            if line.is_empty() {
                line.push_str(word);
            } else if line.len() + 1 + word.len() <= text_width {
                line.push(' ');
                line.push_str(word);
            } else {
                if first {
                    println!("{}{}", prefix, line);
                    first = false;
                } else {
                    println!("{}{}", indent, line);
                }
                line = word.to_string();
            }
        }
        if first {
            println!("{}{}", prefix, line);
        } else {
            println!("{}{}", indent, line);
        }
    }
}

fn cmd_check_all(spec_name: &str) {
    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);

    require_fresh_read(&spox_dir, spec_name, &spec_path, "-c", "checking");

    let content = read_spec_content(&spec_path);
    let lines: Vec<&str> = content.lines().collect();
    let open_count = lines.iter().filter(|l| l.starts_with("- [ ] ")).count();

    if open_count == 0 {
        println!("{}: no open criteria", spec_name);
        return;
    }

    let mut new_lines: Vec<String> = lines.iter().map(|l| {
        if l.starts_with("- [ ] ") {
            format!("- [x] {}", &l["- [ ] ".len()..])
        } else {
            l.to_string()
        }
    }).collect();

    if new_lines[0].starts_with("status: ") {
        new_lines[0] = "status: completed".to_string();
    }

    let trailing_newline = if content.ends_with('\n') { "\n" } else { "" };
    write_spec_content(&spec_path, &(new_lines.join("\n") + trailing_newline));
    invalidate_cache(&spox_dir, spec_name);

    println!("checked: {} — all {} open criteria done", spec_name, open_count);
    println!("status:  {} → completed", spec_name);
}

fn cmd_check(spec_name: &str, n_str: &str) {
    if n_str == "all" {
        return cmd_check_all(spec_name);
    }

    let use_label = is_hex_label(n_str);
    let n_pos: Option<usize> = if use_label {
        None
    } else {
        match n_str.parse::<usize>() {
            Ok(0) => {
                eprintln!("error: criterion index starts at 1");
                std::process::exit(1);
            }
            Ok(n) => Some(n),
            Err(_) => None,
        }
    };
    if !use_label && n_pos.is_none() {
        eprintln!("error: criterion must be a 4-char hex label (e.g. a3f2) from `spox view -c`, a position number, or 'all'");
        std::process::exit(1);
    }

    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);

    require_fresh_read(&spox_dir, spec_name, &spec_path, "-c", "checking");

    let content = read_spec_content(&spec_path);
    let lines: Vec<&str> = content.lines().collect();
    let total_open = lines.iter().filter(|l| l.starts_with("- [ ] ")).count();

    let (target, criterion_text) = if use_label {
        let mut matches: Vec<(usize, String)> = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if let Some(text) = line.strip_prefix("- [ ] ") {
                if criterion_label(text) == n_str {
                    matches.push((i, text.to_string()));
                }
            }
        }
        match matches.len() {
            0 => {
                eprintln!("error: no open criterion with label '{}' in spec '{}'", n_str, spec_name);
                std::process::exit(1);
            }
            1 => matches.remove(0),
            _ => {
                eprintln!("error: label '{}' matches {} criteria — use a position number instead", n_str, matches.len());
                std::process::exit(1);
            }
        }
    } else {
        let n = n_pos.unwrap();
        let mut open_count = 0;
        let mut found: Option<(usize, String)> = None;
        for (i, line) in lines.iter().enumerate() {
            if line.starts_with("- [ ] ") {
                open_count += 1;
                if open_count == n {
                    found = Some((i, line.strip_prefix("- [ ] ").unwrap_or("").to_string()));
                    break;
                }
            }
        }
        found.unwrap_or_else(|| {
            eprintln!(
                "error: spec '{}' has {} open criterion/criteria (you asked for #{})",
                spec_name, total_open, n
            );
            std::process::exit(1);
        })
    };

    let mut new_lines: Vec<String> = lines.iter().map(|l| l.to_string()).collect();
    new_lines[target] = format!("- [x] {}", criterion_text);

    let was_last = total_open == 1;
    if was_last && new_lines[0].starts_with("status: ") {
        new_lines[0] = "status: completed".to_string();
    }

    let trailing_newline = if content.ends_with('\n') { "\n" } else { "" };
    write_spec_content(&spec_path, &(new_lines.join("\n") + trailing_newline));
    invalidate_cache(&spox_dir, spec_name);

    let label = criterion_label(&criterion_text);
    println!("checked: {} [{}] — {}", spec_name, label, criterion_text);
    if was_last {
        println!("status:  {} → completed (all criteria done)", spec_name);
    }
}

// The text of a ticked criterion. spox writes `[x]`; other editors may write `[X]`.
fn checked_text(line: &str) -> Option<&str> {
    line.strip_prefix("- [x] ").or_else(|| line.strip_prefix("- [X] "))
}

// `spox uncheck <spec> <label|n|all>`: the reverse of `check`. A completed spec
// moves one step back, to pending-verification; other statuses are left alone.
fn cmd_uncheck(spec_name: &str, selector: &str) {
    let all = selector == "all";
    let use_label = is_hex_label(selector);
    let n_pos: Option<usize> = if all || use_label { None } else { selector.parse().ok() };
    if n_pos == Some(0) {
        eprintln!("error: criterion index starts at 1");
        std::process::exit(1);
    }
    if !all && !use_label && n_pos.is_none() {
        eprintln!("error: criterion must be a 4-char hex label (e.g. a3f2) from `spox view --checked`, a position number, or 'all'");
        std::process::exit(1);
    }

    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    require_fresh_read(&spox_dir, spec_name, &spec_path, "--checked", "unchecking");

    let content = read_spec_content(&spec_path);
    let mut new_lines: Vec<String> = content.lines().map(str::to_string).collect();
    // (line index, criterion text) of every ticked criterion, in file order.
    let checked: Vec<(usize, String)> = content
        .lines()
        .enumerate()
        .filter_map(|(i, line)| checked_text(line).map(|text| (i, text.to_string())))
        .collect();

    let targets: Vec<(usize, String)> = if all {
        if checked.is_empty() {
            println!("{}: no checked criteria", spec_name);
            return;
        }
        checked
    } else if let Some(n) = n_pos {
        let total = checked.len();
        let target = checked.into_iter().nth(n - 1).unwrap_or_else(|| {
            eprintln!(
                "error: spec '{}' has {} checked criterion/criteria (you asked for #{})",
                spec_name, total, n
            );
            std::process::exit(1);
        });
        vec![target]
    } else {
        let matches: Vec<(usize, String)> = checked
            .into_iter()
            .filter(|(_, text)| criterion_label(text) == selector)
            .collect();
        match matches.len() {
            0 => {
                eprintln!("error: no checked criterion with label '{}' in spec '{}'", selector, spec_name);
                std::process::exit(1);
            }
            1 => matches,
            count => {
                eprintln!("error: label '{}' matches {} criteria — use a position number instead", selector, count);
                std::process::exit(1);
            }
        }
    };

    for (i, text) in &targets {
        new_lines[*i] = format!("- [ ] {}", text);
    }

    let was_completed = new_lines[0].strip_prefix("status: ").map(str::trim) == Some("completed");
    if was_completed {
        new_lines[0] = "status: pending-verification".to_string();
    }

    let trailing_newline = if content.ends_with('\n') { "\n" } else { "" };
    write_spec_content(&spec_path, &(new_lines.join("\n") + trailing_newline));
    invalidate_cache(&spox_dir, spec_name);

    if all {
        println!("unchecked: {} — all {} checked criteria reopened", spec_name, targets.len());
    } else {
        let text = &targets[0].1;
        println!("unchecked: {} [{}] — {}", spec_name, criterion_label(text), text);
    }
    if was_completed {
        println!("status:  {} → pending-verification", spec_name);
    }
}

fn print_valid_statuses() {
    eprintln!("valid statuses: {}", VALID_STATUSES.join(", "));
}

fn cmd_set_status(spec_name: &str, value: &str) {
    if !VALID_STATUSES.contains(&value) {
        eprintln!("error: invalid status '{}'", value);
        print_valid_statuses();
        std::process::exit(1);
    }

    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    let content = read_spec_content(&spec_path);

    let old_status = content
        .lines()
        .next()
        .and_then(|l| l.strip_prefix("status: "))
        .unwrap_or("(none)")
        .trim()
        .to_string();

    let new_content = if content.starts_with("status: ") {
        let rest_start = content.find('\n').unwrap_or(content.len());
        format!("status: {}{}", value, &content[rest_start..])
    } else {
        format!("status: {}\n{}", value, content)
    };

    write_spec_content(&spec_path, &new_content);
    println!("{}: {} → {}", spec_name, old_status, value);
}

fn allow_check_cmd(project_dir: &PathBuf) {
    let claude_dir = project_dir.join(".claude");
    let settings_path = claude_dir.join("settings.local.json");

    let mut settings: Value = fs::read_to_string(&settings_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));

    let mut allow = settings["permissions"]["allow"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let missing: Vec<&str> = ["Bash(spox check *)", "Bash(spox uncheck *)"]
        .into_iter()
        .filter(|cmd| !allow.contains(&Value::String(cmd.to_string())))
        .collect();

    if !missing.is_empty() {
        allow.extend(missing.iter().map(|cmd| Value::String(cmd.to_string())));
        settings["permissions"]["allow"] = Value::Array(allow);

        if let Err(e) = fs::create_dir_all(&claude_dir) {
            eprintln!("warning: could not create .claude/: {}", e);
            return;
        }
        let json = serde_json::to_string_pretty(&settings).unwrap_or_default();
        fs::write(&settings_path, json + "\n").unwrap_or_else(|e| {
            eprintln!("warning: could not write settings.local.json: {}", e);
        });
        println!("settings: allowed {}", missing.join(", "));
    }
}

fn merge_settings(root: &PathBuf, skill_dir: &PathBuf) {
    let settings_path = root.join(".claude").join("settings.local.json");

    let mut settings: Value = fs::read_to_string(&settings_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| json!({}));

    // Merge permissions.allow
    let spox_cmds = [
        "Bash(spox list)",
        "Bash(spox list -c)",
        "Bash(spox list --criteria)",
        "Bash(spox view *)",
        "Bash(spox view -c *)",
        "Bash(spox view --criteria *)",
        "Bash(spox check *)",
        "Bash(spox check * all)",
        "Bash(spox uncheck *)",
        "Bash(spox status * *)",
        "Bash(spox init)",
        "Bash(spox skill install)",
        "Bash(spox path)",
        "Bash(spox format)",
        "Bash(spox attention)",
        "Bash(spox -C * attention)",
        "Bash(spox -C * list)",
        "Bash(spox -C * list -c)",
        "Bash(spox -C * list --criteria)",
        "Bash(spox -C * view *)",
        "Bash(spox -C * check *)",
        "Bash(spox -C * uncheck *)",
        "Bash(spox -C * status * *)",
        "Bash(spox -C * path)",
        "Bash(spox -C * format)",
    ];
    let allow = settings["permissions"]["allow"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut added_cmds = Vec::new();
    let mut new_allow = allow.clone();
    for cmd in spox_cmds {
        let v = Value::String(cmd.to_string());
        if !allow.contains(&v) {
            new_allow.push(v);
            added_cmds.push(cmd);
        }
    }
    settings["permissions"]["allow"] = Value::Array(new_allow);

    // Merge hooks.PreToolUse — add our hook if not already present
    let hook_cmd = skill_dir.join("check-chain.sh").to_string_lossy().to_string();
    let pre_tool_use = settings["hooks"]["PreToolUse"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let already_hooked = pre_tool_use.iter().any(|entry| {
        entry["hooks"]
            .as_array()
            .map(|hooks| hooks.iter().any(|h| h["command"] == hook_cmd))
            .unwrap_or(false)
    });
    let hook_added = if !already_hooked {
        let entry = json!({
            "matcher": "Bash",
            "hooks": [{ "type": "command", "command": hook_cmd, "timeout": 5 }]
        });
        let mut new_hooks = pre_tool_use;
        new_hooks.push(entry);
        settings["hooks"]["PreToolUse"] = Value::Array(new_hooks);
        true
    } else {
        false
    };

    let json = serde_json::to_string_pretty(&settings).unwrap_or_default();
    fs::write(&settings_path, json + "\n").unwrap_or_else(|e| {
        eprintln!("warning: could not write settings.local.json: {}", e);
    });

    if !added_cmds.is_empty() {
        println!("settings: added {} allowed command(s) to permissions.allow", added_cmds.len());
    }
    if hook_added {
        println!("settings: registered check-chain hook in hooks.PreToolUse");
    }
    if added_cmds.is_empty() && !hook_added {
        println!("settings: already up to date");
    }
}

fn write_skill_file(path: &PathBuf, content: &str) -> &'static str {
    let existing = fs::read_to_string(path).ok();
    let status = match existing {
        Some(ref s) if s == content => "unchanged",
        Some(_) => "updated",
        None => "installed",
    };
    if status != "unchanged" {
        fs::write(path, content).unwrap_or_else(|e| {
            eprintln!("error: could not write {}: {}", path.display(), e);
            std::process::exit(1);
        });
    }
    status
}

fn cmd_skill_install() {
    let root = find_project_root();
    let dest_dir = root.join(".claude").join("skills").join("spox");
    let dest_file = dest_dir.join("SKILL.md");

    fs::create_dir_all(&dest_dir).unwrap_or_else(|e| {
        eprintln!("error: could not create {}: {}", dest_dir.display(), e);
        std::process::exit(1);
    });

    let main_status = write_skill_file(&dest_file, SKILL_MD);

    let mut any_changed = main_status != "unchanged";
    for (name, content) in [("sdd.md", SDD_MD), ("spec-template.md", SPEC_TEMPLATE_MD), ("check-chain.sh", CHECK_CHAIN_SH)] {
        let path = dest_dir.join(name);
        if write_skill_file(&path, content) != "unchanged" {
            any_changed = true;
        }
    }

    let new_spec_dir = root.join(".claude").join("skills").join("new-spec");
    fs::create_dir_all(&new_spec_dir).unwrap_or_else(|e| {
        eprintln!("error: could not create {}: {}", new_spec_dir.display(), e);
        std::process::exit(1);
    });
    let new_spec_file = new_spec_dir.join("SKILL.md");
    let new_spec_status = write_skill_file(&new_spec_file, NEW_SPEC_SKILL_MD);
    if new_spec_status != "unchanged" {
        any_changed = true;
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let hook_path = dest_dir.join("check-chain.sh");
        if let Ok(meta) = fs::metadata(&hook_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            fs::set_permissions(&hook_path, perms).unwrap_or_else(|e| {
                eprintln!("warning: could not chmod check-chain.sh: {}", e);
            });
        }
    }

    for dir in [&dest_dir, &new_spec_dir] {
        write_skill_file(&dir.join(".gitignore"), SKILL_GITIGNORE);
    }

    let old_file = dest_dir.join("SPOX.md");
    if old_file.exists() {
        fs::remove_file(&old_file).unwrap_or_else(|e| {
            eprintln!("warning: could not remove {}: {}", old_file.display(), e);
        });
        println!("migrated: removed {}", old_file.display());
    }

    if any_changed {
        if main_status != "unchanged" {
            let rel = dest_file.strip_prefix(&root).unwrap_or(&dest_file);
            eprintln!("spox: skill {} {}", main_status, rel.display());
        }
        if new_spec_status != "unchanged" {
            let rel = new_spec_file.strip_prefix(&root).unwrap_or(&new_spec_file);
            eprintln!("spox: skill {} {}", new_spec_status, rel.display());
        }
    } else {
        println!("skill: already up to date");
    }
    merge_settings(&root, &dest_dir);
}

fn cmd_init() {
    let spox_dir = env::current_dir()
        .unwrap_or_else(|e| {
            eprintln!("error: {}", e);
            std::process::exit(1);
        })
        .join(".spox");

    if spox_dir.exists() {
        eprintln!("error: .spox already exists at {}", spox_dir.display());
        std::process::exit(1);
    }

    fs::create_dir(&spox_dir).unwrap_or_else(|e| {
        eprintln!("error: could not create {}: {}", spox_dir.display(), e);
        std::process::exit(1);
    });

    let format_file = spox_dir.join(".format.md");
    fs::write(&format_file, FORMAT_MD).unwrap_or_else(|e| {
        eprintln!("error: could not write {}: {}", format_file.display(), e);
        std::process::exit(1);
    });

    println!("created: {}", spox_dir.display());
    println!("created: {}", format_file.display());

    let project_dir = spox_dir.parent().map(|p| p.to_path_buf()).unwrap_or_else(|| spox_dir.clone());

    // Ignore .spox/.cache/ and .spox/.format.md (a synced template, not
    // project state) via a self-contained .gitignore inside .spox/,
    // rather than editing the project's own .gitignore. This works no
    // matter where .spox/ lives and needs no git-root detection.
    let spox_gitignore = spox_dir.join(".gitignore");
    fs::write(&spox_gitignore, ".cache/\n.format.md\n").unwrap_or_else(|e| {
        eprintln!("error: could not write {}: {}", spox_gitignore.display(), e);
        std::process::exit(1);
    });
    println!("created: {}", spox_gitignore.display());

    allow_check_cmd(&project_dir);
}

fn status_group(status: &str) -> u8 {
    let s = status.to_lowercase();
    if s.contains("partial") || s.contains("progress") || s.contains("wip") || s.contains("active") {
        0
    } else if s.contains("complet") || s.contains("done") || s.contains("finish") || s.contains("implement") {
        2
    } else if s.contains("draft") || s.contains("plan") || s.contains("todo") || s.contains("backlog") {
        1
    } else {
        0
    }
}

fn spox_repo_dir() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let real = std::fs::canonicalize(&exe).ok()?;
    // binary lives at $REPO/target/release/spox — go up three levels
    real.parent()?.parent()?.parent().map(PathBuf::from)
}

fn spox_cache_dir() -> Option<PathBuf> {
    let home = env::var("HOME").ok()?;
    Some(PathBuf::from(home).join(".cache").join("spox"))
}

fn last_check_path() -> Option<PathBuf> {
    Some(spox_cache_dir()?.join("last_check"))
}

fn should_check_updates() -> bool {
    let path = match last_check_path() {
        Some(p) => p,
        None => return false,
    };
    fs::metadata(&path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .map(|d| d.as_secs() > 86400)
        .unwrap_or(true)
}

fn mark_checked() {
    if let Some(path) = last_check_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = fs::write(&path, b"");
    }
}

fn git_head(repo: &PathBuf) -> Option<Vec<u8>> {
    std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(repo)
        .output()
        .ok()
        .map(|o| o.stdout)
}

fn git_pull(repo: &PathBuf) -> Result<(), String> {
    let output = std::process::Command::new("git")
        .args(["pull", "--quiet"])
        .current_dir(repo)
        .output()
        .map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

fn cargo_build_release(repo: &PathBuf) -> Result<(), String> {
    let status = std::process::Command::new("cargo")
        .args(["build", "--release", "--quiet"])
        .current_dir(repo)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("cargo build exited with {}", status))
    }
}

fn maybe_self_update() {
    if !should_check_updates() {
        return;
    }
    mark_checked();

    let repo = match spox_repo_dir() {
        Some(d) if d.join(".git").exists() => d,
        _ => return,
    };

    let before = git_head(&repo);

    if git_pull(&repo).is_err() {
        return;
    }

    if before.is_some() && git_head(&repo) != before {
        eprintln!("spox: new version pulled, rebuilding...");
        let _ = cargo_build_release(&repo);
        eprintln!("spox: updated");
    }
}

fn cmd_update() {
    let repo = match spox_repo_dir() {
        Some(d) if d.join(".git").exists() => d,
        _ => {
            eprintln!("error: spox is not running from a git checkout");
            std::process::exit(1);
        }
    };

    let before = git_head(&repo);

    if let Err(e) = git_pull(&repo) {
        eprintln!("error: git pull failed: {}", e);
        std::process::exit(1);
    }

    mark_checked();

    let after = git_head(&repo);
    if before.is_some() && after == before {
        eprintln!("spox: already up to date");
    } else {
        let head_short = after
            .as_ref()
            .map(|h| String::from_utf8_lossy(h).trim().chars().take(7).collect::<String>())
            .unwrap_or_default();
        eprintln!("spox: updated to {}, rebuilding...", head_short);

        if let Err(e) = cargo_build_release(&repo) {
            eprintln!("error: build failed: {}", e);
            std::process::exit(1);
        }

        eprintln!("spox: rebuilt successfully");
    }

    maybe_update_skill(true);
}

fn truncate_with_ellipsis(s: &str, max_width: usize) -> String {
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_width {
        return s.to_string();
    }
    if max_width == 0 {
        return String::new();
    }
    if max_width == 1 {
        return "…".to_string();
    }
    let mut truncated: String = chars[..max_width - 1].iter().collect();
    truncated.push('…');
    truncated
}

// All specs in a `.spox` dir: visible `.md` files, parsed.
fn read_specs(spox_dir: &Path) -> std::io::Result<Vec<Spec>> {
    Ok(fs::read_dir(spox_dir)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| !n.starts_with('.')).unwrap_or(false))
        .filter(|p| p.extension().and_then(|s| s.to_str()) == Some("md"))
        .filter_map(|p| parse_spec(&p))
        .collect())
}

const ATTENTION_STATUSES: [&str; 2] = ["ongoing", "pending-verification"];
const ATTENTION_MAX_LISTED: usize = 5;
const ATTENTION_AGENT_LINE: &str =
    "Agent: mention this briefly at a natural moment, offer to go through it, and do not change any spec without asking.";

#[derive(PartialEq, Clone, Copy)]
enum AttentionScope {
    All,
    Nearest,
}

fn parse_attention_scope(value: &str) -> AttentionScope {
    match value {
        "all" => AttentionScope::All,
        "nearest" => AttentionScope::Nearest,
        other => {
            eprintln!("error: invalid scope '{}' (expected 'all' or 'nearest')", other);
            std::process::exit(1);
        }
    }
}

// How a spec file stands in git. `Committed` carries the last commit time
// (unix seconds); `Uncommitted` is untracked, or has staged/unstaged changes.
enum GitState {
    Committed(u64),
    Uncommitted,
}

fn git_output(dir: &Path, args: &[&str]) -> Option<std::process::Output> {
    std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        // `git status` would otherwise refresh the index, i.e. write to .git.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .ok()
}

fn in_git_work_tree(dir: &Path) -> bool {
    git_output(dir, &["rev-parse", "--is-inside-work-tree"])
        .map(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true")
        .unwrap_or(false)
}

fn spec_git_state(spox_dir: &Path, file: &str) -> GitState {
    let committed = git_output(spox_dir, &["log", "-1", "--format=%ct", "--", file])
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok());
    let Some(secs) = committed else { return GitState::Uncommitted };
    let dirty = git_output(spox_dir, &["status", "--porcelain", "--", file])
        .map(|o| !o.stdout.is_empty())
        .unwrap_or(false);
    if dirty { GitState::Uncommitted } else { GitState::Committed(secs) }
}

fn mtime_age_days(path: &Path) -> Option<u64> {
    let elapsed = fs::metadata(path).ok()?.modified().ok()?.elapsed().unwrap_or_default();
    Some(elapsed.as_secs() / 86400)
}

struct AttentionEntry {
    project: usize,
    name: String,
    status: String,
    // None = uncommitted (untracked or with uncommitted changes).
    age_days: Option<u64>,
    open: usize,
}

// Project dirs to scan: the one containing `cwd`, plus (scope `all`) every
// `.spox` below `cwd`. No `.spox` at or above `cwd` means nothing to scan.
fn attention_projects(cwd: &Path, scope: AttentionScope) -> Vec<PathBuf> {
    let Some(containing) = find_spox_above(cwd) else { return Vec::new() };
    let mut dirs = vec![containing];
    if scope == AttentionScope::All {
        let mut below = Vec::new();
        collect_spox_below(cwd, 1, &mut below);
        below.sort();
        for dir in below {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    dirs
}

// Header for a project in the report: the project containing the current
// directory is named by its own folder, the others by their path below it.
fn attention_project_label(project: &Path, containing: bool, cwd: &Path) -> String {
    let own_name = || {
        project
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".to_string())
    };
    if containing {
        return own_name();
    }
    match project.strip_prefix(cwd) {
        Ok(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
        _ => own_name(),
    }
}

// The report text plus the project (dir containing the nearest `.spox`) it is
// about; None when there is nothing to report or no spox project.
fn build_attention_report(scope: AttentionScope) -> Option<(String, PathBuf)> {
    let Ok(cwd) = env::current_dir() else { return None };
    let spox_dirs = attention_projects(&cwd, scope);

    let mut labels: Vec<String> = Vec::new();
    let mut entries: Vec<AttentionEntry> = Vec::new();

    for (idx, spox_dir) in spox_dirs.iter().enumerate() {
        let project = spox_dir.parent().unwrap_or(spox_dir);
        labels.push(attention_project_label(project, idx == 0, &cwd));
        let Ok(specs) = read_specs(spox_dir) else { continue };
        let use_git = in_git_work_tree(spox_dir);

        for spec in specs.iter().filter(|s| ATTENTION_STATUSES.contains(&s.status.as_str())) {
            let file = format!("{}.md", spec.name);
            let age_days = if use_git {
                match spec_git_state(spox_dir, &file) {
                    GitState::Uncommitted => None,
                    GitState::Committed(secs) => {
                        let now = SystemTime::now()
                            .duration_since(SystemTime::UNIX_EPOCH)
                            .map(|d| d.as_secs())
                            .unwrap_or(secs);
                        Some(now.saturating_sub(secs) / 86400)
                    }
                }
            } else {
                Some(mtime_age_days(&spox_dir.join(&file)).unwrap_or(0))
            };
            entries.push(AttentionEntry {
                project: idx,
                name: spec.name.clone(),
                status: spec.status.clone(),
                age_days,
                open: spec.open_criteria.len(),
            });
        }
    }

    let total = entries.len();
    if total == 0 {
        return None;
    }

    // Up to 5 committed specs (oldest first) and up to 5 uncommitted ones.
    let by_name = |a: &&AttentionEntry, b: &&AttentionEntry| {
        labels[a.project].cmp(&labels[b.project]).then(a.name.cmp(&b.name))
    };
    let mut committed: Vec<&AttentionEntry> = entries.iter().filter(|e| e.age_days.is_some()).collect();
    committed.sort_by(|a, b| b.age_days.cmp(&a.age_days).then_with(|| by_name(a, b)));
    committed.truncate(ATTENTION_MAX_LISTED);
    let mut uncommitted: Vec<&AttentionEntry> = entries.iter().filter(|e| e.age_days.is_none()).collect();
    uncommitted.sort_by(by_name);
    uncommitted.truncate(ATTENTION_MAX_LISTED);
    let hidden = total - committed.len() - uncommitted.len();

    // Projects with a shown committed spec come first (oldest spec first),
    // then projects that only have uncommitted ones.
    let mut order: Vec<usize> = Vec::new();
    for e in committed.iter().chain(uncommitted.iter()) {
        if !order.contains(&e.project) {
            order.push(e.project);
        }
    }

    let mut report = if total == 1 {
        "spox attention: 1 spec needs a look\n".to_string()
    } else {
        format!("spox attention: {} specs need a look\n", total)
    };
    for project in order {
        report.push_str(&labels[project]);
        report.push('\n');
        let rows: Vec<&&AttentionEntry> = committed
            .iter()
            .chain(uncommitted.iter())
            .filter(|e| e.project == project)
            .collect();
        for (i, e) in rows.iter().enumerate() {
            let branch = if i + 1 == rows.len() { "┗━" } else { "┣━" };
            let age = match e.age_days {
                Some(d) => format!("{}d", d),
                None => "uncommitted".to_string(),
            };
            report.push_str(&format!("  {} {}  {}  {}  {} open\n", branch, e.name, e.status, age, e.open));
        }
    }
    if hidden > 0 {
        report.push_str(&format!("…and {} more\n", hidden));
    }
    report.push_str(ATTENTION_AGENT_LINE);
    report.push('\n');

    let first = &spox_dirs[0];
    Some((report, first.parent().unwrap_or(first).to_path_buf()))
}

fn print_report(report: &str) {
    use std::io::Write;
    let _ = std::io::stdout().write_all(report.as_bytes());
}

const HOOK_INTERVAL_SECS: u64 = 86400;

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

// Throttle state: one `<unix seconds>\t<project path>` line per project.
fn read_hook_state(path: &Path) -> Vec<(u64, String)> {
    let Ok(content) = fs::read_to_string(path) else { return Vec::new() };
    content
        .lines()
        .filter_map(|line| {
            let (secs, project) = line.split_once('\t')?;
            Some((secs.parse().ok()?, project.to_string()))
        })
        .collect()
}

// Write via a temp file so a concurrent reader never sees a partial file.
fn write_hook_state(path: &Path, entries: &[(u64, String)]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut content = String::new();
    for (secs, project) in entries {
        content.push_str(&format!("{}\t{}\n", secs, project));
    }
    let tmp = path.with_extension(format!("tmp{}", std::process::id()));
    fs::write(&tmp, content)?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e
    })
}

// `--hook`: the same report, but at most once per 24 hours per project, and
// silent about everything else (the caller discards stderr and ignores the
// exit status anyway).
fn cmd_attention_hook(scope: AttentionScope) {
    let Some((report, project)) = build_attention_report(scope) else { return };
    let Some(state_path) = spox_cache_dir().map(|d| d.join("attention_hook")) else { return };
    let key = project.display().to_string();
    let now = unix_now();

    // Keep only entries that are still within the window; anything older (or
    // from the future) would count as due anyway.
    let mut entries: Vec<(u64, String)> = read_hook_state(&state_path)
        .into_iter()
        .filter(|(secs, _)| *secs <= now && now - *secs < HOOK_INTERVAL_SECS)
        .collect();
    if entries.iter().any(|(_, p)| *p == key) {
        return;
    }
    entries.push((now, key));

    // Record first: if the time cannot be stored, stay silent rather than
    // repeat the report at every session start.
    if write_hook_state(&state_path, &entries).is_err() {
        return;
    }
    print_report(&report);
}

struct AttentionArgs {
    scope: AttentionScope,
    hook: bool,
}

fn cmd_attention(args: AttentionArgs) {
    if args.hook {
        cmd_attention_hook(args.scope);
    } else if let Some((report, _)) = build_attention_report(args.scope) {
        print_report(&report);
    }
}

// `spox attention [--scope all|nearest] [--hook]`; the flag wins over SPOX_ATTENTION_SCOPE.
fn attention_args_from_flags(flags: &[String]) -> AttentionArgs {
    let mut scope: Option<AttentionScope> = None;
    let mut hook = false;
    let mut iter = flags.iter();
    while let Some(flag) = iter.next() {
        if flag == "--hook" {
            hook = true;
        } else if flag == "--scope" {
            let Some(value) = iter.next() else {
                eprintln!("error: --scope requires a value ('all' or 'nearest')");
                std::process::exit(1);
            };
            scope = Some(parse_attention_scope(value));
        } else if let Some(value) = flag.strip_prefix("--scope=") {
            scope = Some(parse_attention_scope(value));
        } else {
            eprintln!("error: unexpected arguments");
            eprintln!("run `spox help` for usage");
            std::process::exit(1);
        }
    }
    let scope = scope
        .or_else(|| {
            env::var("SPOX_ATTENTION_SCOPE")
                .ok()
                .filter(|v| !v.is_empty())
                .map(|v| parse_attention_scope(&v))
        })
        .unwrap_or(AttentionScope::All);
    AttentionArgs { scope, hook }
}

fn cmd_list(show_criteria: bool, filter: Option<&str>, active_only: bool, show_tagline: bool) {
    let spox_dir = require_spox_dir();

    let mut specs = read_specs(&spox_dir).unwrap_or_else(|e| {
        eprintln!("error: {}", e);
        std::process::exit(1);
    });

    if let Some(name) = filter {
        specs.retain(|s| s.name == name);
        if specs.is_empty() {
            eprintln!("error: spec '{}' not found in {}", name, spox_dir.display());
            std::process::exit(1);
        }
    }

    if active_only {
        specs.retain(|s| {
            let lower = s.status.to_lowercase();
            status_group(&s.status) != 2 && !lower.contains("discard")
        });
    }

    if specs.is_empty() {
        if active_only {
            eprintln!("no active specs in {}", spox_dir.display());
        } else {
            eprintln!("no specs found in {}", spox_dir.display());
        }
        maybe_update_skill(false);
        return;
    }

    specs.sort_by(|a, b| {
        status_group(&a.status)
            .cmp(&status_group(&b.status))
            .then(b.date.cmp(&a.date))
            .then(a.name.cmp(&b.name))
    });

    let name_width = specs.iter().map(|s| s.name.len()).max().unwrap_or(0);
    let status_width = specs.iter().map(|s| s.status.len()).max().unwrap_or(0);
    let term_width = terminal_width();
    for spec in &specs {
        if show_tagline {
            let prefix = format!(
                "{:<name_width$}  {:<status_width$}  ",
                spec.name,
                spec.status,
                name_width = name_width,
                status_width = status_width
            );
            let tagline = spec.tagline.as_deref().unwrap_or("");
            let available = term_width.saturating_sub(prefix.chars().count());
            let truncated = truncate_with_ellipsis(tagline, available);
            println!("{}", format!("{}{}", prefix, truncated).trim_end());
        } else {
            println!("{:<width$}  {}", spec.name, spec.status, width = name_width);
        }
        if show_criteria {
            print_criteria(&spec.open_criteria);
        }
        let spec_path = spox_dir.join(format!("{}.md", spec.name));
        store_mtime_cache(&spox_dir, &spec.name, &spec_path);
    }

    maybe_update_skill(false);
}

fn cmd_view_raw(spec_name: &str) {
    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    let content = read_spec_content(&spec_path);
    if use_glow() && print_via_glow(&content) {
        return;
    }
    print!("{}", content);
}

fn cmd_view_criteria(spec_name: &str) {
    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    let spec = parse_spec(&spec_path).unwrap_or_else(|| {
        eprintln!("error: could not parse spec '{}'", spec_name);
        std::process::exit(1);
    });
    println!("{:<width$}  {}", spec.name, spec.status, width = spec.name.len());
    print_criteria(&spec.open_criteria);
    store_mtime_cache(&spox_dir, spec_name, &spec_path);
    maybe_update_skill(false);
}

fn cmd_view_checked(spec_name: &str) {
    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    let spec = parse_spec(&spec_path).unwrap_or_else(|| {
        eprintln!("error: could not parse spec '{}'", spec_name);
        std::process::exit(1);
    });
    let checked: Vec<String> = read_spec_content(&spec_path)
        .lines()
        .filter_map(|line| checked_text(line).map(str::to_string))
        .collect();
    println!("{}  {}", spec.name, spec.status);
    print_criteria(&checked);
    store_mtime_cache(&spox_dir, spec_name, &spec_path);
    maybe_update_skill(false);
}

// --- Open questions: parsing, labelling, `view --questions`, `answer`, `unanswer` ---
//
// Ported rule-for-rule (for the subset spox answers — plain list items, never bold
// numbered lines, singular "Open question:" headings or asking paragraphs) from
// `OpenQuestions.swift` in spox-board: a heading whose text contains "open question",
// at level 2+ and any wording, opens a section running to the next heading of the same
// or a higher level; each top-level bullet or numbered item in it is one question.

fn strip_cr(line: &str) -> &str {
    line.strip_suffix('\r').unwrap_or(line)
}

fn is_blank_line(line: &str) -> bool {
    strip_cr(line).trim().is_empty()
}

fn is_fence_line(line: &str) -> bool {
    strip_cr(line).trim_start().starts_with("```")
}

// ATX heading: 1-6 `#`, then whitespace, then text (any trailing `#`s stripped).
fn heading_level_and_text(line: &str) -> Option<(usize, String)> {
    let line = strip_cr(line);
    let level = line.chars().take_while(|&c| c == '#').count();
    if level == 0 || level > 6 {
        return None;
    }
    let rest = &line[level..];
    if !rest.starts_with(|c: char| c.is_whitespace()) {
        return None;
    }
    let mut text = rest.trim().to_string();
    while text.ends_with('#') {
        text.pop();
    }
    Some((level, text.trim_end().to_string()))
}

// Byte length of a top-level list marker (`- `, `* `, `+ `, `1. `, `2) `) at the very
// start of the line — any leading whitespace means it's not top-level, so it belongs
// to the question above it instead of starting a new one.
fn item_marker_len(line: &str) -> Option<usize> {
    let line = strip_cr(line);
    match line.as_bytes().first() {
        Some(b'-') | Some(b'*') | Some(b'+') => {
            let rest = &line[1..];
            let ws = rest.len() - rest.trim_start().len();
            (ws >= 1 && !rest.trim_start().is_empty()).then_some(1 + ws)
        }
        _ => {
            let digits = line.chars().take_while(|c| c.is_ascii_digit()).count();
            if digits == 0 {
                return None;
            }
            let after_digits = &line[digits..];
            if !after_digits.starts_with('.') && !after_digits.starts_with(')') {
                return None;
            }
            let rest = &after_digits[1..];
            let ws = rest.len() - rest.trim_start().len();
            (ws >= 1 && !rest.trim_start().is_empty()).then_some(digits + 1 + ws)
        }
    }
}

fn without_marker(line: &str) -> String {
    let line = strip_cr(line);
    match item_marker_len(line) {
        Some(n) => line[n..].trim().to_string(),
        None => line.trim().to_string(),
    }
}

// Line ranges (start..end, half-open) of every section whose heading matches.
fn open_question_sections(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut heads: Vec<(usize, usize, String)> = Vec::new();
    let mut in_fence = false;
    for (i, line) in lines.iter().enumerate() {
        if is_fence_line(line) {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        if let Some((level, text)) = heading_level_and_text(line) {
            heads.push((i, level, text));
        }
    }
    let mut sections = Vec::new();
    for (n, (idx, level, text)) in heads.iter().enumerate() {
        if *level < 2 || !text.to_lowercase().contains("open question") {
            continue;
        }
        let mut end = lines.len();
        for (later_idx, later_level, _) in &heads[n + 1..] {
            if *later_level <= *level {
                end = *later_idx;
                break;
            }
        }
        sections.push((idx + 1, end));
    }
    sections
}

// An existing `  Answer: ...` block under a question, as an inclusive line range.
struct Answer {
    start: usize,
    end: usize,
}

struct Question {
    item_start: usize,
    // Last non-blank line of the question's own text (before any answer), inclusive.
    last_content: usize,
    answer: Option<Answer>,
}

fn build_question(lines: &[&str], start: usize, group_end: usize) -> Question {
    // An answer block is the first indented, non-blank line after `start` that starts
    // (once trimmed) with "Answer:" — always true of one spox wrote, since the question's
    // own lines come first and nothing follows the answer but blank separators.
    let mut answer_start = None;
    for (i, line) in lines.iter().enumerate().take(group_end).skip(start + 1) {
        let line = strip_cr(line);
        let indent = line.len() - line.trim_start().len();
        if indent > 0 && line.trim_start().starts_with("Answer:") {
            answer_start = Some(i);
            break;
        }
    }
    let question_text_end = answer_start.unwrap_or(group_end);
    let mut last_content = start;
    for (i, line) in lines.iter().enumerate().take(question_text_end).skip(start) {
        if !is_blank_line(line) {
            last_content = i;
        }
    }
    let answer = answer_start.map(|a_start| {
        let mut end = a_start;
        for (i, line) in lines.iter().enumerate().take(group_end).skip(a_start) {
            if !is_blank_line(line) {
                end = i;
            }
        }
        Answer { start: a_start, end }
    });
    Question { item_start: start, last_content, answer }
}

// A bold numbered line (`**1. ...**`, `**2) ...**`): the board's own convention for
// writing a question without a plain list item.
fn is_bold_numbered(line: &str) -> bool {
    let Some(rest) = strip_cr(line).trim_start().strip_prefix("**") else {
        return false;
    };
    let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits == 0 {
        return false;
    }
    match rest[digits..].strip_prefix('.').or_else(|| rest[digits..].strip_prefix(')')) {
        Some(after) => after.starts_with(|c: char| c.is_whitespace()),
        None => false,
    }
}

// True when a section's only non-blank content is a single "None" / "(none)" / "n/a" /
// "nothing" line — holding no question at all, list item or not.
fn section_is_just_none(lines: &[&str], lo: usize, hi: usize) -> bool {
    let mut in_fence = false;
    let mut content: Vec<&str> = Vec::new();
    for line in lines.iter().take(hi).skip(lo) {
        if is_fence_line(line) {
            in_fence = !in_fence;
            continue;
        }
        if in_fence {
            continue;
        }
        let stripped = strip_cr(line).trim();
        if !stripped.is_empty() {
            content.push(stripped);
        }
    }
    let [only] = content[..] else { return false };
    let only = only.trim_start_matches(|c| "-*+ ".contains(c)).trim_start();
    let only = only.strip_prefix('(').unwrap_or(only).trim_start();
    let lower = only.to_lowercase();
    ["none", "n/a", "nothing"].iter().any(|word| {
        lower.strip_prefix(word).is_some_and(|rest| {
            !rest.chars().next().is_some_and(|c| c.is_alphanumeric() || c == '_')
        })
    })
}

fn section_has_bold_numbered(lines: &[&str], lo: usize, hi: usize) -> bool {
    let mut in_fence = false;
    for line in lines.iter().take(hi).skip(lo) {
        if is_fence_line(line) {
            in_fence = !in_fence;
            continue;
        }
        if !in_fence && is_bold_numbered(line) {
            return true;
        }
    }
    false
}

fn parse_questions(lines: &[&str]) -> Vec<Question> {
    let mut questions = Vec::new();
    for (sec_start, sec_end) in open_question_sections(lines) {
        // Two cases the board's own counting rule carves out: a section that only says
        // "None" holds no question, and where a section has bold numbered lines, those
        // are the questions (not answerable here — see the spec's non-goals) and the
        // plain bullets under them are not separate ones.
        if section_is_just_none(lines, sec_start, sec_end) || section_has_bold_numbered(lines, sec_start, sec_end) {
            continue;
        }
        let mut in_fence = false;
        let mut item_starts: Vec<usize> = Vec::new();
        for (i, line) in lines.iter().enumerate().take(sec_end).skip(sec_start) {
            if is_fence_line(line) {
                in_fence = !in_fence;
                continue;
            }
            if in_fence {
                continue;
            }
            if item_marker_len(line).is_some() {
                item_starts.push(i);
            }
        }
        for (k, &start) in item_starts.iter().enumerate() {
            let group_end = item_starts.get(k + 1).copied().unwrap_or(sec_end);
            questions.push(build_question(lines, start, group_end));
        }
    }
    questions
}

// All of a question's own lines (marker stripped from the first), without its answer —
// the text its label is made from, so answering it or other questions coming and going
// never changes it.
fn question_text(lines: &[&str], q: &Question) -> String {
    let mut parts = vec![without_marker(lines[q.item_start])];
    for line in lines.iter().take(q.last_content + 1).skip(q.item_start + 1) {
        parts.push(strip_cr(line).to_string());
    }
    parts.join("\n")
}

fn question_label(lines: &[&str], q: &Question) -> String {
    criterion_label(&question_text(lines, q))
}

fn answer_text(lines: &[&str], a: &Answer) -> String {
    let first = strip_cr(lines[a.start]).trim_start();
    let first = first.strip_prefix("Answer:").unwrap_or(first).trim();
    let mut parts = vec![first.to_string()];
    for line in lines.iter().take(a.end + 1).skip(a.start + 1) {
        parts.push(strip_cr(line).trim().to_string());
    }
    parts.join("\n")
}

fn print_questions(lines: &[&str], questions: &[Question]) {
    let n = questions.len();
    let labels: Vec<String> = questions.iter().map(|q| question_label(lines, q)).collect();
    let has_collision = {
        let mut seen = std::collections::HashSet::new();
        labels.iter().any(|l| !seen.insert(l.clone()))
    };
    for (i, q) in questions.iter().enumerate() {
        let is_last = i + 1 == n;
        let branch = if is_last { "  ┗━" } else { "  ┣━" };
        let prefix = if has_collision {
            format!("{} {}. [{}] ", branch, i + 1, labels[i])
        } else {
            format!("{} [{}] ", branch, labels[i])
        };
        let indent: String = if is_last {
            " ".repeat(prefix.chars().count())
        } else {
            format!("  ┃{}", " ".repeat(prefix.chars().count().saturating_sub(3)))
        };
        let text = question_text(lines, q);
        let mut text_lines = text.lines();
        println!("{}{}", prefix, text_lines.next().unwrap_or(""));
        for line in text_lines {
            println!("{}{}", indent, line);
        }
        if let Some(a) = &q.answer {
            let ans = answer_text(lines, a);
            let mut ans_lines = ans.lines();
            println!("{}Answer: {}", indent, ans_lines.next().unwrap_or(""));
            for line in ans_lines {
                println!("{}  {}", indent, line);
            }
        }
    }
}

fn cmd_view_questions(spec_name: &str) {
    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    let spec = parse_spec(&spec_path).unwrap_or_else(|| {
        eprintln!("error: could not parse spec '{}'", spec_name);
        std::process::exit(1);
    });
    let content = read_spec_content(&spec_path);
    let raw: Vec<&str> = content.split('\n').collect();
    let questions = parse_questions(&raw);

    println!("{}  {}", spec.name, spec.status);
    if questions.is_empty() {
        println!("  (no open questions)");
    } else {
        print_questions(&raw, &questions);
    }
    store_mtime_cache(&spox_dir, spec_name, &spec_path);
    maybe_update_skill(false);
}

// Resolves a hex label or a 1-based position in `view --questions` order, exactly as
// `check`/`uncheck` resolve a criterion selector.
fn resolve_question_selector<'a>(
    questions: &'a [Question],
    lines: &[&str],
    selector: &str,
    spec_name: &str,
) -> &'a Question {
    if is_hex_label(selector) {
        let matches: Vec<&Question> =
            questions.iter().filter(|q| question_label(lines, q) == selector).collect();
        return match matches.len() {
            0 => {
                eprintln!("error: no question with label '{}' in spec '{}'", selector, spec_name);
                std::process::exit(1);
            }
            1 => matches[0],
            count => {
                eprintln!("error: label '{}' matches {} questions — use a position number instead", selector, count);
                std::process::exit(1);
            }
        };
    }
    match selector.parse::<usize>() {
        Ok(0) => {
            eprintln!("error: question index starts at 1");
            std::process::exit(1);
        }
        Ok(n) => questions.get(n - 1).unwrap_or_else(|| {
            eprintln!(
                "error: spec '{}' has {} open question(s) (you asked for #{})",
                spec_name,
                questions.len(),
                n
            );
            std::process::exit(1);
        }),
        Err(_) => {
            eprintln!("error: question must be a 4-char hex label (e.g. a3f2) from `spox view --questions`, or a position number");
            std::process::exit(1);
        }
    }
}

// `spox answer <spec> <label> <text>`: writes `  Answer: <text>` under the question's
// last line (replacing any answer already there), and nothing else in the file changes.
fn cmd_answer(spec_name: &str, selector: &str, text: &str) {
    let answer_lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    if answer_lines.is_empty() {
        eprintln!("error: answer must not be empty");
        std::process::exit(1);
    }
    if text.lines().any(is_fence_line) {
        eprintln!("error: answer must not contain a line that opens a code fence");
        std::process::exit(1);
    }

    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    require_fresh_read(&spox_dir, spec_name, &spec_path, "--questions", "answering");

    let content = read_spec_content(&spec_path);
    let raw: Vec<&str> = content.split('\n').collect();
    let questions = parse_questions(&raw);
    let q = resolve_question_selector(&questions, &raw, selector, spec_name);

    let mut new_answer: Vec<String> = Vec::with_capacity(answer_lines.len());
    new_answer.push(format!("  Answer: {}", answer_lines[0].trim()));
    for line in &answer_lines[1..] {
        new_answer.push(format!("    {}", line.trim()));
    }
    let (remove_start, remove_end) = match &q.answer {
        Some(a) => (a.start, a.end + 1),
        None => (q.last_content + 1, q.last_content + 1),
    };
    let label = question_label(&raw, q);
    let qtext = without_marker(raw[q.item_start]);

    let mut new_lines: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
    new_lines.splice(remove_start..remove_end, new_answer);
    write_spec_content(&spec_path, &new_lines.join("\n"));
    invalidate_cache(&spox_dir, spec_name);

    println!("answered: {} [{}] — {}", spec_name, label, qtext);
}

// `spox unanswer <spec> <label>`: removes the question's `Answer:` block, leaving the
// file exactly as it was before the answer.
fn cmd_unanswer(spec_name: &str, selector: &str) {
    let spox_dir = require_spox_dir();
    let spec_path = find_spec_path(&spox_dir, spec_name);
    require_fresh_read(&spox_dir, spec_name, &spec_path, "--questions", "unanswering");

    let content = read_spec_content(&spec_path);
    let raw: Vec<&str> = content.split('\n').collect();
    let questions = parse_questions(&raw);
    let q = resolve_question_selector(&questions, &raw, selector, spec_name);
    let label = question_label(&raw, q);
    let qtext = without_marker(raw[q.item_start]);

    let Some(a) = &q.answer else {
        println!("{} [{}] — no answer to remove", spec_name, label);
        return;
    };

    let mut new_lines: Vec<String> = raw.iter().map(|s| s.to_string()).collect();
    new_lines.drain(a.start..=a.end);
    write_spec_content(&spec_path, &new_lines.join("\n"));
    invalidate_cache(&spox_dir, spec_name);

    println!("unanswered: {} [{}] — {}", spec_name, label, qtext);
}

fn cmd_help() {
    println!("usage: spox [-C <dir>] <command> [options]");
    println!();
    println!("Options:");
    println!("  -C <dir>               act as if started in <dir> (project dir, a dir inside it, or its .spox);");
    println!("                         SPOX_PROJECT=<dir> does the same, -C wins");
    println!();
    println!("Commands:");
    println!("  list [-c] [-a] [-t]    list all specs (-c: open criteria, -a: hide completed/discarded, -t: show tagline)");
    println!("  view [-c] <spec>       show a spec (raw file, or -c for criteria dashboard)");
    println!("  view --checked <spec>  show a spec's checked criteria with their labels");
    println!("  view --questions <spec> show a spec's open questions with their labels and any answer");
    println!("  check <spec> <label>   check off a criterion by stable hex label");
    println!("  check <spec> all       check off all remaining open criteria");
    println!("  uncheck <spec> <label> untick a checked criterion (a completed spec goes to pending-verification)");
    println!("  uncheck <spec> all     untick all checked criteria");
    println!("  answer <spec> <label> <text>  write <text> as the answer to an open question (user-only, see skill)");
    println!("  unanswer <spec> <label>       remove a question's answer (user-only, see skill)");
    println!("  status <spec> <value>  set a spec's status field ({})", VALID_STATUSES.join(", "));
    println!("  attention [--scope s]  report stale ongoing/pending-verification specs (silent if none; s: all|nearest)");
    println!("  attention --hook       same report, at most once a day per project; for session hooks");
    println!("  path                   print the resolved .spox directory");
    println!("  format                 print the project's .format.md");
    println!("  init                   create .spox/ in the current directory");
    println!("  skill install          install the spox skill into .claude/skills/");
    println!("  update                 git pull and rebuild spox");
    println!("  version                print the installed version");
    println!("  help                   show this message");
}

fn main() {
    let args = apply_project_option(env::args().skip(1).collect());
    // `attention` is called from session hooks: it must stay fast, read-only
    // and quiet, so it never triggers the background self-update.
    if args.first().map(String::as_str) != Some("attention") {
        maybe_self_update();
    }

    match args.as_slice() {
        [a, flags @ ..] if a == "attention" => {
            cmd_attention(attention_args_from_flags(flags));
        }
        [a] if a == "version" || a == "--version" || a == "-V" => {
            println!("spox {}", env!("CARGO_PKG_VERSION"));
        }
        [a] if a == "init" => {
            cmd_init();
        }
        [a] if a == "update" => {
            cmd_update();
        }
        [a] if a == "path" => {
            cmd_path();
        }
        [a] if a == "format" => {
            cmd_format();
        }
        [a, b] if a == "skill" && b == "install" => {
            cmd_skill_install();
        }
        [a, b, c] if a == "check" => {
            cmd_check(b, c);
        }
        [a, b, c] if a == "uncheck" => {
            cmd_uncheck(b, c);
        }
        [a, b, c, d] if a == "answer" => {
            cmd_answer(b, c, d);
        }
        [a, b, c] if a == "unanswer" => {
            cmd_unanswer(b, c);
        }
        [a, b, c] if a == "status" => {
            cmd_set_status(b, c);
        }
        [a] if a == "status" => {
            eprintln!("usage: spox status <spec> <value>");
            print_valid_statuses();
            std::process::exit(1);
        }
        [a, flags @ ..] if a == "list" => {
            let mut show_criteria = false;
            let mut active_only = false;
            let mut show_tagline = false;
            for flag in flags {
                match flag.as_str() {
                    "-c" | "--criteria" => show_criteria = true,
                    "-a" | "--active" => active_only = true,
                    "-t" | "--tagline" => show_tagline = true,
                    _ => {
                        eprintln!("error: unexpected arguments");
                        eprintln!("run `spox help` for usage");
                        std::process::exit(1);
                    }
                }
            }
            cmd_list(show_criteria, None, active_only, show_tagline);
        }
        [a, b, c] if a == "view" && b == "--checked" => {
            cmd_view_checked(c);
        }
        [a, b, c] if a == "view" && b == "--questions" => {
            cmd_view_questions(c);
        }
        [a, b] if a == "view" => {
            cmd_view_raw(b);
        }
        [a, b, c] if a == "view" && (b == "-c" || b == "--criteria") => {
            cmd_view_criteria(c);
        }
        [a] if a == "help" || a == "--help" || a == "-h" => {
            cmd_help();
        }
        _ => {
            // Deprecated positional forms (bare `spox` and `spox <spec>`) plus error handling.
            let show_criteria = args.iter().any(|a| a == "--criteria" || a == "-c");
            let positional: Vec<&str> = args.iter()
                .filter(|a| *a != "--criteria" && *a != "-c")
                .map(|s| s.as_str())
                .collect();

            // Known commands that didn't match their arm = wrong number of arguments.
            let known_cmds = ["check", "uncheck", "answer", "unanswer", "status", "skill", "list", "view", "init", "update", "path", "format", "attention", "version", "help"];
            let first_pos = positional.first().copied();
            if positional.len() > 1 || first_pos.map(|p| known_cmds.contains(&p)).unwrap_or(false) {
                eprintln!("error: unexpected arguments");
                eprintln!("run `spox help` for usage");
                std::process::exit(1);
            }

            match first_pos {
                None => {
                    eprintln!("error: bare `spox` is no longer supported — use `spox list`");
                    std::process::exit(1);
                }
                Some(name) => {
                    if show_criteria {
                        eprintln!("error: `spox -c {}` is no longer supported — use `spox view -c {}`", name, name);
                    } else {
                        eprintln!("error: `spox {}` is no longer supported — use `spox view {}`", name, name);
                    }
                    std::process::exit(1);
                }
            }
        }
    }
}
