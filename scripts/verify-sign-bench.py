"""Check every output with SDK apksigner and zipalign, outside timed runs."""
import argparse
import csv
import hashlib
import re
import statistics
import subprocess
import zipfile
from pathlib import Path

def contents(path):
    with zipfile.ZipFile(path) as z:
        assert len(z.namelist()) == len(set(z.namelist())), path
        return {n:hashlib.sha256(z.read(n)).hexdigest() for n in z.namelist()
                if not n.upper().startswith('META-INF/')}

def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument('tools',type=Path)
    cli.add_argument('outputs',type=Path)
    cli.add_argument('csv',type=Path)
    cli.add_argument('inputs',type=Path,nargs='+')
    cli.add_argument('--matched',action='store_true')
    args=cli.parse_args()
    with args.csv.open() as f:
        rows=list(csv.DictReader(f))
    assert len(rows)==22*len(args.inputs)
    certs=set()
    for i,apk in enumerate(args.inputs):
        source=contents(apk)
        print(apk.name,apk.stat().st_size,hashlib.sha256(apk.read_bytes()).hexdigest(),flush=True)
        times={}
        for backend in ('java','rust'):
            samples={}
            for row in rows:
                if row['fixture']!=str(i) or row['backend']!=backend:
                    continue
                index=int(row['round'])
                path=args.outputs/f'{index}-{i}-{backend}.apk'
                subprocess.run([args.tools/'zipalign','-c','-P','16','4',path],check=True)
                result=subprocess.run([args.tools/'apksigner','verify','--verbose','--print-certs',path],
                                      check=True,capture_output=True,text=True)
                for version in (2,3):
                    assert re.search(fr'Verified using v{version} scheme .*: true',result.stdout),path
                digest=re.search(r'Signer #1 certificate SHA-256 digest: (\w+)',result.stdout)[1]
                certs.add(digest)
                assert contents(path)==source,path
                samples[index]=float(row['ms'])
            assert set(samples)==set(range(11))
            values=[samples[k] for k in range(1,11)]
            times[backend]=statistics.median(values)
            print(backend,'median, min, max ms',times[backend],min(values),max(values),flush=True)
        print('speedup',times['java']/times['rust'],flush=True)
    if args.matched:
        assert len(certs)==1,certs
    print(len(rows),'verified outputs. Certificate digests:',sorted(certs))

if __name__=='__main__':
    main()
