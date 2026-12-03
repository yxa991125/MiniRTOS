"""Pinned ARM ELF CFG bounds; DDI 0439E/RM0383 explicit conservative cycle model.

Model: ALU 1, MRS 2, branch/refill 4, every instruction fetch +2 (ART miss,
two flash wait states). Data transfers charge 6 per word, including core and
APB1 bridge latency; multiple transfers add 1 setup, PC restore adds 3.
Barriers charge 6. Basic exception entry/exit charge 18/16. No DMA/bus
contention, NMI, faults, debugger interruption, or flash programming is admitted.
IT instructions are charged with all predicated instructions executed: the
longest path is exact for this conservative CFG, not an instruction simulator.
"""
import argparse
from collections import deque
from fractions import Fraction
import hashlib
import io
import json
from pathlib import Path
import re
import struct

from capstone import Cs, CS_ARCH_ARM, CS_MODE_THUMB, CS_MODE_MCLASS
from capstone.arm import ARM_OP_IMM, ARM_OP_MEM, ARM_REG_PC, ARM_REG_R6
from elftools.elf.elffile import ELFFile

ROOT = Path(__file__).resolve().parents[2]
ELF_PATH = ROOT/'runs/build/20261201_201714_fd929d_f411-nucleo_release_protected-reference-timing/CortexOS.elf'
IMAGE = '71F52ACA178E8FF3D1E3480F45883C3FC7F00E13CB60D8C52BC71CF3A4647E4E'
ADMISSION = ROOT/'runs/n22-route1/20261201-resource/admission/result.json'
BUDGET_SHA = '8DFABF3444683BAD5F5A13476DA9552AA5F3D6E46EDD50158BF80F1D0A6710A0'
CONDITIONS = ('eq','ne','hs','lo','mi','pl','vs','vc','hi','ls','ge','lt','gt','le')
BRANCHES = {'b', 'cbz', 'cbnz'} | {'b'+c for c in CONDITIONS}
ALU = set('adc adcs add adds addw sub subs subw and ands bic bics orr orrs eor eors mov movs movw movt mvn mvns cmp cmn tst teq lsl lsls lsr lsrs asr asrs ror rors rrx ubfx sbfx bfi bfc clz uxtb uxth sxtb sxth rsb rsbs mul nop'.split())


def require(ok, message):
    if not ok:
        raise ValueError(message)


def sha(data):
    return hashlib.sha256(data).hexdigest().upper()


def mnemonic(i):
    m = i.mnemonic.removesuffix('.w').removesuffix('.n')
    if m in BRANCHES:
        return m
    for suffix in CONDITIONS:
        if m.endswith(suffix) and m[:-2] in ALU | {'ldr','ldrb','str','strb','bl','dmb'}:
            return m[:-2]
    return m


def instruction_cycles(i):
    m = mnemonic(i)
    if m in ALU or m in ('it','itt','ite','ittt','itte','itet','itee'):
        base = 1
    elif m in ('mrs','msr','clrex'):
        base = 2
    elif m in BRANCHES | {'bl','bx','blx'}:
        base = 4
    elif m in ('dmb','dsb','isb'):
        base = 6
    elif m in ('ldr','ldrb','ldrh','ldrsb','ldrsh','str','strb','strh','ldrex','strex'):
        base = 6
    elif m in ('ldrd','strd'):
        base = 13
    elif m in ('push','pop','stmdb','ldmia'):
        registers = re.search(r'\{([^}]+)\}', i.op_str)
        require(registers is not None, 'missing register list')
        base = 1 + 6*len(registers[1].split(',')) + (3 if 'pc' in registers[1] else 0)
    else:
        raise ValueError('unknown mnemonic: ' + i.mnemonic)
    return base + 2


