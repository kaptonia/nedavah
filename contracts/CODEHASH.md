# Monthly's identity

Computed by `identity.sh` from a clean build under the pinned settings of
`foundry.toml`: solc 0.8.28, evm_version cancun, optimizer on with 10000
runs, no via_ir, no metadata. `Monthly` is one contract, without a proxy
and without a library. Its constructor takes one argument, the coin, and
writes it into the code, so the code that stands at an address depends on
the coin it was deployed for. The rows below are for the one coin it is
deployed for: USDC on Ethereum mainnet, the row `token`.

## The code

| key | value |
|---|---|
| `creationCodeHash` | `0x08ff168bfabda8e096418c88ffff65c0032d0676b2e66c05b586581a0a218af1` |
| `creationCodeSize` | `6659` |
| `token` | `0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48` |
| `initcodeHash` | `0xd4e3488f763dc02b1feacefc25d9d1433069e8fb4738f0164bc03a01a7e95ed0` |
| `runtimeCodeHash` | `0x312357ae4fd3f7c27bb1c6bb4009a43ca29002c079ca0b0804ac62f867c1316f` |
| `runtimeCodeSize` | `6506` |

`creationCodeHash` is the keccak256 of the compiled creation code before
any argument, and `creationCodeSize` its length in bytes. `initcodeHash`
is the keccak256 of the creation code followed by `token` as one 32-byte
word, which is the initcode a deployer is handed. `runtimeCodeHash` is the
keccak256 of the code that stands at the address after that deployment, and
`runtimeCodeSize` its length in bytes. A reader compares the code at an
address with `runtimeCodeHash` and asks it `token()`.

## The functions

Every function the code answers to, by selector.

| signature | selector |
|---|---|
| `APART()` | `0xfda068cf` |
| `MOST_MONTHS()` | `0x92c6979e` |
| `cancel(bytes32[])` | `0xbdccc3f4` |
| `cancelAll(address)` | `0x97e8f717` |
| `charge(bytes32[])` | `0xd66062ee` |
| `idOf(address,bytes32)` | `0xc5104d25` |
| `monthOf(uint256)` | `0x7f819629` |
| `open(bytes32,address,uint96,uint8)` | `0xf8fe4493` |
| `openWithPermit(bytes32,address,uint96,uint8,uint256,uint256,uint8,bytes32,bytes32)` | `0x2bc175ab` |
| `plans(bytes32)` | `0xaa4f2653` |
| `rounds(address)` | `0x60b127eb` |
| `token()` | `0xfc0c546a` |

## The events

Each event by the first topic of its log.

| signature | topic |
|---|---|
| `AllCancelled(address,address)` | `0xa27588d8576afa2e818341b7b55595e91dc44d5207fa5e65d1b5083f0c6468e3` |
| `Cancelled(bytes32,address)` | `0x37f7fee84bd656bac1447df96e3014d8a7e8352e960e827b202efad2f908ecd3` |
| `Charged(bytes32,uint24)` | `0x1acf103236c1f9ea218f4f6eb7e6699cf96b9bc3403fe19e4e0792545cfaf613` |
| `Missed(bytes32,uint24)` | `0x8860b7f8bd39c9adaff44e5040fd919e77e95f198571f00a1337745681032479` |
| `Opened(bytes32,address,address,uint96,uint24,uint24)` | `0x428d37d7b2d4b0abf0eb8b9249617fcac78d109eb8cd0e895ce770dca1a22c95` |

## The errors

| signature | selector |
|---|---|
| `BadTerms()` | `0x8dc59921` |
| `NotAllowed()` | `0x3d693ada` |
| `Unpaid()` | `0x0d7d0e0f` |
| `Used()` | `0x31a496a3` |

## The tests

| key | value |
|---|---|
| `tests` | `183` |
| `testsPassed` | `183` |
| `testListSha256` | `0x07f5f4f9923f80d510c2dc868129826bfd2e5828bbb7572633907ae01cb47fb4` |

`tests` counts the tests of `test/`, `testsPassed` those that pass, and
`testListSha256` is the sha256 of their names, each written
`file:Contract::signature`, sorted, joined by newlines with one at the end.
