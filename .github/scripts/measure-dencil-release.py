"""Verify actual portable-cache downloads and Lake results from the production preparation command."""
import json
import os
from pathlib import Path
import re

temp = Path(os.environ['RUNNER_TEMP'])
mode = os.environ['COVERAGE']
root = os.environ['ROOT_MODULE']
expected = set(json.loads(Path(__file__).with_name('dencil-compiler-keys.json').read_bytes()))
log = (temp / 'lake-release.log').read_text()
reused = set(re.findall(r'\] Reused (D5\.[A-Za-z0-9_.]+)(?=\s|$)', log))
built = set(re.findall(r'\] Built (D5\.[A-Za-z0-9_.]+)(?=\s|$)', log))
downloads = [dict(name=n, bytes=int(b), seconds=float(t)) for n,b,t in
             re.findall(r'^Downloaded ([^:]+): (\d+) bytes in ([.\d]+)s',log,re.M)]
shards = [d for d in downloads if d['name'].startswith('compiler-shard-')]
times = re.findall(r'^#\d+ ([.\d]+) Build completed successfully', log, re.M)
selected = re.search(r'^Selected (\d+) Trureturing modules in ([.\d]+)s',log,re.M)
staged = re.findall(r'^Staged (\d+) mappings from (compiler-shard-[^ ]+) in ([.\d]+)s',log,re.M)
upstream = 'f8267b60758ba0ff8f8ea3065335bfe7eb3a6ad6' if mode=='exact' else os.environ['UPSTREAM']
metrics = dict(source=upstream,mode=mode,downloads=downloads,staging=staged,actualReused=sorted(reused),actualBuilt=sorted(built),
               selectionSeconds=float(selected[2]) if selected else None,lakeSeconds=float(times[-1]) if times else None,
               shardBytes=sum(d['bytes'] for d in shards))
(temp / 'transfer.json').write_text(json.dumps(metrics,indent=2))
assert times and selected and root in expected and len(expected)==56
assert not reused & built and reused | built == expected, (len(reused),len(built), sorted(expected-reused-built))
count = {'full':56,'partial':27,'cold':0,'exact':56}[mode]
assert len(reused)==int(selected[1])==count and (root in reused)==(count==56)
assert sum(int(n) for n,_,_ in staged)==count
if mode=='partial':
    assert len(shards)==2 and metrics['shardBytes']==67739488
if mode=='cold':
    assert not downloads and not staged
if mode=='exact':
    assert not any(d['name'] in ('compiler-plan-v2.json','trureturing-tools.tar.gz') for d in downloads)
    assert 'from lean-modules-'+upstream+' for trureturing '+upstream in log
if mode in ('full','partial'):
    assert any(d['name']=='trureturing-tools.tar.gz' for d in downloads)
print(f"{mode}: {len(reused)} Reused, {len(built)} Built, {metrics['shardBytes']} shard bytes, {times[-1]}s")
