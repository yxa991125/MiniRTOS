"""Read-only Thumb call/stack evidence. Unknown paths never become zero bounds."""
import argparse
from collections import deque
from dataclasses import dataclass, field
import hashlib
import importlib.metadata
import io
import json
from pathlib import Path
import struct

import capstone as cs
from capstone import arm as arm
from elftools.elf.elffile import ELFFile


SP, PC, LR = arm.ARM_REG_SP, arm.ARM_REG_PC, arm.ARM_REG_LR
COMPARISON = "unsigned_comparison"
FLAGS = "nzcv_possibilities"
EQUALITIES = "equal_word_locations"
UNKNOWN_WORD = ("unknown_word",)
MAX_STACK_WORDS = 64
ALL_FLAGS = (1 << 16) - 1
U32_MAX = 0xFFFFFFFF
VOLATILE = {arm.ARM_REG_R0, arm.ARM_REG_R1, arm.ARM_REG_R2,
            arm.ARM_REG_R3, arm.ARM_REG_R12, LR}


def number(value):
    return ("constant", value & 0xFFFFFFFF)


def stack(value):
    return ("stack", value)


def unsigned_range(low, high):
    return number(low) if low == high else ("range", low, high)


def unsigned_bounds(value):
    if value and value[0] == "constant":
        return value[1], value[1]
    if value and value[0] == "range":
        return value[1], value[2]
    return None


def join_value(left, right):
    if left == right:
        return left
    if left and right and left[0] == right[0] == "equalities":
        common = left[1] & right[1]
        return ("equalities", common) if common else None
    a, b = unsigned_bounds(left), unsigned_bounds(right)
    if a is not None and b is not None:
        return unsigned_range(min(a[0], b[0]), max(a[1], b[1]))
    return None


def cell_key(cell):
    return cell[1] if cell[0] == 0 else ("slot", cell[1])


def equal_cells(env, cell):
    result = {cell}
    for pair in env.get(EQUALITIES, ("equalities", frozenset()))[1]:
        if cell in pair:
            result.update(pair)
    return result


def unlink_cells(env, cells):
    pairs = env.get(EQUALITIES, ("equalities", frozenset()))[1]
    pairs = frozenset(pair for pair in pairs if not cells.intersection(pair))
    if pairs:
        env[EQUALITIES] = ("equalities", pairs)
    else:
        env.pop(EQUALITIES, None)


def copy_equality(env, before, destination, source):
    peers = equal_cells(before, source)
    unlink_cells(env, {destination})
    # An overlapping store may already have invalidated another stack cell.
    peers = {p for p in peers if p[0] == 0 or cell_key(p) in env}
    pairs = set(env.get(EQUALITIES, ("equalities", frozenset()))[1])
    pairs.update(tuple(sorted((destination, p))) for p in peers if p != destination)
    if pairs:
        env[EQUALITIES] = ("equalities", frozenset(pairs))


def stack_slots(env):
    return [key for key in env if isinstance(key, tuple) and key[0] == "slot"]


def forget_slots(env, keys):
    for key in keys:
        env.pop(key, None)
    unlink_cells(env, {(1, key[1]) for key in keys})


def condition_holds(condition, flags):
    n, z, c, v = (bool(flags & bit) for bit in (8, 4, 2, 1))
    return {arm.ARM_CC_EQ: z, arm.ARM_CC_NE: not z,
            arm.ARM_CC_HS: c, arm.ARM_CC_LO: not c,
            arm.ARM_CC_MI: n, arm.ARM_CC_PL: not n,
            arm.ARM_CC_VS: v, arm.ARM_CC_VC: not v,
            arm.ARM_CC_HI: c and not z, arm.ARM_CC_LS: not c or z,
            arm.ARM_CC_GE: n == v, arm.ARM_CC_LT: n != v,
            arm.ARM_CC_GT: not z and n == v, arm.ARM_CC_LE: z or n != v,
            arm.ARM_CC_AL: True}.get(condition)


def comparison_flags(value, immediate):
    low, high = unsigned_bounds(value) or (0, U32_MAX)
    mask = 0
    for flags in range(16):
        z, c = bool(flags & 4), bool(flags & 2)
        if ((low < immediate and not c and not z)
                or (low <= immediate <= high and flags == 6)
                or (high > immediate and c and not z)):
            mask |= 1 << flags
    return ("nzcv", mask)


def chain_upper(functions, address, cache, path=frozenset()):
    if address in cache:
        return cache[address]
    function = functions.get(address)
    if function is None or function.gaps or address in path:
        return None
    value = function.observed_peak
    for call in function.calls.values():
        child = chain_upper(functions, call["target"], cache, path | {address})
        if child is None:
            cache[address] = None
            return None
        value = max(value, call["caller_live_bytes"] + child)
    cache[address] = value
    return value


def parse_context_layout(data):
    expected = (0x43584652, 1, 40, 32, 104, 104, 4, 0)
    if data is None or len(data) != 32 or struct.unpack("<8I", data) != expected:
        raise ValueError("Unsupported Cortex-M4 context layout descriptor")
    return {"version": 1, "basic_software_bytes": 40, "basic_hardware_bytes": 32,
            "extended_software_bytes": 104, "extended_hardware_bytes": 104,
            "max_alignment_bytes": 4}


