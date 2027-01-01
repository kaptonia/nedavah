#!/bin/sh
# The trading kernel: the Akhuzan Market's own source at a pinned revision, checked out beside ours,
# with kernel.patch: a listing says who may judge it, and any of them will do here.
set -e
cd "$(dirname "$0")/.."
REV=29def27
SRC=${1:-https://github.com/kaptonia/akhuzan-market}
[ -d vendor/akhuzan-market/.git ] || git clone -q --no-checkout "$SRC" vendor/akhuzan-market
cd vendor/akhuzan-market && (git cat-file -e $REV 2>/dev/null || git fetch -q origin) && git checkout -q -f $REV && git apply ../../tools/kernel.patch && git log --oneline -1
