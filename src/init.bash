# suggest: fish/zsh-style grey history suggestions for bash (>= 4.4, emacs mode only;
# vi mode is not supported). Load with:  eval "$(suggest init bash)"
# Keys are bound (and other bindings and the DEBUG trap snapshotted) at the first prompt;
# after changing either later, eval it again.

# `a= b=` assigns empty strings; single-quoted `$` code is expanded later, by bash.
# shellcheck disable=SC1007,SC2016

__suggest_bin=__SUGGEST_BIN__
__suggest_ghost= __suggest_for= __suggest_point=0 __suggest_pw= __suggest_ps= __suggest_room=0
__suggest_ready= __suggest_tabbed=

# How the ghost is drawn: before running a `bind -x` handler bash clears the prompt's last
# row (\r\e[K\r) and afterwards redraws only that row (prompt tail + line) from column 0
# without clearing to EOL. So we print prompt tail + line + grey ghost; bash's redraw
# overwrites the identical text and the ghost to its right survives.
#
# Bash writes that clear with its own write() before the handler runs, so no synchronized
# output a handler starts can cover it: a terminal that draws as soon as bytes arrive
# presents the blank row, cursor at column 0, for a frame or two on every key, and cursor
# trails (Tern's comet) streak from column 0 back to the cursor.
# So once a handler has drawn the row itself, it holds: it points fd 2 (readline's output)
# at /dev/null, keeping the terminal on a spare fd. Bash's redraw after the handler and its
# clear before the next key then never reach the terminal, and the next handler draws over
# the unchanged row in one synchronized write. Readline still believes it drew what is on
# screen (minus the ghost). Held, every key we don't handle goes through the guard (below),
# which releases fd 2 before readline runs it, and precmd releases after a Ctrl-C. Lines
# that don't fit on the prompt's row are left to bash's own clear and redraw.
#
# The first key at a prompt still finds fd 2 live, so its handler repaints the cleared row
# before the query. Where bash's redraw is visible, the handler's last byte moves the cursor
# to column 0 for it, so the cursor isn't parked there (and drawn) during slow work.
#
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

# Draw the prompt's row with grey $1 in one synchronized write, leaving the cursor at
# READLINE_POINT (call __suggest_measure first).
__suggest_paint() {
  (( __suggest_room > 0 )) || return
  printf '\e[?2026h\r%s%s\e7%s\e[90m%s\e[0m\e[K\e8\e[?2026l' "$__suggest_ps" \
    "${READLINE_LINE:0:READLINE_POINT}" "${READLINE_LINE:READLINE_POINT}" "$1" \
    >&"${__suggest_tty:-2}"
}

# End a handler that leaves the line being edited: show grey $1 and hold, or, when the
# line doesn't fit on the prompt's row, release and leave the redraw to bash.
__suggest_show() {
  __suggest_ghost=$1 __suggest_for=$READLINE_LINE __suggest_point=$READLINE_POINT
  if (( __suggest_room > 0 )); then
    __suggest_paint "$1"
    __suggest_hold
    __suggest_tab "$1"
  else
    # Held, bash's clear went to /dev/null; the row fitted on one line, so redo it, last.
    local cr=${__suggest_tty:+$'\r\e[K'}
    __suggest_release
    printf %s "$cr" >&2
  fi
}