def compose_entry_candidate(prefixes, worker_bytes, usable_bytes, context, permissions=0):
    result = {"status": "unknown", "software_peak_bytes": None, "conditional_reserve_bytes": None,
              "remaining_bytes": None, "usable_bytes": usable_bytes,
              "header_binding_verified": False, "runtime_peak_verified": False,
              "complete_budget_verified": False,
              "conditions": ["Trusted BootImage first-entry header still names this worker/state.",
                             "All retained enter<T> prefixes cover the configured task entry.",
                             "Basic frame only, static no-FPU policy; no unsupported PSP writes.",
                             "Ordinary-chain assumptions, including no unmodeled asynchronous local writes.",
                             "MSP, handler nesting, other tasks and hardware acceptance are not included."]}
    if (permissions != 0 or worker_bytes is None or not prefixes
            or any(p["prefix_upper_bytes"] is None or p["callback_live_bytes"] is None
                   or p["reachable_exception_sites"] for p in prefixes)):
        return result
    values = [worker_bytes, usable_bytes] + [p[k] for p in prefixes for k in ("prefix_upper_bytes", "callback_live_bytes")]
    if any(not isinstance(v, int) or isinstance(v, bool) or v < 0 for v in values):
        raise ValueError("Invalid entry candidate input")
    software = max(max(p["prefix_upper_bytes"] for p in prefixes),
                   worker_bytes + max(p["callback_live_bytes"] for p in prefixes))
    initial = context["basic_software_bytes"] + context["basic_hardware_bytes"]
    reserve = max(initial, software + initial + context["max_alignment_bytes"])
    if reserve > U32_MAX:
        raise ValueError("Entry candidate arithmetic exceeds ARM address size")
    return {**result, "status": "within_conditional_envelope" if reserve <= usable_bytes else "exceeds_frozen_stack",
            "software_peak_bytes": software, "conditional_reserve_bytes": reserve,
            "remaining_bytes": usable_bytes - reserve}


@dataclass
class Function:
    address: int
    size: int
    names: list
    code: bytes
    calls: dict = field(default_factory=dict)
    gaps: dict = field(default_factory=dict)
    exceptions: dict = field(default_factory=dict)
    jump_tables: dict = field(default_factory=dict)
    widenings: dict = field(default_factory=dict)
    range_constraints: dict = field(default_factory=dict)
    it_blocks: dict = field(default_factory=dict)
    predicate_edges: dict = field(default_factory=dict)
    memory_events: dict = field(default_factory=dict)
    terminal_cuts: dict = field(default_factory=dict)
    observed_peak: int = 0
    visited: set = field(default_factory=set)

    def gap(self, pc, reason):
        self.gaps[(pc, reason)] = {"pc": pc, "reason": reason}


