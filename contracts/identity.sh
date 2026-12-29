#!/bin/sh
# Recomputes Monthly's identity from the pinned compile and compares it with
# the rows of CODEHASH.md, row for row and in order: the code, every selector,
# every event topic and error selector, and the tests by name. Always from a
# clean build. Prints the rows; exits nonzero where a test fails or a row
# differs.
set -e
cd "$(dirname "$0")"
forge clean
forge build --silent
code=$(forge script script/Identity.s.sol 2>/dev/null | grep -E "^  (creationCodeHash|creationCodeSize|token|initcodeHash|runtimeCodeHash|runtimeCodeSize) " | sed 's/^  //')
if [ "$(echo "$code" | wc -l | tr -d ' ')" != 6 ]; then
  echo "identity: the script did not print the six lines of the code" >&2
  exit 1
fi
forge test --json > out/identity.tests.json 2>/dev/null || true
rows=$(
  echo "$code" | awk '{printf "| `%s` | `%s` |\n", $1, $2}'
  python3 - <<'PY'
import json, subprocess
a = json.load(open('out/Monthly.sol/Monthly.json'))
def keccak(s):
    return subprocess.run(['cast', 'keccak', s], check=True, capture_output=True, text=True).stdout.strip()
def sig(x):
    assert all(not i['type'].startswith('tuple') for i in x['inputs'])
    return x['name'] + '(' + ','.join(i['type'] for i in x['inputs']) + ')'
for s, v in sorted(a['methodIdentifiers'].items()):
    assert keccak(s)[2:10] == v
    print('| `%s` | `0x%s` |' % (s, v))
for kind, cut in (('event', 66), ('error', 10)):
    for s in sorted(sig(x) for x in a['abi'] if x['type'] == kind):
        print('| `%s` | `%s` |' % (s, keccak(s)[:cut]))
raw = open('out/identity.tests.json', encoding='utf-8', errors='replace').read()
t = json.loads(raw[raw.find('{'):])
names = sorted('%s::%s' % (k, n) for k, v in t.items() for n in v['test_results'])
bad = sorted('%s::%s' % (k, n) for k, v in t.items() for n, r in v['test_results'].items() if r['status'] != 'Success')
print('| `tests` | `%d` |' % len(names))
print('| `testsPassed` | `%d` |' % (len(names) - len(bad)))
print('| `testListSha256` | `0x%s` |' % __import__('hashlib').sha256(('\n'.join(names) + '\n').encode()).hexdigest())
PY
)
echo "$rows"
if [ "$(echo "$rows" | awk -F'`' '$2=="tests"{a=$4} $2=="testsPassed"{b=$4} END{print (a!="" && a==b) ? "ok" : "no"}')" != ok ]; then
  echo "identity: not every test passes" >&2
  exit 1
fi
if [ "$(grep -E '^\| `' CODEHASH.md)" != "$rows" ]; then
  echo "CODEHASH.md's rows are not the rows printed, row for row" >&2
  exit 1
fi
echo "CODEHASH.md agrees"
