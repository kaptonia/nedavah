#!/usr/bin/env bash
# Real Zikaron identities and faces on a throwaway anvil. Touches nothing outside this folder:
# HOME and ZIKARON_DATA point under $W, and ZIKARON_LOOPBACK_ONLY=1 bars every non-loopback node.
#
#   zk-local.sh up                       build the CLI if missing, start anvil, place the 3 contracts
#   zk-local.sh author NAME PLATFORM HANDLE PAYOUT_PRIVKEY DISPLAYNAME
#                                        one author on the plain-folder road (no vault); prints the root
#   zk-local.sh bind NAME PLATFORM HANDLE        add an account face
#   zk-local.sh payout NAME PAYOUT_PRIVKEY       add an address face, role payout
#   zk-local.sh release NAME ENTRYID             release a face
#   zk-local.sh table ROOT                       face table JSON, by root alone (what a site knows)
#   zk-local.sh vault NAME                       one author on the vault road (vault-init, passcode file)
#   zk-local.sh down                     stop the anvil this script started
#   zk-local.sh demo                     up, author, release, rebind, vault, down
#
# env: CHAIN (11155111 default, or 8453, 84532, 1)  PORT (18545)  W (work folder)
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
SRC=${SRC:-$(cd "$HERE/../../.." && pwd)/zikaron-main}
W=${W:-$HERE/zk/run}; PORT=${PORT:-18545}; CHAIN=${CHAIN:-11155111}
R=http://127.0.0.1:$PORT
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$HERE/zk/target}
BIN=$CARGO_TARGET_DIR/release/zikaron
# anvil dev account 0 pays for the book and the funding
PURSE=0xac0974bec39a17e36ba4a6b4d238ff944bacb478cbed5efcae784d7bf4f2ff80
BOOK=0x3db7c505dd25361f1a66f6c5bd96b48df27f668c
PASS=${PASS:-Zk4q8Lm2}   # throwaway: 8 letters or digits
case $CHAIN in
  11155111) FROM=12101380
            REG=0xC29410B882c4C3b77e33659d2f06ac563e7B08a3; REV=0x506E536d4b463f48BB053Fe7C3DF265BC21B02Fe;;
  1)        FROM=26387029;;
  8453)     FROM=70877383;;
  84532)    FROM=74004554;;
  *) echo "chain $CHAIN has no row in zikaron-anchor/src/deploy.rs" >&2; exit 2;;
