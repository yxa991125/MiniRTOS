"""Read-only ELF audit for dedicated five-role and reference fault fixtures, not HIL acceptance."""
import io
import struct

from elftools.elf.elffile import ELFFile

ACTORS = ("command", "rx", "tx", "health", "sender")
CASES = ("peer-read", "peer-write", "kernel", "peripheral", "guard", "execute")
REFERENCE_CASES = CASES + ("stale-addresses", "guard-stack", "table-held", "logger-held", "uart-disabled")
LAYOUT = ((0x20018000, 8192, 0x20019000, 4096),
          (0x2001C000, 4096, 0x2001C800, 2048),
          (0x2001D000, 4096, 0x2001D800, 2048),
          (0x2001A000, 8192, 0x2001B000, 4096),
          (0x20010000, 32768, 0x20016000, 8192))
TYPES = (("CommandPrivate", ("incoming",), 200), ("RxPrivate", ("input",), 64),
         ("TxPrivate", ("record",), 512), ("HealthPrivate", ("output",), 512),
         ("SenderPrivate", ("core", "response_buf"), 96))


def require(value, message):
    if not value:
        raise ValueError(message)


def selection(variant, *, reference=False):
    require(type(variant) is int and 1 <= variant <= (69 if reference else 30), "unknown variant")
    if reference and variant >= 65:
        return 0, 8 + (variant-68 if variant >= 68 else variant-65), 1500 if variant >= 68 else 0
    if reference and variant >= 49:
        actor, case = divmod((variant - 49) % 8, 2)
        return actor, case + 6, 1500 if variant >= 57 else 0
    actor, case = divmod((variant - 1) % 24 if reference else variant - 1, 6)
    return actor, case, 1500 if reference and variant > 24 else 0


def variant_for(actor, case, watchdog=None, *, reference=False):
    names = REFERENCE_CASES if reference else CASES
    require(actor in (ACTORS[:4] if reference else ACTORS) and case in names, "unknown actor/case")
    a, c = ACTORS.index(actor), names.index(case)
    require(watchdog in ('disabled','enabled') if reference else watchdog is None, "invalid watchdog policy")
    if c >= 8:
        require(a == 0 and not (c == 10 and watchdog == 'enabled'), 'unsupported trusted boundary selection')
        return (68 if watchdog == 'enabled' else 65) + c-8
    if c >= 6:
        return 49 + a*2 + c-6 + (8 if watchdog == 'enabled' else 0)
    return 1 + a*6 + c + (24 if watchdog == 'enabled' else 0)


def descriptor(words, variant, *, reference=False):
    role_count = 4 if reference else 5
    actor, case, watchdog_ms = selection(variant, reference=reference)
    require(len(words) == 5 + 8 * role_count and all(type(w) is int and 0 <= w < 2**32 for w in words), "bad descriptor words")
    require(tuple(words[:5]) == (2 if reference else 1, variant, actor, case, watchdog_ms), "descriptor identity/watchdog mismatch")
    rows = [tuple(words[5 + 8*i:13 + 8*i]) for i in range(role_count)]
    for index, row in enumerate(rows):
        arena, size, stack, stack_size, state, state_size, scratch, count = row
        require(row[:4] == LAYOUT[index], "production arena/stack changed")
        require(state == arena + 8 and state_size > 0 and state + state_size <= stack, "state capacity/header mismatch")
        require(state <= scratch <= state + state_size - count and count == TYPES[index][2], "scratch outside typed private state")
        require(scratch % 2 == 0, "unaligned execute scratch")
    target = (rows[(actor + 1) % role_count][0] if case < 2 else
              0x20000000 if case == 2 else 0x40000000 if case == 3 else
              rows[actor][2] if case == 4 else rows[actor][6])
    result = {"actor": ACTORS[actor], "fault_case": (REFERENCE_CASES if reference else CASES)[case], "variant": variant,
            "rows": rows, "fault_address": None if case == 5 else target,
            "fault_pc": target if case == 5 else None, "cfsr": 1 if case == 5 else 0x82}
    if reference:
        result.update(watchdog_policy="enabled" if watchdog_ms else "disabled", watchdog_ms=watchdog_ms)
    if 6 <= case <= 7:
        result.update(fault_address=None, fault_pc=None, exception=6 if case == 6 else 4,
                      cfsr=0x10000 if case == 6 else 0x10, valid_flags=19 if case == 6 else 3)
        if case == 7:
            result['frame_sp'] = rows[actor][2] - 16
    if case >= 8:
        result.update(fault_address=None, fault_pc=None, exception=6,cfsr=0x10000,
                      valid_flags=(1 if case == 8 else 3 if case == 9 else 19),
                      exc_return=0xFFFFFFF1 if case < 10 else 0xFFFFFFFD,
                      trusted_handler=case < 10, domain_known=case != 8,
                      console_disabled=case == 10)
    return result


