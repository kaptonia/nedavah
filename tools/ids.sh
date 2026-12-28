# 场景里几样东西的编号，给拍照与测试用
eval "$(python3 -c "
import json;s=json.load(open('$(dirname "$0")/../world/scene.json'));w=s['works'];z=s['zik']
print('ANIM=%s ORIG=%s BAG=%s RAIN=%s'%(w['BV1Zm4y1k9Rt'],w['129904411'],w['134900218'],w['Lx1937rainB']),'LIN=%s AHE=%s'%(z['linxia']['root'],z['ahe']['root']),'DM=%s ASK=%s GROUP=%s ROOM=%s'%(s['talks']['dm'],s['talks']['ask'],s['talks']['group'],s['talks']['room']))")"
