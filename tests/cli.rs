//! The `suggest` binary's command line: `query`, `init bash`, `--version`.
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_suggest");

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("suggest-cli-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn query(hist: &Path, prefix: Option<&str>) -> Output {
    let mut c = Command::new(BIN);
    c.arg("query").arg(hist).env_remove("SUGGEST_PREFIX");
    if let Some(p) = prefix {
        c.env("SUGGEST_PREFIX", p);
    }
    c.output().unwrap()
}

#[test]
fn query_reads_prefix_from_env_and_prints_bare_suffix() {
    let d = tmpdir("env");
    let h = d.join("hist");
    std::fs::write(&h, "ls\ngit status\ngit stash\ngit status\n").unwrap();
    let o = query(&h, Some("git st"));
    assert!(o.status.success());
    assert_eq!(o.stdout, b"atus", "no trailing newline, most frequent wins");
}

#[test]
fn query_without_prefix_prints_nothing() {
    let d = tmpdir("noprefix");
    let h = d.join("hist");
    std::fs::write(&h, "git status\n").unwrap();
    for p in [None, Some("")] {
        let o = query(&h, p);
        assert!(o.status.success());
        assert!(o.stdout.is_empty());
    }
}

#[test]
fn query_refuses_prefix_in_argv() {
    let d = tmpdir("argv");
    let h = d.join("hist");
    std::fs::write(&h, "git status\n").unwrap();
    let o = Command::new(BIN).arg("query").arg(&h).arg("git s").output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    assert!(String::from_utf8_lossy(&o.stderr).contains("SUGGEST_PREFIX=<PREFIX> suggest query <HISTFILE>"));
}

#[test]
fn query_missing_or_special_histfile_is_silent() {
    for h in ["/nonexistent/hist", "/dev/zero", "/dev/null"] {
        let o = query(Path::new(h), Some("git"));
        assert!(o.status.success(), "{h}");
        assert!(o.stdout.is_empty(), "{h}");
    }
}

#[test]
fn query_cuts_ghost_at_control_chars() {
    let d = tmpdir("ctl");
    let h = d.join("hist");
    std::fs::write(&h, b"echo a\x1b]0;pwned\x07b\necho c\xc2\x9b31m\nprintf x\ty\n").unwrap();
    assert_eq!(query(&h, Some("echo a")).stdout, b"");
    assert_eq!(query(&h, Some("echo ")).stdout, b"c", "newest match, cut before U+009B");
    assert_eq!(query(&h, Some("printf ")).stdout, b"x");
}

#[test]
fn query_skips_histtimeformat_timestamps() {
    let d = tmpdir("ts");
    let h = d.join("hist");
    std::fs::write(&h, "#1700000000\nmake test\n#1700000001\nmake build\n").unwrap();
    assert_eq!(query(&h, Some("make ")).stdout, b"build");
    assert_eq!(query(&h, Some("#17")).stdout, b"");
}

#[test]
fn query_uses_only_the_last_mebibyte() {
    let d = tmpdir("tail");
    let h = d.join("hist");
    let mut data = String::from("old-only-command\n");
    data.push_str(&"filler line padding padding\n".repeat(50_000)); // ~1.4 MB
    std::fs::write(&h, data).unwrap();
    assert_eq!(query(&h, Some("old-")).stdout, b"");
    assert_eq!(query(&h, Some("filler ")).stdout, b"line padding padding");
}

#[test]
fn init_bash_embeds_quoted_binary_path() {
    // A path with a space and a single quote must survive the round trip through bash.
    // Hard link, not copy: a copy's write fd can leak into a child another test thread
    // forks meanwhile, and exec then fails with ETXTBSY. Same filesystem as the binary.
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("cli-{}/it's a dir", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let exe = d.join("suggest");
    std::fs::hard_link(BIN, &exe).unwrap();
    let o = Command::new(&exe).args(["init", "bash"]).output().unwrap();
    assert!(o.status.success());
    let script = String::from_utf8(o.stdout).unwrap();
    assert!(!script.contains("__SUGGEST_BIN__"));
    let o = Command::new("bash")
        .args(["--norc", "--noprofile", "-c", r#"eval "$1"; printf %s "$__suggest_bin""#, "_", &script])
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(Path::new(std::str::from_utf8(&o.stdout).unwrap()), exe.canonicalize().unwrap());
}

#[test]
fn init_bash_parses() {
    let o = Command::new(BIN).args(["init", "bash"]).output().unwrap();
    let mut c = Command::new("bash").args(["--norc", "-n"]).stdin(std::process::Stdio::piped()).spawn().unwrap();
    use std::io::Write;
    c.stdin.take().unwrap().write_all(&o.stdout).unwrap();
    assert!(c.wait().unwrap().success());
}

#[test]
fn version_matches_cargo() {
    let o = Command::new(BIN).arg("--version").output().unwrap();
    assert_eq!(String::from_utf8(o.stdout).unwrap(), format!("suggest {}\n", env!("CARGO_PKG_VERSION")));
}

#[test]
fn unknown_usage_exits_2() {
    for args in [&[][..], &["init", "zsh"][..], &["query"][..]] {
        let o = Command::new(BIN).args(args).output().unwrap();
        assert_eq!(o.status.code(), Some(2), "{args:?}");
    }
}