def longest_path(edges, costs, start):
    """Topological DP, rejecting actual reachable cycles regardless of addresses."""
    reachable, pending = set(), [start]
    while pending:
        node = pending.pop()
        if node not in reachable:
            require(node in edges and node in costs, 'CFG target outside decoded instructions')
            reachable.add(node)
            pending.extend(edges[node])
    degree = {n: 0 for n in reachable}
    for n in reachable:
        for target in edges[n]:
            degree[target] += 1
    queue, order = deque(n for n in degree if degree[n] == 0), []
    while queue:
        n = queue.popleft()
        order.append(n)
        for target in edges[n]:
            degree[target] -= 1
            if degree[target] == 0:
                queue.append(target)
    require(len(order) == len(reachable), 'unbounded_loop_found: unproven reachable CFG cycle')
    values, paths = {}, {}
    for n in reversed(order):
        next_node = max(edges[n], key=lambda k: values[k]) if edges[n] else None
        values[n] = costs[n] + (values[next_node] if next_node is not None else 0)
        paths[n] = next_node
    path, node = [], start
    while node is not None:
        path.append(node)
        node = paths[node]
    return values[start], path, reachable


class Image:
    def __init__(self, data):
        require(sha(data) == IMAGE, 'firmware SHA-256 mismatch')
        self.elf = ELFFile(io.BytesIO(data))
        require(self.elf['e_machine'] == 'EM_ARM' and self.elf.elfclass == 32
                and self.elf.little_endian, 'unexpected ELF architecture')
        self.symbols = list(self.elf.get_section_by_name('.symtab').iter_symbols())
        self.md = Cs(CS_ARCH_ARM, CS_MODE_THUMB | CS_MODE_MCLASS)
        self.md.detail = True

    def read(self, address, size):
        sections = [s for s in self.elf.iter_sections() if s['sh_type'] != 'SHT_NOBITS'
                    and s['sh_addr'] <= address and address+size <= s['sh_addr']+s['sh_size']]
        require(len(sections) == 1, 'ELF address mapping ambiguous')
        s = sections[0]
        return s.data()[address-s['sh_addr']:address-s['sh_addr']+size]

    def symbol(self, name):
        found = [s for s in self.symbols if s.name == name or (name in ('handle_uart_irq','record_rx_error') and name in s.name)]
        require(len(found) == 1, 'missing/ambiguous symbol: '+name)
        return found[0]

    def instructions(self, name):
        s = self.symbol(name)
        start = s['st_value'] & ~1
        rows = list(self.md.disasm(self.read(start, s['st_size']), start))
        require(sum(i.size for i in rows) == s['st_size'], 'incomplete symbol decoding')
        return rows


def graph(rows):
    edges, calls = {}, {}
    for i in rows:
        m, following = mnemonic(i), i.address+i.size
        if m in BRANCHES:
            require(i.operands[-1].type == ARM_OP_IMM, 'indirect branch')
            edges[i.address] = [i.operands[-1].imm] + ([] if m == 'b' else [following])
        elif m == 'bl':
            require(i.operands[0].type == ARM_OP_IMM, 'indirect call')
            edges[i.address], calls[i.address] = [following], i.operands[0].imm
        elif (m == 'bx' and i.op_str == 'lr') or (m == 'pop' and 'pc' in i.op_str):
            edges[i.address] = []
        else:
            require(m not in ('bx','blx') and 'pc' not in i.op_str.split(',')[0], 'unexpected control transfer')
            edges[i.address] = [following]
    return edges, calls


