# nedavah

Creators add their own works; readers support them directly.

A work is a link to something published by one of the creator's verified accounts, or an article or a set of pictures published here. Videos and large files stay where they are. This site keeps links, what creators write and the pictures in it, identities, a way to pay a creator directly from wallet to wallet, once or every month, discussion, end-to-end encrypted messages, and shops for the creators who want one.

The site is at [nedavah.xyz](https://nedavah.xyz). The monthly contract is on Ethereum mainnet at [`0x092581F8413CA5f6A866816b0F8Aea62C99CA902`](https://etherscan.io/address/0x092581F8413CA5f6A866816b0F8Aea62C99CA902), and for trials on Sepolia at [`0x73433048D3Fb4D65330Bf5901d6aD91d1eac57C3`](https://sepolia.etherscan.io/address/0x73433048D3Fb4D65330Bf5901d6aD91d1eac57C3). It has been through three rounds of our own adversarial audit, the last two on the same bytes without a finding of high, medium or low severity; nobody outside has audited it.

## Run the sample

```
sh tools/kernel.sh                 # the trading kernel, at its pinned revision
cargo build
node tools/world.mjs --fresh       # a test chain, stand-in platforms, the site; about two minutes
```

The site is at http://localhost:8800 and its control room at http://localhost:8800/stage. Everything runs on this machine: the chain is a throwaway one with the real Zikaron, Galeed, Eravon and Chelek contracts, identities and orders are made with the real command-line programs in `kit/`, and the coins are test coins. The first run builds those programs and contracts from checkouts of [Eravon](https://github.com/kaptonia/eravon), [Zikaron](https://github.com/kaptonia/zikaron) and [Chelek](https://github.com/kaptonia/chelek) beside this one; `tools/world/README.md` names the settings. The public repositories do not carry two small data files it reads, `reference/multicall3/runtime.hex` and `tools/gauges/anvil-world/data/succession-book.init.hex`, so for now the sample cannot be built from them alone. The site itself can.

Ctrl-C stops it all; `node tools/world.mjs` goes on from there.

## Check

```
cargo test
node tools/words.mjs               # both languages have every word, every error has one
(cd contracts && ./identity.sh)          # monthly support, the contract: its tests, and its bytes against CODEHASH.md
node tools/md-check.mjs            # what the notes' Markdown turns into
node tools/attacks.mjs             # attacks that once worked, replayed
node tools/months.mjs              # subscriptions through several months; moves the sample's clock
node tools/firms.mjs               # companies: proposals, payments, collecting and ending; moves the clock
                                   # needs a sample built with COMPANIES=1 node tools/world.mjs --fresh
node tools/flows.mjs               # real clicks through every road; the sample must be running
node tools/quiet.mjs               # an open page sends next to nothing
node tools/shots.mjs DIR --phone home=/ item=/a/…/shop/…
```

## Parts

| Where | What |
|---|---|
| `src/works.rs`, `posts.rs`, `pictures.rs` | works linked from platforms, works published here, and the pictures in them |
| `src/identity.rs`, `bindings.rs` | a creator's identity from the chain, and the marker on each platform |
| `src/resolve.rs`, `fetch.rs` | reading works and profiles from public pages |
| `src/notes.rs`, `web/js/md.js` | what a creator writes beside a work, likes and saves |
| `src/support.rs` | where to pay, read anew each time it is asked, and names on payments |
| `src/projects.rs`, `web/js/projects.js` | projects: some of a creator's works under one purpose, and which payments were for it |
| `src/company.rs`, `web/js/company.js` | Chelek companies: their pages and projects, each act by a proposal of the company's own, written here and read back from the chain |
| `src/backers.rs`, `web/js/backers.js` | who stands behind a creator or a project, and behind whom an account stands |
| `src/badges.rs`, `web/js/badges.js` | badges creators design and give to people who supported them |
| `docs/nedavah-monthly-v1.md`, `joint/`, `deploy/` | what the monthly contract is to do and hold to, its tests against the real Chelek contracts, and how it is put on the chain |
| `contracts/`, `src/monthly.rs`, `web/js/sub.js`, `collect.js` | monthly support: the contract, what the chain says of it, the reader's side and the creator's |
| `src/client.rs`, `web/js/zk.js` | Zikaron's web client on a host of its own, and the way there and back. It holds an identity's keys in the reader's browser; `[zikaron]` in the configuration says where, and the site offers it once its files are there |
| `src/grants.rs`, `web/js/records.js` | Zikaron records of a work's source file, one to each version, and chains of authorization for derivative works |
| `src/chat.rs`, `web/js/seal.js` | messages; the server holds ciphertext |
| `src/shop.rs`, `web/js/goods.js` | shops on the shared trading kernel |
| `web/js/pick.js` | what to show today, worked out in the browser; `rank.js` feeds it, and `apart.js` runs a reader's own in its place, cut off from the network and the page |
| `tools/world.mjs`, `scene.mjs` | the sample world |

For now everything is on Ethereum mainnet, except the shops, which may also be on OP Mainnet and Base. It holds no key and sends no transaction. What companies can do is built but not shown until Chelek is released: `companies = true` shows it.

## Run a site of your own

```
sh tools/kernel.sh && cargo build --release
sudo sh deploy/site/install.sh target/release/nedavah
```

The first time, `deploy/site/install.sh` writes `/etc/nedavah/config.toml` from `config.example.toml` with a new secret: fill in `origin`, `admins` and the default guild there, then `systemctl enable --now nedavah`. `src/config.rs` names every field; `sample`, `stand_in`, `control` and `ahead` stay out of it. It listens on this machine only, so put a reverse proxy or a tunnel in front and name the header that carries the visitor's address. An encrypted backup is made every day in `/var/backups/nedavah`; keep a copy of the backup key and the configuration elsewhere. Running it again upgrades: a backup first, then the program and the pages.

`deploy/rehearsal/` puts a site for rehearsals beside it: the same program on Sepolia, OP Sepolia and Base Sepolia, apart in everything it keeps. With a `[rehearsal]` table the program refuses to start beside any other chain.

## License

[MIT](LICENSE). `vendor/` holds Zikaron's crates under their own copy of it; the licenses of the fonts and scripts in `web/vendor/` and `src/fonts/` are beside them or at their heads.
