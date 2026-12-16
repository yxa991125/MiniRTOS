"""Offline checks for the CortexOS study. Python 3.9+, no network or serial I/O."""
import argparse,hashlib,json,re,sys
from pathlib import Path
ROOT=Path(__file__).resolve().parent
def read(p):return json.loads(p.read_text(encoding='utf-8-sig'))
def require(ok,why):
    if not ok:raise ValueError(why)
def validate_vectors():
    path=ROOT/'parser_vectors.json'; items=read(path); expected={}
    for v in items:
        key=v['case_id']; b=bytes.fromhex(v['input_hex']);b.decode('utf-8')
        require(key not in expected and len(b)==v['bytes']<=192,'invalid vector '+key)
        expected[key]=v['expected']
    require(len(expected)==45,'unexpected vector count')
    return expected,hashlib.sha256(path.read_bytes()).hexdigest()
def check_replay(path):
    expected,h=validate_vectors(); obj=read(path)
    require(obj['vector_sha256']==h,'different vectors')
    require(obj['deployment'] in ('D0','L','W','H'),'unknown deployment')
    require(bool(re.fullmatch('[0-9a-f]{64}',obj['binary_sha256'])),'binary_sha256 required')
    got={}
    for x in obj['results']:
        key=x['case_id'];require(key not in got,'duplicate '+key)
        got[key]=x['actual']
    mismatches=[k for k in sorted(expected.keys()|got.keys()) if k not in got or k not in expected or json.dumps(got[k],sort_keys=True)!=json.dumps(expected[k],sort_keys=True)]
    require(not mismatches,'missing, extra or wrong: '+', '.join(mismatches))
    print('MATCH',obj['deployment'],len(got),'normalized parser results only')
def source(root):
    watched=read(ROOT/'source_watch.json');changed=[]; content={}
    for name,want in watched['files'].items():
        p=root/name
        if not p.is_file():changed.append('missing '+name);continue
        s=p.read_text(encoding='utf-8-sig');content[name]=s
        if hashlib.sha256(s.encode()).hexdigest()!=want:changed.append('changed '+name)
    if changed:
        print(*changed,sep='\n')
        raise ValueError('source differs from reference; review manually, no budget inherited')
    print('REFERENCE FILES MATCH',len(content),'(selected files only)');return content
def budget(content):
    def get(leaf):
        xs=[s for n,s in content.items() if n.endswith('/'+leaf)]
        require(len(xs)==1,leaf);return xs[0]
    def const(leaf,key):
        m=re.search(r'pub const '+key+r': usize = ([0-9_]+);',get(leaf));require(m is not None,key);return int(m[1])
    def specs(s):
        return [tuple(map(int,x)) for x in re.findall(r'ChannelSpec\s*\{\s*slot:\s*(\d+),\s*depth:\s*(\d+),\s*max_payload:\s*(\d+),?\s*\}',s)]
    def usage(cs):return [sum(d for _,d,n in cs),sum(d*n for _,d,n in cs)]
    ref=specs(get('reference_app_config.rs')); bench=specs(get('protected_bench.rs'))
    require(len(ref)==5 and len(bench)==4,'manual manifest review required')
    new=ref+[(12,2,192),(13,1,16)]
    limits=[const('message.rs','POOL_SLOTS'),const('message.rs','POOL_BYTES')]
    require(const('rpc.rs','MAX_SERVICES')>=2 and const('rpc.rs','MAX_PAYLOAD')>=192,'RPC limits')
    require(len({s for s,d,n in new})==len(new) and max(s for s,d,n in new)<const('service_policy.rs','MAX_SERVICE_OBJECTS'),'slots')
    for items in (new,bench):
        require(all(d<=const('message.rs','MAX_DEPTH') and n<=const('message.rs','MAX_PAYLOAD') for s,d,n in items),'channel bounds')
    # Proposed extra benchmark channel pair for separate M6 stage. Existing M5 stays intact.
    groups={'reference':ref,'reference_with_parser':new,'bench':bench,'bench_with_parser':bench+[(8,2,192),(9,1,16)]}
    print('slot count / payload bytes; logical capacity only')
    for k,v in groups.items():
        values=usage(v);print(k,values,'limit',limits)
        require(len({s for s,_,_ in v})==len(v) and all(x<=cap for x,cap in zip(values,limits)),k)
    print('accept_buffer',const('rpc.rs','REQUEST_HEADER')+192,'reply_buffer',const('message.rs','HEADER_BYTES')+16)
def main():
    ap=argparse.ArgumentParser(description=__doc__);g=ap.add_mutually_exclusive_group()
    g.add_argument('--source',type=Path,help='unmodified reference root (selected files)')
    g.add_argument('--replay',type=Path,help='normalized results JSON, one deployment')
    args=ap.parse_args()
    if args.source:budget(source(args.source))
    elif args.replay:check_replay(args.replay)
    else:
        e,h=validate_vectors();print('VECTOR FORMAT OK',len(e));print('vector_sha256',h)
if __name__=='__main__':
    try:main()
    except (ValueError,TypeError,KeyError,OSError) as e:
        print('REVIEW:',e,file=sys.stderr);sys.exit(1)
