# suggest

[![CI](https://github.com/vivekchauhan/suggest/actions/workflows/ci.yml/badge.svg)](https://github.com/vivekchauhan/suggest/actions/workflows/ci.yml)

zsh-autosuggestions-style grey history suggestions for **bash**, from a single
~300 KB binary with no dependencies.

As you type, the most likely completion from your history appears in grey after
the cursor. Press → to take it.

```
$ git c▌ommit -m "wip"
        └───────────── grey suggestion from history
```

## Install

```bash
cargo build --release
cp target/release/suggest ~/.local/bin/
```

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

- **Ranking:** `suggest query <HISTFILE> <PREFIX>` reads the last ≤1 MiB of the
  history file and prints the rest of the best matching line. Each unique line
  scores `Σ 0.99^age` over its occurrences (age = entries since that use), so
  frequent and recent commands both win. There is no database or daemon: the
  history file is the data store.
- **Freshness:** a `history -a` runs before each prompt, so commands from the
  current session are suggested immediately (and other shells see them too).
- **Display:** printable keys are bound with `bind -x`. The handler updates the
  line, then prints the prompt's last line, the line and the grey suggestion.
  Bash redraws the same prompt and line over it, so the suggestion stays to the
  right. While a suggestion is visible, other keys are temporarily wrapped so it
  is cleared before they run.
- **No flicker:** bash blanks the prompt's last line before every `bind -x`
  handler, so the handler repaints it (keeping the previous suggestion while it
  still matches) before querying or rebinding keys. The repaint is wrapped in
  synchronized output (`\e[?2026h`…`\e[?2026l`), so terminals that support it
  (kitty, alacritty, ghostty, foot, wezterm) never draw the blank line.
  The repaint leaves the cursor where it belongs and only the handler's last
  byte moves it to column 0 for readline's redraw. Otherwise it would sit on
  the prompt's icon for a few ms per key, which cursor-trail animations (Tern's
  `comet`) smear across the line.
- **Prompt integrations:** bash runs the DEBUG trap for `bind -x` handlers too,
  so shell integrations that mark commands from it (such as Tern's) took the
  first key at each prompt for a command starting. At the first prompt the trap
  is wrapped to skip handlers.

## Performance

Measured on bash 5.3, Linux:

| | Cost |
|---|---|
| Keystroke, 500-line history (handler + binary) | ~1.1 ms |
| Keystroke, 32,768-line history (~640 KB) | ~2.3 ms |
| Suggestion appears/disappears (key rebinds) | ~4–5 ms extra, once |
| Shell startup (`eval`) | ~1.3 ms |
| First-prompt setup (once per shell) | ~9 ms |
| Memory per shell (functions + saved bindings) | ~170 KB |
| Binary memory per keystroke (exits immediately) | ~2 MB peak |

About 0.4 ms of each keystroke is process start-up; the rest grows with history
size, capped by reading at most the last 1 MiB.

## Limitations

- Emacs mode only; vi mode is not supported.
- Sets `bind-tty-special-chars off`, so readline keeps the Backspace binding.
- Ctrl-C while a suggestion is shown leaves the grey text in scrollback.
- Wide characters (CJK, emoji) can throw off the "fits on this row" check.
- Key bindings changed after the first prompt are reset when a suggestion
  clears; run the `eval` again after changing bindings.

## Uninstall

Remove the `eval` line from `~/.bashrc` and delete `~/.local/bin/suggest`.

## Development

```bash
mise install   # project-local Rust toolchain (mise.toml)
cargo test
```
