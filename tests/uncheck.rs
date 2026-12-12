use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const CRITERIA: &str = "- [x] one\n- [ ] two\n- [X] three\n";

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    // A project with one spec, `alpha`, with the given status and criteria.
    fn new(name: &str, status: &str, criteria: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("spox-uncheck-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("work/.spox")).unwrap();
        // A fresh last_check keeps the daily self-update (git pull + cargo
        // build of the spox repo) from running during tests.
        let cache = root.join("home/.cache/spox");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("last_check"), b"").unwrap();
        fs::write(root.join("work/.spox/.format.md"), include_str!("../format.md")).unwrap();
        let sb = Sandbox { root };
        fs::write(sb.spec_path(), spec(status, criteria)).unwrap();
        sb
    }

    fn spec_path(&self) -> PathBuf {
        self.root.join("work/.spox/alpha.md")
    }

    fn content(&self) -> String {
        fs::read_to_string(self.spec_path()).unwrap()
    }

    fn spox(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_spox"))
            .args(args)
            .current_dir(self.root.join("work"))
            .env("HOME", self.root.join("home"))
            .env_remove("SPOX_PROJECT")
            .env("SPOX_NO_GLOW", "1")
            .output()
            .unwrap()
    }

    fn read(&self) {
        assert!(self.spox(&["view", "--checked", "alpha"]).status.success());
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn spec(status: &str, criteria: &str) -> String {
    format!("status: {}\ndate: 2026-01-01\n\n# T\n\n## Acceptance criteria\n{}", status, criteria)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

// The label `view --checked` prints next to `text`.
fn label_of(view: &str, text: &str) -> String {
    let line = view.lines().find(|l| l.ends_with(&format!("] {}", text))).unwrap();
    line.split('[').nth(1).unwrap().split(']').next().unwrap().to_string()
}

#[test]
fn view_checked_lists_only_ticked_criteria() {
    let sb = Sandbox::new("view", "completed", CRITERIA);
    let view = out(&sb.spox(&["view", "--checked", "alpha"]));
    assert!(view.starts_with("alpha  completed\n"), "{}", view);
    assert!(view.contains("] one\n") && view.contains("] three\n"), "{}", view);
    assert!(!view.contains("two"), "{}", view);
}

#[test]
fn uncheck_by_label_reopens_a_completed_spec() {
    let sb = Sandbox::new("label", "completed", CRITERIA);
    let label = label_of(&out(&sb.spox(&["view", "--checked", "alpha"])), "three");
    let o = sb.spox(&["uncheck", "alpha", &label]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(
        out(&o),
        format!("unchecked: alpha [{}] — three\nstatus:  alpha → pending-verification\n", label)
    );
    assert_eq!(sb.content(), spec("pending-verification", "- [x] one\n- [ ] two\n- [ ] three\n"));
    // The label is the same once the criterion is open again.
    let open = out(&sb.spox(&["view", "-c", "alpha"]));
    assert_eq!(label_of(&open, "three"), label);
}

#[test]
fn uncheck_by_position_counts_checked_criteria_only() {
    let sb = Sandbox::new("position", "completed", CRITERIA);
    sb.read();
    assert!(sb.spox(&["uncheck", "alpha", "2"]).status.success());
    assert_eq!(sb.content(), spec("pending-verification", "- [x] one\n- [ ] two\n- [ ] three\n"));
}

#[test]
fn uncheck_all_reopens_everything() {
    let sb = Sandbox::new("all", "completed", CRITERIA);
    sb.read();
    let o = sb.spox(&["uncheck", "alpha", "all"]);
    assert_eq!(
        out(&o),
        "unchecked: alpha — all 2 checked criteria reopened\nstatus:  alpha → pending-verification\n"
    );
    assert_eq!(sb.content(), spec("pending-verification", "- [ ] one\n- [ ] two\n- [ ] three\n"));
}

#[test]
fn check_then_uncheck_steps_back_to_pending_verification() {
    let sb = Sandbox::new("roundtrip", "pending-verification", "- [ ] one\n");
    assert!(sb.spox(&["view", "-c", "alpha"]).status.success());
    assert!(sb.spox(&["check", "alpha", "all"]).status.success());
    assert_eq!(sb.content(), spec("completed", "- [x] one\n"));
    sb.read();
    assert!(sb.spox(&["uncheck", "alpha", "1"]).status.success());
    assert_eq!(sb.content(), spec("pending-verification", "- [ ] one\n"));
}

#[test]
fn other_statuses_are_left_alone() {
    for status in ["draft", "ongoing", "pending-verification", "discarded"] {
        for selector in ["1", "all"] {
            let sb = Sandbox::new(&format!("keep-{}-{}", status, selector), status, "- [x] one\n");
            sb.read();
            let o = sb.spox(&["uncheck", "alpha", selector]);
            assert!(o.status.success(), "{}", err(&o));
            assert!(!out(&o).contains("status:"), "{}", out(&o));
            assert_eq!(sb.content(), spec(status, "- [ ] one\n"));
        }
    }
}

#[test]
fn uncheck_all_with_nothing_ticked_changes_nothing() {
    let sb = Sandbox::new("none", "completed", "- [ ] one\n");
    sb.read();
    let o = sb.spox(&["uncheck", "alpha", "all"]);
    assert!(o.status.success());
    assert_eq!(out(&o), "alpha: no checked criteria\n");
    assert_eq!(sb.content(), spec("completed", "- [ ] one\n"));
}

#[test]
fn uncheck_requires_a_fresh_read() {
    let sb = Sandbox::new("guard", "completed", CRITERIA);
    let unread = sb.spox(&["uncheck", "alpha", "1"]);
    assert!(!unread.status.success());
    assert!(err(&unread).contains("has not been read yet"), "{}", err(&unread));
    assert_eq!(sb.content(), spec("completed", CRITERIA));

    sb.read();
    std::thread::sleep(std::time::Duration::from_millis(20));
    let edited = spec("completed", "- [x] one\n");
    fs::write(sb.spec_path(), &edited).unwrap();
    let stale = sb.spox(&["uncheck", "alpha", "1"]);
    assert!(!stale.status.success());
    assert!(err(&stale).contains("has changed since you last read it"), "{}", err(&stale));
    assert_eq!(sb.content(), edited);

    // A write uses up the read, so the next one needs a new read.
    sb.read();
    assert!(sb.spox(&["uncheck", "alpha", "1"]).status.success());
    assert!(!sb.spox(&["uncheck", "alpha", "all"]).status.success());
}

#[test]
fn bad_selectors_leave_the_file_unchanged() {
    let sb = Sandbox::new("bad", "completed", CRITERIA);
    sb.read();
    let open_label = label_of(&out(&sb.spox(&["view", "-c", "alpha"])), "two");
    for (selector, message) in [
        (open_label.as_str(), "no checked criterion with label"),
        ("3", "has 2 checked criterion/criteria"),
        ("0", "index starts at 1"),
        ("nope", "must be a 4-char hex label"),
    ] {
        let o = sb.spox(&["uncheck", "alpha", selector]);
        assert!(!o.status.success(), "{}", selector);
        assert!(err(&o).contains(message), "{}: {}", selector, err(&o));
        assert_eq!(sb.content(), spec("completed", CRITERIA));
    }
}

#[test]
fn shared_label_needs_a_position() {
    let criteria = "- [x] same\n- [x] same\n";
    let sb = Sandbox::new("collision", "completed", criteria);
    let view = out(&sb.spox(&["view", "--checked", "alpha"]));
    let label = label_of(&view, "same");
    let o = sb.spox(&["uncheck", "alpha", &label]);
    assert!(!o.status.success());
    assert!(err(&o).contains("matches 2 criteria"), "{}", err(&o));
    assert_eq!(sb.content(), spec("completed", criteria));
    assert!(sb.spox(&["uncheck", "alpha", "2"]).status.success());
    assert_eq!(sb.content(), spec("pending-verification", "- [x] same\n- [ ] same\n"));
}

#[test]
fn wrong_argument_count_is_a_usage_error() {
    let sb = Sandbox::new("usage", "completed", CRITERIA);
    for args in [&["uncheck"][..], &["uncheck", "alpha"][..]] {
        let o = sb.spox(args);
        assert!(!o.status.success());
        assert!(err(&o).contains("unexpected arguments"), "{}", err(&o));
    }
}

#[test]
fn init_and_skill_install_allow_uncheck() {
    let sb = Sandbox::new("perms", "draft", CRITERIA);
    let fresh = sb.root.join("work/fresh");
    fs::create_dir_all(fresh.join(".git")).unwrap();
    let settings = fresh.join(".claude/settings.local.json");
    let dir = fresh.to_str().unwrap().to_string();

    assert!(sb.spox(&["-C", &dir, "init"]).status.success());
    assert!(fs::read_to_string(&settings).unwrap().contains("\"Bash(spox uncheck *)\""));

    fs::remove_file(&settings).unwrap();
    assert!(sb.spox(&["-C", &dir, "skill", "install"]).status.success());
    let installed = fs::read_to_string(&settings).unwrap();
    assert!(installed.contains("\"Bash(spox uncheck *)\""));
    assert!(installed.contains("\"Bash(spox -C * uncheck *)\""));
}
