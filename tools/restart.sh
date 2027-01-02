#!/bin/sh
# 停下本仓的主样张（站点 8800 的那一份），再接着起；起好就回来。日志写到 $1，$2 可给 --fresh
unset WORLD SITE CHAIN_PORT SITE_PORT ROOM_PORT COMPANIES BIN # 主样张用自己的目录与端口，不沾外面给别的样张的设置
cd "$(dirname "$0")/.."; at=$(pwd -P)
mine() { for i in $(pgrep -x node); do ps -o command= -p "$i" | grep -q "^node tools/world.mjs" && lsof -a -p "$i" -d cwd -Fn 2>/dev/null | grep -qx "n$at" && ! ps eww "$i" | grep -q " SITE_PORT=" && echo "$i"; done; }
p=$(mine); [ -n "$p" ] && kill -INT $p && while kill -0 $p 2>/dev/null; do sleep .2; done
nohup node tools/world.mjs --strict $2 > "$1" 2>&1 & i=0; until grep -q "控制台 \|没有搭完\|站点停了" "$1"; do sleep .3; i=$((i+1)); [ $i -gt 2000 ] && break; done; tail -12 "$1"
