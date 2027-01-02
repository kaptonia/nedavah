#!/usr/bin/env bash
# A creator's shop on a throwaway local chain: real Eravon contracts, a real listing, real orders, no window, no real money.
# One anvil (chain id 84532) holds Eravon, Galeed and Zikaron together. Everything lives under $W; no installed app, vault
# or public node is touched: HOME and *_DATA point under $W and *_LOOPBACK_ONLY=1 bars every node that is not this machine.
#
#   up                         build what is missing, start the chain, place the contracts, a guild with 3 judges  (again: no-op)
#   down                       stop the chain (its state is kept; up goes on from there)
#   reset                      down, and delete the world
#   persona NAME PLATFORM HANDLE DISPLAYNAME   a Zikaron root with a home, an account, a name and a payout face
#   shop NAME                  an Eravon seller vault: node, payout, deposit; with a persona NAME, bound to it by both keys
#   reader NAME                an Eravon buyer vault with ETH and USDC
#   samples NAME               the two sample bundles, naming the local guild and persona NAME
#   publish NAME ZIP           import the bundle, sign, post on the board; prints a line a piece: stage, product id, state, link
#   takedown NAME LINK         the seller takes down what publish put up
#   pay READER LINK            pay a payment link; prints order address and receipt
#   open NAME RECEIPT          the seller takes the receipt and opens the case; then the judge is drawn
#   accept ORDER               the seated judge accepts (no-op when the guild's quote accepts by itself)
#   deliver NAME ORDER DIR     claim delivery with a manifest of DIR
#   confirm READER ORDER       the buyer confirms; the money is released
#   refund NAME ORDER          the seller gives the money back
#   state ORDER | events ORDER what the chain says
#   station                    a message and file station on this machine (down stops it and its messages are gone)
#   messages seller|buyer NAME set case messages up;  say seller|buyer NAME ORDER TEXT;  hear seller|buyer NAME ORDER
#   fetch seller|buyer NAME ORDER MESSAGE DIR   a delivered file
#   erv seller|buyer NAME VERB [flags]    any other Eravon verb, e.g. erv seller ada seller-order-list
#   zik ...                    any verb of zk-local.sh on the same chain
#   mint ADDRESS USDC          test USDC (whole coins); ETH too
#   market                     Akhuzan Market's server on this chain and guild, port PORT+1 (down stops it)
#   demo                       the whole road once
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"; KIT=${KIT:-$(cd "$HERE/../.." && pwd)/kit}
# sources are taken from a commit, not from the working tree. The Eravon and Zikaron checkouts sit beside this repository
BESIDE=$(cd "$HERE/../../.." && pwd)
SRC=${SRC:-$BESIDE/eravon-main}; REV=${REV:-dc6b66957}; ZSRC=${ZSRC:-$BESIDE/zikaron-main}; ZREV_AT=${ZREV_AT:-b0af7a64}
ZK_SCRIPT=${ZK_SCRIPT:-$HERE/zk-local.sh}; ZK_TARGET=${ZK_TARGET:-$KIT/zkbin}
W=${W:-$HERE/run}; PORT=${PORT:-18745}; START=${START:-77020000}; AUTO_ACCEPT=${AUTO_ACCEPT:-0}
CHAIN=84532; R=http://127.0.0.1:$PORT
BIN=${ERAVON_BIN:-$KIT/bin/eravon}
C2=0x4e59b44847b379578588920cA78FbF26c0B4956C
BOARD=0x62d4040839c4d4b9480f0fb60028b257acef6420; LOGIC=0xaabe2b547b555d08c26ad09cec4d9436bd5c2f80
VERIFIER=0x86e73507bb79c888c968fe7ef733688957af18af; PANEL=0x4ed1d231cd27a84517f183f1455188713dbd06d1
REGISTRY=0x5da2894fc5260832330305f50f948401b3c904d8; USDC=0x036CbD53842c5426634e7929541eC2318f3dCF7e
ZREG=0x36Ea8A857a5FE813429d4D9947000C644A88809A; ZREV=0x0Af771f809358FcC2afd13Bdff98fb7cd6c9Fe42
BOOK=0x3db7c505dd25361f1a66f6c5bd96b48df27f668c; MULTICALL=0xcA11bde05977b3631167028862bE2a173976CA11
PURSE=0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80   # anvil dev account 0
PASS=${PASS:-Zk4q8Lm2}
umask 077; mkdir -p "$W"

