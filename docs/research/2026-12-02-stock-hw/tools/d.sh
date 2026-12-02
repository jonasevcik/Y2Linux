#!/bin/sh
# usage: d.sh <workdir> <dis.py args...>
# <workdir> holds vmlinux and syms.txt as written by wheelfw.py (or kallsyms.py).
# Set PYTHON to an interpreter that has capstone (e.g. a venv).
W=$1; shift
exec "${PYTHON:-python3}" -I "$(dirname "$0")/dis.py" "$W/vmlinux" "$W/syms.txt" "$@"
