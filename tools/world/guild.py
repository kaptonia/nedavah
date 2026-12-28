#!/usr/bin/env python3
"""Lays a guild with its judges on the local chain, from throwaway keys, by the same documents the real desk publishes:
each judge anchors a genesis and an amanah entry and publishes a judge document; the guild publishes its roster, covenant
and card and engages its panel on Eravon's panel book.   guild.py RPC START_BLOCK OUT.json [AUTO_ACCEPT 0|1]
Forms: eravon-main/staging-feature/P6/journey/common.rs (judge_onboard, guild_docs, engage)."""
import hashlib, json, subprocess, sys

RPC, START, OUT = sys.argv[1], int(sys.argv[2]), sys.argv[3]
AUTO = int(sys.argv[4]) if len(sys.argv) > 4 else 0
CHAIN = 84532
REGISTRY = '0x5da2894fc5260832330305f50f948401b3c904d8'
PANEL = '0x4ed1d231cd27a84517f183f1455188713dbd06d1'
USDC = '0x036cbd53842c5426634e7929541ec2318f3dcf7e'
PCH = '0x231091139f91a9d0914d6e477cb7b93aaac3dc3bbffd0cf452fe6f1fd0cf5519'
DAY = 86400
NAME, LAW = '本地测试行会', '本地测试行会约法。只看交付物是否含条款写明的元素、尺寸、格式与数量，风格不判。裁决期 14 天。'


def cast(*a):
    r = subprocess.run(['cast', *a], capture_output=True, text=True)
    if r.returncode: sys.exit(f'cast {a[0]} {a[1] if len(a) > 1 else ""}: {r.stderr.strip()}')
    return r.stdout.strip()
def canon(o): return json.dumps(o, sort_keys=True, separators=(',', ':'), ensure_ascii=False)
def sha(t): return '0x' + hashlib.sha256(t.encode()).hexdigest()
def hx(t): return '0x' + t.encode().hex()
def key(label):  # a throwaway key made from its public label: the same address every run
    k = cast('keccak', 'nedavah-local/' + label); return cast('wallet', 'address', k).lower(), k
def send(k, to, sig, *args):
    r = json.loads(cast('send', '--rpc-url', RPC, '--private-key', k, '--gas-limit', '9000000', '--json', to, sig, *args))
    if r['status'] != '0x1': sys.exit(f'{sig} reverted: {r["transactionHash"]}')
def fund(a): cast('rpc', '--rpc-url', RPC, 'anvil_setBalance', a, '0x56bc75e2d63100000')
def now(): return int(cast('block', 'latest', '-f', 'timestamp', '--rpc-url', RPC))


def quote(auto):
    # 15 words: token, premium bps, fee unit, feed, feed, max stale, fee fixed, fee bps, min, max, cap, ruling, offer, lapse, auto-accept
    w = [int(USDC, 16), 250, 0, 0, 0, 0, 0, 500, 0, 0, 0, 14 * DAY, 3 * DAY, 0, auto]
    return '0x' + ''.join(f'{x:064x}' for x in w)
QKEY = f'{CHAIN}:{PCH}:{USDC}'


def entry(who, seq, prev, kind, body):
    m = {'body': body, 'entryType': kind, 'judge': who[0], 'prev': prev, 'seq': seq, 'spec': 'galeed/1'}
    m['sig'] = cast('wallet', 'sign', '--private-key', who[1], 'galeed/1\n' + sha(canon(m)))
    t = canon(m); send(who[1], REGISTRY, 'anchorCarried(bytes32,bytes)', sha(t), hx(t)); return sha(t)


def judge(who, name):
    fund(who[0])
    g = entry(who, 0, None, 'genesis', {'statement_md': '本账本自此起。'})
    a = entry(who, 1, g, 'amanah', {'quotes': {QKEY: quote(0)}, 'text_md': LAW, 'version': 1})
    head = int(cast('block-number', '--rpc-url', RPC))
    doc = {'amanah': {'entry_id': a}, 'issued': now(), 'judge': who[0], 'kind': 'galeed.judge/1', 'name': name,
           'ledger': {'root': who[0], 'basis': {'chains': [{'chainId': CHAIN, 'fromBlock': START, 'registries': [REGISTRY], 'senders': [who[0]], 'toBlock': head}]}}}
    send(who[1], REGISTRY, 'publish(bytes)', hx(canon(doc)))


g = key('guild'); fund(g[0])
judges = [key(f'judge-{i}') for i in (1, 2, 3)]
for i, j in enumerate(judges): judge(j, f'测试判官{"甲乙丙"[i]}')
t = now(); exp = t + 365 * DAY
for doc in (
    {'chainId': CHAIN, 'expires': exp, 'guild': g[0], 'issued': t - 100, 'judges': [j[0] for j in judges], 'kind': 'galeed.roster/1', 'name': NAME},
    {'chainId': CHAIN, 'guild': g[0], 'issued': t - 100, 'kind': 'galeed.guildamanah/1', 'quotes': {QKEY: quote(AUTO)}, 'text_md': LAW, 'version': 1},
    {'guild': g[0], 'home': 'https://guild.example', 'issued': t - 50, 'kind': 'galeed.guildcard/1', 'name': NAME, 'note_md': '只在本机测试链上。'},
):
    send(g[1], REGISTRY, 'publish(bytes)', hx(canon(doc)))
send(g[1], PANEL, 'engage(bytes32,address[],bytes32[],bytes32,uint64,address)', PCH, '[' + ','.join(j[0] for j in judges) + ']',
     '[' + ','.join([sha(LAW)] * 3) + ']', '0x' + '33' * 32, str(exp), '0x' + '00' * 20)
json.dump({'guild': g[0], 'guildKey': g[1], 'name': NAME, 'pointer': f'galeed:guild:{CHAIN}:{g[0]}', 'autoAccept': bool(AUTO), 'premiumBps': 250, 'feeBps': 500,
           'judges': {j[0]: j[1] for j in judges}}, open(OUT, 'w'), ensure_ascii=False, indent=1)
print(g[0])
