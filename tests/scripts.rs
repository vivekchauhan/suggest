//! install.sh and uninstall.sh against a fake $HOME, with `curl` faked by a local
//! "release" directory.
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BIN: &str = env!("CARGO_BIN_EXE_suggest");
const ROOT: &str = env!("CARGO_MANIFEST_DIR");

struct Env {
    home: PathBuf,
    releases: PathBuf,
    fakebin: PathBuf,
}

impl Env {
    fn new(name: &str) -> Env {
        let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("scripts-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let (home, releases, fakebin) = (d.join("home"), d.join("releases"), d.join("fakebin"));
        for p in [&home, &releases, &fakebin] {
            std::fs::create_dir_all(p).unwrap();
        }
        // Looks like Omarchy to install.sh.
        std::fs::create_dir_all(home.join(".local/share/omarchy")).unwrap();
        let curl = fakebin.join("curl");
        std::fs::write(
            &curl,
            r#"#!/usr/bin/env bash
out= url=
while (($#)); do
  case $1 in
    -o) out=$2; shift 2 ;;
    --proto) [[ $2 == =https ]] || exit 1; shift 2 ;;
    -*) shift ;;
    *) url=$1; shift ;;
  esac
done
[[ $url == https://* ]] || exit 1
cp "$FAKE_RELEASES/${url##*/}" "$out" 2>/dev/null || exit 22
"#,
        )
        .unwrap();
        std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
        Env { home, releases, fakebin }
    }

    /// Publish the test binary as this machine's release asset, with its checksum.
    fn publish(&self, tamper: bool) {
        let asset = format!("suggest-{}-linux", std::env::consts::ARCH);
        let p = self.releases.join(&asset);
        std::fs::copy(BIN, &p).unwrap();
        let o = Command::new("sha256sum").arg(&asset).current_dir(&self.releases).output().unwrap();
        std::fs::write(self.releases.join(format!("{asset}.sha256")), o.stdout).unwrap();
        if tamper {
            let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
            std::io::Write::write_all(&mut f, b"x").unwrap();
        }
    }

    fn run(&self, script: &str) -> Output {
        let path = format!("{}:/usr/local/bin:/usr/bin:/bin", self.fakebin.display());
        Command::new("bash")
            .arg(Path::new(ROOT).join(script))
            .env_clear()
            .env("PATH", path)
            .env("HOME", &self.home)
            .env("FAKE_RELEASES", &self.releases)
            .output()
            .unwrap()
    }

    fn bashrc(&self) -> String {
        std::fs::read_to_string(self.home.join(".bashrc")).unwrap_or_default()
    }

    fn installed(&self) -> PathBuf {
        self.home.join(".local/bin/suggest")
    }
}

fn ok(o: &Output) {
    assert!(o.status.success(), "stdout: {}\nstderr: {}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
}

#[test]
fn install_then_uninstall_round_trip() {
    let e = Env::new("roundtrip");
    let before = "# my bashrc\nalias ll='ls -l'\n";
    std::fs::write(e.home.join(".bashrc"), before).unwrap();
    e.publish(false);

    ok(&e.run("install.sh"));
    assert!(e.installed().is_file());
    assert_eq!(
        e.bashrc(),
        format!("{before}\n# suggest: grey history autosuggestions\neval \"$(~/.local/bin/suggest init bash)\"\n")
    );

    // The added line loads suggest from the installed path.
    let o = Command::new("bash")
        .args(["--norc", "--noprofile", "-i", "-c", r#"source ~/.bashrc; declare -F __suggest_render; echo "$__suggest_bin""#])
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &e.home)
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    ok(&o);
    assert_eq!(String::from_utf8_lossy(&o.stdout), format!("__suggest_render\n{}\n", e.installed().display()));

    // Running it again upgrades the binary but doesn't add a second line.
    ok(&e.run("install.sh"));
    assert_eq!(e.bashrc().matches("suggest init bash").count(), 1);

    ok(&e.run("uninstall.sh"));
    assert!(!e.installed().exists());
    assert_eq!(e.bashrc(), before);
    let backup = std::fs::read_to_string(e.home.join(".bashrc.suggest-uninstall.bak")).unwrap();
    assert!(backup.contains("suggest init bash"));

    // Again: harmless.
    ok(&e.run("uninstall.sh"));
    assert_eq!(e.bashrc(), before);
}

#[test]
fn install_refuses_checksum_mismatch() {
    let e = Env::new("tamper");
    e.publish(true);
    let o = e.run("install.sh");
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("checksum mismatch"));
    assert!(!e.installed().exists());
    assert_eq!(e.bashrc(), "");
}

#[test]
fn install_refuses_checksum_naming_another_file() {
    // A .sha256 line for some other file, with that file's correct hash, must not pass.
    let e = Env::new("othername");
    e.publish(false);
    let asset = format!("suggest-{}-linux", std::env::consts::ARCH);
    let other = e.releases.join("other");
    std::fs::write(&other, "something else").unwrap();
    let o = Command::new("sha256sum").arg("other").current_dir(&e.releases).output().unwrap();
    std::fs::write(e.releases.join(format!("{asset}.sha256")), o.stdout).unwrap();
    assert!(!e.run("install.sh").status.success());
    assert!(!e.installed().exists());
}

#[test]
fn install_refuses_missing_release_and_non_omarchy() {
    let e = Env::new("missing");
    assert!(!e.run("install.sh").status.success());
    assert!(!e.installed().exists());

    let e = Env::new("notomarchy");
    e.publish(false);
    std::fs::remove_dir_all(e.home.join(".local/share/omarchy")).unwrap();
    if Path::new("/etc/os-release").exists()
        && std::fs::read_to_string("/etc/os-release").unwrap().lines().any(|l| l == "ID=omarchy" || l == "ID=\"omarchy\"")
    {
        return; // genuinely Omarchy
    }
    let o = e.run("install.sh");
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("only supports Omarchy"));
    assert!(!e.installed().exists());
}

#[test]
fn uninstall_removes_old_style_lines_and_keeps_symlinked_bashrc() {
    let e = Env::new("symlink");
    let real = e.home.join("dotfiles-bashrc");
    std::fs::write(
        &real,
        "export A=1\n\n# suggest: grey history autosuggestions\neval \"$(suggest init bash)\"\nexport B=2\n",
    )
    .unwrap();
    std::os::unix::fs::symlink(&real, e.home.join(".bashrc")).unwrap();
    ok(&e.run("uninstall.sh"));
    assert!(e.home.join(".bashrc").symlink_metadata().unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read_to_string(&real).unwrap(), "export A=1\nexport B=2\n");
}

#[test]
fn uninstall_leaves_a_different_suggest_alone() {
    let e = Env::new("other");
    std::fs::create_dir_all(e.installed().parent().unwrap()).unwrap();
    std::fs::write(e.installed(), "#!/bin/sh\necho another tool\n").unwrap();
    let o = e.run("uninstall.sh");
    ok(&o);
    assert!(e.installed().exists());
    assert!(String::from_utf8_lossy(&o.stderr).contains("not this suggest"));
}