def atomic_proofs(rows, edges):
    """Recognize compiler exclusive-update patterns, never remove an arbitrary edge."""
    witnesses = []
    for index, i in enumerate(rows):
        if mnemonic(i) != 'strex':
            continue
        previous = rows[max(0,index-9):index]
        loads = [j for j in previous if mnemonic(j) == 'ldrex']
        require(bool(loads), 'strex without nearby ldrex')
        load = loads[-1]
        memory = i.op_str[i.op_str.index('['):]
        require(load.op_str[load.op_str.index('['):] == memory, 'exclusive address mismatch')
        between = [j for j in previous if j.address > load.address]
        require(all(mnemonic(j) in ALU | {'bne','cbnz','dmb','it'} for j in between), 'unproven exclusive body')
        status = i.op_str.split(',')[0]
        tail = rows[index+1:index+9]
        first = tail[0]
        if mnemonic(first) in ('cbz','cbnz'):
            require(first.op_str.split(',')[0] == status, 'exclusive status mismatch')
            branch, taken = first, mnemonic(first) == 'cbz'
        else:
            require(first.mnemonic == 'cmp' and first.op_str == status+', #0', 'exclusive status compare')
            if mnemonic(tail[1]) in ('beq','bne'):
                branch, taken = tail[1], mnemonic(tail[1]) == 'beq'
            else:
                require([(mnemonic(j), j.op_str) for j in tail[:4]] == [
                    ('cmp',status+', #0'), ('mov',status+', #0'), ('it','eq'),
                    ('mov',status+', #-1')], 'unproven CAS status materialization')
                if mnemonic(tail[4]) == 'b':
                    target = tail[4].operands[0].imm
                    merged = next(k for k,j in enumerate(rows) if j.address == target)
                    require(rows[merged].op_str == status+', '+status+', #0x1f'
                            and mnemonic(rows[merged+1]) == 'bne', 'unproven merged CAS test')
                    # Shared test also has a CLREX failure predecessor. Do not
                    # specialize it; the first successful attempt bypasses it.
                    continue
                require(mnemonic(tail[4]) == 'lsls' and tail[4].op_str == status+', '+status+', #0x1f'
                        and mnemonic(tail[5]) == 'beq', 'unproven CAS success branch')
                branch, taken = tail[5], False
        original = list(edges[branch.address])
        require(len(original) == 2, 'exclusive status is not conditional')
        edges[branch.address] = [original[0 if taken else 1]]
        witnesses.append(dict(ldrex=load.address, strex=i.address, status_branch=branch.address,
            removed_edge=[branch.address, original[1 if taken else 0]],
            proof='priority 0, PRIGROUP 0; matching exclusive SRAM address; no preemption/DMA/fault; STREX status=0'))
    # Initial saturating compare-exchange: its preceding LDR and LDREX observe
    # the same word with no intervening writer. Failure/retry arms are unreachable.
    by = {i.address:i for i in rows}
    for k, load in enumerate(rows):
        if mnemonic(load) != 'ldrex' or k+2 >= len(rows):
            continue
        compare, branch = rows[k+1:k+3]
        if mnemonic(compare) != 'cmp' or mnemonic(branch) != 'bne' or '#' in compare.op_str:
            continue
        for prior in rows[max(0,k-20):k]:
            if mnemonic(prior) != 'ldr' or prior.operands[1].type != ARM_OP_MEM:
                continue
            if (prior.op_str[prior.op_str.index('['):] != load.op_str[load.op_str.index('['):]
                    or compare.op_str != load.op_str.split(',')[0]+', '+prior.op_str.split(',')[0]):
                continue
            protected = {prior.operands[0].reg, prior.operands[1].mem.base}
            address, visited = prior.address+prior.size, set()
            while address != load.address and address not in visited:
                visited.add(address)
                i = by[address]
                if (mnemonic(i) not in ALU | {'it','b'} or protected.intersection(i.regs_access()[1])
                        or len(edges[address]) != 1):
                    break
                address = edges[address][0]
            if address == load.address:
                removed = edges[branch.address][0]
                edges[branch.address] = [branch.address+branch.size]
                witnesses.append(dict(load=prior.address, ldrex=load.address, removed_edge=[branch.address,removed],
                    proof='same SRAM load, unchanged base/expected registers, no intervening writer at priority 0'))
                break
    return witnesses


def breakdown(rows, edges, costs, start):
    total, path, reachable = longest_path(edges, costs, start)
    leaders = {start} | {v for n in reachable if len(edges[n]) != 1 for v in edges[n]}
    leaders |= {v for n in reachable for v in edges[n] if v != n+next(i.size for i in rows if i.address == n)}
    blocks, block = [], []
    for i in rows:
        if i.address not in reachable:
            continue
        if block and (i.address in leaders or edges[block[-1]] != [i.address]):
            blocks.append(block)
            block = []
        block.append(i.address)
    if block:
        blocks.append(block)
    return dict(cycles=total, acyclic=True, longest_path=path,
        blocks=[dict(start=b[0], instructions=b, successors=edges[b[-1]]) for b in blocks],
        instructions=[dict(address=i.address, bytes_hex=i.bytes.hex(), mnemonic=i.mnemonic,
            operands=i.op_str, cycles=costs[i.address], successors=edges[i.address]) for i in rows if i.address in reachable])


