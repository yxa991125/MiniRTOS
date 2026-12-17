"""Check one privileged PMSAv7 boot capture against an independent board layout."""
import argparse
from dataclasses import dataclass
from pathlib import Path
import re


HEX = r'(0x[0-9a-fA-F]{1,8})'
ROW = re.compile(
    rf'mpu_audit: pid=(\d+) arena={HEX}:{HEX} guard={HEX}:{HEX} '
    rf'ctrl={HEX} rnr=(\d+) rbar={HEX} rasr={HEX}'
)
FLASH = {'f411': 512 * 1024, 'f303': 256 * 1024}
F411 = ((0x20018000, 8192), (0x2001C000, 4096), (0x2001D000, 4096),
        (0x2001A000, 8192), (0x20010000, 4096))


@dataclass(frozen=True)
class Region:
    number: int
    base: int
    size: int
    srd: int
    ap: int
    xn: bool

    @property
    def rights(self):
        # PMSAv7 AP=100 is reserved; execute also requires data read access.
        rw = ('--', '--', 'r-', 'rw', None, '--', 'r-', 'r-')[self.ap]
        return rw + ('x' if not self.xn and rw[0] == 'r' else '-')

    def spans(self):
        step = self.size // 8 if self.size >= 256 else self.size
        for i, start in enumerate(range(self.base, self.base + self.size, step)):
            if not self.srd & (1 << i):
                yield start, start + step


def decode(number, rbar, rasr):
    if not rasr & 1:
        return None
    base = rbar & ~0x1f  # VALID and REGION are not address bits.
    size = 1 << (((rasr >> 1) & 31) + 1)
    srd = (rasr >> 8) & 255
    ap = (rasr >> 24) & 7
    if size < 32 or base % size or (size < 256 and srd) or ap == 4:
        raise ValueError(f'rnr={number}: invalid base, size, SRD or AP')
    return Region(number, base, size, srd, ap, bool(rasr & (1 << 28)))


def effective(regions):
    """Return merged unprivileged intervals, including overriding NoAccess spans."""
    spans = [(lo, hi, r) for r in regions for lo, hi in r.spans()]
    edges = sorted({x for lo, hi, _ in spans for x in (lo, hi)})
    result = []
    for lo, hi in zip(edges, edges[1:]):
        matches = [r for start, end, r in spans if start <= lo < end]
        if not matches:
            continue
        rights = max(matches, key=lambda r: r.number).rights
        if result and result[-1][1:] == (lo, rights):
            lo = result.pop()[0]
        result.append((lo, hi, rights))
    return result


def audit(text, board, tasks):
    if board not in FLASH or tasks not in (4, 5):
        raise ValueError('expected f411 or f303 and 4 or 5 tasks')
    layout = F411[:tasks] if board == 'f411' else [
        (0x2000A000 - (tasks - i) * 4096, 4096) for i in range(tasks)
    ]
    rows = {}
    for line_no, line in enumerate(text.splitlines(), 1):
        if 'mpu_audit:' not in line:
            continue
        match = ROW.fullmatch(line[line.index('mpu_audit:'):].rstrip())
        if not match:
            raise ValueError(f'line {line_no}: malformed MPU record')
        pid, base, size, guard, length, ctrl, n, rbar, rasr = (
            int(v, 0) for v in match.groups()
        )
        if not 1 <= pid <= tasks or n >= 8 or (pid, n) in rows:
            raise ValueError(f'line {line_no}: unexpected or duplicate pid={pid} rnr={n}')
        if ctrl != 0x5:
            raise ValueError(f'pid={pid} CTRL={ctrl:#x}: require ENABLE | PRIVDEFENA only')
        if (base, size) != layout[pid - 1] or (guard, length) != (base + size // 2, 32):
            raise ValueError(f'pid={pid}: unexpected arena or guard declaration')
        rows[pid, n] = decode(n, rbar, rasr)

    maps = {}
    arenas = []
    for pid, (base, size) in enumerate(layout, 1):
        guard = base + size // 2
        for n in range(8):
            if (pid, n) not in rows:
                raise ValueError(f'pid={pid}: missing rnr={n}')
        regions = [rows[pid, n] for n in range(8) if rows[pid, n] is not None]
        if [r.number for r in regions] != [0, 1, 2]:
            raise ValueError(f'pid={pid}: only regions 0, 1, 2 must be enabled')
        arena = regions[1]
        if any(lo < arena.base + arena.size and arena.base < hi for lo, hi in arenas):
            raise ValueError(f'pid={pid}: overlapping arenas')
        arenas.append((arena.base, arena.base + arena.size))
        expected = [(0x08000000, FLASH[board], 6, False),
                    (base, size, 3, True), (guard, 32, 0, True)]
        for region, spec in zip(regions, expected):
            if (region.base, region.size, region.ap, region.xn) != spec:
                raise ValueError(f'pid={pid}: unexpected {region}, expected {spec}')
        maps[pid] = effective(regions)
        if maps[pid] != [
            (0x08000000, 0x08000000 + FLASH[board], 'r-x'),
            (base, guard, 'rw-'), (guard, guard + 32, '---'),
            (guard + 32, base + size, 'rw-'),
        ]:
            raise ValueError(f'pid={pid}: effective permissions differ: {maps[pid]}')
    return maps


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('capture', type=Path)
    parser.add_argument('--board', choices=FLASH, required=True)
    parser.add_argument('--tasks', type=int, choices=(4, 5), required=True)
    args = parser.parse_args()
    try:
        maps = audit(args.capture.read_text(encoding='utf-8-sig'), args.board, args.tasks)
    except (OSError, ValueError) as exc:
        parser.exit(1, f'MPU FAIL: {exc}\n')
    for pid, spans in maps.items():
        print(f'pid={pid}', *(f'{lo:#010x}..{hi:#010x} {rights}' for lo, hi, rights in spans))
    print(f'MPU OK {args.board} tasks={args.tasks}')


if __name__ == '__main__':
    main()
