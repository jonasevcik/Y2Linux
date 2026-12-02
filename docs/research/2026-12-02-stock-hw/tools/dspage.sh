#!/bin/sh
# usage: dspage.sh <0-based page index NNNN> ...  -> $S/dl/ds-mt6323-pages/pNNNN.png
SP=${S:?set S to the work dir holding venv/, tools/ and dl/}
D=$SP/dl/ds-mt6323-pages; U="https://archive.org/download/mediatek_202304/MT6323L_PMIC_Data_Sheet_V1.3_20150724_jp2.zip"
for n in "$@"; do
  m="MT6323L_PMIC_Data_Sheet_V1.3_20150724_jp2/MT6323L_PMIC_Data_Sheet_V1.3_20150724_$n.jp2"
  [ -f "$D/p$n.png" ] && continue
  "$SP/venv/bin/python" -I "$SP/tools/remotezip.py" "$U" get "$m" "$D/p$n.jp2" >/dev/null && sips -s format png --resampleWidth 1400 "$D/p$n.jp2" --out "$D/p$n.png" >/dev/null && rm -f "$D/p$n.jp2"
done
ls -la $D