# ---- small tools ----
j() { python3 -c 'import json,sys
v=json.load(sys.stdin)
for k in sys.argv[1].split("."): v=v[int(k)] if k.lstrip("-").isdigit() else v[k]
print(v if isinstance(v,str) else json.dumps(v,ensure_ascii=False))' "$1"; }
alive() { cast chain-id --rpc-url "$R" >/dev/null 2>&1; }
now() { cast block latest -f timestamp --rpc-url "$R"; }
settle() { local h; h=$(cast block-number --rpc-url "$R"); until [ "$(cast block-number --rpc-url "$R")" -ge $((h+${1:-1})) ]; do sleep 0.2; done; }
rpc() { cast rpc --rpc-url "$R" "$@" >/dev/null; }
send() { cast send --gas-limit 9000000 --rpc-url "$R" --private-key "$@" --json | python3 -c 'import json,sys
r=json.load(sys.stdin); print(r["transactionHash"]); sys.exit(0 if r["status"]=="0x1" else 1)'; }
key() { cast keccak "nedavah-local/$1"; }
addr() { cast wallet address --private-key "$1" | tr A-F a-f; }
lower() { tr A-F a-f; }

# ---- the chain ----
from() { mkdir -p "$KIT/$1"; git -C "$2" archive "$3" ${@:4} | tar x -C "$KIT/$1"; }   # DIR REPO REV PATHS
cargo_bin() { # CRATE BIN FLAGS: into bin/
  [ -f "$KIT/src/Cargo.toml" ] || from src "$SRC" "$REV"
  (cd "$KIT/src" && CARGO_TARGET_DIR="$KIT/target" cargo build --release --offline --locked -p "$1" --bin "$2" "${@:3}"); mkdir -p "$KIT/bin"; cp "$KIT/target/release/$2" "$KIT/bin/$2"; }
build() {
  [ -x "$BIN" ] || cargo_bin app eravon --no-default-features
  local d=$KIT/code; [ -s "$d/done" ] && return 0
  mkdir -p "$d" "$KIT/forge"/{erv,reg,usdc}/src "$KIT/forge/zk"/{zikaron-core,contracts}
  local e=$KIT/forge/from z=$KIT/forge/zfrom
  from forge/from "$SRC" "$REV" base/eravon-standard/src base/eravon-standard/foundry.toml base/galeed-core/contracts/src reference/multicall3
  from forge/zfrom "$ZSRC" "$ZREV_AT" base/zikaron-core/contracts base/contracts/lib tools/gauges/anvil-world/data
  cp "$e"/base/eravon-standard/src/*.sol "$KIT/forge/erv/src/"; cp "$e/base/galeed-core/contracts/src/GaleedRegistry.sol" "$KIT/forge/reg/src/"
  cp "$HERE/sol/LocalUSDC.sol" "$KIT/forge/usdc/src/"
  for p in erv reg usdc; do sed 's/^libs = .*/libs = []/' "$e/base/eravon-standard/foundry.toml" > "$KIT/forge/$p/foundry.toml"; (cd "$KIT/forge/$p" && forge build --offline >/dev/null 2>&1); done
  cp -R "$z/base/zikaron-core/contracts" "$KIT/forge/zk/zikaron-core/"; cp -R "$z/base/contracts/lib" "$KIT/forge/zk/contracts/"
  (cd "$KIT/forge/zk/zikaron-core/contracts"
   forge inspect --offline src/ZikaronRegistry.sol:ZikaronRegistry deployedBytecode > "$d/zregistry.run"
   forge inspect --offline src/ZikaronRevocation.sol:ZikaronRevocation deployedBytecode > "$d/zrevocation.run")
  art() { python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))[sys.argv[2]]["object"])' "$KIT/forge/$1/out/$2.sol/$2.json" "$3"; }
  art erv Eravon bytecode > "$d/logic.init"; art erv EravonVerifier bytecode > "$d/verifier.init"
  art erv EravonPanelBook bytecode > "$d/panel.init"; art erv EravonBoard bytecode > "$d/board.init"
  art reg GaleedRegistry deployedBytecode > "$d/registry.run"; art usdc LocalUSDC deployedBytecode > "$d/usdc.run"
  cp "$e/reference/multicall3/runtime.hex" "$d/multicall.run"
  tr -d '\n' < "$z/tools/gauges/anvil-world/data/succession-book.init.hex" > "$d/book.init"
  echo ok > "$d/done"
}
is() { local h; h=$(cast keccak "$(cast code "$1" --rpc-url "$R")"); [ "$h" = "$2" ] || { echo "code hash of $1 is $h, not $2" >&2; exit 1; }; }
up() {
  if alive; then [ -s "$W/guild.json" ] && { echo "already up: $R" >&2; return 0; }; echo "port $PORT is taken" >&2; exit 1; fi
  build
  local old=0; [ -s "$W/chain.json" ] && old=1
  # genesis a little in the past, 64 blocks 12 s apart, then a block a second in real time: readers walk back from the head
  local ts; ts=$(( $(date +%s) + ${AHEAD:-0} - 1000 ))
  if [ $old = 1 ]; then anvil --port "$PORT" --chain-id $CHAIN --state "$W/chain.json" --block-time 1 --silent > "$W/anvil.log" 2>&1 &
  else anvil --port "$PORT" --chain-id $CHAIN --number "$START" --timestamp $ts --state "$W/chain.json" --block-time 1 --silent > "$W/anvil.log" 2>&1 & fi
  echo $! > "$W/anvil.pid"; until alive; do sleep 0.1; done
  if [ $old = 1 ]; then rpc anvil_setTime "$(( $(date +%s) + ${AHEAD:-0} ))"; settle 2; echo "up again at $R" >&2; return 0; fi
  rpc anvil_mine 0x40 0xc; rpc anvil_setTime "$(( $(date +%s) + ${AHEAD:-0} ))"; settle 1
  put() { send $PURSE $C2 "$(cast keccak "$1")$(sed 's/^0x//' "$KIT/code/$2.init")" >/dev/null; }
  put eravon/1 logic; put eravon/1/verify verifier; put eravon/1/panel panel; put eravon/1/board board; put galeed/succession-book book
  lay() { rpc anvil_setCode "$1" "$(cat "$KIT/code/$2.run")"; }
  lay $REGISTRY registry; lay $USDC usdc; lay $MULTICALL multicall; lay $ZREG zregistry; lay $ZREV zrevocation
  is $LOGIC 0x6fa7f01827ce0ad1543d5f183920073526de54150d3a4ddcde5231dfd519d7fa
  is $VERIFIER 0x2bbc633e66fd4b81e7660302716aec28dc978145093b7cb3cd2f399ad1c4991d
  is $PANEL 0x91dc1b8a8092f9a24232897224f2cef9234c75b42e625d3b162092b49f5073d8
  is $BOARD 0xac601fba7fc2b8f38d9116c746dd485944f06d5306c4ed6930321b82b6035353
  is $REGISTRY 0x5e12bdb00bad03039a110c509428bbb7cd2247c80d27a867c391a92bd4140443
  is $ZREG 0xfa97a1d9b22fab2b52f4e27c9a965b32734c40001b565ab365d05c887118f57d
  is $ZREV 0x07a2fef228662aa2adc0a273a304ac4372898138ee1a8a8531760207988ddec2
  is $BOOK 0xdb3293b42187b8b7270e62d5eaafee45af02c9caf3a0c8fe376cb4195f2f6aca
  is $MULTICALL 0xd5c15df687b16f2ff992fc8d767b4216323184a2bbc6ee2f9c398c318e770891
  python3 "$HERE/guild.py" "$R" "$START" "$W/guild.json" "$AUTO_ACCEPT" >/dev/null
  echo "chain $CHAIN at $R; guild $(j guild < "$W/guild.json")" >&2
}
down() { [ -f "$W/station.pid" ] && { kill $(cat "$W/station.pid") 2>/dev/null || true; rm -f "$W/station.pid" "$W/station.in" "$W/stations"; }
  [ -f "$W/market.pid" ] && { kill "$(cat "$W/market.pid")" 2>/dev/null || true; rm -f "$W/market.pid"; }
  [ -f "$W/anvil.pid" ] || return 0; local p; p=$(cat "$W/anvil.pid"); kill -INT "$p" 2>/dev/null || true
  for _ in $(seq 100); do kill -0 "$p" 2>/dev/null || break; sleep 0.1; done; rm -f "$W/anvil.pid"; }
