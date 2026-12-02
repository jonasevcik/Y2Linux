#!/bin/sh
# usage: lk.sh <release-dir-name e.g. stock-3.2.8-fm> <lkdis.py args...>
SP=${S:?set S to the work dir holding venv/, tools/ and dl/}
R=$1; shift
exec "$SP/venv/bin/python" -I "$SP/tools/lkdis.py" "$SP/dl/$R/lk.bin" "$@"
