"""One exact B1 startup observation; never writes DWT, DEMCR or counters."""
import io
from pathlib import Path

from elftools.elf.elffile import ELFFile
import queue_cost_admission as a
from queue_cost_transport import Backend,save,stopped_after,ROOT

REVIEW=ROOT/'runs/queue-cost/20261123-first-hil-review'
LOAD=0x080172da


def contract(resource):
    a.require(resource['variant']=='control' and resource['elf_sha256']==a.CASES['control'][2],
              'startup observation requires exact B1')
    path=REVIEW/'native-clock-initialize.json'
    seal=a.read_json(REVIEW/'integrity.json')
    a.require(a.sha(path)==seal['files'][path.relative_to(ROOT).as_posix()]['sha256'],'clock review changed')
    record=a.read_json(path)
    elf=ELFFile(io.BytesIO(Path(resource['elf']).read_bytes()))
    section=elf.get_section_by_name('.text')
    begin=record['address']-section['sh_addr']
    actual=section.data()[begin:begin+record['bytes']]
    a.require(actual==b''.join(bytes.fromhex(i['bytes']) for i in record['instructions']),
              'clock initializer differs from reviewed native instructions')
    a.require(record['address']==0x080172ba and record['bytes']==124,'clock function bounds')
    return path


def check_steps(before,loaded,shifted,branched):
    for row in [before,loaded,shifted,branched]:
        a.require(row['xpsr']&511==0 and row['cfsr']==row['hfsr']==0,'unexpected startup exception')
    a.require([r['pc'] for r in [before,loaded,shifted]]==[LOAD,LOAD+2,LOAD+4],
              'startup instruction sequence changed')
    a.require(shifted['r0']==(loaded['r0']<<6)&0xffffffff,'CPU shift result mismatch')
    missing=bool(loaded['r0']&(1<<25))
    a.require(branched['pc']==(0x0801731c if missing else 0x080172e0),'capability branch mismatch')
    return dict(cpu_dwt_ctrl=hex(loaded['r0']),nocyccnt=missing,
        trace_enabled_before=bool(before['demcr']&(1<<24)),
        demcr_unchanged=all(r['demcr']==before['demcr'] for r in [loaded,shifted,branched]),
        branch='Missing' if missing else 'enable_trace',
        counter_or_trace_written_by_observer=False,performance_acceptance=False)


class ClockStartupBackend(Backend):
    def __init__(self,args,plan,out):
        path=contract(plan['resource_admission'])
        super().__init__(args,plan,out)
        self.inputs[str(Path(__file__).resolve())]=a.sha(__file__)
        self.inputs[str(path)]=a.sha(path)
        save(out/'startup-inputs.json',self.inputs)

    def capture(self,index):
        a.require(index==0,'startup observation has one case only')
        self.unchanged()
        directory=self.out/'startup-observation';directory.mkdir(exist_ok=False)
        self.open(directory)
        mi=self.mi
        mi.console('mem 0xe0001000 0xe0001080 rw')
        a.require(mi.value('$pc')==self.resource['entry']['reset'] and mi.value('$xpsr')&511==0,
                  'not at fresh Reset')
        a.require(mi.value('*(unsigned int*)0xe0042008')==0,'foreign peripheral freeze')
        fp=mi.value('*(unsigned int*)0xe0002000')
        a.require(((fp>>4)&15)==6 and ((fp>>28)&15)==0,'unsupported FPB')
        a.require(all(mi.value(f'*(unsigned int*){0xe0002008+4*j:#x}')==0 for j in range(6)),
                  'foreign breakpoint')
        save(directory/'owner.json',dict(pid=self.server.pid,fpb=fp,sites=[self.resource['entry']['main'],LOAD]))
        mi.console(f'hbreak *{self.resource["entry"]["main"]:#x}')
        stopped_after(mi,'-exec-continue')
        a.require(mi.value('$pc')==self.resource['entry']['main'],'not at main')
        bank=self.resource['bank']['address']
        a.require(mi.value(f'*(unsigned int*){bank:#x}')==0xffffffff,'fixture already selected')
        mi.console(f'set {{unsigned int}}{bank:#x} = 0')
        mi.console('delete breakpoints')
        mi.console(f'hbreak *{LOAD:#x}')
        stopped_after(mi,'-exec-continue')
        def snapshot():
            r={name:mi.value('$'+name) for name in ['pc','r0','r4','r5','xpsr']}
            for name,address in [('demcr',0xe000edfc),('dwt_ctrl',0xe0001000),
                                 ('cfsr',0xe000ed28),('hfsr',0xe000ed2c)]:
                r[name]=mi.value(f'*(unsigned int*){address:#x}')
            return r
        before=snapshot();save(directory/'before-load.json',before)
        a.require(before['pc']==LOAD and before['r4']==0xe0001000,'wrong capability load site')
        mi.console('delete breakpoints')
        a.require(all(mi.value(f'*(unsigned int*){0xe0002008+4*j:#x}')==0 for j in range(6)),
                  'owned comparator not removed')
        mi.console(f'set {{unsigned int}}0xe0002000 = {(fp&1)|2}')
        a.require(mi.value('*(unsigned int*)0xe0002000')==fp,'FPB control not restored')
        rows=[]
        for name in ['after-load','after-shift','after-branch']:
            stopped_after(mi,'-exec-step-instruction')
            row=snapshot();save(directory/(name+'.json'),row);rows.append(row)
        report=check_steps(before,*rows)
        save(directory/'report.json',report)
        self.close();self.unchanged()
        return dict(case=0,calls=0,diagnostic_only=True,report=str(directory/'report.json'),branch=report['branch'])
