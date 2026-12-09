# pathdeck: name PATH dirs, flip which ones are active. Works in zsh and bash.
# Install: echo 'source ~/Public/window-enviroment-setter/pathdeck.sh' >> ~/.zshrc
#
#   pathdeck add hdr  ~/builds/ffmpeg-svtav1hdr/bin   register a dir under a name
#   pathdeck add av1  ~/builds/ffmpeg-svtav1/bin
#   pathdeck use hdr [other...]   make exactly these active (first one wins on conflicts)
#   pathdeck on NAME / off NAME   toggle one, keep the rest
#   pathdeck pick                 numbered menu, choose several: "1 3"
#   pathdeck ls                   list (* = active)
#   pathdeck rm NAME              forget it
#
# Active set is saved, so every new shell starts with it.
# The prompt shows what is active in this shell, e.g. "[ffmpeg-hdr] ~ $".
# Set PATHDECK_NO_PROMPT=1 before sourcing to skip that (use $PATHDECK_PROMPT in your own theme).

PATHDECK_DIR="${PATHDECK_DIR:-$HOME/.config/pathdeck}"

_pathdeck_dir() { awk -v n="$1" '$1==n { sub(/^[^ ]+ /, ""); print; exit }' "$PATHDECK_DIR/paths"; }
_pathdeck_drop() { awk -v n="$2" '$1!=n' "$1" > "$1.tmp" && mv "$1.tmp" "$1"; }

_pathdeck_apply() {
  [ -f "$PATHDECK_DIR/paths" ] || return 0
  local p=":$PATH:" pre="" name dir
  # strip every registered dir, then prepend only the active ones, in order
  while read -r name dir; do p="${p//:"$dir":/:}"; done < "$PATHDECK_DIR/paths"
  while read -r name; do
    dir="$(_pathdeck_dir "$name")"; [ -n "$dir" ] && pre="$pre$dir:"
  done < "$PATHDECK_DIR/active"
  p="${p#:}"; PATH="$pre${p%:}"; export PATH
  PATHDECK_PROMPT="$(paste -sd, "$PATHDECK_DIR/active")"; [ -n "$PATHDECK_PROMPT" ] && PATHDECK_PROMPT="[$PATHDECK_PROMPT] "
  hash -r
}

pathdeck() {
  mkdir -p "$PATHDECK_DIR"; touch "$PATHDECK_DIR/paths" "$PATHDECK_DIR/active"
  local cmd="${1:-ls}" n name dir nums; [ $# -gt 0 ] && shift
  case "$cmd" in
    add)
      [ $# -eq 2 ] && [ -d "$2" ] || { echo "usage: pathdeck add NAME EXISTING_DIR" >&2; return 1; }
      _pathdeck_drop "$PATHDECK_DIR/paths" "$1"
      echo "$1 $(cd "$2" && pwd)" >> "$PATHDECK_DIR/paths" ;;
    rm)  for n; do _pathdeck_drop "$PATHDECK_DIR/paths" "$n"; _pathdeck_drop "$PATHDECK_DIR/active" "$n"; done ;;
    use|on)
      for n; do [ -n "$(_pathdeck_dir "$n")" ] || { echo "unknown: $n (see pathdeck ls)" >&2; return 1; }; done
      [ "$cmd" = use ] && : > "$PATHDECK_DIR/active"
      for n; do _pathdeck_drop "$PATHDECK_DIR/active" "$n"; echo "$n" >> "$PATHDECK_DIR/active"; done ;;
    off) for n; do _pathdeck_drop "$PATHDECK_DIR/active" "$n"; done ;;
    pick)
      awk '{ print NR ") " $0 }' "$PATHDECK_DIR/paths"
      printf 'numbers to activate (space separated, empty = none): '; read -r nums
      : > "$PATHDECK_DIR/active"
      for n in $(echo "$nums"); do awk -v i="$n" 'NR==i { print $1 }' "$PATHDECK_DIR/paths" >> "$PATHDECK_DIR/active"; done ;;
    ls)
      while read -r name dir; do
        if grep -Fqx "$name" "$PATHDECK_DIR/active"; then n='*'; else n=' '; fi
        printf '%s %-12s %s\n' "$n" "$name" "$dir"
      done < "$PATHDECK_DIR/paths"
      return ;;
    *) echo "commands: add use on off pick ls rm" >&2; return 1 ;;
  esac
  _pathdeck_apply
  pathdeck ls
}

# Re-apply at each prompt if config changed (tray app or another terminal flipped it).
_pathdeck_sync() {
  local s; s="$(cat "$PATHDECK_DIR/paths" "$PATHDECK_DIR/active" 2>/dev/null)" || :
  [ "$s" = "${_PATHDECK_LAST-}" ] || { _PATHDECK_LAST="$s"; _pathdeck_apply; }
}
if [ -n "${ZSH_VERSION-}" ]; then autoload -Uz add-zsh-hook; add-zsh-hook precmd _pathdeck_sync
else PROMPT_COMMAND="_pathdeck_sync${PROMPT_COMMAND:+;$PROMPT_COMMAND}"; fi
_pathdeck_sync
if [ -z "${PATHDECK_NO_PROMPT-}" ] && [ -z "${_PATHDECK_PS1_DONE-}" ]; then
  _PATHDECK_PS1_DONE=1
  [ -n "${ZSH_VERSION-}" ] && setopt PROMPT_SUBST
  PS1='${PATHDECK_PROMPT-}'"$PS1"
fi