esac
REG=${REG:-0x36Ea8A857a5FE813429d4D9947000C644A88809A}; REV=${REV:-0x0Af771f809358FcC2afd13Bdff98fb7cd6c9Fe42}
umask 077; mkdir -p "$W"/{home,data,authors,sec}
zk() { env HOME="$W/home" ZIKARON_DATA="${DATA:-$W/data}" ZIKARON_LOOPBACK_ONLY=1 LANG=en_US.UTF-8 ZKA_TIMEOUT_SECS=10 "$BIN" "$@"; }
get() { python3 -c 'import json,sys
v=json.load(sys.stdin)
for k in sys.argv[1].split("."): v=v[int(k)] if k.isdigit() else v[k]
print(v)' "$1"; }
low() { tr 'A-F' 'a-f'; }
# the table reads to the last block at or before (newest head time - 1 s), so wait two blocks
settle() { local h; h=$(cast block-number --rpc-url $R); until [ "$(cast block-number --rpc-url $R)" -ge $((h+2)) ]; do sleep 0.2; done; }

up() {
  [ -x "$BIN" ] || (cd "$SRC" && cargo build --release --offline --locked -p app --no-default-features --bin zikaron)
  if [ ! -s "$W/registry.hex" ]; then
    mkdir -p "$W/stage/zikaron-core" "$W/stage/contracts"
    cp -R "$SRC/base/zikaron-core/contracts" "$W/stage/zikaron-core/"; cp -R "$SRC/base/contracts/lib" "$W/stage/contracts/"
    (cd "$W/stage/zikaron-core/contracts"
     forge inspect --offline src/ZikaronRegistry.sol:ZikaronRegistry deployedBytecode > "$W/registry.hex"
     forge inspect --offline src/ZikaronRevocation.sol:ZikaronRevocation deployedBytecode > "$W/revocation.hex")
  fi
  if cast chain-id --rpc-url $R >/dev/null 2>&1; then echo "port $PORT is taken" >&2; exit 1; fi
  # genesis in the past, then 64 blocks 12 s apart, then real time: the reader walks back from the head
  anvil --port $PORT --chain-id $CHAIN --number $FROM --timestamp $(($(date +%s)-1000)) --block-time 1 --silent > "$W/anvil.log" 2>&1 &
  echo $! > "$W/anvil.pid"
  until cast chain-id --rpc-url $R >/dev/null 2>&1; do sleep 0.1; done
  cast rpc anvil_mine 0x40 0xc --rpc-url $R >/dev/null
  cast rpc anvil_setTime "$(date +%s)" --rpc-url $R >/dev/null
  cast send --private-key $PURSE 0x4e59b44847b379578588920cA78FbF26c0B4956C \
    "$(cast keccak galeed/succession-book)$(sed 's/^0x//' "$SRC/tools/gauges/anvil-world/data/succession-book.init.hex" | tr -d '\n')" --rpc-url $R >/dev/null
  cast rpc anvil_setCode $REG "$(cat "$W/registry.hex")" --rpc-url $R >/dev/null
  cast rpc anvil_setCode $REV "$(cat "$W/revocation.hex")" --rpc-url $R >/dev/null
  code() { local h; h=$(cast keccak "$(cast code "$1" --rpc-url $R)"); [ "$h" = "$2" ] || { echo "code hash of $1 is $h" >&2; exit 1; }; }
  code $REG  0xfa97a1d9b22fab2b52f4e27c9a965b32734c40001b565ab365d05c887118f57d
  code $REV  0x07a2fef228662aa2adc0a273a304ac4372898138ee1a8a8531760207988ddec2
  code $BOOK 0xdb3293b42187b8b7270e62d5eaafee45af02c9caf3a0c8fe376cb4195f2f6aca
  echo "chain $CHAIN at $R, three contracts in place" >&2
}
down() { [ -f "$W/anvil.pid" ] && kill "$(cat "$W/anvil.pid")" 2>/dev/null; rm -f "$W/anvil.pid"; }

# ---- plain-folder road: key in a file, ledger in a folder ----
P() { local n=$1; shift; local v=$1; shift; zk "$v" --key-file "$W/authors/$n/key" --ledger "$W/authors/$n/ledger" --endpoint $CHAIN=$R "$@"; }
# one transaction a call; the genesis first, then each face entry carried in calldata; loop until nothing is left
send() { local n=$1 out rc; while :; do set +e; out=$(P "$n" anchor 2>/dev/null); rc=$?; set -e
    [ $rc = 0 ] && { echo "$out" >&2; continue; }
    case $out in *'"E_ON_CHAIN"'*|*'"QUEUE_EMPTY"'*) break;; *) echo "$out" >&2; return 1;; esac; done; settle; }
root() { cat "$W/authors/$1/root"; }
bind() { P "$1" face-account --platform "$2" --handle "$3"; echo; send "$1"; }
payout() { # the address's own key signs the consent, personal_sign (EIP-191) over "zikaron.face/1\n0x<sha256 of the declaration>"
  local a h sig; a=$(cast wallet address --private-key "$2" | low)
  h=$(printf 'zikaron.face/1\nroot:%s\naddress:%s\nrole:payout' "$(root "$1")" "$a" | shasum -a 256 | cut -c1-64)
  sig=$(cast wallet sign --private-key "$2" "$(printf 'zikaron.face/1\n0x%s' "$h")")
  P "$1" face-key --address "$a" --role payout --sig "$sig"; echo; send "$1"; }
