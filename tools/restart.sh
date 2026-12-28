#!/bin/sh
# 停下自己起的样张世界，再接着起；起好就回来。日志写到 $1
cd "$(dirname "$0")/.."; pkill -INT -f "node tools/world.mjs"; while pgrep -f "node tools/world.mjs" >/dev/null; do sleep .2; done
nohup node tools/world.mjs --strict $2 > "$1" 2>&1 & i=0; until grep -q "控制台\|没有搭完\|站点停了" "$1"; do sleep .3; i=$((i+1)); [ $i -gt 330 ] && break; done; tail -12 "$1"
