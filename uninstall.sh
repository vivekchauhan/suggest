#!/usr/bin/env bash
# Remove suggest:
#   curl -fsSL https://raw.githubusercontent.com/vivekchauhan/suggest/main/uninstall.sh | bash
# Undoes install.sh: deletes ~/.local/bin/suggest and the lines that load it from ~/.bashrc.
set -euo pipefail

bin=$HOME/.local/bin/suggest
rc=$HOME/.bashrc
marker='# suggest: grey history autosuggestions'

main() {
  if [[ -e $bin ]]; then
    # Only delete it if it is this suggest (its init script is embedded), not another tool.
    if grep -qa __suggest_paint "$bin"; then
      rm -f "$bin"
      echo "Removed ~/.local/bin/suggest"
    else
      echo "Left ~/.local/bin/suggest alone: it is not this suggest" >&2
    fi
  fi

  if [[ -f $rc ]] && grep -qF -e 'suggest init bash' -e "$marker" "$rc"; then
    local backup=$rc.suggest-uninstall.bak new
    cp -p "$rc" "$backup"
    # Drop the loader lines, plus the comment and blank line install.sh added before them.
    new=$(awk -v marker="$marker" '
      index($0, "suggest init bash") { next }
      $0 == marker { held = 0; next }
      held { print ""; held = 0 }
      $0 == "" { held = 1; next }
      { print }
      END { if (held) print "" }
    ' "$rc")
    # Write in place, so a symlinked ~/.bashrc (dotfile managers) stays a symlink.
    printf '%s\n' "$new" >"$rc"
    echo "Removed suggest from ~/.bashrc (backup: ~/.bashrc.suggest-uninstall.bak)"
  fi

  if command -v suggest >/dev/null; then
    echo "Note: another suggest is still on PATH at $(command -v suggest); delete it if you installed it by hand." >&2
  fi
  echo "Done. Open a new terminal, or run: exec bash"
}

main "$@"
