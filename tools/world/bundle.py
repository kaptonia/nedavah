#!/usr/bin/env python3
"""Two sample goods bundles in the form a website hands to Eravon (eravon.goods.bundle/2).
   bundle.py OUTDIR GUILD_ADDRESS ACCOUNT_ADDRESS IMAGE.jpg [GUILD_LABEL]
A bundle holds one series or none, so a commission in stages and a plain item are two bundles."""
import hashlib, json, os, sys, zipfile

out, guild, account, image = sys.argv[1:5]
label = sys.argv[5] if len(sys.argv) > 5 else '本地测试行会'
img = open(image, 'rb').read(); sha = hashlib.sha256(img).hexdigest()
canon = lambda o: json.dumps(o, sort_keys=True, separators=(',', ':'), ensure_ascii=False).encode()
REFS = f'\n\n```eravon.goods-refs/1\nimage {sha} img-1.jpg\n```'
LADDER = [{'name': '交付与条款相符，驳回', 'pct': '0'}, {'name': '部分元素缺失', 'pct': '50'}, {'name': '未交付或完全不符', 'pct': '100'}]


def block(item, cat, *more):
    return '\n'.join(['```akhuzan.market/1', f'item {item}', f'category {cat}', 'delivery digital', f'account {account.lower()}', *more, '```'])


def write(name, drafts, whole=True):
    doc = {'v': 'eravon.goods.bundle/2', 'whole': whole, 'from': {'name': 'NEDAVAH', 'url': 'https://nedavah.example'}, 'chains': [84532], 'token': 'USDC',
           'candidates': [{'kind': 'guild', 'address': guild.lower(), 'label': label}], 'drafts': drafts,
           'files': [{'path': 'images/img-1.jpg', 'sha256': sha, 'bytes': len(img)}]}
    body = canon(doc); p = os.path.join(out, name)
    with zipfile.ZipFile(p, 'w', zipfile.ZIP_STORED) as z:
        for n, b in (('bundle.json', body), ('images/img-1.jpg', img)):
            i = zipfile.ZipInfo(n, (2026, 1, 1, 0, 0, 0)); i.external_attr = 0o100644 << 16; z.writestr(i, b)
    print(json.dumps({'file': p, 'fingerprint': hashlib.sha256(body).hexdigest(), 'drafts': [d['name'] for d in drafts]}, ensure_ascii=False))


os.makedirs(out, exist_ok=True)
item, title = 'commission01', '角色立绘约稿'
sheet = '人物：一名。尺寸：3000 x 4000 像素。格式：PNG 与 PSD 各一份。\n修改：每段两次，超出每次 10 USDC。\n用途：个人使用。\n制作方式：手工。'
sid = '0x' + hashlib.sha256(b'nedavah-local/commission01').hexdigest()  # a real site draws 32 random bytes
stages = [('草稿', '30', '3', '草稿一份，PNG。'), ('线稿', '30', '5', '线稿一份，PNG。'), ('成稿', '40', '7', '成稿一份，PNG 与 PSD。')]
drafts = []
for k, (n, price, days, note) in enumerate(stages, 1):
    first = k == 1
    drafts.append({'name': f'{title} · {n}', 'key': f'{item}.p{k}', 'group': item, 'price': price, 't1': days, 't2': '3', 'openWindow': 172800, 'ladder': LADDER,
                   'description': (sheet + '\n\n' if first else '') + block(item, 'services/design', f'title {title}') + (REFS if first else ''),
                   'deliveryNote': note, 'seriesId': sid, 'stage': str(k), 'stages': str(len(stages))})
write('commission.zip', drafts)
write('digital.zip', [{'name': '壁纸合集', 'key': 'wallpaper01.0-1', 'group': 'wallpaper01', 'digital': True, 'price': '5', 't1': '1', 't2': '3', 'openWindow': 172800, 'ladder': LADDER,
                       'description': '十二张壁纸，3840 x 2160，PNG。\n\n' + block('wallpaper01', 'digital/templates') + REFS, 'deliveryNote': '下载文件一份。', 'buyerMayOpen': False}])