def bytes_at(elf, address, count, execute=False):
    matches = [s for s in elf.iter_segments() if s["p_type"] == "PT_LOAD"
               and s["p_paddr"] <= address and address + count <= s["p_paddr"] + s["p_filesz"]]
    require(len(matches) == 1, "missing/ambiguous file-backed range")
    segment = matches[0]
    require(0x08000000 <= address <= 0x08080000 - count and not segment["p_flags"] & 2, "not read-only F411 Flash")
    require(not execute or segment["p_flags"] & 1, "instruction site not executable")
    at = address - segment["p_paddr"]
    return segment.data()[at:at + count]


def type_bytes(die):
    while die.tag in ("DW_TAG_typedef", "DW_TAG_const_type", "DW_TAG_volatile_type"):
        die = die.get_DIE_from_attribute("DW_AT_type")
    if "DW_AT_byte_size" in die.attributes:
        return die.attributes["DW_AT_byte_size"].value
    require(die.tag == "DW_TAG_array_type", "missing private field size")
    size = type_bytes(die.get_DIE_from_attribute("DW_AT_type"))
    dimensions = [c for c in die.iter_children() if c.tag == "DW_TAG_subrange_type"]
    require(bool(dimensions), "array without dimensions")
    for dimension in dimensions:
        if "DW_AT_count" in dimension.attributes:
            count = dimension.attributes["DW_AT_count"].value
        else:
            lower = dimension.attributes.get("DW_AT_lower_bound")
            count = dimension.attributes["DW_AT_upper_bound"].value + 1 - (lower.value if lower else 0)
        require(type(count) is int and count > 0, "invalid array dimension")
        size *= count
    return size


def typed_field(die, fields):
    offset = 0
    for field in fields:
        while die.tag in ("DW_TAG_typedef", "DW_TAG_const_type", "DW_TAG_volatile_type"):
            die = die.get_DIE_from_attribute("DW_AT_type")
        members = [c for c in die.iter_children() if c.tag == "DW_TAG_member"
                   and c.attributes.get("DW_AT_name") and c.attributes["DW_AT_name"].value == field.encode()]
        require(len(members) == 1, "missing/ambiguous private member")
        member = members[0]
        location = member.attributes["DW_AT_data_member_location"].value
        require(type(location) is int, "non-constant private member offset")
        offset += location
        die = member.get_DIE_from_attribute("DW_AT_type")
    return offset, type_bytes(die)


