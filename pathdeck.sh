# pathdeck for zsh and bash: applies your pathdeck folders to PATH at every prompt.
# Install: echo 'source /path/to/pathdeck.sh' >> ~/.zshrc   (or ~/.bashrc)
#
# Each folder is an environment variable: FFMPEG_HDR=~/builds/ffmpeg-svtav1hdr/bin.
# The pathdeck window (pathdeck --gui) is the main way to use it. From a shell:
#   pathdeck add FFMPEG_HDR ~/builds/ffmpeg-svtav1hdr/bin   add a folder (at the bottom of the list)
#   pathdeck on NAME... / off NAME...                switch folders on or off
#   pathdeck use NAME...       switch on exactly these (higher in the list wins)
#   pathdeck ls                list (* = on)
#   pathdeck rm NAME           forget a folder (and unset its variable)
#
# Every folder is exported as its variable (on or off). PATH becomes: your switched-on
# folders in list order, then the PATH you already had.
# System paths (anything already on PATH) are never changed.
# The prompt shows your switched-on folders, e.g. "[FFMPEG_HDR] ~ $".
# Set PATHDECK_NO_PROMPT=1 before sourcing to skip that (use $PATHDECK_PROMPT in your own theme).

PATHDECK_DIR="${PATHDECK_DIR:-$HOME/.config/pathdeck}"

_pathdeck_dir() { awk -v n="$1" '$1==n { sub(/^[^ ]+ /, ""); print; exit }' "$PATHDECK_DIR/paths"; }
_pathdeck_drop() { awk -v n="$2" '$1!=n' "$1" > "$1.tmp" && mv "$1.tmp" "$1"; }

_pathdeck_apply() {
  [ -f "$PATHDECK_DIR/paths" ] || return 0
  local p=":$PATH:" pre="" names="" vars="" name dir
  # strip your folders, then put the switched-on ones first, in list order
  while read -r name dir; do
    p="${p//:"$dir":/:}"
    case "$name" in PATH|[!A-Za-z_]*|*[!A-Za-z0-9_]*) ;; *) export "$name=$dir"; vars="$vars $name" ;; esac
  done < "$PATHDECK_DIR/paths"
  # unset variables of folders that were removed or renamed
  for name in $(echo "${_PATHDECK_VARS-}"); do case " $vars " in *" $name "*) ;; *) unset "$name" ;; esac; done
  _PATHDECK_VARS="$vars"
  while read -r name dir; do
    grep -Fqx "$name" "$PATHDECK_DIR/active" || continue
    pre="$pre$dir:"; names="$names${names:+,}$name"
  done < "$PATHDECK_DIR/paths"
  p="${p#:}"; PATH="$pre${p%:}"; export PATH
  PATHDECK_PROMPT="${names:+[$names] }"
  hash -r
}

pathdeck() {
  mkdir -p "$PATHDECK_DIR"; touch "$PATHDECK_DIR/paths" "$PATHDECK_DIR/active"
  local cmd="${1:-ls}" n name dir; [ $# -gt 0 ] && shift
  case "$cmd" in
    add)
      [ $# -eq 2 ] && [ -d "$2" ] || { echo "usage: pathdeck add NAME EXISTING_DIR" >&2; return 1; }
      case "$1" in [!A-Z_]*|*[!A-Z0-9_]*) echo "NAME must be a variable name: A-Z, 0-9 and _, e.g. FFMPEG_HDR" >&2; return 1 ;; esac
      if [ -z "$(_pathdeck_dir "$1")" ] && { [ "$1" = PATH ] || printenv "$1" >/dev/null; }; then
        echo "$1 is already a variable; pick another name" >&2; return 1
      fi
      dir="$(cd "$2" && pwd)"
      if ! awk -v d="$dir" '{ sub(/^[^ ]+ /, "") } $0==d { f=1 } END { exit !f }' "$PATHDECK_DIR/paths"; then
        case ":$PATH:" in *:"$dir":*|*:"$dir/":*)
          echo "$dir is already on PATH; pathdeck does not change system paths" >&2; return 1 ;;
        esac
      fi
      _pathdeck_drop "$PATHDECK_DIR/paths" "$1"
      echo "$1 $dir" >> "$PATHDECK_DIR/paths" ;;
    rm) for n; do _pathdeck_drop "$PATHDECK_DIR/paths" "$n"; _pathdeck_drop "$PATHDECK_DIR/active" "$n"; done ;;
    use|on)
      for n; do [ -n "$(_pathdeck_dir "$n")" ] || { echo "unknown: $n (see pathdeck ls)" >&2; return 1; }; done
      [ "$cmd" = use ] && : > "$PATHDECK_DIR/active"
      for n; do _pathdeck_drop "$PATHDECK_DIR/active" "$n"; echo "$n" >> "$PATHDECK_DIR/active"; done ;;
    off) for n; do _pathdeck_drop "$PATHDECK_DIR/active" "$n"; done ;;
    ls)
      while read -r name dir; do
        if grep -Fqx "$name" "$PATHDECK_DIR/active"; then n='*'; else n=' '; fi
        printf '%s %-16s %s\n' "$n" "$name" "$dir"
      done < "$PATHDECK_DIR/paths"
      return ;;
    *) echo "commands: add on off use ls rm" >&2; return 1 ;;
  esac
  _pathdeck_apply
  pathdeck ls
}

# Re-apply at each prompt if the list changed (window, tray or another terminal).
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
