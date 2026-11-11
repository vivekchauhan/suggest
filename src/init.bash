# suggest: fish/zsh-style grey history suggestions for bash (>= 4.4, emacs mode only;
# vi mode is not supported). Load with:  eval "$(suggest init bash)"
# Keys are bound (and other bindings and the DEBUG trap snapshotted) at the first prompt;
# after changing either later, eval it again.

__suggest_bin=__SUGGEST_BIN__
__suggest_ghost= __suggest_for= __suggest_pw= __suggest_ps= __suggest_room=0 __suggest_ready=

# How the ghost is drawn: before running a `bind -x` handler bash clears the prompt's last
# row (\r\e[K) and afterwards redraws only that row (prompt tail + line) from column 0
# without clearing to EOL. So we print prompt tail + line + grey ghost; bash's redraw
# overwrites the identical text and the ghost to its right survives.
#
# Until something is printed, the row (and the prompt's icon) is blank, so handlers repaint
# it before any slow work (the query, rebinding keys), and wrap the repaint in synchronized
# output (\e[?2026h ... \e[?2026l) so terminals that support it never show the blank row.
# The repaint leaves the cursor where it belongs (saved with \e7, restored with \e8), and
# only the handler's last byte moves it to column 0 for bash's redraw: a cursor parked on
# the prompt's icon during the slow work gets drawn there, and terminals with cursor
# trails (Tern) streak it across the line.
# Handlers only draw while bash reads a command: precmd sets __suggest_live and this
# no-output expansion, appended to PS0, clears it when the command starts (so `read -e`
# inside a command keeps plain readline behaviour).
__suggest_ps0='${__suggest_live:$((__suggest_live=0)):0}'
__suggest_prompt() {   # once per prompt; no external commands
  [[ $__suggest_pw ]] && return
  local p=${PS1@P}
  p=${p##*$'\n'}
  __suggest_ps=${p//[$'\001\002']}
  while [[ $p == *$'\001'*$'\002'* ]]; do p=${p%%$'\001'*}${p#*$'\002'}; done
  __suggest_pw=${#p}
}

# Sets __suggest_room: free columns on the prompt's row after the line, or 0 if the line
# has control chars (newline, tab) or wraps; bash's own redraw handles those. Counts
# bytes, which is never less than the display width of UTF-8 text.
__suggest_measure() {
  local LC_ALL=C
  if [[ $READLINE_LINE == *[[:cntrl:]]* ]]; then
    __suggest_room=0
  else
    __suggest_room=$(( ${COLUMNS:-80} - __suggest_pw - ${#READLINE_LINE} ))
  fi
}

# Repaint the cleared row with grey $1, leaving the cursor at READLINE_POINT (call
# __suggest_measure first). Handlers end with \r once the slow work is done.
__suggest_paint() {
  (( __suggest_room > 0 )) || return
  printf '\r%s%s\e7%s\e[90m%s\e[0m\e[K\e8' "$__suggest_ps" \
    "${READLINE_LINE:0:READLINE_POINT}" "${READLINE_LINE:READLINE_POINT}" "$1" >&2
}

__suggest_render() {
  local line=$READLINE_LINE g= room old=$__suggest_for$__suggest_ghost
  if (( ! __suggest_live )); then   # read -e etc.: not a command line, no PS1 to paint
    __suggest_ghost=
    __suggest_unguard
    return
  fi
  printf '\e[?2026h' >&2
  __suggest_prompt
  __suggest_measure
  room=$(( __suggest_room - 1 ))
  if (( READLINE_POINT == ${#line} && ${#line} && room > 0 )); then
    # Paint before querying, keeping the old ghost while it still matches the line.
    [[ $__suggest_ghost && $old == "$line"?* ]] && g=${old:${#line}:room}
    __suggest_paint "$g"
    g=$("$__suggest_bin" query "${HISTFILE:-$HOME/.bash_history}" "$line" 2>/dev/null)
    g=${g%%[[:cntrl:]]*}
    g=${g:0:room}
  fi
  __suggest_ghost=$g __suggest_for=$line
  __suggest_paint "$g"
  printf '\e[?2026l' >&2
  if [[ $g ]]; then
    __suggest_guard
  else
    __suggest_unguard
  fi
  printf '\r' >&2
}

__suggest_insert() {   # $1: hex code of the typed char
  local c
  printf -v c "\\x$1"
  READLINE_LINE=${READLINE_LINE:0:READLINE_POINT}$c${READLINE_LINE:READLINE_POINT}
  (( READLINE_POINT++ ))
  __suggest_render
}

__suggest_backspace() {
  if (( READLINE_POINT > 0 )); then
    READLINE_LINE=${READLINE_LINE:0:READLINE_POINT-1}${READLINE_LINE:READLINE_POINT}
    (( READLINE_POINT-- ))
  fi
  __suggest_render
}

__suggest_forward() {  # $1: char | eol | word
  local line=$READLINE_LINE g=$__suggest_ghost
  if [[ $g && $line == "$__suggest_for" ]] && (( READLINE_POINT == ${#line} )); then
    if [[ $1 == word ]]; then
      [[ $g =~ ^[[:space:]]*[^[:space:]]+ ]] && g=$BASH_REMATCH
      READLINE_LINE+=$g READLINE_POINT=$(( ${#line} + ${#g} ))
      __suggest_render
    else
      READLINE_LINE+=$g READLINE_POINT=$(( ${#line} + ${#g} ))
      __suggest_clear
    fi
    return
  fi
  case $1 in
    char) (( READLINE_POINT < ${#line} && READLINE_POINT++ )) ;;
    eol)  READLINE_POINT=${#line} ;;
    word) [[ ${line:READLINE_POINT} =~ ^[^[:alnum:]]*[[:alnum:]]* ]]
          (( READLINE_POINT += ${#BASH_REMATCH} )) ;;
  esac
  __suggest_render
}

# Keys we don't handle let readline redraw the line without clearing to EOL, which would
# leave stale ghost chars. While a ghost is shown, every other binding K is replaced by the
# macro "\C-x\C-s!K": \C-x\C-s! is a bind -x (so bash clears the row) that restores the
# original bindings, then K is re-read and runs its original function. Only the first key
# goes through the macro, so functions checking rl_last_func (menu-complete cycling,
# history-search, yank-pop) keep working.
__suggest_guard() {
  [[ $__suggest_guarded ]] && return
  __suggest_guarded=1
  bind -m emacs "${__suggest_guards[@]}"
  # Tab accepts the shown ghost; unguard restores its completion binding.
  bind -m emacs -x '"\C-i": __suggest_forward eol'
}

__suggest_unguard() {
  [[ $__suggest_guarded ]] || return
  __suggest_guarded=
  bind -m emacs "${__suggest_origs[@]}"
  local x
  for x in "${__suggest_xorigs[@]}"; do bind -m emacs -x "$x"; done
}

__suggest_clear() {   # also a bind -x (via the guard macro): repaint before unbinding
  __suggest_ghost=
  (( __suggest_live )) || { __suggest_unguard; return; }
  printf '\e[?2026h' >&2
  __suggest_prompt
  __suggest_measure
  __suggest_paint
  printf '\e[?2026l' >&2
  __suggest_unguard
  printf '\r' >&2
}

# Prompt integrations (Tern, kitty, bash-preexec) mark a command's start from a DEBUG trap,
# and bash runs that trap for `bind -x` handlers too, so the first key typed at a prompt
# looked like a command starting (OSC 133;C, window title, cursor shape) and the real
# command never got its own mark. Wrap the trap installed by the first prompt so it skips
# handlers (READLINE_POINT is set only while one runs); called as a function with "$_",
# it still sees the same $?, PIPESTATUS, $_ and BASH_COMMAND.
# $1: `trap -p DEBUG` as printed at top level (functions don't see the DEBUG trap).
__suggest_wrap_debug() {
  local t=$1 a
  [[ $t && $t != *__suggest_dbg* ]] || return
  eval "a=($t)"   # trap -- 'code' DEBUG
  eval "__suggest_dbg() { ${a[2]}
}"
  trap '${READLINE_POINT+: }__suggest_dbg "$_"' DEBUG
}

__suggest_setup() {   # $1: the DEBUG trap, for __suggest_wrap_debug
  local i k h line
  # Otherwise readline rebinds the tty erase char (\C-?) on every prompt, over our handler.
  bind 'set bind-tty-special-chars off'
  for (( i = 32; i < 127; i++ )); do
    printf -v k '\\%03o' "$i"
    printf -v h '%x' "$i"
    bind -m emacs -x "\"$k\": __suggest_insert $h"
  done
  for k in '\C-?' '\C-h'; do bind -m emacs -x "\"$k\": __suggest_backspace"; done
  for k in '\e[C' '\eOC' '\C-f'; do bind -m emacs -x "\"$k\": __suggest_forward char"; done
  for k in '\e[F' '\eOF' '\e[4~' '\C-e'; do bind -m emacs -x "\"$k\": __suggest_forward eol"; done
  for k in '\ef' '\e[1;5C'; do bind -m emacs -x "\"$k\": __suggest_forward word"; done
  bind -m emacs -x '"\C-x\C-s!": __suggest_clear'

  # Snapshot the remaining bindings; bind -p/-s/-X print re-readable lines.
  # Rebinding costs ~20us per key, so skip keys that re-dispatch or can't change the
  # line, and of the 8-bit self-inserts keep only UTF-8 lead bytes.
  __suggest_origs=() __suggest_xorigs=() __suggest_guards=()
  while IFS= read -r line; do
    [[ $line == '"'* ]] || continue
    k=${line%%'": '*}
    k=${k#'"'}
    case $line in
      '"\C-x\C-s'*|*': do-lowercase-version'|*': digit-argument') continue ;;
      *': self-insert') [[ $k == '\3'[0-6][0-7] ]] || continue ;;
    esac
    __suggest_origs+=("$line")
    __suggest_guards+=("\"$k\": \"\\C-x\\C-s!$k\"")
  done < <(bind -m emacs -p; bind -m emacs -s)
  # Other tools' bind -x keys (fzf's \C-r) clear the row too, so the ghost must be dropped.
  while IFS= read -r line; do
    [[ $line == *__suggest_* ]] && continue
    k=${line%%'" "'*}
    k=${k#'"'}
    __suggest_xorigs+=("$line")
    __suggest_guards+=("\"$k\": \"\\C-x\\C-s!$k\"")
  done < <(bind -m emacs -X)
  __suggest_wrap_debug "$1"
  __suggest_ready=1
}

__suggest_precmd() {   # $1: the DEBUG trap until set up (see PROMPT_COMMAND below)
  local s=$?
  history -a
  __suggest_pw= __suggest_ghost=
  printf '\e[?2026l' >&2   # end a synchronized update a Ctrl-C may have cut short
  [[ $PS0 == *"$__suggest_ps0"* ]] || PS0+=$__suggest_ps0
  __suggest_live=1
  __suggest_unguard   # e.g. after Ctrl-C with a ghost shown
  [[ $__suggest_ready ]] || __suggest_setup "$1"
  return $s
}

if [[ $- == *i* ]] && (( BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 404 )); then
  # Appended, not prepended: prompt themes (starship) read $? and PIPESTATUS first. Until
  # set up, it also reads the DEBUG trap here, at top level, where `trap -p` can see it.
  __suggest_pc='__suggest_precmd "${__suggest_ready:-$(trap -p DEBUG)}"'
  # An entry from an earlier eval (maybe an older version) is replaced in place.
  if [[ ${PROMPT_COMMAND@a} == *a* ]]; then
    __suggest_i=${#PROMPT_COMMAND[@]}
    for __suggest_k in "${!PROMPT_COMMAND[@]}"; do
      [[ ${PROMPT_COMMAND[__suggest_k]} == *__suggest_precmd* ]] && __suggest_i=$__suggest_k
    done
    PROMPT_COMMAND[__suggest_i]=$__suggest_pc
    unset __suggest_i __suggest_k
  elif [[ $PROMPT_COMMAND != *"$__suggest_pc"* ]]; then
    if [[ $PROMPT_COMMAND == *__suggest_precmd* ]]; then
      PROMPT_COMMAND=${PROMPT_COMMAND/__suggest_precmd/$__suggest_pc}
    else
      PROMPT_COMMAND=${PROMPT_COMMAND:+$PROMPT_COMMAND$'\n'}$__suggest_pc
    fi
  fi
fi