reset() { down; [ -d "$W" ] || return 0   # only a folder this script made
  if [ -f "$W/anvil.log" ] || [ -z "$(ls -A "$W")" ]; then rm -rf "$W"; else echo "$W is not a world of this script" >&2; return 1; fi; }
mint() { rpc anvil_setBalance "$1" 0x56bc75e2d63100000; send $PURSE $USDC "$(cast calldata 'mint(address,uint256)' "$1" "$(python3 -c 'import sys; from decimal import Decimal; print(int(Decimal(sys.argv[1])*10**6))' "$2")")" >/dev/null; }

# ---- Zikaron, on the same chain ----
zik() { W="$W/zk" PORT=$PORT CHAIN=$CHAIN CARGO_TARGET_DIR="$ZK_TARGET" SRC="$ZSRC" bash "$ZK_SCRIPT" "$@"; }
root() { cat "$W/zk/authors/$1/root"; }
persona() { zik author "$1" "$2" "$3" "$(key "payout-$1")" "$4"; }

# ---- Eravon ----
erv() { # seat name verb flags
  local seat=$1 n=$2 v=$3 d=$W/$1-$2; shift 3
  env -i PATH="$PATH" HOME="$d/home" TMPDIR="${TMPDIR:-/tmp}" LANG=en_US.UTF-8 ERAVON_DATA="$d/machine" ERAVON_LOOPBACK_ONLY=1 ZIKARON_LOOPBACK_ONLY=1 \
    ERAVON_POST_STATIONS="$(cat "$W/stations" 2>/dev/null || echo 'directory=ws://127.0.0.1:1;inbox=ws://127.0.0.1:1;files=http://127.0.0.1:2')" \
    "$BIN" "$v" --data "$d/data" --now "$(now)" --passcode-file "$d/pass" "$@" || { local rc=$?; echo; return $rc; }; echo; }