release() { P "$1" face-release --subject "$2"; echo; send "$1"; }
table() { zk face-table --root "$1" --endpoint $CHAIN=$R; echo; }
author() { local n=$1 k; [ -e "$W/authors/$n" ] && { echo "author $n exists" >&2; return 1; }
  mkdir -p "$W/authors/$n/ledger"; k=$(zk keygen)
  echo "$k" | get privkey > "$W/authors/$n/key"; echo "$k" | get address > "$W/authors/$n/root"
  cast rpc anvil_setBalance "$(root "$n")" 0x56bc75e2d63100000 --rpc-url $R >/dev/null
  zk init --key-file "$W/authors/$n/key" --ledger "$W/authors/$n/ledger" --statement "NEDAVAH test author $n" >&2; echo >&2
  P "$n" face-home --chain $CHAIN >&2; echo >&2
  send "$n"                       # the home must be read from chain before any other face is accepted
  P "$n" face-account --platform "$2" --handle "$3" >&2; echo >&2
  P "$n" face-name --name "$5" >&2; echo >&2   # 1 to 32 characters, no space
  payout "$n" "$4" >&2
  root "$n"; }

# ---- vault road: vault-init and a passcode file ----
vault() { local n=$1 D L A pf C

  export DATA="$W/vault-$n"; pf="$W/sec/$n.pass"
  printf '%s\n' "$PASS" > "$pf"
  zk vault-init --passcode-file "$pf" --mnemonic-out "$W/sec/$n.words" --name custom --label "$n" --statement "NEDAVAH test vault $n" > "$W/vault-$n.json"
  D=$(get data < "$W/vault-$n.json"); L=$(get path < "$W/vault-$n.json")/ledger; A=$(get address < "$W/vault-$n.json")
  V() { local v=$1 rc=0; shift; zk "$v" --ledger "$L" --passcode-file "$pf" "$@" || rc=$?; echo; return $rc; }
  sendv() { local out rc; while :; do set +e; out=$(V anchor 2>/dev/null); rc=$?; set -e; [ $rc = 0 ] && { echo "$out"; continue; }
      case $out in *'"QUEUE_EMPTY"'*) break;; *) echo "$out"; return 1;; esac; done; settle; }
  # "custom" gives a home with no chain at all; add this one and make it the writing chain
  zk chain-add --data "$D" --passcode-file "$pf" --chain $CHAIN --name local --endpoint $CHAIN=$R --registry $REG --revocations $REV --book-address $BOOK --from-block $FROM; echo
  zk chain-move --data "$D" --passcode-file "$pf" --chain $CHAIN; echo
  zk auto-anchor --data "$D" --passcode-file "$pf" --auto on; echo
  cast rpc anvil_setBalance "$A" 0x56bc75e2d63100000 --rpc-url $R >/dev/null
  V face-home --chain $CHAIN; sendv
  V face-account --platform youtube --handle "$n"
  V face-name --name "$n"
  C=$(zk face-consent --data "$D" --passcode-file "$pf" --identity "$A" --role payout | get consent)
  V face-key --address "$A" --role payout --sig "${C##*:}"
  sendv
  V face-table; unset DATA; }

demo() {
  trap down EXIT; up
  local r e; r=$(author ada youtube test 0x59c6995e998f97a5a0044966f0945389dc9e86dae88c7a8412f4603b6b78690d AdaTest)
  echo "== table of $r"; table "$r" | tee "$W/table-1.json"
  e=$(python3 -c 'import json,sys
print([f for f in json.load(sys.stdin)["table"]["faces"] if f["kind"]=="account"][0]["spans"][-1]["entry"])' < "$W/table-1.json")
  echo "== release $e"; release ada "$e"; table "$r" | tee "$W/table-2.json"
  echo "== bind again"; bind ada youtube test; table "$r" | tee "$W/table-3.json"
  echo "== vault road"; vault bea; }
c=${1:-demo}; [ $# -gt 0 ] && shift; "$c" "$@"
