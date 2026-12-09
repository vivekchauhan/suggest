#!/usr/bin/env bash
# Install or upgrade suggest on Omarchy:
#   curl -fsSL https://raw.githubusercontent.com/vivekchauhan/suggest/main/install.sh | bash
set -euo pipefail

releases=https://github.com/vivekchauhan/suggest/releases/latest/download
tmp=

die() { echo "suggest: $*" >&2; exit 1; }

is_omarchy() {
  [[ -d $HOME/.local/share/omarchy ]] && return
  command -v omarchy-version >/dev/null && return
  grep -qE '^ID="?omarchy"?$' /etc/os-release 2>/dev/null
}

main() {
  is_omarchy || die "this installer only supports Omarchy (https://omarchy.org), so it was cancelled. To build from source, see https://github.com/vivekchauhan/suggest#build-from-source"
  local arch
  arch=$(uname -m)
  [[ $arch == x86_64 || $arch == aarch64 ]] || die "only x86_64 and aarch64 are supported, not $arch"
  local asset=suggest-$arch-linux

  tmp=$(mktemp -d)
  trap 'rm -rf "$tmp"' EXIT
  echo "Downloading suggest..."
  local dl=(curl -fsSL --proto '=https' --tlsv1.2) want got
  "${dl[@]}" -o "$tmp/$asset" "$releases/$asset"
  "${dl[@]}" -o "$tmp/$asset.sha256" "$releases/$asset.sha256"
  # Hash the file we downloaded ourselves; `sha256sum -c` would check whatever file the
  # .sha256 names.
  read -r want _ <"$tmp/$asset.sha256" || true
  got=$(sha256sum "$tmp/$asset")
  got=${got%% *}
  [[ $want =~ ^[0-9a-f]{64}$ && $want == "$got" ]] || die "checksum mismatch, nothing installed"

  install -Dm755 "$tmp/$asset" "$HOME/.local/bin/suggest"
  echo "Installed $("$HOME/.local/bin/suggest" --version) to ~/.local/bin/suggest"

  # Any mention counts, so a commented-out line stays disabled.
  if grep -qF 'suggest init bash' "$HOME/.bashrc" 2>/dev/null; then
    echo "suggest is already loaded from ~/.bashrc"
  else
    # Run it by path, not whichever `suggest` comes first on PATH.
    # shellcheck disable=SC2016 # the $(...) is for bash to expand at startup
    printf '\n# suggest: grey history autosuggestions\n%s\n' 'eval "$(~/.local/bin/suggest init bash)"' >>"$HOME/.bashrc"
    echo "Added suggest to the end of ~/.bashrc"
  fi
  echo "Open a new terminal, or run: exec bash"
}

main "$@"
