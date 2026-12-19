use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Sandbox {
    root: PathBuf,
}

impl Sandbox {
    // A project with one spec, `alpha`, whose body is `body` (inserted after the title).
    fn new(name: &str, body: &str) -> Sandbox {
        let root = std::env::temp_dir().join(format!("spox-answer-{}-{}", std::process::id(), name));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("work/.spox")).unwrap();
        // A fresh last_check keeps the daily self-update (git pull + cargo
        // build of the spox repo) from running during tests.
        let cache = root.join("home/.cache/spox");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("last_check"), b"").unwrap();
        fs::write(root.join("work/.spox/.format.md"), include_str!("../format.md")).unwrap();
        let sb = Sandbox { root };
        fs::write(sb.spec_path(), spec(body)).unwrap();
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
        assert!(self.spox(&["view", "--questions", "alpha"]).status.success());
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn spec(body: &str) -> String {
    format!("status: draft\ndate: 2026-01-01\n\n# T\n\n{}", body)
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn err(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

// The label `view --questions` prints next to the first line of `text`.
fn label_of(view: &str, text: &str) -> String {
    let line = view.lines().find(|l| l.contains(&format!("] {}", text))).unwrap();
    line.split('[').nth(1).unwrap().split(']').next().unwrap().to_string()
}

const ONE_QUESTION: &str = "## Open questions\n- one?\n\n## Notes\n- x\n";
const TWO_QUESTIONS: &str = "## Open questions\n- one?\n- two?\n\n## Notes\n- x\n";

#[test]
fn view_questions_lists_labelled_questions() {
    let sb = Sandbox::new("view", TWO_QUESTIONS);
    let view = out(&sb.spox(&["view", "--questions", "alpha"]));
    assert!(view.starts_with("alpha  draft\n"), "{}", view);
    assert!(view.contains("] one?") && view.contains("] two?"), "{}", view);
}

#[test]
fn view_questions_with_none_prints_placeholder() {
    let sb = Sandbox::new("none", "## Open questions\n- None\n\n## Notes\n- x\n");
    let view = out(&sb.spox(&["view", "--questions", "alpha"]));
    assert!(view.contains("no open questions"), "{}", view);
}

#[test]
fn answer_writes_indented_answer_line_and_nothing_else_changes() {
    let sb = Sandbox::new("basic", ONE_QUESTION);
    sb.read();
    let o = sb.spox(&["answer", "alpha", "1", "as recommended"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(
        sb.content(),
        spec("## Open questions\n- one?\n  Answer: as recommended\n\n## Notes\n- x\n")
    );
}

#[test]
fn answer_by_label_matches_position() {
    let sb = Sandbox::new("label", TWO_QUESTIONS);
    let view = out(&sb.spox(&["view", "--questions", "alpha"]));
    let label = label_of(&view, "two?");
    let o = sb.spox(&["answer", "alpha", &label, "yes"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(
        sb.content(),
        spec("## Open questions\n- one?\n- two?\n  Answer: yes\n\n## Notes\n- x\n")
    );
}

#[test]
fn label_is_stable_across_answering_and_other_questions_changing() {
    let sb = Sandbox::new("stable", TWO_QUESTIONS);
    let before = out(&sb.spox(&["view", "--questions", "alpha"]));
    let label = label_of(&before, "one?");
    assert!(sb.spox(&["answer", "alpha", &label, "yes"]).status.success());
    let after = out(&sb.spox(&["view", "--questions", "alpha"]));
    assert_eq!(label_of(&after, "one?"), label);
}

#[test]
fn answering_an_answered_question_replaces_the_answer() {
    let sb = Sandbox::new("replace", ONE_QUESTION);
    sb.read();
    assert!(sb.spox(&["answer", "alpha", "1", "first"]).status.success());
    sb.read();
    let o = sb.spox(&["answer", "alpha", "1", "second"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(
        sb.content(),
        spec("## Open questions\n- one?\n  Answer: second\n\n## Notes\n- x\n")
    );
}

#[test]
fn unanswer_restores_the_file_exactly() {
    let sb = Sandbox::new("roundtrip", TWO_QUESTIONS);
    let original = sb.content();
    sb.read();
    assert!(sb.spox(&["answer", "alpha", "2", "as recommended"]).status.success());
    sb.read();
    let o = sb.spox(&["unanswer", "alpha", "2"]);
    assert!(o.status.success(), "{}", err(&o));
    assert_eq!(sb.content(), original);
}

#[test]
fn unanswer_with_no_answer_is_a_quiet_no_op() {
    let sb = Sandbox::new("noop", ONE_QUESTION);
    sb.read();
    let o = sb.spox(&["unanswer", "alpha", "1"]);
    assert!(o.status.success(), "{}", err(&o));
    assert!(out(&o).contains("no answer to remove"), "{}", out(&o));
    assert_eq!(sb.content(), spec(ONE_QUESTION));
}

#[test]
fn multiline_answer_indents_further_lines_and_drops_blanks() {
    let sb = Sandbox::new("multiline", ONE_QUESTION);
    sb.read();
    let o = sb.spox(&["answer", "alpha", "1", "first line\n\nsecond line"]);
    assert!(o.status.success(), "{}", err(&o));
    let content = sb.content();
    assert!(content.contains("  Answer: first line\n"), "{}", content);
    assert!(content.contains("    second line\n"), "{}", content);
    // No line of the answer reads as a criterion, a question, a heading or the status line.
    assert!(!content.contains("\n- [ ]"));
    assert_eq!(content.lines().filter(|l| l.starts_with('#')).count(), 3);
}

#[test]
fn answer_and_unanswer_also_take_a_position_number() {
    let sb = Sandbox::new("position", TWO_QUESTIONS);
    sb.read();
    assert!(sb.spox(&["answer", "alpha", "2", "yes"]).status.success());
    sb.read();
    assert!(sb.spox(&["unanswer", "alpha", "2"]).status.success());
    assert_eq!(sb.content(), spec(TWO_QUESTIONS));
}

#[test]
fn answer_requires_a_fresh_read() {
    let sb = Sandbox::new("guard-missing", ONE_QUESTION);
    let unread = sb.spox(&["answer", "alpha", "1", "yes"]);
    assert!(!unread.status.success());
    assert!(err(&unread).contains("has not been read yet"), "{}", err(&unread));
    assert_eq!(sb.content(), spec(ONE_QUESTION));

    sb.read();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(sb.spec_path(), spec(ONE_QUESTION)).unwrap();
    let stale = sb.spox(&["answer", "alpha", "1", "yes"]);
    assert!(!stale.status.success());
    assert!(err(&stale).contains("has changed since you last read it"), "{}", err(&stale));
    assert_eq!(sb.content(), spec(ONE_QUESTION));
}

#[test]
fn unanswer_requires_a_fresh_read() {
    let sb = Sandbox::new("guard-unanswer", ONE_QUESTION);
    let unread = sb.spox(&["unanswer", "alpha", "1"]);
    assert!(!unread.status.success());
    assert!(err(&unread).contains("has not been read yet"), "{}", err(&unread));
}

#[test]
fn bad_selectors_leave_the_file_unchanged() {
    let sb = Sandbox::new("bad", TWO_QUESTIONS);
    sb.read();
    for (selector, message) in [
        ("aaaa", "no question with label"),
        ("3", "has 2 open question"),
        ("0", "index starts at 1"),
        ("nope", "must be a 4-char hex label"),
    ] {
        let o = sb.spox(&["answer", "alpha", selector, "yes"]);
        assert!(!o.status.success(), "{}", selector);
        assert!(err(&o).contains(message), "{}: {}", selector, err(&o));
        assert_eq!(sb.content(), spec(TWO_QUESTIONS));
    }
}

#[test]
fn shared_label_needs_a_position() {
    let body = "## Open questions\n- same?\n- same?\n\n## Notes\n- x\n";
    let sb = Sandbox::new("collision", body);
    let view = out(&sb.spox(&["view", "--questions", "alpha"]));
    let label = label_of(&view, "same?");
    let o = sb.spox(&["answer", "alpha", &label, "yes"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("matches 2 questions"), "{}", err(&o));
    assert_eq!(sb.content(), spec(body));
    assert!(sb.spox(&["answer", "alpha", "2", "yes"]).status.success());
}

#[test]
fn empty_answer_is_rejected() {
    let sb = Sandbox::new("empty", ONE_QUESTION);
    sb.read();
    for text in ["", "   ", "\n\n"] {
        let o = sb.spox(&["answer", "alpha", "1", text]);
        assert!(!o.status.success());
        assert!(err(&o).contains("must not be empty"), "{}", err(&o));
        assert_eq!(sb.content(), spec(ONE_QUESTION));
    }
}

#[test]
fn answer_with_a_code_fence_line_is_rejected() {
    let sb = Sandbox::new("fence", ONE_QUESTION);
    sb.read();
    let o = sb.spox(&["answer", "alpha", "1", "before\n```\nafter"]);
    assert!(!o.status.success());
    assert!(err(&o).contains("code fence"), "{}", err(&o));
    assert_eq!(sb.content(), spec(ONE_QUESTION));
}

#[test]
fn indented_lines_under_a_question_belong_to_it() {
    let body = "## Open questions\n- a question that\n  wraps onto a second line?\n- another one?\n\n## Notes\n- x\n";
    let sb = Sandbox::new("indented", body);
    let view = out(&sb.spox(&["view", "--questions", "alpha"]));
    // The wrapped continuation is part of the first question, not a second one.
    assert_eq!(view.lines().filter(|l| l.trim_start().starts_with('┣') || l.trim_start().starts_with('┗')).count(), 2);
    assert!(sb.spox(&["answer", "alpha", "1", "ok"]).status.success());
    assert_eq!(
        sb.content(),
        spec("## Open questions\n- a question that\n  wraps onto a second line?\n  Answer: ok\n- another one?\n\n## Notes\n- x\n")
    );
}

#[test]
fn only_a_heading_containing_open_question_counts() {
    let body = "## Something else\n- not a question\n\n## Open questions\n- one?\n\n## Notes\n- x\n";
    let sb = Sandbox::new("heading", body);
    let view = out(&sb.spox(&["view", "--questions", "alpha"]));
    assert!(!view.contains("not a question"), "{}", view);
    assert!(view.contains("] one?"), "{}", view);
}

#[test]
fn init_and_skill_install_do_not_allow_answer_or_unanswer() {
    let sb = Sandbox::new("perms", ONE_QUESTION);
    let fresh = sb.root.join("work/fresh");
    fs::create_dir_all(fresh.join(".git")).unwrap();
    let settings = fresh.join(".claude/settings.local.json");
    let dir = fresh.to_str().unwrap().to_string();

    assert!(sb.spox(&["-C", &dir, "init"]).status.success());
    let installed: serde_json::Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    let allow = installed["permissions"]["allow"].as_array().cloned().unwrap_or_default();
    assert!(allow.iter().all(|v| !v.as_str().unwrap_or("").contains("answer")), "{:?}", allow);

    fs::remove_file(&settings).unwrap();
    assert!(sb.spox(&["-C", &dir, "skill", "install"]).status.success());
    let installed: serde_json::Value = serde_json::from_str(&fs::read_to_string(&settings).unwrap()).unwrap();
    let allow = installed["permissions"]["allow"].as_array().cloned().unwrap_or_default();
    assert!(allow.iter().all(|v| !v.as_str().unwrap_or("").contains("answer")), "{:?}", allow);
}

#[test]
fn wrong_argument_count_is_a_usage_error() {
    let sb = Sandbox::new("usage", ONE_QUESTION);
    for args in [&["answer", "alpha"][..], &["answer", "alpha", "1"][..], &["unanswer"][..], &["unanswer", "alpha"][..]] {
        let o = sb.spox(args);
        assert!(!o.status.success(), "{:?}", args);
        assert!(err(&o).contains("unexpected arguments"), "{:?}: {}", args, err(&o));
    }
}
