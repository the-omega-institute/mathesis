"""Linux acceptance probe for the fixed source in the original proof plan."""
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path('cache-consumer/sdk/proof-harness/templates/paper').resolve()))
import release_cache as cache
keys = json.loads(Path(__file__).with_name('dencil-compiler-keys.json').read_bytes())
old = 'ee912dd74c0221eae7c9380238e95c33b335be29'
pin = '1b2df8ede683ef5a44dbc766a717479335fa23b8'
root = os.environ['ROOT_MODULE']
partial = os.environ['COVERAGE'] == 'partial'
temp = Path(os.environ['RUNNER_TEMP'])
image = temp / 'proof-image'
assert root in keys and len(keys) == 56 and os.environ['UPSTREAM'] == pin

def stage():
    started = time.monotonic()
    blobs = []
    expected = set()
    elapsed = 0
    if partial:
        tag = 'lean-modules-' + old
        release = json.loads(subprocess.check_output(['gh','api',f'{cache.API}/releases/tags/{tag}']))
        asset = next(a for a in release['assets'] if a['name'] == 'index.json')
        assert asset['label'] == 'verified-compiler-index'
        with tempfile.TemporaryDirectory(dir=temp) as name:
            directory = Path(name)
            index = cache.compiler_index(directory, release)
            assert index['source'] == old
            groups = cache.selected_shards(index,{root})
            selected = {shard:{m for m in modules if index['targets'][m]['key'] == keys[m]}
                        for shard,modules in groups.items()}
            elapsed = time.monotonic() - started
            assert set.union(*groups.values()) == set(keys)
            staging = image / 'release-cache'
            staging.mkdir()
            for shard, matches in sorted(selected.items()):
                if not matches:
                    continue
                row = index['shards'][shard]
                assert row['artifact_kind']=='compiler' and matches <= set(row['members'])
                archive = directory / 'shard.tar.gz'
                start = time.monotonic()
                cache.download(row['version'],row['asset'],row['bytes'],row['sha256'],archive)
                received = time.monotonic()
                count = cache.stage_shard(archive,matches,{'trureturing','reg'},staging)
                assert count == len(matches)
                blobs.append(dict(asset=row['asset'],bytes=archive.stat().st_size(),
                                  downloadSeconds=received-start,stageSeconds=time.monotonic()-received))
                expected.update(matches)
                archive.unlink()
        assert len(blobs)==2 and sum(b['bytes'] for b in blobs)==67739488 and len(expected)==27
    else:
        assert not (image / 'release-cache').exists()
    result = dict(source=pin,published=old if partial else None,expectedReuse=sorted(expected),
                  indexSelectionSeconds=elapsed,shards=blobs)
    (temp/'transfer.json').write_text(json.dumps(result, indent=2))

def report():
    text = (temp/'lake-release.log').read_text()
    reused = set(re.findall(r'\] Reused (D5\.[A-Za-z0-9_.]+)(?=\s|$)', text))
    built = set(re.findall(r'\] Built (D5\.[A-Za-z0-9_.]+)(?=\s|$)', text))
    assert 'Build completed successfully' in text
    observed = json.loads((temp/'transfer.json').read_bytes())
    expected = set(observed['expectedReuse'])
    lake_ok = re.search(r'^#\d+ ([.\d]+) Build completed successfully',text,re.M)
    assert lake_ok
    observed.update(actualReused=sorted(reused),actualBuilt=sorted(built),lakeSeconds=float(lake_ok[1]))
    print(json.dumps(observed))
    (temp/'transfer.json').write_text(json.dumps(observed,indent=2))
    assert reused==expected and built==set(keys)-expected, (reused ^ expected, built ^ (set(keys)-expected))
    assert root in built

if sys.argv[1]=='stage':
    stage()
else:
    report()
