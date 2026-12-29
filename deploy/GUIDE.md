# nedavah 每月订阅合约 Monthly:部署到以太坊主网

合约 `0x092581F8413CA5f6A866816b0F8Aea62C99CA902`,只部署在以太坊主网。构造参数是主网 USDC `0xA0b86991c6218b36c1d19D4a2e9Eb0cE3606eB48`,已接在初始码末尾。它经公共部署器(CREATE2)发,谁发都落在这个地址;发完没有管理人,也没有升级的路。

## 在终端里跑

```bash
cd <deploy 所在目录>
export DEPLOYER=<发的钱包地址>
export DEPLOYERKEY=<钥档的路径>
```

1. 演练,不发、不花钱,印一行(链号、部署器、USDC、预测地址、估的 gas、钱包余额够不够):

   ```bash
   ./deploy.sh dryrun
   ```

2. 发一笔,问一次部署钥的口令:

   ```bash
   ./deploy.sh send mainnet
   ```

3. 事后随时可核:

   ```bash
   ./deploy.sh verify
   ```

节点默认用公共节点 `https://ethereum-rpc.publicnode.com`,要换就在命令前加 `RPC=<地址>`。脚本只认链号 1。

## 看什么算成

末行是「读回 `0x092581F8413CA5f6A866816b0F8Aea62C99CA902` 码摘要对,token() 答主网 USDC」。哪一样不对,脚本当场停。重跑不会重发:那个地址上已有码即不发。

- 码摘要(链上运行码的 keccak256):`0x312357ae4fd3f7c27bb1c6bb4009a43ca29002c079ca0b0804ac62f867c1316f`。
- 初始码 `Monthly.initcode` 由 `Monthly.sol` 编出(solc 0.8.28,cancun,优化器 10000 次,不走 via-IR,不带元数据),末尾接构造参数;摘要 `0xd4e3488f763dc02b1feacefc25d9d1433069e8fb4738f0164bc03a01a7e95ed0`。
- 盐是 `nedavah/monthly` 的 keccak256:`0x5128df7aef3c7d1261054c268954bc2339b6dc00cc47b9cd3e6951fd6554a045`。
- 地址是 keccak256(`0xff` ‖ 部署器 `0x4e59b44847b379578588920cA78FbF26c0B4956C` ‖ 盐 ‖ 初始码摘要)的后 20 字节。
- 这几个值与合约目录里 `CODEHASH.md` 的 `initcodeHash`、`runtimeCodeHash` 相同。

## 花多少

这一笔约用 1,455,538 gas(本地链上实测)。主网 gas 价会变,`dryrun` 现读现算。余额不到现价两倍时,脚本说「不够」,一笔不发。

## 口令与钥

口令只在 `send` 时输一次,存进本进程私有的临时档交给 `cast`,退出即删;不进命令行参数。钥档的路径与钱包地址只由环境变量给,脚本与本文都不写。
