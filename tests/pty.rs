//! End to end: a real interactive bash on a pseudo-terminal, typing keys and reading what
//! the terminal receives.
use std::ffi::{c_char, c_int, c_ulong, CStr};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_suggest");

extern "C" {
    fn posix_openpt(flags: c_int) -> c_int;
    fn grantpt(fd: c_int) -> c_int;
    fn unlockpt(fd: c_int) -> c_int;
    fn ptsname_r(fd: c_int, buf: *mut c_char, len: usize) -> c_int;
    fn ioctl(fd: c_int, req: c_ulong, ...) -> c_int;
    fn setsid() -> c_int;
}
const O_RDWR: c_int = 0o2;
const O_NOCTTY: c_int = 0o400;
const TIOCSCTTY: c_ulong = 0x540E;
const TIOCSWINSZ: c_ulong = 0x5414;

#[repr(C)]
struct Winsize {
    row: u16,
    col: u16,
    xpixel: u16,
    ypixel: u16,
}

struct Term {
    master: File,
    out: Arc<Mutex<Vec<u8>>>,
    mark: usize,
    child: Child,
}

impl Term {
    fn spawn(rc: &Path, home: &Path) -> Term {
        let master = unsafe {
            let fd = posix_openpt(O_RDWR | O_NOCTTY);
            assert!(fd >= 0, "posix_openpt");
            assert_eq!(grantpt(fd), 0);
            assert_eq!(unlockpt(fd), 0);
            let ws = Winsize { row: 24, col: 100, xpixel: 0, ypixel: 0 };
            assert_eq!(ioctl(fd, TIOCSWINSZ, &ws as *const Winsize), 0);
            File::from_raw_fd(fd)
        };
        let mut name = [0 as c_char; 128];
        use std::os::fd::AsRawFd;
        assert_eq!(unsafe { ptsname_r(master.as_raw_fd(), name.as_mut_ptr(), name.len()) }, 0);
        let path = unsafe { CStr::from_ptr(name.as_ptr()) }.to_str().unwrap().to_owned();
        let slave = OpenOptions::new().read(true).write(true).custom_flags(O_NOCTTY).open(path).unwrap();

        let mut cmd = Command::new("bash");
        cmd.arg("--noprofile").arg("--rcfile").arg(rc).arg("-i")
            .env_clear()
            .env("PATH", std::env::var_os("PATH").unwrap())
            .env("HOME", home)
            .env("TERM", "xterm-256color")
            .env("INPUTRC", "/dev/null")
            .stdin(Stdio::from(slave.try_clone().unwrap()))
            .stdout(Stdio::from(slave.try_clone().unwrap()))
            .stderr(Stdio::from(slave));
        unsafe {
            cmd.pre_exec(|| {
                if setsid() < 0 || ioctl(0, TIOCSCTTY, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = cmd.spawn().unwrap();
        drop(cmd); // closes our copies of the slave, so reads end when bash exits

        let out = Arc::new(Mutex::new(Vec::new()));
        let (mut r, sink) = (master.try_clone().unwrap(), out.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 4096];
            while let Ok(n @ 1..) = r.read(&mut buf) {
                sink.lock().unwrap().extend_from_slice(&buf[..n]);
            }
        });
        Term { master, out, mark: 0, child }
    }

    fn send(&mut self, keys: &str) {
        self.master.write_all(keys.as_bytes()).unwrap();
    }

    /// Wait for `pat` after the last match; returns what arrived up to its end.
    fn expect(&mut self, pat: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            {
                let out = self.out.lock().unwrap();
                let seen = &out[self.mark..];
                if let Some(i) = seen.windows(pat.len()).position(|w| w == pat.as_bytes()) {
                    let got = String::from_utf8_lossy(&seen[..i + pat.len()]).into_owned();
                    self.mark += i + pat.len();
                    return got;
                }
                if Instant::now() > deadline {
                    panic!("timed out waiting for {pat:?}; got {:?}", String::from_utf8_lossy(seen));
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn setup(name: &str, hist: &str) -> (PathBuf, Term) {
    let d = std::env::temp_dir().join(format!("suggest-pty-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("hist"), hist).unwrap();
    let rc = d.join("rc");
    std::fs::write(
        &rc,
        format!(
            "PS1='PTY> '\nHISTFILE='{}'\nHISTCONTROL=\nunset PROMPT_COMMAND\nbind 'set enable-bracketed-paste off'\neval \"$('{BIN}' init bash)\"\n",
            d.join("hist").display()
        ),
    )
    .unwrap();
    let mut t = Term::spawn(&rc, &d);
    t.expect("PTY> ");
    (d, t)
}

const GREY: &str = "\x1b[90m";
const RIGHT: &str = "\x1b[C";
const CTRL_U: &str = "\x15";

#[test]
fn ghost_accept_and_run() {
    let (_, mut t) = setup("accept", "ls\necho suggest-ok-1\n");
    t.send("echo sugg");
    t.expect(&format!("{GREY}est-ok-1"));
    t.send(RIGHT);
    t.send("\r");
    t.expect("\r\nsuggest-ok-1\r\n");
    t.expect("PTY> ");
}

#[test]
fn tab_accepts_ghost_and_completes_without_one() {
    let (d, mut t) = setup("tab", "echo tab-accepted\n");
    t.send("echo tab");
    t.expect(&format!("{GREY}-accepted"));
    t.send("\t\r");
    t.expect("\r\ntab-accepted\r\n");
    t.expect("PTY> ");
    // No history match: Tab falls through to filename completion.
    std::fs::write(d.join("zz-unique-file"), "").unwrap();
    t.send(&format!("cat {}/zz-uni", d.display()));
    t.send("\t");
    t.expect("que-file");
    t.send(&format!("{CTRL_U}\r"));
    t.expect("PTY> ");
}

#[test]
fn alt_f_accepts_a_word() {
    let (_, mut t) = setup("word", "git commit -m wip\n");
    t.send("git c");
    t.expect(&format!("{GREY}ommit -m wip"));
    t.send("\x1bf");
    t.expect(&format!("git commit\x1b7{GREY} -m wip"));
}

#[test]
fn commands_from_this_session_are_suggested() {
    let (d, mut t) = setup("fresh", "ls\n");
    t.send("echo fresh-cmd-42\r");
    t.expect("\r\nfresh-cmd-42\r\n");
    t.expect("PTY> ");
    t.send("echo fre");
    t.expect(&format!("{GREY}sh-cmd-42"));
    let hist = std::fs::read_to_string(d.join("hist")).unwrap();
    assert!(hist.ends_with("echo fresh-cmd-42\n"), "{hist:?}");
}

#[test]
fn other_keys_and_ctrl_c_restore_readline() {
    let (_, mut t) = setup("restore", "git status\n");
    t.send("git s");
    t.expect(&format!("{GREY}tatus"));
    // Ctrl-U is not ours: the ghost is dropped and readline's own kill-line runs.
    t.send(CTRL_U);
    t.send("echo after-kill\r");
    t.expect("\r\nafter-kill\r\n");
    t.expect("PTY> ");
    t.send("git s");
    t.expect(&format!("{GREY}tatus"));
    t.send("\x03");
    t.expect("^C");
    t.expect("PTY> ");
    t.send("echo after-ctrl-c\r");
    t.expect("\r\nafter-ctrl-c\r\n");
}

#[test]
fn read_e_gets_no_ghost() {
    let (_, mut t) = setup("reade", "git status\n");
    // The prompt is spelled so the typed command line doesn't contain it.
    t.send("read -e -p 'RE''AD> ' v; echo \"[$v]\"\r");
    t.expect("READ> ");
    t.send("git s\r");
    let seen = t.expect("[git s]");
    assert!(!seen.contains(GREY), "{seen:?}");
}