def input_proofs(root, admission):
    pins = {}
    def read(path, expected=None):
        data = path.read_bytes()
        require(expected is None or sha(data) == expected.upper(), 'input SHA mismatch: '+str(path))
        pins[str(path.relative_to(root))] = sha(data)
        return data
    budget = json.loads(read(admission.parent/'timing-budget.json', BUDGET_SHA))
    result = json.loads(read(admission))
    require(result['status'] == 'PASS' and result['profiles'][0]['elf_sha256'] == IMAGE, 'admission identity')
    native = admission.parent.parent/'native'
    def proof(path):
        key = path.relative_to(root).as_posix()
        return json.loads(read(path, budget['archival_inputs'][key]))
    direct = proof(native/'psp-direct/release-direct.json')
    tasks = {r['role']:r['no_fp_or_control_writes'] for r in direct['roots']}
    require(direct['elf_sha256'].upper() == IMAGE, 'direct PSP ELF mismatch')
    for role, flag, folder in (('command','compiled_no_fp_or_control_writes','psp-command-v2'),
                               ('health','no_fp_or_control_writes','psp-health')):
        p = proof(native/'task-review'/folder/'result.json')
        require(p['status'] == 'PASS' and len(p['profiles']) == 1 and p['profiles'][0]['elf_sha256'].upper() == IMAGE, 'PSP proof mismatch')
        tasks[role] = p['profiles'][0][flag]
    require(set(tasks) == {'idle','rx','tx','command','health'} and all(v is True for v in tasks.values()), 'basic frame not proved')
    frame_path = 'src/arch/cortex_m/task_frame.rs'
    frame = read(root/frame_path, budget['inputs'][frame_path]).decode('utf-8')
    require('control: 2 | unprivileged as u32 | if floating { 4 } else { 0 }' in frame
            and 'exception_return: if floating { 0xFFFF_FFED } else { 0xFFFF_FFFD }' in frame
            and 'control & !4 == 3 && exception_return == self.exception_return' in frame,
            'protected task PSP entry precondition changed')
    source_paths = ('src/bsp/f411_interrupt_policy.rs','src/arch/cortex_m/startup_config.rs')
    sources = [read(root/p, budget['inputs'][p]).decode('utf-8') for p in source_paths]
    policy = sources[0].split('pub(crate) const REFERENCE_POLICY: InterruptPolicy = InterruptPolicy {',1)[1].split('};',1)[0]
    require(re.findall(r'IrqPriority\s*\{\s*number:\s*(\d+),\s*priority:\s*(0x[0-9A-Fa-f]+|\d+)\s*\}',policy)
            == [('38','0'),('6','0x20'),('50','0')], 'unexpected enabled IRQ policy')
    require('implemented_bits: 4' in policy and 'pub const SVC_PRIORITY: u8 = 0x10;' in sources[1]
            and 'state.priority_group != 0' in sources[1]
            and 's.systick_priority = 0xFE;' in sources[1] and 's.pendsv_priority = 0xFF;' in sources[1], 'priority policy changed')
    return pins, tasks


