//! The bash side (init.bash): key handlers driven directly, and shell integration set up
//! the way `eval "$(suggest init bash)"` does it.
use std::path::PathBuf;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_suggest");

fn tmpdir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("suggest-shell-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// Run `body` in a non-interactive bash that has loaded init.bash, as if bash were reading
/// a command line at prompt `$ `. `bind` is stubbed (it needs readline); the PTY tests cover
/// real bindings. Returns (stdout, what the handlers drew on the terminal).
/// Helpers: `keys STR` types STR; `state` prints LINE|POINT|GHOST.
fn handlers(name: &str, hist: &[u8], body: &str) -> (String, String) {
    let d = tmpdir(name);
    std::fs::write(d.join("hist"), hist).unwrap();
    let script = format!(
        r#"
bind() {{ :; }}
eval "$("$SUGGEST_TEST_BIN" init bash)"
PS1='$ ' COLUMNS=${{COLUMNS:-80}} HISTFILE=$DIR/hist
__suggest_live=1 READLINE_LINE= READLINE_POINT=0
keys() {{ local i h; for ((i = 0; i < ${{#1}}; i++)); do printf -v h %x "'${{1:i:1}}"; __suggest_insert "$h"; done; }}
state() {{ printf '%s|%s|%s\n' "$READLINE_LINE" "$READLINE_POINT" "$__suggest_ghost"; }}
{body}
"#
    );
    let o = Command::new("bash")
        .args(["--norc", "--noprofile", "-c", &script])
        .env("SUGGEST_TEST_BIN", BIN)
        .env("DIR", &d)
        .env_remove("COLUMNS")
        .output()
        .unwrap();
    assert!(o.status.success(), "bash failed: {}", String::from_utf8_lossy(&o.stderr));
    (String::from_utf8(o.stdout).unwrap(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[test]
fn typing_shows_grey_ghost() {
    let (out, term) = handlers("type", b"ls\ngit status\n", "keys 'git s'; state");
    assert_eq!(out, "git s|5|tatus\n");
    assert!(term.contains("\r$ git s\x1b7\x1b[90mtatus\x1b[0m\x1b[K\x1b8"), "{term:?}");
    assert!(term.starts_with("\x1b[?2026h") && term.ends_with("\x1b[?2026l"), "synchronized: {term:?}");
}

#[test]
fn right_end_and_ctrl_e_accept_whole_ghost() {
    for how in ["char", "eol"] {
        let (out, _) = handlers(how, b"git status\n", &format!("keys 'git s'; __suggest_forward {how}; state"));
        assert_eq!(out, "git status|10|\n", "{how}");
    }
}

#[test]
fn alt_f_accepts_one_word_and_suggests_the_rest() {
    let (out, _) = handlers("word", b"git commit -m wip\n", "keys 'git c'; __suggest_forward word; state");
    assert_eq!(out, "git commit|10| -m wip\n");
}

#[test]
fn movement_without_ghost_still_moves() {
    let body = "READLINE_LINE='ab cd' READLINE_POINT=0
__suggest_forward char; state
__suggest_forward word; state
__suggest_forward eol; state";
    let (out, _) = handlers("move", b"", body);
    assert_eq!(out, "ab cd|1|\nab cd|2|\nab cd|5|\n");
}

#[test]
fn no_ghost_when_cursor_is_not_at_end() {
    let (out, _) = handlers("mid", b"git status\n", "keys 'git s'; READLINE_POINT=2; __suggest_render; state");
    assert_eq!(out, "git s|2|\n");
}

#[test]
fn backspace_requeries() {
    let (out, _) = handlers("bs", b"git log\n", "keys 'git lx'; state; __suggest_backspace; state");
    assert_eq!(out, "git lx|6|\ngit l|5|og\n");
}

#[test]
fn ghost_is_cut_to_fit_the_row() {
    // 12 columns: "$ " + "git s" leaves 5, one kept free for the cursor.
    let (out, _) = handlers("narrow", b"git status\n", "COLUMNS=12; keys 'git s'; state");
    assert_eq!(out, "git s|5|tatu\n");
    // Line wraps: no ghost, nothing held, bash redraws itself.
    let (out, _) = handlers("wrap", b"git status\n", r#"COLUMNS=6; keys 'git s'; state; echo "held=$__suggest_tty""#);
    assert_eq!(out, "git s|5|\nheld=\n");
}

#[test]
fn ghost_stops_at_control_chars_from_history() {
    let (out, term) = handlers("ctl", b"echo hi\x1b]0;pwned\x07 there\n", "keys 'echo h'; state");
    assert_eq!(out, "echo h|6|i\n");
    assert!(!term.contains("pwned"), "{term:?}");
}

#[test]
fn typed_line_is_passed_in_env_not_argv() {
    let body = r#"
cat >"$DIR/stub" <<'EOF'
#!/bin/bash
printf '%s\n' "$#" "$*" "$SUGGEST_PREFIX" >"$DIR/call"
EOF
chmod +x "$DIR/stub"
__suggest_bin=$DIR/stub
keys ' export TOKEN=hunter2'
cat "$DIR/call""#;
    let (out, _) = handlers("env", b"", body);
    let hist = tmpdir("env").join("hist");
    assert_eq!(out, format!("2\nquery {}\n export TOKEN=hunter2\n", hist.display()));
}

#[test]
fn histfile_defaults_to_bash_history() {
    let body = r#"HOME=$DIR; mv "$DIR/hist" "$DIR/.bash_history"; unset HISTFILE; keys 'make t'; state"#;
    let (out, _) = handlers("default", b"make test\n", body);
    assert_eq!(out, "make t|6|est\n");
}

#[test]
fn inactive_outside_command_line() {
    // `read -e` inside a command: PS0 cleared __suggest_live; plain readline behaviour.
    let (out, term) = handlers("reade", b"git status\n", "__suggest_live=0; keys 'git s'; state");
    assert_eq!(out, "git s|5|\n");
    assert!(term.is_empty(), "{term:?}");
}

#[test]
fn other_keys_drop_ghost_and_release_terminal() {
    let body = r#"keys 'git s'; echo "held=${__suggest_tty:+yes}"; __suggest_clear; state; echo "held=$__suggest_tty""#;
    let (out, _) = handlers("clear", b"git status\n", body);
    assert_eq!(out, "held=yes\ngit s|5|\nheld=\n");
}

/// Run `body` in an interactive bash (no tty) after `pre`, so init.bash registers itself.
fn interactive(pre: &str, body: &str) -> String {
    let script = format!("{pre}\n{body}");
    let o = Command::new("bash")
        .args(["--norc", "--noprofile", "-i", "-c", &script])
        .env("SUGGEST_TEST_BIN", BIN)
        .env("INPUTRC", "/dev/null")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(o.status.success(), "bash failed: {}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8(o.stdout).unwrap()
}

const LOAD: &str = r#"eval "$("$SUGGEST_TEST_BIN" init bash)""#;

#[test]
fn prompt_command_string_appended_once() {
    let out = interactive(
        &format!("PROMPT_COMMAND='theme_precmd'\n{LOAD}\n{LOAD}"),
        r#"printf '%s' "$PROMPT_COMMAND""#,
    );
    assert_eq!(out, "theme_precmd\n__suggest_precmd \"${__suggest_ready:-$(trap -p DEBUG)}\"");
}

#[test]
fn prompt_command_array_appended_once() {
    let out = interactive(
        &format!("PROMPT_COMMAND=(a b)\n{LOAD}\n{LOAD}"),
        r#"printf '%s\n' "${#PROMPT_COMMAND[@]}" "${PROMPT_COMMAND[0]}" "${PROMPT_COMMAND[2]%% *}""#,
    );
    assert_eq!(out, "3\na\n__suggest_precmd\n");
}

#[test]
fn first_prompt_binds_keys_and_keeps_others_restorable() {
    // bind -X prints `"k" "cmd"` on bash 5.3 and `"k": "cmd"` on 5.2: compare without the colon.
    let out = interactive(
        &format!("bind -x '\"\\C-r\": my_search'\n{LOAD}"),
        r#"__suggest_precmd ""
nocolon() { sed -E 's/^("([^"\\]|\\.)*"):? /\1 /'; }
bind -X | grep -E '^"(a|\\C-\?|\\C-f|\\ef|\\C-x\\C-s!)"' | nocolon | sort
printf 'guard %s\n' "${__suggest_guards[@]}" | grep -F '"\C-r"'
printf '%s\n' "${__suggest_xorigs[@]}" | nocolon | sed 's/^/xorig /'
bind -v | grep -E 'bind-tty-special-chars|convert-meta'"#,
    );
    assert_eq!(
        out,
        concat!(
            "\"\\C-?\" \"__suggest_backspace\"\n",
            "\"\\C-f\" \"__suggest_forward char\"\n",
            "\"\\C-x\\C-s!\" \"__suggest_clear\"\n",
            "\"\\ef\" \"__suggest_forward word\"\n",
            "\"a\" \"__suggest_insert 61\"\n",
            "guard \"\\C-r\": \"\\C-x\\C-s!\\C-r\"\n",
            "xorig \"\\C-r\" \"my_search\"\n",
            "set bind-tty-special-chars off\n",
            "set convert-meta off\n",
        )
    );
}

#[test]
fn other_tools_bind_x_keys_parsed_in_both_bash_formats() {
    // bash 5.2 prints `"k": "cmd"`, 5.3 `"k" "cmd"`; quotes inside the command are escaped.
    let body = r#"
bind() {
  [[ $* == '-m emacs -X' ]] && printf '%s\n' '"\C-r": "fzf_history"' '"\C-t" "say \"a\": \"b\""' \
    '"\ex": "__suggest_insert 78"'
  return 0
}
__suggest_setup ""
printf 'g %s\n' "${__suggest_guards[@]}"
printf 'x %s\n' "${__suggest_xorigs[@]}""#;
    let (out, _) = handlers("xformats", b"", body);
    assert_eq!(
        out,
        concat!(
            "g \"\\C-r\": \"\\C-x\\C-s!\\C-r\"\n",
            "g \"\\C-t\": \"\\C-x\\C-s!\\C-t\"\n",
            "x \"\\C-r\": \"fzf_history\"\n",
            "x \"\\C-t\" \"say \\\"a\\\": \\\"b\\\"\"\n",
        )
    );
}

#[test]
fn debug_trap_skips_key_handlers() {
    // READLINE_POINT is set only while a `bind -x` handler runs.
    let out = interactive(
        &format!("trap 'n=$((n + 1))' DEBUG\n{LOAD}\n__suggest_wrap_debug \"$(trap -p DEBUG)\""),
        r#"n=0; true; true; a=$n
READLINE_POINT=0; n=0; true; true; b=$n
unset READLINE_POINT; trap - DEBUG
echo "$a $b"
trap -p DEBUG"#,
    );
    // Before a command the original trap runs (it saw n=0, true, true); in a handler, never.
    assert_eq!(out, "3 0\n");
}
