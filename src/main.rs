//! `suggest`: history-based ghost-text suggestions for bash.
use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::Path;

const TAIL_BYTES: u64 = 1 << 20;
const DECAY: f64 = 0.99;
const INIT_BASH: &str = include_str!("init.bash");

/// Read at most the last `limit` bytes of a regular file; a truncated read drops the
/// partial first line. Anything else (FIFO, device) is refused before opening, as opening
/// or reading it could block or never end.
fn read_tail(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let len = meta.len();
    let mut f = File::open(path).ok()?;
    let mut buf = Vec::new();
    if len > limit {
        f.seek(SeekFrom::Start(len - limit)).ok()?;
        f.take(limit).read_to_end(&mut buf).ok()?;
        let cut = buf.iter().position(|&b| b == b'\n').map_or(buf.len(), |i| i + 1);
        buf.drain(..cut);
    } else {
        f.take(limit).read_to_end(&mut buf).ok()?;
    }
    Some(buf)
}

/// `#` followed only by digits: a HISTTIMEFORMAT timestamp line.
fn is_timestamp(line: &[u8]) -> bool {
    line.len() > 1 && line[0] == b'#' && line[1..].iter().all(u8::is_ascii_digit)
}

/// Offset of the last newline in `d`.
#[cfg(target_os = "linux")]
fn last_newline(d: &[u8]) -> Option<usize> {
    extern "C" {
        fn memrchr(s: *const u8, c: i32, n: usize) -> *const u8;
    }
    // SAFETY: memrchr reads only the d.len() bytes at d and returns a pointer into them or null.
    let hit = unsafe { memrchr(d.as_ptr(), i32::from(b'\n'), d.len()) };
    (!hit.is_null()).then(|| hit as usize - d.as_ptr() as usize)
}

/// macOS's libc has no memrchr.
#[cfg(not(target_os = "linux"))]
fn last_newline(d: &[u8]) -> Option<usize> {
    d.iter().rposition(|&b| b == b'\n')
}

/// `data.rsplit(|&b| b == b'\n')`, but searching with libc's vectorised memrchr on Linux.
fn lines_rev(data: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = Some(data);
    std::iter::from_fn(move || {
        let d = rest?;
        let Some(at) = last_newline(d) else {
            rest = None;
            return Some(d);
        };
        rest = Some(&d[..at]);
        Some(&d[at + 1..])
    })
}

/// Best completion suffix for `prefix`, scoring each unique line by sum of DECAY^age.
fn best_suffix<'a>(data: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    if prefix.is_empty() {
        return None;
    }
    // line -> (score, age of newest occurrence)
    let mut scores: HashMap<&[u8], (f64, usize)> = HashMap::new();
    let (mut weight, mut age) = (1.0_f64, 0_usize);
    for raw in lines_rev(data) {
        let line = raw.strip_suffix(b"\r").unwrap_or(raw);
        if line.is_empty() || is_timestamp(line) {
            continue;
        }
        if line.len() > prefix.len() && line.starts_with(prefix) {
            scores.entry(line).or_insert((0.0, age)).0 += weight;
        }
        weight *= DECAY;
        age += 1;
    }
    scores
        .into_iter()
        .max_by(|(_, (sa, aa)), (_, (sb, ab))| sa.total_cmp(sb).then(ab.cmp(aa)))
        .map(|(line, _)| &line[prefix.len()..])
}

/// `s` up to its first control character: C0, DEL, or C1 (as UTF-8 U+0080..U+009F or as a
/// raw 8-bit byte), so history can't put terminal escape sequences in the ghost whatever
/// the shell's locale. Other invalid UTF-8 (Latin-1 text) is kept.
fn printable(s: &[u8]) -> &[u8] {
    let mut end = 0;
    for chunk in s.utf8_chunks() {
        let valid = chunk.valid();
        if let Some((i, _)) = valid.char_indices().find(|(_, c)| c.is_control()) {
            return &s[..end + i];
        }
        end += valid.len();
        let invalid = chunk.invalid();
        if invalid.iter().any(|b| (0x80..0xa0).contains(b)) {
            return &s[..end];
        }
        end += invalid.len();
    }
    s
}

fn shell_quote(s: &[u8]) -> Vec<u8> {
    let mut out = vec![b'\''];
    for &b in s {
        if b == b'\'' {
            out.extend_from_slice(b"'\\''");
        } else {
            out.push(b);
        }
    }
    out.push(b'\'');
    out
}

