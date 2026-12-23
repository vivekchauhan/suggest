# suggest

[![CI](https://github.com/vivekchauhan/suggest/actions/workflows/ci.yml/badge.svg)](https://github.com/vivekchauhan/suggest/actions/workflows/ci.yml)

zsh-autosuggestions-style grey history suggestions for **bash**, from a single
~1.2 MB static binary with no dependencies.

As you type, the most likely completion from your history appears in grey after
the cursor. Press → to take it.

```
$ git c▌ommit -m "wip"
        └───────────── grey suggestion from history
```

## Install

### Omarchy

```bash
curl -fsSL https://raw.githubusercontent.com/vivekchauhan/suggest/main/install.sh | bash
```

[`install.sh`](install.sh) downloads the latest release binary, verifies its
SHA-256 checksum, installs it to `~/.local/bin/suggest`, and appends
`eval "$(~/.local/bin/suggest init bash)"` to `~/.bashrc` unless that file already mentions
it. Then open a new terminal, or run `exec bash`.

It only runs on Omarchy (x86_64 or ARM64) and cancels without changing anything
elsewhere. Run it again to upgrade, and check the installed version with
`suggest --version`.

### Build from source

```bash
cargo build --release
cp target/release/suggest ~/.local/bin/
```

On Linux with glibc the build links libc statically, which needs `libc.a`. Some
distributions package it separately (`glibc-static` on Fedora).

Add this to the **end** of `~/.bashrc`, after starship, fzf and anything else that changes key bindings:

```bash
eval "$(suggest init bash)"
```

Open a new terminal, or run `exec bash`.

Requires bash ≥ 4.4 in emacs mode (the default). macOS's stock `/bin/bash` is 3.2,
so use Homebrew bash there.

## Keys

| Key | Action |
|---|---|
| `Tab`, `→`, `End`, `Ctrl-E`, `Ctrl-F` | Accept the whole suggestion (when the cursor is at the end of the line) |
| `Tab` with no suggestion shown | Normal completion |
| `Alt-F`, `Ctrl-→` | Accept the next word |
| anything else | Works as before; the suggestion is cleared first |

## How it works

- **Ranking:** `SUGGEST_PREFIX=<PREFIX> suggest query <HISTFILE>` reads the last ≤1 MiB of the
  history file and prints the rest of the best matching line. Each unique line
  scores `Σ 0.99^age` over its occurrences (age = entries since that use), so
  frequent and recent commands both win. There is no database or daemon: the
  history file is the data store.
- **Freshness:** a `history -a` runs before each prompt, so commands from the
  current session are suggested immediately (and other shells see them too).
- **Display:** printable keys are bound with `bind -x`. The handler updates the
  line, then prints the prompt's last line, the line and the grey suggestion.
  While you type, bash's own output (fd 2) points at `/dev/null`, so readline's
  redraw after the handler doesn't touch the row. Any other key first restores
  fd 2 and the original bindings, then runs as before.
- **No flicker:** bash blanks the prompt's last line before every `bind -x`
  handler, with its own write, so no synchronized output (`\e[?2026h`…) a
  handler starts can cover it. Terminals that draw as soon as bytes arrive
  showed that blank line, cursor at column 0, for a frame or two on every key,
  and cursor-trail animations (Tern's `comet`) streaked it across the line.
  With fd 2 muted between keys, that clear never reaches the terminal; each key
  is a single synchronized write that changes the line in place. Only the first
  key at a prompt, and the first after a key `suggest` doesn't handle, still
  follows a visible clear, and its handler repaints before querying.
- **Prompt integrations:** bash runs the DEBUG trap for `bind -x` handlers too,
  so shell integrations that mark commands from it (such as Tern's) took the
  first key at each prompt for a command starting. At the first prompt the trap
  is wrapped to skip handlers.

## Performance

Measured on bash 5.3, Linux:

| | Cost |
|---|---|
| Keystroke, 500-line history (handler + binary) | ~0.9 ms |
| Keystroke, 32,768-line history (~450 KB) | ~1.7 ms |
| First key at a prompt, and the first other key after typing (key rebinds) | ~4–5 ms extra, once |
| Shell startup (`eval`) | ~1.3 ms |
| First-prompt setup (once per shell) | ~9 ms |
| Memory per shell (functions + saved bindings) | ~170 KB |
| Binary memory per keystroke (exits immediately) | ~1 MB peak, ~2 MB with a large history |

About 0.2 ms of each keystroke is process start-up; the rest grows with history
size, capped by reading at most the last 1 MiB.

## Limitations

- Emacs mode only; vi mode is not supported.
- Sets `bind-tty-special-chars off`, so readline keeps the Backspace binding, and
  `convert-meta off` (already off in UTF-8 locales), so bash 5.2 keeps Alt-F bound.
- While you type, readline's own output is muted, so a terminal resize isn't
  redrawn until the next key, and `set -b` job notices printed in between are lost.
- Wide characters (CJK, emoji) can throw off the "fits on this row" check.
- Key bindings changed after the first prompt are reset by the next key
  `suggest` doesn't handle; run the `eval` again after changing bindings.

## Uninstall

```bash
curl -fsSL https://raw.githubusercontent.com/vivekchauhan/suggest/main/uninstall.sh | bash
```

[`uninstall.sh`](uninstall.sh) deletes `~/.local/bin/suggest` (only if it really
is this tool) and removes every line that runs `suggest init bash` from
`~/.bashrc`, along with the comment `install.sh` added. It first backs up
`~/.bashrc` to `~/.bashrc.suggest-uninstall.bak`, and edits the file in place, so a
symlinked `~/.bashrc` stays a symlink. It works on any system, and running it
again is harmless.

Terminals that are already open keep their bindings, but just stop showing
suggestions. Open a new terminal, or run `exec bash`, to start clean.

If you installed the binary somewhere other than `~/.local/bin`, the script
prints where `suggest` still is so you can delete it.

## Development

```bash
mise install   # project-local Rust toolchain (mise.toml)
cargo test
```

`cargo test` runs unit tests, the CLI, the bash key handlers, a real interactive
bash on a pseudo-terminal, and `install.sh`/`uninstall.sh` against a fake
`$HOME` with `curl` faked. It needs Linux and bash ≥ 4.4.

## Releasing

Versions follow [semver](https://semver.org). To cut a release, bump `version`
in `Cargo.toml`, run `cargo build` to update `Cargo.lock`, merge that to `main`,
then tag it:

```bash
git tag v0.2.0 && git push origin v0.2.0
```

The [release workflow](.github/workflows/release.yml) checks that the tag
matches `Cargo.toml`, then builds and tests natively on x86_64 and ARM64 runners.
It publishes `suggest-x86_64-linux`, `suggest-aarch64-linux` and a `.sha256` for
each to GitHub Releases, where `install.sh` picks the one matching `uname -m`.