def audit(data, variant, *, reference=False):
    elf = ELFFile(io.BytesIO(data))
    require(elf.elfclass == 32 and elf.little_endian and elf["e_machine"] == "EM_ARM"
            and elf["e_type"] == "ET_EXEC", "not ARM ELF32 executable")
    symbols = elf.get_section_by_name(".symtab")
    require(symbols is not None, "symbols required")
    def symbol(name, size):
        matches = symbols.get_symbol_by_name(name)
        require(matches is not None and len(matches) == 1 and matches[0]["st_size"] == size, "missing/wrong symbol: " + name)
        return matches[0]["st_value"] & ~1
    identities = [s for s in elf.iter_sections() if s.name == ".cortexos.identity"]
    require(len(identities) == 1, "missing/duplicate identity")
    identity = identities[0]
    require(identity["sh_size"] == 32 and identity["sh_type"] == "SHT_PROGBITS"
            and identity["sh_addralign"] == 4 and identity["sh_addr"] % 4 == 0
            and identity["sh_flags"] in (2, 0x200002), "malformed identity section")
    raw_identity = bytes_at(elf, identity["sh_addr"], 32)
    require(struct.unpack("<8I", raw_identity) == (0x43584944, 1, 32, 1, 14 if reference else 10, variant, 7, 0), "not the selected role14 identity" if reference else "not the selected role10 identity")
    word_count = 37 if reference else 45
    at = symbol("APP_ISOLATION_SPEC", word_count * 4)
    result = descriptor(list(struct.unpack("<" + str(word_count) + "I", bytes_at(elf, at, word_count * 4))), variant, reference=reference)
    sites = {}
    for name, size, code in (("read", 4, b"\x00\x68\x70\x47"), ("write", 4, b"\x01\x60\x70\x47"),
                             ("execute", 2, b"\x00\x47")):
        address = symbol("app_isolation_" + name, size)
        require(bytes_at(elf, address, size, execute=True) == code, "unexpected access instruction")
        sites[name] = address
    if reference:
        for name, size, code in (("usage",4,b"\x02\xde\xfe\xe7"), ("stack",8,b"\x85\x46\x01\xdf\x03\xde\xfe\xe7")):
            address = symbol('app_isolation_' + name, size)
            require(bytes_at(elf,address,size,execute=True) == code, 'unexpected diagnostic stimulus')
            sites[name] = address
    if reference and variant >= 65:
        address=symbol('app_isolation_kernel_fault',4)
        require(bytes_at(elf,address,4,execute=True)==b'\x04\xde\xfe\xe7','unexpected trusted UDF')
        sites['kernel_fault']=address
        boundary=symbol('APP_BOUNDARY_STATE',32)
        entry=symbols.get_symbol_by_name('__wrap___cortexos_validate_bootstrap')
        require(entry is not None and len(entry)==1 and entry[0]['st_size']>0,'missing bootstrap wrapper')
        state=symbols.get_symbol_by_name('APP_BOUNDARY_STATE')[0]
        section=elf.get_section(state['st_shndx'])
        require(state['st_info']['type']=='STT_OBJECT' and section['sh_flags'] & 7 == 3 and
                0x20000000 <= boundary <= 0x20010000-32,'boundary state outside kernel RAM')
        result['boundary_state']={'address':boundary,'bytes':32,'symbol':'APP_BOUNDARY_STATE'}
    failed = symbols.get_symbol_by_name("app_isolation_failed")
    require(failed is not None and len(failed) == 1, "missing failure site")
    require(bytes_at(elf, failed[0]["st_value"] & ~1, 2, execute=True) == b"\x01\xde", "failure site is not UDF")
    if result['fault_case'] in ('stale-addresses','uart-disabled'):
        result['fault_pc'] = sites['usage']
    elif result["fault_pc"] is None and result['fault_case'] not in ('guard-stack','table-held','logger-held'):
        result["fault_pc"] = sites["write" if result["fault_case"] == "peer-write" else "read"]
    selected_types = TYPES[:4] if reference else TYPES
    types = {name: [] for name, _, _ in selected_types}
    for unit in elf.get_dwarf_info().iter_CUs():
        for die in unit.iter_DIEs():
            if die.tag != "DW_TAG_structure_type":
                continue
            name = die.attributes.get("DW_AT_name")
            if name is not None and name.value.decode() in types and "DW_AT_byte_size" in die.attributes:
                types[name.value.decode()].append(die)
    for row, (name, fields, _) in zip(result["rows"], selected_types):
        layouts = {(d.attributes["DW_AT_byte_size"].value, *typed_field(d, fields)) for d in types[name]}
        require(layouts == {(row[5], row[6] - row[4], row[7])}, "descriptor differs from actual DWARF private type: " + name)
    import context_save_gate
    result.update(save_gate=context_save_gate.audit(data,fault_entry='__cortexos_memory_fault'))
    result.update(descriptor_address=at, access_sites=sites, hardware_access=False,
                  isolation_verified=False, stable_halt_verified=False, complete_goal=False)
    return result
