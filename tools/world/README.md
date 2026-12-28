# A creator's shop on a local chain

`erv-local.sh` gives a real Eravon listing, real orders and a real Zikaron persona on one throwaway anvil. No window, no real money, no public node. Run it without arguments for the verb list.

```
./erv-local.sh demo                         # everything once, about 2 min
```

Step by step (times on one Mac):

| command | time | prints |
|---|---|---|
| `./erv-local.sh up` | 19 s, 2 s when resumed | `chain 84532 at http://127.0.0.1:18745; guild 0xe31b…eea7` |
| `./erv-local.sh persona ada youtube test AdaTest` | 16 s | last line: the root |
| `./erv-local.sh shop ada` | 10 s | seller address `0x98e503f35d0a019cb0a251ad243a4ccfcf371f46` |
| `./erv-local.sh reader ben` | 3 s | buyer address `0x55f65515da120c6ab900cabf857c9eacbe5edf86` |
| `./erv-local.sh samples ada` | 0.1 s | two zips in `run/bundles/` |
| `./erv-local.sh publish ada run/bundles/digital.zip` | 4 s | `0 p1798432950 listed eravon://open?e=…` |
| `./erv-local.sh publish ada run/bundles/commission.zip` | 9 s | three such lines, stages 1 to 3 |
| `./erv-local.sh pay ben "eravon://open?e=…"` | 4 s | order address, then `eravon-receipt:…` |
| `./erv-local.sh open ada "eravon-receipt:…"` | 8 s | order address |
| `./erv-local.sh accept 0x<order>` | 1 s | transaction |
| `./erv-local.sh deliver ada 0x<order> DIR` | 1 s | transaction |
| `./erv-local.sh confirm ben 0x<order>` | 2 s | transaction |
| `./erv-local.sh state 0x<order>` | 0.1 s | `released judge 0xe1b8…c66e accepted` |
| `./erv-local.sh down` / `reset` | 0.2 s | state kept / deleted |

Case messages and automatic delivery: `station`, `messages seller ada`, `messages buyer ben`, then `say`, `hear`, `fetch`.

## Environment

`W` world folder (`./run`), `PORT` (18745), `START` first block (77020000), `AUTO_ACCEPT=1` guild quote that seats an accepted judge (read by `up`), `ERAVON_BIN` (`bin/eravon`), `REV` and `SRC` the Eravon commit and checkout built from (`../eravon-main` beside this repository), `ZREV_AT` and `ZSRC` the same for Zikaron (`../zikaron-main`), `PASS` the vault passcode, `MARKET_BIN`. Use the same `W` and `PORT` for every call of a world.

## Files

- `guild.py`: the guild, three judges, their documents and panel. Keys and addresses are the same every run; they are written to `run/guild.json`.
- `bundle.py OUTDIR GUILD ACCOUNT IMAGE.jpg [LABEL]`: the sample bundles. Copies in `samples/` name the guild above and one run's persona root.
- `sol/LocalUSDC.sol`: the USDC stand-in. Anyone may `mint`; `setBlacklisted` turns `isBlacklisted` on.
- `bin/eravon`, `bin/casepost-stand`, `zkbin/release/zikaron`: built CLIs. Deleted ones are built again from the pinned commit.
- `run/<seat>-<name>/`: one vault with its last answers (`pay.json`, `paste.json`, `watch.json`, `claim.json`, `confirm.json`).
