#!/bin/zsh
# nedavah 每月订阅合约 Monthly:经公共 CREATE2 部署器发到以太坊主网,一笔。构造参数是主网 USDC,已接在初始码末尾;谁发都落在同一地址,发完没有管理人。
#   ./deploy.sh dryrun         不发。核:链号、部署器、USDC、预测地址、已有码与否、估 gas、约多少 ETH、发的钱包余额够不够
#   ./deploy.sh send mainnet   先把上面几样再核一遍并印出,再问一次口令,发一笔;已有码即不发;读回核码摘要与 token()
#   ./deploy.sh verify         读回码摘要与 token(),与定值比
# 只认以太坊主网(链号 1)。发的钱包与钥档由环境变量给:DEPLOYER=<发的钱包地址> DEPLOYERKEY=<钥档的路径>;节点可用 RPC=<地址> 换。
# 口令只在这里输,存进本进程私有的临时档(600)交 cast,退出即删;不进命令行参数,不落别处。
set -euo pipefail
cd "$(dirname "$0")"
F=0x4e59b44847b379578588920cA78FbF26c0B4956C
A=0x092581F8413CA5f6A866816b0F8Aea62C99CA902
SALT=0x5128df7aef3c7d1261054c268954bc2339b6dc00cc47b9cd3e6951fd6554a045
INITHASH=0xd4e3488f763dc02b1feacefc25d9d1433069e8fb4738f0164bc03a01a7e95ed0
CODEHASH=0x312357ae4fd3f7c27bb1c6bb4009a43ca29002c079ca0b0804ac62f867c1316f
TOKEN=0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48
RPC=${RPC:-https://ethereum-rpc.publicnode.com}
die() { echo "!! $*" >&2; exit 1; }
same() { [ "$(cast to-check-sum-address "$1")" = "$(cast to-check-sum-address "$2")" ]; }
# 那个地址上现在是什么:无码;码摘要对且 token() 答主网 USDC;或别的
state() {
  local code t; code=$(cast code $A --rpc-url $RPC) || return 1
  [ "$code" = 0x ] && { echo 无码; return; }
  [ "$(cast keccak "$code")" = $CODEHASH ] || { echo "码摘要 $(cast keccak "$code") 不对"; return; }
  t=$(cast call $A 'token()(address)' --rpc-url $RPC) || { echo "码摘要对,token() 读不到"; return; }
  same "$t" $TOKEN && echo "码摘要对,token() 答主网 USDC" || echo "码摘要对,token() 答 $t,不是主网 USDC"
}
[ "$(cast keccak "$(cat Monthly.initcode)")" = $INITHASH ] || die "初始码摘要与定值不符"
[ "$(cast keccak nedavah/monthly)" = $SALT ] || die "盐不符"
[ "0x$(tail -c 41 Monthly.initcode | tr -d '\n' | tr 'A-F' 'a-f')" = "$(echo $TOKEN | tr 'A-F' 'a-f')" ] || die "初始码末尾的构造参数不是主网 USDC"
DATA=$SALT$(cut -c3- Monthly.initcode | tr -d '\n')
me() { [ -n "${DEPLOYER:-}" ] || die "先给 DEPLOYER=<发的钱包地址>"; echo $DEPLOYER; }
# 发之前要成立的几样;成立即印一行,答真;已部署答 3
ready() {
  local who got gas price bal s
  who=$(me) || return 1
  [ "$(cast chain-id --rpc-url $RPC)" = 1 ] || { echo "节点 $RPC 答的不是以太坊主网"; return 1; }
  [ "$(cast code $F --rpc-url $RPC)" != 0x ] || { echo "链上没有公共部署器"; return 1; }
  [ "$(cast code $TOKEN --rpc-url $RPC)" != 0x ] || { echo "链上 $TOKEN 没有码,不是主网 USDC"; return 1; }
  s=$(state); [ "$s" = 无码 ] || { echo "$A 已部署:$s"; return 3; }
  got=$(cast call --from $who $F "$DATA" --rpc-url $RPC)
  same "0x${got: -40}" $A || { echo "预测地址 $got 不对"; return 1; }
  gas=$(cast estimate --from $who $F "$DATA" --rpc-url $RPC); price=$(cast gas-price --rpc-url $RPC); bal=$(cast balance $who --rpc-url $RPC)
  python3 -I - "$gas" "$price" "$bal" "$who" <<'P'
import sys
g,p,b=map(int,sys.argv[1:4]); me=sys.argv[4]
need=g*p*2  # 按两倍现价留余量:cast 按上限预付
print(f"未部署,预测地址对;gas 约 {g:,},现价约 {g*p/1e18:.6f} ETH;发的钱包 {me[:6]}…{me[-4:]} 有 {b/1e18:.6f} ETH,{'够' if b>=need else '不够'}")
sys.exit(0 if b>=need else 1)
P
}
verb=${1:-}; [ $# -gt 0 ] && shift
case "$verb" in
  dryrun) rc=0; ready || rc=$?; [ $rc = 0 ] || [ $rc = 3 ] || exit 1;;
  send)
    [ "${1:-}" = mainnet ] || die "send 要写明 mainnet"
    [ -n "${DEPLOYERKEY:-}" ] || die "先给 DEPLOYERKEY=<钥档的路径>"
    rc=0; ready || rc=$?
    case $rc in 0) ;; 3) echo "已部署,没有要发的"; exit 0;; *) die "不满足,一笔未发";; esac
    PF=$(umask 077; mktemp "${TMPDIR:-/tmp}/monthly-pw.XXXXXX"); trap 'rm -f "$PF"' EXIT INT TERM
    read -rs "PW?口令(部署钥 $(me)):"; echo; print -rn -- "$PW" > "$PF"; unset PW
    echo "发 mainnet"
    cast send $F "$DATA" --from $(me) --keystore "$DEPLOYERKEY" --password-file "$PF" --rpc-url $RPC | grep -E '^(transactionHash|blockNumber|status|gasUsed) '
    # 公共节点背后有好几台,有的慢几块:读到码摘要对且 token() 对才算,至多等三分钟
    for i in {1..36}; do s=$(state) || s=没读到; [ "$s" = "码摘要对,token() 答主网 USDC" ] && break; sleep 5; done
    echo "读回 $A $s"; [ "$s" = "码摘要对,token() 答主网 USDC" ] || die "等了三分钟还没读对;过一会儿跑 ./deploy.sh verify 再看";;
  verify) [ "$(cast chain-id --rpc-url $RPC)" = 1 ] || die "节点 $RPC 答的不是以太坊主网"; s=$(state); echo "$A $s"; [ "$s" = "码摘要对,token() 答主网 USDC" ];;
  *) sed -n 2,7p "$0"; exit 2;;
esac