class Audit:
    def __init__(self, image, labels=None, max_steps=20000):
        for package, required in {"capstone": "5.0.9", "pyelftools": "0.33"}.items():
            if importlib.metadata.version(package) != required:
                raise ValueError("Unvalidated analysis dependency: " + package)
        self.image = bytes(image)
        self.elf = ELFFile(io.BytesIO(self.image))
        if (self.elf.elfclass != 32 or not self.elf.little_endian
                or self.elf.header.e_machine != "EM_ARM"
                or self.elf.header.e_type != "ET_EXEC"):
            raise ValueError("Expected a linked little-endian ELF32 ARM image")
        self.decoder = cs.Cs(cs.CS_ARCH_ARM, cs.CS_MODE_THUMB | cs.CS_MODE_MCLASS)
        self.decoder.detail = True
        self.max_steps = max_steps
        self.functions = {}
        self.readonly = []
        for section in self.elf.iter_sections():
            if section["sh_flags"] & 2 and not section["sh_flags"] & 1 and section["sh_type"] != "SHT_NOBITS":
                self.readonly.append((section["sh_addr"], section.data()))
        table = self.elf.get_section_by_name(".symtab")
        if table is None:
            raise ValueError("A full symbol table is required")
        self.mapping_ranges = []
        mapping_sections = {}
        for symbol in table.iter_symbols():
            kind = symbol.name.split(".", 1)[0]
            if kind in ("$t", "$d", "$a") and isinstance(symbol["st_shndx"], int):
                points = mapping_sections.setdefault(symbol["st_shndx"], {})
                points.setdefault(symbol["st_value"], set()).add(kind)
        for section_index, points in mapping_sections.items():
            section = self.elf.get_section(section_index)
            addresses = sorted(points)
            for index, start in enumerate(addresses):
                end = addresses[index + 1] if index + 1 < len(addresses) else section["sh_addr"] + section["sh_size"]
                kinds = points[start]
                self.mapping_ranges.append((start, end, next(iter(kinds)) if len(kinds) == 1 else None))
        self.symbol_entries = {s.name: s["st_value"] & ~1 for s in table.iter_symbols()
                               if s["st_value"] and isinstance(s["st_shndx"], int)}
        for symbol in table.iter_symbols():
            if symbol["st_info"]["type"] != "STT_FUNC" or not symbol["st_size"]:
                continue
            if not isinstance(symbol["st_shndx"], int):
                continue
            address, size = symbol["st_value"] & ~1, symbol["st_size"]
            section = self.elf.get_section(symbol["st_shndx"])
            offset = address - section["sh_addr"]
            if not section["sh_flags"] & 4 or offset < 0 or offset + size > section["sh_size"]:
                raise ValueError("Function outside its executable section")
            if address in self.functions:
                function = self.functions[address]
                function.names.append(symbol.name)
                if size > function.size:
                    function.size, function.code = size, section.data()[offset:offset + size]
            else:
                self.functions[address] = Function(address, size, [symbol.name], section.data()[offset:offset + size])
            if not symbol["st_value"] & 1:
                self.functions[address].gap(address, "non_thumb_symbol")
        if not self.functions:
            raise ValueError("No sized function symbols")
        for label in labels or []:
            function = self.functions.get(label["address"] & ~1)
            if function and label["kind"] in "TtWw":
                function.names.append(label["name"])
        for function in self.functions.values():
            function.names = sorted(set(function.names))
        self.context_layout = None
        self.entry_domains = []
        context_symbols = [s for s in table.iter_symbols() if s.name == "CORTEXOS_CONTEXT_LAYOUT"]
        if context_symbols:
            if len(context_symbols) != 1 or context_symbols[0]["st_size"] != 32:
                raise ValueError("Invalid context descriptor symbol")
            address = context_symbols[0]["st_value"]
            self.context_layout = {**parse_context_layout(self.read_bytes(address, 32)), "address": address}
            layout_symbols = [s for s in table.iter_symbols() if s.name == "CORTEXOS_LAYOUT_RECORDS"]
            if len(layout_symbols) != 1 or layout_symbols[0]["st_size"] != 336:
                raise ValueError("Missing production domain layout for entry candidates")
            raw = self.read_bytes(layout_symbols[0]["st_value"], 336)
            if raw is None:
                raise ValueError("Domain layout must be read-only")
            words = struct.unpack("<84I", raw)
            if words[:4] != (0x43584F53, 2, 5, 16):
                raise ValueError("Unsupported production domain layout")
            for i, role in enumerate(("sender", "command", "health", "rx", "tx")):
                n = 4 + 16 * i
                if words[n + 6] != 32 or words[n + 3] <= 32:
                    raise ValueError("Invalid stack/guard for entry candidate")
                self.entry_domains.append({"role": role, "usable_bytes": words[n + 3] - 32,
                                           "permissions": words[n + 7]})
        self.noreturn = {}
        if self.elf.get_section_by_name(".debug_info") is not None:
            dwarf = self.elf.get_dwarf_info()
            for unit in dwarf.iter_CUs():
                for die in unit.iter_DIEs():
                    if die.tag != "DW_TAG_subprogram":
                        continue
                    attributes = die.attributes
                    flag = attributes.get("DW_AT_noreturn")
                    entry = attributes.get("DW_AT_low_pc")
                    linkage = attributes.get("DW_AT_linkage_name") or attributes.get("DW_AT_name")
                    if not flag or not flag.value or not entry or not linkage:
                        continue
                    address = entry.value & ~1
                    name = linkage.value.decode("utf-8", errors="strict")
                    function = self.functions.get(address)
                    # Only a concrete defining DIE matching an actual ELF entry
                    # may prune normal return. Declarations and names alone do not.
                    if function and name in function.names:
                        self.noreturn[address] = {"address": address, "linkage_name": name,
                                                  "cu_offset": unit.cu_offset, "die_offset": die.offset}

    def read_bytes(self, address, size):
        for start, data in self.readonly:
            if start <= address and address + size <= start + len(data):
                return data[address - start:address - start + size]
        return None

    def read_word(self, address):
        data = self.read_bytes(address, 4)
        return int.from_bytes(data, "little") if data is not None else None

    def mapped_as(self, address, size, kind):
        return any(start <= address and address + size <= end and actual == kind
                   for start, end, actual in self.mapping_ranges)

    @staticmethod
    def value(operand, env):
        if operand.type == arm.ARM_OP_IMM:
            return number(operand.imm)
        if operand.type == arm.ARM_OP_REG and not operand.shift.type:
            return env.get(operand.reg)
        return None

    @staticmethod
    def arithmetic(left, right, subtract=False):
        if left is None or right is None or right[0] != "constant":
            return None
        sign = -1 if subtract else 1
        if left[0] == "constant":
            return number(left[1] + sign * right[1])
        if left[0] == "stack":
            return stack(left[1] + sign * right[1])
        limits = unsigned_bounds(left)
        low, high = limits[0] + sign * right[1], limits[1] + sign * right[1]
        # A wrapping interval is not a small non-wrapping index range.
        return unsigned_range(low, high) if 0 <= low <= high <= U32_MAX else None

    @staticmethod
    def refine_branch(env, condition, taken):
        mask = env.get(FLAGS, ("nzcv", ALL_FLAGS))[1]
        allowed = sum(1 << flags for flags in range(16) if mask & (1 << flags)
                      and condition_holds(condition, flags) in (taken, None))
        if not allowed:
            return None
        env = {**env, FLAGS: ("nzcv", allowed)}
        comparison = env.get(COMPARISON)
        if comparison is None:
            return env
        _, reg, immediate = comparison[:3]
        if not taken:
            condition = {arm.ARM_CC_HI: arm.ARM_CC_LS, arm.ARM_CC_LS: arm.ARM_CC_HI,
                         arm.ARM_CC_HS: arm.ARM_CC_LO, arm.ARM_CC_LO: arm.ARM_CC_HS,
                         arm.ARM_CC_EQ: arm.ARM_CC_NE, arm.ARM_CC_NE: arm.ARM_CC_EQ}.get(condition)
        low, high = unsigned_bounds(env.get(reg)) or (0, U32_MAX)
        if condition == arm.ARM_CC_HI:
            low = max(low, immediate + 1)
        elif condition == arm.ARM_CC_HS:
            low = max(low, immediate)
        elif condition == arm.ARM_CC_LO:
            high = min(high, immediate - 1)
        elif condition == arm.ARM_CC_LS:
            high = min(high, immediate)
        elif condition == arm.ARM_CC_EQ:
            low, high = max(low, immediate), min(high, immediate)
        elif condition == arm.ARM_CC_NE:
            if low == immediate:
                low += 1
            if high == immediate:
                high -= 1
        else:
            return env
        if low > high:
            return None
        result = dict(env)
        for cell in equal_cells(env, (0, reg)):
            key = cell_key(cell)
            a, b = unsigned_bounds(env.get(key)) or (0, U32_MAX)
            a, b = max(a, low), min(b, high)
            if a > b:
                return None
            result[key] = unsigned_range(a, b)
        return result

    def location_name(self, key):
        return self.decoder.reg_name(key) if isinstance(key, int) else "stack[entry_sp{:+d}]".format(key[1])

    def forget_memory(self, function, pc, env, reason, start=None, size=None):
        keys = [key for key in stack_slots(env)
                if start is None or (key[1] < start + size and start < key[1] + 4)]
        if keys:
            function.memory_events[(pc, reason, tuple(sorted(keys)))] = {
                "pc": pc, "kind": "invalidate", "reason": reason,
                "entry_sp_offsets": sorted(key[1] for key in keys)}
            forget_slots(env, keys)

    def memory_effects(self, function, insn, before, after, writes):
        unlink_cells(after, {(0, reg) for reg in writes})
        pc = insn.address
        operands = list(insn.operands)
        if (insn.id == arm.ARM_INS_MOV and len(operands) == 2
                and all(o.type == arm.ARM_OP_REG and not o.shift.type for o in operands)
                and operands[0].reg not in (SP, PC) and operands[1].reg not in (SP, PC)):
            copy_equality(after, before, (0, operands[0].reg), (0, operands[1].reg))
            function.memory_events[(pc, "register_copy")] = {"pc": pc, "kind": "register_copy",
                "source": insn.reg_name(operands[1].reg), "destination": insn.reg_name(operands[0].reg)}

        memory = [o.mem for o in operands if o.type == arm.ARM_OP_MEM]
        address = None
        if len(memory) == 1 and not insn.writeback and not memory[0].index:
            base = before.get(memory[0].base)
            if base and base[0] == "stack":
                # Data addresses wrap at 32 bits even when the symbolic affine
                # expression was formed using e.g. an ADD with 0xFFFFFFFC.
                address = ((base[1] + memory[0].disp + (1 << 31)) & U32_MAX) - (1 << 31)
                if address + 8 > (1 << 31):
                    address = None
        frame_supported = -(1 << 31) <= after[SP][1] <= 0
        if not frame_supported:
            self.forget_memory(function, pc, after, "stack_offset_range")
        local_word = (frame_supported and address is not None and address % 4 == 0
                      and after[SP][1] <= address and address + 4 <= 0)
        store_width = {arm.ARM_INS_STR: 4, arm.ARM_INS_STRB: 1,
                       arm.ARM_INS_STRH: 2, arm.ARM_INS_STRD: 8}.get(insn.id)
        if store_width is not None:
            self.forget_memory(function, pc, after, "store_overlap" if address is not None else "unknown_store",
                               address, store_width)
            if (insn.id == arm.ARM_INS_STR and local_word and len(operands) == 2
                    and operands[0].type == arm.ARM_OP_REG and operands[0].reg not in (SP, PC)):
                if ("slot", address) not in after and len(stack_slots(after)) >= MAX_STACK_WORDS:
                    self.forget_memory(function, pc, after, "stack_fact_capacity")
                source = operands[0].reg
                value = before.get(source) or UNKNOWN_WORD
                after[("slot", address)] = value
                copy_equality(after, before, (1, address), (0, source))
                function.memory_events[(pc, "word_store", address, value)] = {
                    "pc": pc, "kind": "word_store", "source": insn.reg_name(source),
                    "entry_sp_offset": address, "value": None if value == UNKNOWN_WORD else value}
        elif insn.id in (arm.ARM_INS_PUSH, arm.ARM_INS_VPUSH):
            self.forget_memory(function, pc, after, "push_overlap", after[SP][1], before[SP][1] - after[SP][1])
        elif (insn.mnemonic.startswith(("st", "vst", "swp"))
              or (memory and not insn.mnemonic.startswith(("ld", "vld", "pop", "vpop"))
                  and insn.id not in (arm.ARM_INS_TBB, arm.ARM_INS_TBH))):
            # Includes implicit-address STM and atomic/vector stores: decoder
            # operand access hints alone do not prove that memory is unchanged.
            self.forget_memory(function, pc, after, "unmodeled_memory_effect")
        if (insn.id == arm.ARM_INS_LDR and local_word and len(operands) == 2
                and operands[0].type == arm.ARM_OP_REG and operands[0].reg not in (SP, PC)
                and ("slot", address) in before):
            destination = operands[0].reg
            value = before[("slot", address)]
            after[destination] = None if value == UNKNOWN_WORD else value
            copy_equality(after, before, (0, destination), (1, address))
            function.memory_events[(pc, "word_load", address, value)] = {
                "pc": pc, "kind": "word_load", "destination": insn.reg_name(destination),
                "entry_sp_offset": address, "value": None if value == UNKNOWN_WORD else value}
        expired = [key for key in stack_slots(after)
                   if key[1] < after[SP][1] or key[1] + 4 > 0]
        if expired:
            function.memory_events[(pc, "stack_lifetime", tuple(sorted(expired)))] = {
                "pc": pc, "kind": "invalidate", "reason": "stack_lifetime",
                "entry_sp_offsets": sorted(key[1] for key in expired)}
            forget_slots(after, expired)

    def table_targets(self, function, insn, env):
        operands = insn.operands
        if len(operands) != 1 or operands[0].type != arm.ARM_OP_MEM:
            return None
        mem = operands[0].mem
        width = 1 if insn.id == arm.ARM_INS_TBB else 2
        if mem.base != PC or not mem.index or mem.disp or insn.writeback:
            return None
        if width == 1 and operands[0].shift.type:
            return None
        if width == 2 and (operands[0].shift.type != arm.ARM_SFT_LSL or operands[0].shift.value != 1):
            return None
        limits = unsigned_bounds(env.get(mem.index))
        previous = function.jump_tables.get(insn.address)
        if limits is not None and previous is not None:
            limits = (min(limits[0], previous["index_min"]), max(limits[1], previous["index_max"]))
        if limits is None or limits[1] - limits[0] >= 4096:
            return None
        # Unlike a literal LDR, TBB/TBH uses PC+4 without word alignment.
        base = insn.address + 4
        start, end = base + width * limits[0], base + width * (limits[1] + 1)
        if not (function.address <= start < end <= function.address + function.size
                and self.mapped_as(start, end - start, "$d")):
            return None
        data = self.read_bytes(start, end - start)
        if data is None:
            return None
        entries = []
        for index in range(limits[0], limits[1] + 1):
            offset = width * (index - limits[0])
            value = int.from_bytes(data[offset:offset + width], "little")
            target = base + 2 * value
            if not (function.address <= target < function.address + function.size
                    and self.mapped_as(target, 2, "$t")):
                return None
            entries.append({"index": index, "element_address": base + width * index,
                            "offset": value, "target": target})
        function.jump_tables[insn.address] = {"pc": insn.address, "base": base, "element_bytes": width,
                                             "index_register": insn.reg_name(mem.index),
                                             "index_min": limits[0], "index_max": limits[1], "entries": entries}
        return {entry["target"] for entry in entries}

    def call(self, function, pc, target, height, kind):
        target = target & ~1 if target is not None else None
        previous = function.calls.get((pc, target, kind))
        if previous is not None:
            height = max(height, previous["caller_live_bytes"])
        function.calls[(pc, target, kind)] = {"pc": pc, "target": target,
                                            "caller_live_bytes": height, "kind": kind,
                                            "noreturn_contract": target in self.noreturn}
        if target not in self.functions:
            function.gap(pc, "unresolved_call" if target is None else "unresolved_entry")

    def analyze_function(self, function, stop_at=None):
        pending = deque()
        states = {}
        decoded = {}
        it_instructions = {}
        it_owners = {}
        range_growth = {}

        def branch_env(insn, env, taken):
            result = self.refine_branch(env, insn.cc, taken)
            comparison = env.get(COMPARISON)
            if comparison is not None and result is not None:
                _, reg, immediate, comparison_pc = comparison
                limits = unsigned_bounds(result.get(reg))
                if limits is not None:
                    function.range_constraints[(insn.address, taken, comparison_pc, env.get(FLAGS))] = {
                        "comparison_pc": comparison_pc, "branch_pc": insn.address,
                        "condition": insn.mnemonic, "taken": taken, "register": insn.reg_name(reg),
                        "comparison_immediate": immediate,
                        "before": unsigned_bounds(env.get(reg)) or (0, U32_MAX), "after": limits,
                        "equal_locations": sorted(self.location_name(cell_key(cell))
                                                  for cell in equal_cells(env, (0, reg)))}
            return result

        def enqueue(pc, env, it_left):
            if env is None:
                return
            if not function.address <= pc < function.address + function.size:
                function.gap(pc, "fallthrough_outside_symbol")
                return
            # Keep flag/provenance alternatives separate until a later branch
            # consumes their correlation, including after the end of IT.
            key = (pc, it_left, env.get(FLAGS, ("nzcv", ALL_FLAGS)), env.get(COMPARISON))
            old = states.get(key)
            if old is not None:
                if old.get(SP) != env.get(SP):
                    function.gap(pc, "nonconstant_stack_join_or_growth_cycle")
                    return
                merged = {}
                for reg, value in old.items():
                    joined = join_value(value, env.get(reg))
                    if isinstance(reg, tuple) and reg[0] == "slot" and reg in env and joined is None:
                        joined = UNKNOWN_WORD
                    a, b = unsigned_bounds(value), unsigned_bounds(joined)
                    if a is not None and b is not None and a != b:
                        growth_key = (key, reg)
                        range_growth[growth_key] = range_growth.get(growth_key, 0) + 1
                        if range_growth[growth_key] > 8:
                            low = 0 if b[0] < a[0] else b[0]
                            high = U32_MAX if b[1] > a[1] else b[1]
                            joined = unsigned_range(low, high)
                            function.widenings[(pc, reg)] = {"pc": pc, "register": self.location_name(reg),
                                                             "min": low, "max": high}
                    if joined is not None:
                        merged[reg] = joined
                env = merged
                pairs = env.get(EQUALITIES, ("equalities", frozenset()))[1]
                missing = {cell for pair in pairs for cell in pair
                           if cell[0] == 1 and cell_key(cell) not in env}
                unlink_cells(env, missing)
                if old == env:
                    return
            states[key] = env
            pending.append(key)

        enqueue(function.address, {SP: stack(0)}, None)
        steps = 0
        while pending:
            steps += 1
            if steps > self.max_steps:
                function.gap(function.address, "analysis_step_limit")
                break
            key = pending.popleft()
            pc, it_left = key[:2]
            before = dict(states[key])
            if it_left is not None:
                insn = it_instructions[it_left]
            elif pc not in decoded:
                offset = pc - function.address
                decoded[pc] = next(self.decoder.disasm(function.code[offset:offset + 4], pc, count=1), None)
                insn = decoded[pc]
            else:
                insn = decoded[pc]
            if it_left is None and pc in it_owners:
                function.gap(pc, "entry_into_it_block")
                continue
            if insn is None or pc + insn.size > function.address + function.size:
                function.gap(pc, "instruction_decode_failure")
                continue
            function.visited.add(pc)
            following = pc + insn.size
            if pc == stop_at:
                current = before.get(SP)
                if current is None or current[0] != "stack" or current[1] > 0:
                    function.gap(pc, "invalid_stack_at_prefix_boundary")
                else:
                    height = -current[1]
                    function.observed_peak = max(function.observed_peak, height)
                    function.terminal_cuts[pc] = max(function.terminal_cuts.get(pc, 0), height)
                continue
            if insn.id == arm.ARM_INS_IT:
                if it_left is not None:
                    function.gap(pc, "nested_it_block")
                else:
                    count = len(insn.mnemonic) - 1
                    offset = pc - function.address
                    # Some narrow arithmetic encodings suppress flag updates
                    # inside IT. Decode the body with its real prefix.
                    block = list(self.decoder.disasm(function.code[offset:offset + 18], pc, count=count + 1))
                    if len(block) != count + 1:
                        function.gap(pc, "truncated_it_block")
                        continue
                    body = block[1:]
                    function.it_blocks[pc] = {"pc": pc, "instructions": [
                        {"pc": item.address, "bytes": item.bytes.hex(), "instruction": item.mnemonic,
                         "operands": item.op_str, "condition": item.cc, "updates_flags": item.update_flags}
                        for item in body]}
                    for index, item in enumerate(body):
                        it_instructions[(pc, index)] = item
                        it_owners[item.address] = pc
                        if any(k[0] == item.address and k[1] is None for k in states):
                            function.gap(item.address, "entry_into_it_block")
                    enqueue(following, before, (pc, 0))
                continue
            remaining = None
            if it_left is not None:
                origin, index = it_left
                if (origin, index + 1) in it_instructions:
                    remaining = (origin, index + 1)
                if insn.id in (arm.ARM_INS_CBZ, arm.ARM_INS_CBNZ, arm.ARM_INS_CPS):
                    function.gap(pc, "invalid_it_instruction")
                    continue
                _, writes = insn.regs_access()
                control = (insn.group(cs.CS_GRP_JUMP) or insn.group(cs.CS_GRP_CALL)
                           or insn.group(cs.CS_GRP_RET) or PC in writes)
                if remaining is not None and control:
                    function.gap(pc, "control_transfer_before_it_end")
                    continue
                # BKPT is unconditional even in an IT block.
                if insn.id != arm.ARM_INS_BKPT:
                    skipped = self.refine_branch(before, insn.cc, False)
                    executed = self.refine_branch(before, insn.cc, True)
                    for taken, result in ((False, skipped), (True, executed)):
                        if result is not None:
                            function.predicate_edges[(pc, taken, before.get(FLAGS), before.get(COMPARISON))] = {
                                "pc": pc, "it_pc": origin, "condition": insn.cc, "executed": taken,
                                "flags_before": before.get(FLAGS, ("nzcv", ALL_FLAGS))[1],
                                "flags_after_filter": result[FLAGS][1]}
                    enqueue(following, skipped, remaining)
                    if executed is None:
                        continue
                    before = executed
            after = dict(before)
            operands = list(insn.operands)
            handled = set()
            is_pop_return = False
            unsafe_stack = False

            if insn.id in (arm.ARM_INS_PUSH, arm.ARM_INS_POP, arm.ARM_INS_VPUSH, arm.ARM_INS_VPOP):
                amount = 0
                for operand in operands:
                    name = insn.reg_name(operand.reg) if operand.type == arm.ARM_OP_REG else ""
                    if name.startswith("d") and name[1:].isdigit():
                        amount += 8
                    elif name.startswith("s") and name[1:].isdigit():
                        amount += 4
                    elif operand.type == arm.ARM_OP_REG and insn.id in (arm.ARM_INS_PUSH, arm.ARM_INS_POP):
                        amount += 4
                    else:
                        unsafe_stack = True
                pop = insn.id in (arm.ARM_INS_POP, arm.ARM_INS_VPOP)
                after[SP] = stack(before[SP][1] + (amount if pop else -amount))
                handled.add(SP)
                if pop:
                    for operand in operands:
                        after.pop(operand.reg, None)
                        handled.add(operand.reg)
                    is_pop_return = any(o.reg == PC for o in operands)
            elif insn.id in (arm.ARM_INS_MOV, arm.ARM_INS_MOVW, arm.ARM_INS_MOVT, arm.ARM_INS_ADR) and len(operands) >= 2 and operands[0].type == arm.ARM_OP_REG:
                dest = operands[0].reg
                value = self.value(operands[1], before)
                if insn.id == arm.ARM_INS_MOVT:
                    lower = before.get(dest)
                    value = number((lower[1] & 0xFFFF) | (value[1] << 16)) if lower and value and lower[0] == "constant" else None
                after[dest] = value
                handled.add(dest)
            elif insn.id in (arm.ARM_INS_ADD, arm.ARM_INS_ADDW, arm.ARM_INS_SUB, arm.ARM_INS_SUBW) and len(operands) in (2, 3) and operands[0].type == arm.ARM_OP_REG:
                dest = operands[0].reg
                left = before.get(dest) if len(operands) == 2 else self.value(operands[1], before)
                right = self.value(operands[-1], before)
                after[dest] = self.arithmetic(left, right, insn.id in (arm.ARM_INS_SUB, arm.ARM_INS_SUBW))
                handled.add(dest)
            elif insn.id in (arm.ARM_INS_UXTB, arm.ARM_INS_UXTH) and len(operands) == 2 and operands[0].type == arm.ARM_OP_REG and not operands[1].shift.type:
                dest = operands[0].reg
                limits = unsigned_bounds(self.value(operands[1], before))
                mask = 255 if insn.id == arm.ARM_INS_UXTB else 65535
                after[dest] = (unsigned_range(limits[0], limits[1]) if limits and limits[1] <= mask
                               else unsigned_range(0, mask))
                handled.add(dest)
            elif insn.id in (arm.ARM_INS_STR, arm.ARM_INS_LDR) and insn.writeback and len(operands) in (2, 3) and operands[0].type == arm.ARM_OP_REG and operands[0].reg not in (SP, PC) and operands[1].type == arm.ARM_OP_MEM and operands[1].mem.base == SP and not operands[1].mem.index:
                mem = operands[1].mem
                displacement = None
                if not insn.post_index and len(operands) == 2:
                    displacement = mem.disp
                elif insn.post_index and len(operands) == 3 and operands[2].type == arm.ARM_OP_IMM:
                    displacement = -operands[2].imm if operands[2].subtracted else operands[2].imm
                if displacement is not None:
                    after[SP] = stack(before[SP][1] + displacement)
                    handled.add(SP)
                # Stack writeback is counted here; only proven non-writeback
                # local word transfers are handled by memory_effects below.
            elif insn.id == arm.ARM_INS_LDR and len(operands) >= 2 and operands[0].type == arm.ARM_OP_REG and operands[1].type == arm.ARM_OP_MEM and not insn.writeback:
                dest, mem = operands[0].reg, operands[1].mem
                base = number((pc + 4) & ~3) if mem.base == PC else before.get(mem.base)
                value = None
                if base and base[0] == "constant" and not mem.index:
                    word = self.read_word((base[1] + mem.disp) & 0xFFFFFFFF)
                    value = number(word) if word is not None else None
                after[dest] = value
                handled.add(dest)

            _, writes = insn.regs_access()
            # Implicit writeback is checked separately: decoder register-access
            # lists are not a reason to assume an unhandled SP update is harmless.
            writes = set(writes) | {o.reg for o in operands
                                    if o.type == arm.ARM_OP_REG and o.access & cs.CS_AC_WRITE}
            writeback_sp = insn.writeback and any(o.type == arm.ARM_OP_MEM and o.mem.base == SP for o in operands)
            explicit_sp = bool(operands and operands[0].type == arm.ARM_OP_REG and operands[0].reg == SP and operands[0].access & cs.CS_AC_WRITE)
            if (SP in writes or writeback_sp or explicit_sp) and SP not in handled:
                unsafe_stack = True
            for reg in writes:
                if reg not in handled:
                    after.pop(reg, None)
            comparison = before.get(COMPARISON)
            if insn.update_flags:
                after.pop(FLAGS, None)
            if insn.update_flags or (comparison and comparison[1] in writes):
                after.pop(COMPARISON, None)
            if (insn.id == arm.ARM_INS_CMP and len(operands) == 2
                    and operands[0].type == arm.ARM_OP_REG and operands[0].reg not in (SP, PC)
                    and operands[1].type == arm.ARM_OP_IMM and not operands[1].shift.type):
                after[COMPARISON] = ("cmp", operands[0].reg, operands[1].imm & U32_MAX, pc)
                after[FLAGS] = comparison_flags(before.get(operands[0].reg), operands[1].imm & U32_MAX)
            if insn.id == arm.ARM_INS_MSR:
                function.gap(pc, "stack_bank_or_control_write")
                unsafe_stack = True
            current_sp = after.get(SP)
            if unsafe_stack or current_sp is None or current_sp[0] != "stack" or current_sp[1] > 0:
                function.gap(pc, "unmodeled_or_invalid_stack_write")
                continue
            self.memory_effects(function, insn, before, after, writes)
            after = {r: v for r, v in after.items() if v is not None}
            height = -current_sp[1]
            function.observed_peak = max(function.observed_peak, height)
            if is_pop_return or (insn.id == arm.ARM_INS_BX and operands[0].type == arm.ARM_OP_REG and operands[0].reg == LR):
                if current_sp != stack(0):
                    function.gap(pc, "return_with_nonzero_stack")
                continue
            if insn.id in (arm.ARM_INS_SVC, arm.ARM_INS_BKPT):
                function.exceptions[pc] = {"pc": pc, "instruction": insn.mnemonic,
                                           "immediate": operands[0].imm if operands else None}
                for reg in VOLATILE:
                    after.pop(reg, None)
                unlink_cells(after, {(0, reg) for reg in VOLATILE})
                self.forget_memory(function, pc, after, "svc_or_bkpt")
                after.pop(COMPARISON, None)
                after.pop(FLAGS, None)
                enqueue(following, after, remaining)
                continue
            if insn.id == arm.ARM_INS_UDF:
                function.exceptions[pc] = {"pc": pc, "instruction": "udf", "immediate": None}
                continue
            if insn.id in (arm.ARM_INS_TBB, arm.ARM_INS_TBH):
                targets = self.table_targets(function, insn, before)
                if targets is None:
                    function.gap(pc, "unresolved_jump_table")
                else:
                    for target in sorted(targets):
                        enqueue(target, after, remaining)
                continue
            if insn.id in (arm.ARM_INS_BL, arm.ARM_INS_BLX):
                target_value = self.value(operands[0], before) if operands else None
                target = target_value[1] if target_value and target_value[0] == "constant" else None
                self.call(function, pc, target, height, "call")
                for reg in VOLATILE:
                    after.pop(reg, None)
                unlink_cells(after, {(0, reg) for reg in VOLATILE})
                self.forget_memory(function, pc, after, "ordinary_call")
                after.pop(COMPARISON, None)
                after.pop(FLAGS, None)
                if target is None or (target & ~1) not in self.noreturn:
                    enqueue(following, after, remaining)
                continue
            if insn.id in (arm.ARM_INS_B, arm.ARM_INS_CBZ, arm.ARM_INS_CBNZ, arm.ARM_INS_BX) or PC in writes:
                target_value = None
                if insn.id in (arm.ARM_INS_B, arm.ARM_INS_CBZ, arm.ARM_INS_CBNZ, arm.ARM_INS_BX):
                    target_value = self.value(operands[-1], before)
                elif PC in handled:
                    target_value = after.get(PC)
                target = target_value[1] & ~1 if target_value and target_value[0] == "constant" else None
                conditional = it_left is None and (insn.id in (arm.ARM_INS_CBZ, arm.ARM_INS_CBNZ) or insn.cc not in (arm.ARM_CC_AL, arm.ARM_CC_INVALID))
                taken = branch_env(insn, after, True) if insn.id == arm.ARM_INS_B and conditional else after
                if target is not None and function.address <= target < function.address + function.size:
                    enqueue(target, taken, remaining)
                elif taken is not None:
                    self.call(function, pc, target, height, "tail")
                if conditional:
                    not_taken = branch_env(insn, after, False) if insn.id == arm.ARM_INS_B else after
                    enqueue(following, not_taken, remaining)
                continue
            if insn.group(cs.CS_GRP_JUMP) or insn.group(cs.CS_GRP_CALL) or insn.group(cs.CS_GRP_RET):
                function.gap(pc, "unmodeled_control_transfer")
                continue
            enqueue(following, after, remaining)

    def prefix_report(self, address, callback_pc):
        original = self.functions.get(address)
        if original is None or callback_pc not in original.visited:
            raise ValueError("Prefix boundary is not an analyzed instruction entry")
        offset = callback_pc - address
        insn = next(self.decoder.disasm(original.code[offset:offset + 4], callback_pc, count=1), None)
        calls = [c for c in original.calls.values() if c["pc"] == callback_pc]
        in_it = any(i["pc"] == callback_pc for b in original.it_blocks.values() for i in b["instructions"])
        if (insn is None or insn.id != arm.ARM_INS_BLX or len(insn.operands) != 1
                or insn.operands[0].type != arm.ARM_OP_REG or in_it
                or insn.cc not in (arm.ARM_CC_AL, arm.ARM_CC_INVALID)
                or len(calls) != 1 or calls[0]["target"] is not None or calls[0]["kind"] != "call"):
            raise ValueError("Prefix boundary must be an unconditional unresolved BLX register call")
        prefix = Function(address, original.size, list(original.names), original.code)
        if (address, "non_thumb_symbol") in original.gaps:
            prefix.gap(address, "non_thumb_symbol")
        self.analyze_function(prefix, stop_at=callback_pc)
        functions = {**self.functions, address: prefix}
        reachable, pending = set(), [address]
        while pending:
            node = pending.pop()
            if node in reachable or node not in functions:
                continue
            reachable.add(node)
            pending.extend(c["target"] for c in functions[node].calls.values())
        return {"address": address, "names": original.names, "callback_pc": callback_pc,
                "callback_register": insn.reg_name(insn.operands[0].reg),
                "callback_live_bytes": prefix.terminal_cuts.get(callback_pc),
                "prefix_upper_bytes": chain_upper(functions, address, {}),
                "scope": "Prefix stops before callback; callback body is excluded, not assigned zero cost.",
                "callback_target_resolved": False, "full_entry_verified": False,
                "reachable_functions": sorted(reachable),
                "reachable_gap_sites": sum(len(functions[n].gaps) for n in reachable),
                "reachable_exception_sites": sum(len(functions[n].exceptions) for n in reachable),
                "calls": list(prefix.calls.values()), "gaps": list(prefix.gaps.values()),
                "decoded_addresses": sorted(prefix.visited)}

    def run(self, roots):
        for function in self.functions.values():
            self.analyze_function(function)

        bounds = {}

        root_records = []
        for root in roots:
            address = self.symbol_entries.get(root["symbol"]) if "symbol" in root else root["address"] & ~1
            if address is None:
                raise ValueError("Requested symbol root is absent")
            if address not in self.functions:
                if address not in self.symbol_entries.values():
                    raise ValueError("Requested root is not a function entry")
                root_records.append({**root, "address": address, "ordinary_call_chain_upper_bytes": None,
                                     "reachable_functions": [], "reachable_gap_sites": 1,
                                     "reachable_exception_sites": 0, "gap": "missing_sized_function_extent"})
                continue
            reachable, pending = set(), [address]
            while pending:
                node = pending.pop()
                if node in reachable or node not in self.functions:
                    continue
                reachable.add(node)
                pending.extend(c["target"] for c in self.functions[node].calls.values())
            root_records.append({**root, "address": address,
                                 "ordinary_call_chain_upper_bytes": chain_upper(self.functions, address, bounds),
                                 "reachable_functions": sorted(reachable),
                                 "reachable_gap_sites": sum(len(self.functions[n].gaps) for n in reachable),
                                 "reachable_exception_sites": sum(len(self.functions[n].exceptions) for n in reachable)})
        static_entries = []
        for function in sorted(self.functions.values(), key=lambda f: f.address):
            if "CortexOS::task::image::enter_static" in function.names:
                static_entries.append({
                    "address": function.address, "names": function.names,
                    "ordinary_call_chain_upper_bytes": chain_upper(self.functions, function.address, bounds),
                    "calls": list(function.calls.values()), "gaps": list(function.gaps.values()),
                    "binding_verified": False, "full_entry_verified": False,
                    "scope": "Ordinary static entry root; task/type binding and CPU context require separate evidence."})
        prefixes = []
        for function in sorted(self.functions.values(), key=lambda f: f.address):
            if "CortexOS::task::image::enter" not in function.names:
                continue
            unknown = [c for c in function.calls.values() if c["target"] is None]
            record = {"address": function.address, "names": function.names,
                      "callback_live_bytes": None, "prefix_upper_bytes": None,
                      "reachable_exception_sites": None, "full_entry_verified": False,
                      "callback_target_resolved": False}
            if len(unknown) == 1:
                try:
                    record = self.prefix_report(function.address, unknown[0]["pc"])
                except ValueError as error:
                    record["rejection"] = str(error)
            else:
                record["rejection"] = "Entry does not have exactly one unresolved callback site"
            prefixes.append(record)
        candidates = []
        if self.context_layout is not None:
            for domain in self.entry_domains:
                workers = [r for r in root_records if r.get("name") == "CortexOS::protected_app::" + domain["role"]]
                worker = workers[0]["ordinary_call_chain_upper_bytes"] if len(workers) == 1 else None
                candidate = compose_entry_candidate(prefixes if len(prefixes) == 5 else [], worker,
                                                    domain["usable_bytes"], self.context_layout, domain["permissions"])
                candidates.append({**domain, **candidate, "worker_ordinary_bytes": worker,
                                   "prefix_addresses": [p["address"] for p in prefixes],
                                   "combination": "max(all prefix upper, worker + max(all callback live)) + basic context + max padding"})
        return {
            "schema": 1, "elf_sha256": hashlib.sha256(self.image).hexdigest(),
            "status": "evidence_extracted", "full_call_chain_verified": False,
            "interrupt_nesting_verified": False, "complete_budget_verified": False,
            "tools": {p: importlib.metadata.version(p) for p in ("capstone", "pyelftools")},
            "noreturn_contracts": list(self.noreturn.values()),
            "first_entry_prefixes": prefixes, "static_first_entries": static_entries,
            "context_layout": self.context_layout,
            "conditional_psp_candidates": candidates,
            "assumptions": ["Thumb ELF32 M-class; sized function symbols define entry extents.",
                            "Ordinary calls obey AAPCS callee-save/SP conventions.",
                            "ELF-load constants come only from allocated read-only sections; initialized local word copies may carry proved facts.",
                            "Local aligned word spills require explicit stores, must-equal copies and no intervening possible writes; calls/exceptions invalidate all stack facts.",
                            "At most 64 local word facts are retained; capacity discards facts. No asynchronous external writes to those local words are modeled.",
                            "IT bodies are decoded in context; flag/provenance alternatives remain separate. Unknown flag effects over-approximate all NZCV values.",
                            "Unsigned CMP/branch constraints bound PC-relative TBB/TBH only over read-only ELF data mapping symbols; all possible targets are charged.",
                            "Growing unsigned joins widen changed endpoints to 0/u32::MAX; stack offsets are never widened into finite bounds.",
                            "Concrete matching DW_AT_noreturn contracts prune only post-call fallthrough; the callee is still charged.",
                            "Ordinary bounds exclude CPU frames; entry candidates separately add declared basic context. No MSP nesting, DMA or runtime proof is included."],
            "roots": root_records,
            "functions": [{"address": f.address, "size": f.size, "names": f.names,
                           "decoded_addresses": sorted(f.visited),
                           "observed_local_peak_bytes": f.observed_peak,
                           "local_upper_bytes": None if f.gaps else f.observed_peak,
                           "gaps": list(f.gaps.values()), "calls": list(f.calls.values()),
                           "exceptions": list(f.exceptions.values()), "jump_tables": list(f.jump_tables.values()),
                           "range_widenings": list(f.widenings.values()),
                           "range_constraints": list(f.range_constraints.values()),
                           "it_blocks": list(f.it_blocks.values()), "predicate_edges": list(f.predicate_edges.values()),
                           "memory_events": list(f.memory_events.values())}
                          for f in sorted(self.functions.values(), key=lambda f: f.address)]}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--elf", required=True, type=Path)
    parser.add_argument("--roots", required=True, type=Path)
    parser.add_argument("--labels", type=Path)
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    labels = json.loads(args.labels.read_text(encoding="utf-8-sig")) if args.labels else None
    roots = json.loads(args.roots.read_text(encoding="utf-8-sig"))
    report = Audit(args.elf.read_bytes(), labels).run(roots)
    with args.output.open("x", encoding="utf-8") as stream:
        json.dump(report, stream, indent=2, sort_keys=True)
    print(json.dumps({"status": report["status"], "functions": len(report["functions"]),
                      "roots": len(report["roots"]), "complete_budget_verified": False}))


if __name__ == "__main__":
    main()