vault() { # seat name words
  local d=$W/$1-$2; [ -e "$d" ] && { echo "$1 $2 exists" >&2; return 1; }
  mkdir -p "$d"/{home,machine,data}; printf '%s\n' "$PASS" > "$d/pass"
  if [ -n "$3" ]; then printf '%s\n' "$3" > "$d/words"; set -- "$1" "$2" --phrase-file "$d/words"; else set -- "$1" "$2" --mnemonic-out "$d/words"; fi
  local seat=$1 n=$2; shift 2
  erv "$seat" "$n" "$seat-vault-init" --chain $CHAIN --label "$n" "$@" > "$d/vault.json"; j address < "$d/vault.json" | lower > "$d/address"
  erv "$seat" "$n" "$seat-settings-endpoints" --chain $CHAIN --nodes "$R" >/dev/null; }
who() { cat "$W/$1-$2/address"; }
shop() { local n=$1 a words=""; [ "$n" = ada ] && words="test test test test test test test test test test test junk"
  vault seller "$n" "$words"; a=$(who seller "$n"); mint "$a" 1000
  erv seller "$n" seller-payout-set --own true >/dev/null
  erv seller "$n" seller-payways-set --chain $CHAIN --fund-own true --open-window 172800 --buyer-may-open false --auto-open true >/dev/null
  erv seller "$n" seller-fund-setup --chain $CHAIN --token $USDC --amount 1000000000000 --send true >/dev/null
  erv seller "$n" seller-fund-check --chain $CHAIN --token $USDC > "$W/seller-$n/fund.json"
  if [ -f "$W/zk/authors/$n/root" ]; then
    local sig; sig=$(erv seller "$n" seller-face-consent --identity "$(root "$n")" | j consent)
    ( W="$W/zk" PORT=$PORT CHAIN=$CHAIN CARGO_TARGET_DIR="$ZK_TARGET" SRC="$ZSRC"; export W PORT CHAIN CARGO_TARGET_DIR SRC
      bash "$ZK_SCRIPT" P "$n" face-key --address "$a" --role eravon-seller --sig "${sig##*:}" && bash "$ZK_SCRIPT" send "$n" ) > "$W/seller-$n/face.log" 2>&1
  fi
  echo "$a"; }