fn main() {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    let mut out = std::io::stdout().lock();
    match args.iter().map(|a| a.as_bytes()).collect::<Vec<_>>().as_slice() {
        // The prefix comes from the environment, not argv, which other users can read.
        [b"query", hist] => {
            let prefix = std::env::var_os("SUGGEST_PREFIX").unwrap_or_default();
            if let Some(data) = read_tail(Path::new(OsStr::from_bytes(hist)), TAIL_BYTES) {
                if let Some(s) = best_suffix(&data, prefix.as_bytes()) {
                    let _ = out.write_all(printable(s));
                }
            }
        }
        [b"init", b"bash"] => {
            let exe = std::env::current_exe().map(|p| p.into_os_string().into_vec()).unwrap_or_default();
            let quoted = shell_quote(&exe);
            let script = INIT_BASH.as_bytes();
            let key = b"__SUGGEST_BIN__";
            let mut i = 0;
            while i < script.len() {
                if script[i..].starts_with(key) {
                    let _ = out.write_all(&quoted);
                    i += key.len();
                } else {
                    let _ = out.write_all(&script[i..=i]);
                    i += 1;
                }
            }
        }
        [b"--version"] => {
            let _ = writeln!(out, "suggest {}", env!("CARGO_PKG_VERSION"));
        }
        _ => {
            eprintln!("usage: SUGGEST_PREFIX=<PREFIX> suggest query <HISTFILE>\n       suggest init bash\n       suggest --version");
            std::process::exit(2);
        }
    }
    let _ = out.flush();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q<'a>(d: &'a str, p: &str) -> Option<&'a [u8]> {
        best_suffix(d.as_bytes(), p.as_bytes())
    }

    #[test]
    fn prefix_match() {
        assert_eq!(q("ls\ngit status\necho hi\n", "git"), Some(&b" status"[..]));
        assert_eq!(q("ls\n", "git"), None);
        assert_eq!(q("git status\n", ""), None);
    }

    #[test]
    fn exact_equal_excluded() {
        assert_eq!(q("git\n", "git"), None);
        assert_eq!(q("git\ngit s\n", "git"), Some(&b" s"[..]));
    }

    #[test]
    fn frequency_beats_single_older_use() {
        assert_eq!(q("git a\ngit b\ngit b\ngit c\n", "git "), Some(&b"b"[..]));
        // a once, older than c once: recency wins the tie-ish case
        assert_eq!(q("git a\ngit c\n", "git "), Some(&b"c"[..]));
    }

    #[test]
    fn recent_beats_ancient_frequent() {
        let mut d = String::from("make old\n".repeat(5).as_str());
        d.push_str(&"true\n".repeat(1000));
        d.push_str("make new\n");
        assert_eq!(q(&d, "make "), Some(&b"new"[..]));
    }

    #[test]
    fn timestamps_skipped() {
        assert_eq!(q("#1700000000\nls\n#1700000001\n", "#"), None);
        assert!(is_timestamp(b"#1700000000") && !is_timestamp(b"#") && !is_timestamp(b"#a1"));
        assert_eq!(q("#1\r\n#12 note\r\n", "#"), Some(&b"12 note"[..]));
    }

    #[test]
    fn lines_rev_matches_rsplit() {
        for d in ["", "\n", "a", "a\n", "\na", "a\n\nb\n", "\n\n\n"] {
            let want: Vec<_> = d.as_bytes().rsplit(|&b| b == b'\n').collect();
            assert_eq!(lines_rev(d.as_bytes()).collect::<Vec<_>>(), want, "{d:?}");
        }
    }

    #[test]
    fn invalid_utf8_ok() {
        let d = b"echo \xff\xfe\nls\n";
        assert_eq!(best_suffix(d, b"echo "), Some(&b"\xff\xfe"[..]));
        assert_eq!(best_suffix(d, b"\xff"), None);
    }

    #[test]
    fn missing_file() {
        assert!(read_tail(Path::new("/nonexistent/hist"), TAIL_BYTES).is_none());
    }

    #[test]
    fn printable_cuts_at_control_chars() {
        assert_eq!(printable(b"ls \x1b]0;pwned\x07"), b"ls ");
        assert_eq!(printable(b"a\tb"), b"a");
        assert_eq!(printable(b"a\x7fb"), b"a");
        assert_eq!(printable("a\u{9b}31mb".as_bytes()), b"a");
        assert_eq!(printable(b"a\x9b31mb"), b"a");
        assert_eq!(printable(b"a\xe2\x9b"), b"a");
        assert_eq!(printable("caf\u{e9} \u{2014} ok".as_bytes()), "caf\u{e9} \u{2014} ok".as_bytes());
        assert_eq!(printable(b"latin1 \xe9\xff"), b"latin1 \xe9\xff");
    }

    #[test]
    fn non_regular_files_refused() {
        assert!(read_tail(Path::new("/dev/zero"), TAIL_BYTES).is_none());
        assert!(read_tail(Path::new("/tmp"), TAIL_BYTES).is_none());
    }

    #[test]
    fn tail_truncation_drops_partial_line() {
        let p = std::env::temp_dir().join(format!("suggest-test-{}", std::process::id()));
        std::fs::write(&p, b"abcdef\nline2\nline3\n").unwrap();
        // last 10 bytes = "ine2\nline3\n"-ish: starts mid "line2"
        assert_eq!(read_tail(&p, 10).unwrap(), b"line3\n");
        assert_eq!(read_tail(&p, 1000).unwrap(), b"abcdef\nline2\nline3\n");
        std::fs::remove_file(&p).ok();
    }
}
