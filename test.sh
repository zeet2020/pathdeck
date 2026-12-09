# run: zsh test.sh && bash test.sh
set -e
T=$(mktemp -d); export PATHDECK_DIR=$T/conf HOME=$T
mkdir -p "$T/hdr" "$T/plain"
printf '#!/bin/sh\necho hdr\n'   > "$T/hdr/ff";   chmod +x "$T/hdr/ff"
printf '#!/bin/sh\necho plain\n' > "$T/plain/ff"; chmod +x "$T/plain/ff"
. "$(dirname "$0")/pathdeck.sh"
base=$PATH
pathdeck add hdr "$T/hdr" >/dev/null; pathdeck add av1 "$T/plain" >/dev/null
pathdeck use hdr >/dev/null;      [ "$(ff)" = hdr ]
pathdeck use av1 >/dev/null;      [ "$(ff)" = plain ]
pathdeck use hdr av1 >/dev/null;  [ "$(ff)" = hdr ]       # first wins
pathdeck off hdr >/dev/null;      [ "$(ff)" = plain ]
echo "2" | pathdeck pick >/dev/null; [ "$(ff)" = plain ]
pathdeck off av1 >/dev/null;      [ "$PATH" = "$base" ]   # PATH restored exactly
rm -rf "$T"; echo ok