reader() { local words=""; [ "$1" = ben ] && words="abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"
  vault buyer "$1" "$words"; mint "$(who buyer "$1")" 1000; who buyer "$1"; }
samples() { python3 "$HERE/bundle.py" "$W/bundles" "$(j guild < "$W/guild.json")" "$([ -f "$W/zk/authors/$1/root" ] && root "$1" || who seller "$1")" "$HERE/samples/img-1.jpg"; }
publish() { # a series: the fees of stage k+1 are known only once stage k is signed, so save it (its fees are shown) and publish again
  local n=$1 d=$W/seller-$1 fp i; fp=$(said "$d/import.json" fingerprint erv seller "$n" seller-product-import --file "$2")
  for _ in $(seq 16); do
    if erv seller "$n" seller-product-publish --bundle "$fp" --send true > "$d/publish-$fp.json"; then links "$n" | tee -a "$d/listed.txt"; return 0; fi
    i=$(python3 -c 'import json,sys
print(next((c["id"] for c in json.load(open(sys.argv[1])).get("chains",[]) if c.get("why",{}).get("token")=="E_GOODS_FEES_UNSEEN"),""))' "$d/publish-$fp.json")
    [ -n "$i" ] || { cat "$d/publish-$fp.json" >&2; return 1; }
    said "$d/save.json" id erv seller "$n" seller-product-save --id "$i" >/dev/null
  done; return 1; }
links() { # NAME: of the last import, stage, product id, posting transaction, payment link
  local i
  for i in $(python3 -c 'import json,sys
d=json.load(open(sys.argv[1]))
for i,p in enumerate(d["products"],1): print("%d:%s"%(i if d["seriesId"] else 0, p["pieces"][0]["id"]))' "$W/seller-$1/import.json"); do
    erv seller "$1" seller-product-show --id "${i#*:}" | python3 -c 'import json,sys
v=json.load(sys.stdin); p=v["group"]["pieces"][0]; print(sys.argv[1], p["id"], p["state"], p["link"])' "${i%%:*}"; done; }
said() { # FILE KEY VERB...: run it, keep the answer in FILE, print KEY of it, or the refusal
  local f=$1 k=$2; shift 2; if "$@" > "$f"; then j "$k" < "$f"; else cat "$f" >&2; return 1; fi; }
pay() { said "$W/buyer-$1/pay.json" orders.0.instance erv buyer "$1" buyer-link-pay --link "$2" --candidate 0 --send true && j orders.0.receipt < "$W/buyer-$1/pay.json"; }
open() { local d=$W/seller-$1 id; id=$(said "$d/paste.json" id erv seller "$1" seller-receipt-paste --receipt "$2")
  # with the passcode the same run opens a paid order; one block later the guild's judge can be drawn (by --id: a --scan does not draw)
  settle 2; said "$d/watch.json" state erv seller "$1" seller-watch --id "$id" --send true >/dev/null; j instance < "$d/paste.json"; }
word() { cast call --rpc-url "$R" "$1" "$2" "${@:4}" | python3 -c 'import sys; h=sys.stdin.read().strip()[2:]; i=int(sys.argv[1]); print(h[64*i:64*i+64])' "$3"; }
caseid() { cast logs --rpc-url "$R" --from-block "$START" --address "$1" 0x134d4fbd3d49f10c4ceaf0151ac322e34cf9bbb86390fba208bb02246c3022d7 --json | j 0.topics.1; }
accept() { local c g; c=$(caseid "$1"); g=0x$(word "$1" 'seatOf(bytes32,uint64)' 1 "$c" 0 | cut -c25-)
  [ $((16#$(word "$1" 'seatOf(bytes32,uint64)' 7 "$c" 0))) = 0 ] || { echo "accepted already"; return 0; }
  send "$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["judges"][sys.argv[2]])' "$W/guild.json" "$g")" "$1" "$(cast calldata 'accept(bytes32,uint64)' "$c" 0)"; }
deliver() { said "$W/seller-$1/claim.json" txHash erv seller "$1" seller-claim --instance "$2" --case "$(caseid "$2")" --manifest-dir "$3" --send true; }
confirm() { said "$W/buyer-$1/confirm.json" txHash erv buyer "$1" buyer-confirm --instance "$2" --send true; }
takedown() { local i; i=$(awk -v l="$2" '$4==l{i=$2} END{print i}' "$W/seller-$1/listed.txt"); [ -n "$i" ] || { echo "not listed from here" >&2; return 1; }; said "$W/seller-$1/down.json" id erv seller "$1" seller-product-revoke --id "$i" --send true; }
refund() { said "$W/seller-$1/refund.json" txHash erv seller "$1" seller-refund --instance "$2" --send true; }
state() { local p; p=$(word "$1" 'status()' 0 2>/dev/null || true); [ -n "$p" ] || { echo "not opened, holds $(cast call --rpc-url "$R" $USDC 'balanceOf(address)(uint256)' "$1") units"; return 0; }
  local t="" c; c=$(caseid "$1")
  if [ $((16#$(word "$1" 'status()' 1))) -gt 0 ]; then t=" judge 0x$(word "$1" 'seatOf(bytes32,uint64)' 1 "$c" 0 | cut -c25-)"; [ $((16#$(word "$1" 'seatOf(bytes32,uint64)' 7 "$c" 0))) -gt 0 ] && t="$t accepted" || t="$t seated"; fi
  echo "$(python3 -c 'import sys; print("none funded claimed disputed refunded released settled ruled resigned lapsed".split()[int(sys.argv[1],16)])' "$p")$t"; }
events() { cast logs --rpc-url "$R" --from-block "$START" --address "$1" --json | python3 -c '
import json,sys,subprocess
sig="Opened(bytes32,address,address,address,uint256,bytes32) Priced(address,uint256,uint256,uint256,uint256,uint64) PanelFrozen(address,address,uint256,bytes32,address) DrawArmed(uint64,uint64) Seated(address,bytes32,uint64) DeliveryClaimed(bytes32) Confirmed() Disputed() Refunded(uint8) Settled(uint16) Ruled(uint64,bytes32) Resigned(bytes32,uint8) Lapsed(uint16) Closed(uint8,uint256,uint256,uint256,uint256) Swept(address,address,uint256) Committed(bytes32,address,bytes32)".split()
names={subprocess.run(["cast","keccak",s],capture_output=True,text=True).stdout.strip():s for s in sig}
for l in json.load(sys.stdin):
    d=l["data"][2:]; print(int(l["blockNumber"],16), names.get(l["topics"][0],l["topics"][0]), " ".join(t for t in l["topics"][1:]), "|", " ".join(d[i:i+64].lstrip("0") or "0" for i in range(0,len(d),64)), l["transactionHash"])'; }

# ---- case messages: a message and file station on this machine, from the Eravon tree ----
station() { local b=${STATION_BIN:-$KIT/bin/casepost-stand} r f; rm -f "$W/station.in"; mkfifo "$W/station.in"
  [ -x "$b" ] || cargo_bin eravon-casepost-stand casepost-stand
  "$b" serve < "$W/station.in" > "$W/station.log" 2>&1 & echo $! > "$W/station.pid"
  sleep 2147483 > "$W/station.in" & echo $! >> "$W/station.pid"     # it serves for as long as its input stays open
  until grep -q '^files ' "$W/station.log"; do sleep 0.1; done
  r=$(sed -n 's/^relay //p' "$W/station.log"); f=$(sed -n 's/^files //p' "$W/station.log"); echo "directory=$r;inbox=$r;files=$f" > "$W/stations"; cat "$W/stations"; }
messages() { erv "$1" "$2" "$1-settings-messages" --on true; }     # seller|buyer NAME: set case messages up, once
say() { said "$W/$1-$2/say.json" id erv "$1" "$2" "$1-message-send" --instance "$3" --line all --text "$4"; }
fetch() { said "$W/$1-$2/fetch.json" file erv "$1" "$2" "$1-message-fetch" --instance "$3" --message "$4" --out "$5"; }
hear() { erv "$1" "$2" "$1-message-list" --instance "$3" --line all | python3 -c 'import json,sys
for m in json.load(sys.stdin)["messages"]: print(m["from"], m["kind"], m["text"], json.dumps(m.get("file") or {}, ensure_ascii=False), m["id"])'; }

# ---- the market server, reading this chain, as a check that a site's kernel sees what was published ----
market() { local m=${MARKET:-$BESIDE/akhuzan-market} mp=$((PORT+1)) d=$W/market g; g=$(j guild < "$W/guild.json"); mkdir -p "$d/data"
  cat > "$d/config.toml" <<T
data_dir = "$d/data"
web_dir = "$m/web"
listen = "127.0.0.1:$mp"
site_origin = "http://127.0.0.1:$mp"
secret = "$(cast keccak market-secret-local | cut -c3-)"
trading = true
eravon_open = true
eravon_update = true
[guild]
address = "$g"
name = "本地测试行会"
name_en = "Local test guild"
[chains.base-sepolia]
id = $CHAIN
name = "Base Sepolia"
name_zh = "Base Sepolia"
short = "Base Sepolia"
short_zh = "Base Sepolia"
explorer = "https://sepolia.basescan.org"
logs = ["$R"]
rpc = ["$R"]
browser_rpc = ["$R"]
board_from = $START
logic_from = $START
confirmations = 1
poll_secs = 1
tip_poll_ms = 500
op_stack = true
T
  "${MARKET_BIN:-$m/target/release/akhuzan-market}" --config "$d/config.toml" run > "$d/server.log" 2>&1 & echo $! > "$W/market.pid"
  until curl -sf "http://127.0.0.1:$mp/api/config" >/dev/null; do kill -0 "$(cat "$W/market.pid")" || { cat "$d/server.log"; return 1; }; sleep 0.2; done; echo "http://127.0.0.1:$mp"; }

demo() {
  local r o rc l files=$W/files; up
  [ -f "$W/zk/authors/ada/root" ] || persona ada youtube test AdaTest
  [ -d "$W/seller-ada" ] || shop ada; [ -d "$W/buyer-ben" ] || reader ben
  samples ada; mkdir -p "$files"; echo "the finished picture" > "$files/final.txt"
  publish ada "$W/bundles/digital.zip" | tee "$W/digital.links"; publish ada "$W/bundles/commission.zip" | tee "$W/commission.links"
  while read -r st id tx l; do
    pay ben "$l" > "$W/pay.out"; o=$(sed -n 1p "$W/pay.out"); rc=$(sed -n 2p "$W/pay.out"); echo "== stage $st: $o"; state "$o"
    open ada "$rc" >/dev/null; state "$o"; accept "$o" >/dev/null; state "$o"
    deliver ada "$o" "$files" >/dev/null; state "$o"; confirm ben "$o" >/dev/null; state "$o"; events "$o"
  done < <(cat "$W/digital.links" "$W/commission.links")
}
c=${1:-}; [ -n "$c" ] || { sed -n '2,/^set -euo/p' "$0" | sed '$d'; exit 2; }; shift; "$c" "$@"
