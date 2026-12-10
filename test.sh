# run: zsh test.sh && bash test.sh
set -e
T=$(mktemp -d); export PATHDECK_DIR=$T/conf HOME=$T
mkdir -p "$T/hdr" "$T/plain"
printf '#!/bin/sh\necho HDR\n'   > "$T/hdr/ff";   chmod +x "$T/hdr/ff"
printf '#!/bin/sh\necho plain\n' > "$T/plain/ff"; chmod +x "$T/plain/ff"
. "$(dirname "$0")/pathdeck.sh"
base=$PATH
pathdeck add HDR "$T/hdr" >/dev/null; pathdeck add AV1 "$T/plain" >/dev/null
pathdeck use HDR >/dev/null;      [ "$(ff)" = HDR ]
pathdeck use AV1 >/dev/null;      [ "$(ff)" = plain ]
pathdeck use AV1 HDR >/dev/null;  [ "$(ff)" = HDR ]       # list order wins, not argument order
pathdeck off HDR >/dev/null;      [ "$(ff)" = plain ]
pathdeck off AV1 >/dev/null;      [ "$PATH" = "$base" ]   # PATH restored exactly

# system paths are read-only: a folder already on PATH can't be added
if pathdeck add SYS /usr/bin 2>/dev/null; then echo "added a system path"; exit 1; fi
pathdeck use HDR >/dev/null
[ "$PATHDECK_PROMPT" = "[HDR] " ]
case ":$PATH:" in *:/usr/bin:*) ;; *) echo "/usr/bin lost"; exit 1 ;; esac

# each folder is an exported variable; bad or taken names are refused; removing unsets it
[ "$HDR" = "$T/hdr" ]
[ "$AV1" = "$T/plain" ]
if pathdeck add bad-name "$T/hdr" 2>/dev/null; then echo "accepted bad name"; exit 1; fi
if pathdeck add HOME "$T/hdr" 2>/dev/null; then echo "accepted HOME"; exit 1; fi
pathdeck rm AV1 >/dev/null;       [ -z "${AV1-}" ]
rm -rf "$T"; echo ok