def analyze(elf=ELF_PATH, admission=ADMISSION, root=ROOT):
    data = elf if type(elf) is bytes else Path(elf).read_bytes()
    image = Image(data)
    pins, tasks = input_proofs(Path(root), Path(admission))
    vectors = {}
    for slot, name in ((11,'SVCall'),(54,'USART2'),(66,'TIM5')):
        word = struct.unpack('<I', image.read(0x08000000+4*slot,4))[0]
        require(word == image.symbol(name)['st_value'] | 1, 'vector binding mismatch')
        vectors[name] = dict(slot=slot, value=word)
    require(image.symbol('SVCall')['st_value'] == image.symbol('SVCall_Handler')['st_value'] == 0x0801D949,
            'SVCall aliases changed')
    handler = image.instructions('SVCall_Handler')
    dispatch = [handler[0],handler[1],handler[-1]]
    require([(i.address,i.mnemonic,i.op_str) for i in dispatch] == [
        (0x0801D948,'tst.w','lr, #4'),(0x0801D94C,'bne','#0x801d998'),
        (0x0801D998,'b.w','#0x80001f0')], 'PSP dispatch chain changed')
    svc = image.instructions('__cortexos_svc_marker')
    reads = []
    for i,j in zip(svc,svc[1:]):
        if mnemonic(i) == 'ldr' and i.operands[1].type == ARM_OP_MEM and i.operands[1].mem.base == ARM_REG_PC:
            address = ((i.address+4)&~3)+i.operands[1].mem.disp
            if struct.unpack('<I',image.read(address,4))[0] == 0xE0001004:
                require(mnemonic(j) == 'ldr' and j.operands[1].mem.base == i.operands[0].reg, 'CYCCNT dereference changed')
                reads.append(j.address)
    require(reads == [0x080001FA,0x0800021E,0x08000230,0x08000240], 'unexpected CYCCNT reads')
    by = {i.address:i for i in svc}
    for address,name in ((0x0800022A,'__cortexos_syscall'),(0x0800023A,'__cortexos_svc_handler_report')):
        require(mnemonic(by[address]) == 'bl' and by[address].operands[0].imm == image.symbol(name)['st_value']&~1, 'syscall/report sequence changed')
    require(all(mnemonic(i) not in BRANCHES for i in svc if 0x08000224 <= i.address <= reads[3]), 'nonlinear syscall/report path')
    parts = {}
    for name,lo,hi in (('prologue',svc[0].address,reads[0]), ('marker_return_epilogue',reads[1]+2,0x08000222),
                       ('deferred_epilogue',reads[3]+2,0x08000278)):
        rows = [i for i in svc if lo <= i.address <= hi]
        if name == 'prologue':
            rows = dispatch + rows
            lo = dispatch[0].address
        edges,calls = graph(rows)
        if name == 'prologue':
            edges[dispatch[1].address] = [dispatch[2].address]
        require(not calls, 'call in unwrapped SVC segment')
        edges[rows[-1].address] = []
        if name != 'prologue':
            require(rows[-1].mnemonic == 'bx' and rows[-1].op_str == 'lr', 'SVC return changed')
        parts[name] = breakdown(rows,edges,{i.address:instruction_cycles(i) for i in rows},lo)
    reports, witnesses = {}, {}
    for name in ('record_rx_error','handle_uart_irq','TIM5','USART2'):
        rows = image.instructions(name)
        edges,calls = graph(rows)
        costs = {i.address:instruction_cycles(i) for i in rows}
        witnesses[name] = atomic_proofs(rows,edges)
        if name == 'record_rx_error':
            require(rows[2].op_str == 'r0, #0' and rows[3].mnemonic == 'beq.w', 'RX error dispatch changed')
            edges[rows[3].address] = [rows[3].operands[0].imm]
        for address,target in calls.items():
            require(name == 'handle_uart_irq' and target == image.symbol('record_rx_error')['st_value']&~1, 'unexpected ISR call')
            costs[address] += reports['record_rx_error']['cycles']
        if name == 'USART2':
            require(rows[2].op_str == 'r0, #0' and rows[-1].operands[0].imm == image.symbol('handle_uart_irq')['st_value']&~1, 'USART2 specialization changed')
            edges[rows[-1].address] = []
        if name != 'handle_uart_irq':
            reports[name] = breakdown(rows,edges,costs,rows[0].address)
            continue
        local = {i.address:i for i in rows}
        for address,op in ((0x080080AE,'r6, #1'),(0x080080BA,'r6, #1'),(0x080080BC,'r6, #0x41')):
            require(local[address].op_str == op, 'RX induction changed')
        require(local[0x080080BE].mnemonic == 'beq' and local[0x080080BE].operands[0].imm == 0x0800818E, 'RX exit changed')
        require(all(ARM_REG_R6 not in i.regs_access()[1] for i in rows if 0x080080C0 <= i.address < 0x0800818E), 'RX induction clobbered')
        edges[0x08007FC0] = [0x080080AA]
        for address in calls:
            if address >= 0x080080AA:
                prior = rows[rows.index(local[address])-1]
                require(prior.op_str == 'r0, #0', 'callee not specialized to USART2')
        for count in (1,2,64):
            expanded, weights = {}, {}
            todo = [(rows[0].address,0)]
            while todo:
                node = todo.pop()
                if node in expanded:
                    continue
                address, iteration = node
                successors = edges[address]
                if address == 0x080080BE:
                    successors = [0x0800818E] if iteration == 64 else [0x080080C0]
                if iteration == count and count < 64:
                    if address == 0x080080CA:
                        successors = [0x080080CC]
                    elif address == 0x080080D0:
                        successors = [0x0800818E]
                expanded[node] = [(target,iteration+(target == 0x080080BA)) for target in successors]
                require(all(n <= count for _,n in expanded[node]), 'RX loop exceeds proven bound')
                weights[node] = costs[address]
                todo.extend(expanded[node])
            total,path,_ = longest_path(expanded,weights,(rows[0].address,0))
            reports['rx_'+str(count)] = dict(cycles=total,longest_path=path,acyclic_after_verified_unrolling=True)
        reports[name] = dict(instructions=[dict(address=i.address,mnemonic=i.mnemonic,operands=i.op_str,
            cycles=costs[i.address],successors=edges[i.address]) for i in rows], induction=dict(register='r6',initial=1,
            limit=65,maximum_iterations=64,init=0x080080AE,increment=0x080080BA,compare=0x080080BC,exit=0x080080BE))
    own = 18+parts['prologue']['cycles']+parts['deferred_epilogue']['cycles']+16+1
    tim5 = 18+reports['TIM5']['cycles']+16
    uart = {n:18+reports['USART2']['cycles']+reports['rx_'+str(n)]['cycles']+16 for n in (1,2,64)}
    require(own+tim5+uart[2] < Fraction(84_000_000*10,115200), 'single unwrapped edge exceeds UART frame; physical bound unproved')
    return dict(protocol='n22-svc-unwrapped-v1',firmware_sha256=IMAGE,inputs=pins,vector_bindings=vectors,
        cycle_model=__doc__,no_fp_or_control_writes=tasks,priority_policy=dict(SVCall=16,USART2=0,TIM5=0,
        SysTick=254,PendSV=255,EXTI0=32,PRIGROUP=0),cyccnt_reads=reads,svc=parts,isrs=reports,
        atomic_witnesses=witnesses,unwrapped_self_cycles=own,tim5_single_irq_cycles=tim5,
        entry_precondition='Protected Thread-mode PSP caller: CONTROL=3, basic EXC_RETURN=0xFFFFFFFD; MSP bootstrap excluded',
        usart2_single_iter_cycles=uart[1],usart2_two_iter_cycles=uart[2],usart2_cfg_64iter_cycles=uart[64],
        usart2_both_edges_cycles=uart[2]+uart[1],unwrapped_with_physical_prio0_cycles=own+tim5+uart[2]+uart[1],
        physical_uart_assumptions=dict(baud=115200,frame_bits=10,max_initial_bytes=2,
            next_frame_cycles=dict(numerator=21875,denominator=3),max_both_edges_bytes=3,max_irq_entries=2,
            requires_per_load_frequency_floor_and_full_svc_span_checks=True),
        timing_performance_accepted=False)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--elf',type=Path,default=ELF_PATH)
    parser.add_argument('--admission',type=Path,default=ADMISSION)
    parser.add_argument('--output',type=Path)
    args = parser.parse_args()
    text = json.dumps(analyze(args.elf,args.admission),indent=2)
    if args.output:
        args.output.write_text(text+'\n',encoding='utf-8')
    else:
        print(text)


if __name__ == '__main__':
    main()