__suggest_render() {
  local line=$READLINE_LINE g= room
  if (( ! __suggest_live )); then   # read -e etc.: not a command line, no PS1 to paint
    __suggest_ghost=
    __suggest_release
    return
  fi
  __suggest_prompt
  __suggest_measure
  room=$(( __suggest_room - 1 ))
  if (( READLINE_POINT == ${#line} && ${#line} && room > 0 )); then
    # Not held, bash has just blanked the row (and no ghost was shown): repaint it first.
    [[ $__suggest_tty ]] || __suggest_paint
    # The line goes in the environment, not argv: /proc/PID/cmdline is world-readable
    # (and audit logs record argv), /proc/PID/environ is readable only by its owner.
    # The binary also cuts the ghost at the first control char, whatever the locale.
    g=$(SUGGEST_PREFIX=$line "$__suggest_bin" query "${HISTFILE:-$HOME/.bash_history}" 2>/dev/null)
    g=${g:0:room}
  fi
  __suggest_show "$g"
}

__suggest_insert() {   # $1: hex code of the typed char
  local c
  # shellcheck disable=SC2059 # $1 is two hex digits, building the \xHH escape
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
      [[ $g =~ ^[[:space:]]*[^[:space:]]+ ]] && g=${BASH_REMATCH[0]}
      READLINE_LINE+=$g READLINE_POINT=$(( ${#line} + ${#g} ))
      __suggest_render
    else
      READLINE_LINE+=$g READLINE_POINT=$(( ${#line} + ${#g} ))
      __suggest_measure
      __suggest_show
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

# Held: fd 2 points at /dev/null, the terminal is on fd $__suggest_tty (empty: not held),
# and keys we don't handle are guarded. Keys we don't handle would let readline redraw the
# line without clearing to EOL (leaving stale ghost chars) and, held, draw nothing at all.
# So every other binding K is replaced by the macro "\C-x\C-s!K": \C-x\C-s! is a bind -x
# that drops the ghost and releases (fd 2 and the original bindings back), then K is re-read
# and runs its original function. Only the first key goes through the macro, so functions
# checking rl_last_func (menu-complete cycling, history-search, yank-pop) keep working.
__suggest_hold() {
  [[ $__suggest_tty ]] && return
  exec {__suggest_tty}>&2 2>/dev/null
  bind -m emacs "${__suggest_guards[@]}"
}

__suggest_release() {
  [[ $__suggest_tty ]] || return
  exec 2>&"$__suggest_tty" {__suggest_tty}>&-
  __suggest_tty=
  if [[ $__suggest_tabbed ]]; then
    __suggest_tabbed=
    [[ $__suggest_tabguard ]] || bind -m emacs -r '\C-i'   # else restored below
  fi
  bind -m emacs "${__suggest_origs[@]}"
  local x
  for x in "${__suggest_xorigs[@]}"; do bind -m emacs -x "$x"; done
}

# Held, Tab accepts the ghost while one is shown, and is guarded (completion) otherwise.
__suggest_tab() {   # $1: the ghost
  if [[ $1 ]]; then
    [[ $__suggest_tabbed ]] && return
    __suggest_tabbed=1
    bind -m emacs -x '"\C-i": __suggest_forward eol'
  elif [[ $__suggest_tabbed ]]; then
    __suggest_tabbed=
    if [[ $__suggest_tabguard ]]; then
      bind -m emacs "$__suggest_tabguard"
    else
      bind -m emacs -r '\C-i'
    fi
  fi
}

__suggest_clear() {   # the guard's bind -x: drop the ghost and release before K runs
  local cr=
  __suggest_ghost=
  if (( __suggest_live )); then
    __suggest_prompt
    __suggest_measure
    if (( __suggest_room > 0 )); then
      __suggest_paint
      cr=$'\r'   # for bash's redraw, now visible; printed last (see the top)
    elif [[ $__suggest_tty ]]; then
      cr=$'\r\e[K'   # bash's clear, which went to /dev/null
    fi
  fi
  __suggest_release
  printf %s "$cr" >&2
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
  local i k h line re='^"((\\.|[^"\\])*)"'
  # Otherwise readline rebinds the tty erase char (\C-?) on every prompt, over our handler.
  bind 'set bind-tty-special-chars off'
  # On in the C locale (off in UTF-8 ones), where bash 5.2 drops the "\ef" handler below
  # and Alt-F instead hits a guard and types "f".
  bind 'set convert-meta off'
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
  __suggest_origs=() __suggest_xorigs=() __suggest_guards=() __suggest_tabguard=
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
  # Other tools' bind -x keys (fzf's \C-r) too. bash 5.3 prints `"k" "cmd"`, 5.2 `"k": "cmd"`.
  while IFS= read -r line; do
    [[ $line == *__suggest_* || ! $line =~ $re ]] && continue
    k=${BASH_REMATCH[1]}
    __suggest_xorigs+=("$line")
    __suggest_guards+=("\"$k\": \"\\C-x\\C-s!$k\"")
  done < <(bind -m emacs -X)
  for line in "${__suggest_guards[@]}"; do
    [[ $line == '"\C-i": '* ]] && __suggest_tabguard=$line
  done
  __suggest_wrap_debug "$1"
  __suggest_ready=1
}

__suggest_precmd() {   # $1: the DEBUG trap until set up (see PROMPT_COMMAND below)
  local s=$? c=
  if [[ $__suggest_tty ]]; then
    # Still held: readline gave up the line on a signal (Ctrl-C) and its "^C" and newline
    # went to /dev/null. Print them, dropping the ghost.
    [[ $(bind -v) == *'echo-control-characters on'* ]] && c='^C'
    (( __suggest_point == ${#__suggest_for} )) && c=$'\e[K'$c
    printf '%s\r\n' "$c" >&"$__suggest_tty"
    __suggest_release
  fi
  history -a
  __suggest_pw= __suggest_ghost=
  [[ $PS0 == *"$__suggest_ps0"* ]] || PS0+=$__suggest_ps0
  __suggest_live=1
  [[ $__suggest_ready ]] || __suggest_setup "$1"
  return $s
}

if [[ $- == *i* ]] && (( BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1] >= 404 )); then
  # Appended, not prepended: prompt themes (starship) read $? and PIPESTATUS first. Until
  # set up, it also reads the DEBUG trap here, at top level, where `trap -p` can see it.
  __suggest_pc='__suggest_precmd "${__suggest_ready:-$(trap -p DEBUG)}"'
  # An entry from an earlier eval (maybe an older version) is replaced in place.
  # shellcheck disable=SC2128,SC2178 # PROMPT_COMMAND is a string outside the first branch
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
