#!/usr/bin/env python3
"""Static TCB, Flash/RAM, unsafe, and feature-coupling profiler for CortexOS."""

from __future__ import annotations

import argparse
import json
import re
from pathlib import Path
from typing import Any

FLASH_START, FLASH_END = 0x0800_0000, 0x0808_0000
RAM_START, RAM_END = 0x2000_0000, 0x2002_0000

BUCKETS = (
    "core-sched",
    "arch-cm-mpu",
    "isolation-svc",
    "services-ipc-wait",
    "services-health-diag",
    "bsp-platform-drv",
    "workers-reference",
    "cnc-legacy-residue",
    "probes-timing-bench",
    "core-std-panic",
    "other",
)

HEADER_RE = re.compile(r"^\s*VMA\s+LMA\s+Size\s+Align\s+Out\s+In\s+Symbol\s*$")
ROW_RE = re.compile(
    r"^\s*([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+([0-9a-fA-F]+)\s+(\d+)(\s+)(.*)$"
)
# Exact LLD indentation after Align: 1 space = Out, 9 spaces = In, 17 spaces = Symbol.

TYPES_SRC = "crates/cortexos-types/src"
ARCH_CRATE = "crates/cortexos-arch-cm"
CORE_SRC = "crates/cortexos-core/src"
ISOLATION_SRC = "crates/cortexos-isolation/src"
SERVICES_SRC = "crates/cortexos-services/src"
TYPES_BUCKETS = {
    "core-sched": {"task_state", "trace"},
    "arch-cm-mpu": {"fault_state", "mpu_region", "msp_state", "startup_config", "task_frame"},
    "isolation-svc": {
        "domain", "fault", "fault_text", "firmware_identity", "policy",
        "service_policy", "syscall_abi", "user_buffer",
    },
    "services-ipc-wait": {"message", "ringbuf_core", "rpc", "rx_spsc", "rx_stream", "uart", "wait"},
    "services-health-diag": {"diagnostics", "health", "stack_sample"},
    "bsp-platform-drv": {"backend"},
}
# LLD may only have a length-prefixed Rust input section, without a child symbol.
TYPES_MODULE = re.compile(r"cortexos_types(?:::|\.\.|\d+)([a-z_]+)")
CORE_MODULE = re.compile(r"cortexos_core(?:::|\.\.|\d+)(?:task(?:::|\.\.|\d+))?([a-z_]+)")


# Includes nested protection::{health,channels,uarts} and raw LLD input sections.
SERVICE_MODULE = re.compile(
    r"cortexos_services(?:::|\.\.|\d+)(?:protection(?:::|\.\.|\d+))?([a-z_]+)"
)


def service_bucket(module: str) -> str:
    if module in {"health", "health_runtime", "monitor"}:
        return "services-health-diag"
    return "services-ipc-wait"


def core_bucket(module: str) -> str:
    return {"image": "isolation-svc", "ipc": "services-ipc-wait"}.get(module, "core-sched")


def types_bucket(module: str) -> str:
    return next((b for b, modules in TYPES_BUCKETS.items() if module in modules), "other")


def classify_symbol(symbol: str, in_desc: str = "", out_sec: str = "") -> str:
    text = f"{symbol} {in_desc}".strip()
    low = text.lower()
    if out_sec == ".vector_table":
        return "arch-cm-mpu"
    if out_sec == ".cortexos.identity":
        return "isolation-svc"
    if match := SERVICE_MODULE.search(text):
        return service_bucket(match[1])
    if "cortexos_isolation" in text:
        return "isolation-svc"
    if match := CORE_MODULE.search(text):
        return core_bucket(match[1])
    if "cortexos_arch_cm" in text:
        return "arch-cm-mpu"
    if match := TYPES_MODULE.search(text):
        return types_bucket(match[1])
    if any(
        k in text
        for k in (
            "CortexOS::cnc_",
            "CortexOS..cnc_",
            "CNC_RX_RING",
            "CNC_TX_RING",
            "sender_worker",
            "protected_app",
            "protected_boot",
            "USART1",
        )
    ):
        return "cnc-legacy-residue"
    if any(
        k in text
        for k in (
            "CortexOS::arch::",
            "CortexOS..arch..",
            "libcortexos_asm.a",
            "cortex_m::",
            "cortex_m..",
            "cortex_m_rt",
            "cortexos_msp",
            "PendSV",
            "SVCall",
            "HardFault",
            "MemManage",
            "MemoryManagement",
            "BusFault",
            "UsageFault",
            "DefaultHandler",
            "Reset",
        )
    ):
        return "arch-cm-mpu"
    if any(
        k in text
        for k in (
            "CortexOS::task::domain",
            "CortexOS..task..domain",
            "CortexOS::task::image",
            "CortexOS..task..image",
            "CortexOS::task::protection::SERVICES",
            "CortexOS::task::protection::COPIES",
            "CortexOS::task::protection::",
            "CortexOS..task..protection..",
            "CortexOS::task::syscall_abi",
            "CortexOS..task..syscall_abi",
            "CortexOS::task::user_buffer",
            "CortexOS..task..user_buffer",
            "CortexOS::task::service_policy",
            "CortexOS..task..service_policy",
            "CortexOS::task::fault",
            "CortexOS..task..fault",
            "CortexOS::firmware_identity",
            "CortexOS::layout_audit",
            "__cortexos_syscall",
            "__cortexos_memory_fault",
        )
    ):
        # Refine sub-modules nested under task::protection
        if any(
            sub in text
            for sub in (
                "protection::channels",
                "protection..channels",
                "protection::uarts",
                "protection..uarts",
                "protection::COPIES",
                "protection..COPIES",
                "protection::WAITS",
                "protection..WAITS",
            )
        ):
            return "services-ipc-wait"
        if any(sub in text for sub in ("protection::health", "protection..health")):
            return "services-health-diag"
        return "isolation-svc"
    if any(
        k in text
        for k in (
            "CortexOS::task::wait",
            "CortexOS..task..wait",
            "CortexOS::task::message",
            "CortexOS..task..message",
            "CortexOS::task::channel",
            "CortexOS..task..channel",
            "CortexOS::task::rpc",
            "CortexOS..task..rpc",
            "CortexOS::task::uart",
            "CortexOS..task..uart",
            "CortexOS::ipc::",
            "CortexOS..ipc..",
            "CortexOS::log::",
            "CortexOS..log..",
        )
    ):
        return "services-ipc-wait"
    if any(
        k in text
        for k in (
            "CortexOS::task::health",
            "CortexOS..task..health",
            "CortexOS::task::stack_sample",
            "CortexOS..task..stack_sample",
            "CortexOS::task::diagnostics",
            "CortexOS..task..diagnostics",
            "CortexOS::monitor::",
            "CortexOS..monitor..",
        )
    ):
        return "services-health-diag"
    if any(
        k in text
        for k in (
            "CortexOS::task::scheduler",
            "CortexOS..task..scheduler",
            "CortexOS::task::tcb",
            "CortexOS..task..tcb",
            "CortexOS::task::context",
            "CortexOS..task..context",
            "CortexOS::task::critical",
            "CortexOS..task..critical",
            "CortexOS::timer::",
            "CortexOS..timer..",
            "CortexOS::sync::",
            "CortexOS..sync..",
            "CortexOS::kernel::",
            "CortexOS..kernel..",
            "CortexOS::mem::",
            "CortexOS..mem..",
        )
    ):
        return "core-sched"
    if any(
        k in text
        for k in (
            "CortexOS::bsp::",
            "CortexOS..bsp..",
            "CortexOS::platform::",
            "CortexOS..platform..",
            "CortexOS::device::",
            "CortexOS..device..",
            "CortexOS::driver::",
            "CortexOS..driver..",
            "stm32f4xx_hal",
            "stm32f4",
            "USART2",
            "TIM2",
            "TIM3",
            "EXTI0",
            "SysTick",
        )
    ):
        return "bsp-platform-drv"
    if any(
        k in text
        for k in (
            "CortexOS::reference_",
            "CortexOS..reference_",
            "CortexOS::protected_startup",
            "CortexOS..protected_startup",
            "CortexOS::command_worker",
            "CortexOS..command_worker",
            "CortexOS::command_output",
            "CortexOS..command_output",
            "CortexOS::rx_worker",
            "CortexOS..rx_worker",
            "CortexOS::tx_worker",
            "CortexOS..tx_worker",
            "CortexOS::health_worker",
            "CortexOS..health_worker",
            "CortexOS::output",
            "CortexOS..output",
            "CortexOS::app_protocol",
            "CortexOS..app_protocol",
            "CortexOS::app_state",
            "CortexOS..app_state",
            "CortexOS::rx_stats",
            "CortexOS..rx_stats",
            "CortexOS::main",
            "CortexOS..main",
        )
    ):
        return "workers-reference"
    if any(
        k in text
        for k in (
            "core::",
            "core..",
            "compiler_builtins",
            "panic_halt",
            "fugit::",
            "__aeabi_",
            "memcpy",
            "memset",
            "memcmp",
            "memmove",
            ".Lanon.",
            ".rodata.str",
            ".rodata.cst",
        )
    ):
        return "core-std-panic"
    if "stack" in low and "cortexos" in low:
        return "workers-reference"
    return "other"


def parse_lld_map(map_path: Path) -> dict[str, Any]:
    lines = map_path.read_text(encoding="utf-8").splitlines()
    if not lines or not HEADER_RE.match(lines[0]):
        raise ValueError(f"Unrecognized LLD map header in {map_path}")

    sections: list[dict[str, Any]] = []
    cur_sec: dict[str, Any] | None = None
    cur_input: dict[str, Any] | None = None

    for idx, line in enumerate(lines[1:], start=2):
        if not line.strip():
            continue
        m = ROW_RE.match(line)
        if not m:
            raise ValueError(f"Malformed map row at {map_path}:{idx}: {line!r}")
        vma = int(m.group(1), 16)
        lma = int(m.group(2), 16)
        size = int(m.group(3), 16)
        spaces = len(m.group(5))
        rest = m.group(6).strip()

        if spaces == 1:
            # Output section or top-level linker script expression
            cur_input = None
            if rest.startswith(".") and not rest.startswith(". ="):
                cur_sec = {
                    "name": rest,
                    "vma": vma,
                    "lma": lma,
                    "size": size,
                    "inputs": [],
                }
                sections.append(cur_sec)
            else:
                cur_sec = None
        elif spaces <= 10:
            # Input section row (8 extra spaces -> 9 total)
            if cur_sec is None:
                continue
            if size == 0:
                cur_input = None
                continue
            cur_input = {
                "vma": vma,
                "lma": lma,
                "size": size,
                "in_desc": rest,
                "symbol": None,
            }
            cur_sec["inputs"].append(cur_input)
        else:
            # Child symbol row (16 extra spaces -> 17 total); never double-count size
            if cur_input is not None and rest not in ("$t", "$d", "$a"):
                if cur_input["symbol"] is None or cur_input["symbol"].startswith(".L"):
                    cur_input["symbol"] = rest

    flash_buckets = {b: 0 for b in BUCKETS}
    ram_buckets = {b: 0 for b in BUCKETS}
    section_summary: list[dict[str, Any]] = []
    flash_items: list[dict[str, Any]] = []
    ram_items: list[dict[str, Any]] = []
    total_flash = 0
    total_ram_sections = 0
    ram_vma_min: int | None = None
    ram_vma_max = 0

    for sec in sections:
        size = sec["size"]
        if size == 0:
            continue
        in_flash = FLASH_START <= sec["lma"] < FLASH_END
        in_ram = RAM_START <= sec["vma"] < RAM_END
        if not in_flash and not in_ram:
            continue

        attributed = sum(inp["size"] for inp in sec["inputs"])
        if attributed > size:
            raise ValueError(
                f"Section {sec['name']} attributed {attributed} B > declared {size} B"
            )
        padding = size - attributed
        if in_flash:
            total_flash += size
            flash_buckets["other"] += padding
        if in_ram:
            total_ram_sections += size
            ram_buckets["other"] += padding
            ram_vma_min = sec["vma"] if ram_vma_min is None else min(ram_vma_min, sec["vma"])
            ram_vma_max = max(ram_vma_max, sec["vma"] + size)

        section_summary.append(
            {
                "name": sec["name"],
                "vma": f"0x{sec['vma']:08x}",
                "lma": f"0x{sec['lma']:08x}",
                "size": size,
                "attributed": attributed,
                "padding": padding,
                "in_flash": in_flash,
                "in_ram": in_ram,
            }
        )

        for inp in sec["inputs"]:
            sym = inp["symbol"] or inp["in_desc"]
            bucket = classify_symbol(sym, inp["in_desc"], sec["name"])
            if in_flash:
                flash_buckets[bucket] += inp["size"]
                flash_items.append(
                    {"section": sec["name"], "bucket": bucket, "size": inp["size"], "symbol": sym}
                )
            if in_ram:
                ram_buckets[bucket] += inp["size"]
                ram_items.append(
                    {"section": sec["name"], "bucket": bucket, "size": inp["size"], "symbol": sym}
                )

    if sum(flash_buckets.values()) != total_flash:
        raise RuntimeError("Flash bucket sum mismatch")
    if sum(ram_buckets.values()) != total_ram_sections:
        raise RuntimeError("RAM bucket sum mismatch")

    ram_span = (ram_vma_max - ram_vma_min) if ram_vma_min is not None else 0
    return {
        "map_path": str(map_path),
        "totals": {
            "flash_bytes": total_flash,
            "ram_section_bytes": total_ram_sections,
            "ram_inter_section_padding_bytes": ram_span - total_ram_sections,
            "kernel_static_ram_span_bytes": ram_span,
        },
        "sections": section_summary,
        "flash_by_bucket": flash_buckets,
        "ram_by_bucket": ram_buckets,
        "top_flash": sorted(flash_items, key=lambda x: -x["size"])[:20],
        "top_ram": sorted(ram_items, key=lambda x: -x["size"])[:20],
    }


def classify_src_file(rel_posix: str) -> str:
    if rel_posix.startswith(ISOLATION_SRC + "/"):
        return "isolation-svc"
    if rel_posix.startswith(SERVICES_SRC + "/"):
        return service_bucket(Path(rel_posix).stem)
    if rel_posix.startswith(CORE_SRC + "/"):
        module = rel_posix.removeprefix(CORE_SRC + "/").removeprefix("task/").split("/")[0]
        return core_bucket(Path(module).stem)
    if rel_posix.startswith(TYPES_SRC + "/"):
        return types_bucket(Path(rel_posix).stem)
    if any(
        k in rel_posix
        for k in (
            "timing",
            "probe",
            "queue_cost",
            "rx_latency",
            "svc_stage",
            "src/bench.rs",
            "src/protected_bench.rs",
            "src/bsp/f411_lse",
        )
    ):
        return "probes-timing-bench"
    if rel_posix.startswith(("src/arch/", ARCH_CRATE + "/")):
        return "arch-cm-mpu"
    if rel_posix.startswith(("src/bsp/", "src/platform/", "src/device/", "src/driver/")):
        return "bsp-platform-drv"
    if rel_posix.startswith(("src/cnc_", "src/sender_worker", "src/protected_app", "src/protected_boot")):
        return "cnc-legacy-residue"
    if rel_posix.startswith(("src/reference_", "src/protected_startup", "src/command_", "src/rx_", "src/tx_", "src/health_worker", "src/output", "src/app")):
        return "workers-reference"
    if rel_posix in (
        "src/task/domain.rs",
        "src/task/image.rs",
        "src/task/protection.rs",
        "src/task/syscall_abi.rs",
        "src/task/user_buffer.rs",
        "src/task/service_policy.rs",
        "src/task/fault.rs",
        "src/task/fault_text.rs",
        "src/firmware_identity.rs",
    ):
        return "isolation-svc"
    if rel_posix in (
        "src/task/wait.rs",
        "src/task/message.rs",
        "src/task/channel.rs",
        "src/task/rpc.rs",
        "src/task/rpc_runtime.rs",
        "src/task/uart.rs",
        "src/task/uart_runtime.rs",
        "src/log.rs",
    ) or rel_posix.startswith("src/ipc/"):
        return "services-ipc-wait"
    if rel_posix in (
        "src/task/health.rs",
        "src/task/health_runtime.rs",
        "src/task/stack_sample.rs",
        "src/task/diagnostics.rs",
        "src/monitor.rs",
    ):
        return "services-health-diag"
    if rel_posix in (
        "src/task/scheduler.rs",
        "src/task/tcb.rs",
        "src/task/context.rs",
        "src/task/critical.rs",
        "src/task/mod.rs",
        "src/kernel.rs",
    ) or rel_posix.startswith(("src/timer/", "src/sync/", "src/mem/")):
        return "core-sched"
    return "other"


def scan_unsafe(src_dir: Path) -> dict[str, Any]:
    if not src_dir.is_dir():
        raise ValueError(f"Source directory not found: {src_dir}")

    per_bucket: dict[str, dict[str, int]] = {
        b: {"rs_files": 0, "asm_files": 0, "rs_loc": 0, "asm_loc": 0, "forbid_unsafe": 0, "unsafe_total": 0}
        for b in BUCKETS
    }
    file_rows: list[dict[str, Any]] = []

    # Count firmware sources, not host-side build scripts.
    crates = src_dir.parent / "crates"
    roots = (src_dir, *crates.glob("*/src"), *crates.glob("*/asm"))
    for path in sorted(p for root in roots for p in root.rglob("*")):
        if not path.is_file() or "target" in path.parts:
            continue
        if path.suffix not in (".rs", ".S"):
            continue
        rel = path.relative_to(src_dir.parent).as_posix()
        bucket = classify_src_file(rel)
        text = path.read_text(encoding="utf-8")
        loc = len(text.splitlines())
        if path.suffix == ".S":
            per_bucket[bucket]["asm_files"] += 1
            per_bucket[bucket]["asm_loc"] += loc
            continue
        forbid = "#![forbid(unsafe_code)]" in text
        u_block = len(re.findall(r"\bunsafe\s*\{", text))
        u_fn = len(re.findall(r"\bunsafe\s+(?:extern\s+\"[^\"]+\"\s+)?fn\b", text))
        u_impl = len(re.findall(r"\bunsafe\s+impl\b", text))
        u_attr = len(re.findall(r"#\[unsafe\(", text))
        u_total = u_block + u_fn + u_impl + u_attr
        b = per_bucket[bucket]
        b["rs_files"] += 1
        b["rs_loc"] += loc
        b["forbid_unsafe"] += int(forbid)
        b["unsafe_total"] += u_total
        if u_total > 0:
            file_rows.append(
                {
                    "file": rel,
                    "bucket": bucket,
                    "loc": loc,
                    "unsafe_total": u_total,
                    "unsafe_block": u_block,
                    "unsafe_fn": u_fn,
                    "unsafe_impl": u_impl,
                    "unsafe_attr": u_attr,
                }
            )

    file_rows.sort(key=lambda r: (-r["unsafe_total"], r["file"]))
    return {
        "by_bucket": per_bucket,
        "totals": {
            "rs_files": sum(v["rs_files"] for v in per_bucket.values()),
            "asm_files": sum(v["asm_files"] for v in per_bucket.values()),
            "rs_loc": sum(v["rs_loc"] for v in per_bucket.values()),
            "asm_loc": sum(v["asm_loc"] for v in per_bucket.values()),
            "forbid_unsafe_files": sum(v["forbid_unsafe"] for v in per_bucket.values()),
            "unsafe_constructs": sum(v["unsafe_total"] for v in per_bucket.values()),
        },
        "top_unsafe_files": file_rows[:15],
    }


def scan_feature_coupling(cargo_toml: Path, main_rs: Path) -> dict[str, Any]:
    if not cargo_toml.is_file() or not main_rs.is_file():
        raise ValueError(f"Missing Cargo.toml or main.rs: {cargo_toml}, {main_rs}")
    ct = cargo_toml.read_text(encoding="utf-8")
    in_features = False
    features: dict[str, list[str]] = {}
    cur_key: str | None = None
    buf = ""
    for raw in ct.splitlines():
        line = raw.strip()
        if line.startswith("["):
            if cur_key is not None:
                features[cur_key] = re.findall(r'"([^"]+)"', buf)
                cur_key, buf = None, ""
            in_features = line == "[features]"
            continue
        if not in_features or not line or line.startswith("#"):
            continue
        if cur_key is None:
            m = re.match(r'^([A-Za-z0-9_-]+)\s*=\s*(.*)$', line)
            if not m:
                continue
            cur_key, buf = m.group(1), m.group(2)
        else:
            buf += " " + line
        if buf.count("[") == buf.count("]"):
            features[cur_key] = re.findall(r'"([^"]+)"', buf)
            cur_key, buf = None, ""

    main_lines = main_rs.read_text(encoding="utf-8").splitlines()
    gated_mods: list[dict[str, Any]] = []
    pending_cfgs: list[str] = []
    for line in main_lines:
        s = line.strip()
        if s.startswith("#[cfg("):
            pending_cfgs.append(s)
        elif re.match(r"^(?:pub\s+)?mod\s+([A-Za-z0-9_]+)\s*;", s):
            mod_name = re.match(r"^(?:pub\s+)?mod\s+([A-Za-z0-9_]+)\s*;", s).group(1)
            gated_mods.append({"module": mod_name, "cfgs": list(pending_cfgs)})
            pending_cfgs.clear()
        elif not s.startswith("#[") and s:
            pending_cfgs.clear()

    return {
        "feature_count": len(features),
        "features": features,
        "main_mod_count": len(gated_mods),
        "cfg_gated_mod_count": sum(1 for m in gated_mods if m["cfgs"]),
        "main_modules": gated_mods,
    }


def render_markdown(report: dict[str, Any]) -> str:
    m = report["map"]
    u = report["unsafe"]
    f = report["coupling"]
    t_flash = m["totals"]["flash_bytes"]
    t_ram = m["totals"]["ram_section_bytes"]

    lines = [
        "# CortexOS v1.0 静态 TCB、内存与耦合画像（Step 1.1）",
        "",
        f"- **Map 来源**：`{m['map_path']}`",
        f"- **Flash 总量**：`{t_flash:,} B`（含 `.data` LMA）",
        f"- **内核静态 RAM**：节合计 `{t_ram:,} B`，节间对齐填充 `{m['totals']['ram_inter_section_padding_bytes']} B`，跨度 `{m['totals']['kernel_static_ram_span_bytes']:,} B`",
        f"- **源码安全面**：Rust `{u['totals']['rs_files']}` 文件 / `{u['totals']['rs_loc']:,}` LOC（`#![forbid(unsafe_code)]`：`{u['totals']['forbid_unsafe_files']}` 文件），ASM `{u['totals']['asm_files']}` 文件 / `{u['totals']['asm_loc']}` LOC，`unsafe` 构造 `{u['totals']['unsafe_constructs']}` 处",
        f"- **Feature 耦合**：`Cargo.toml` 共 `{f['feature_count']}` 个 feature；`src/main.rs` 顶层模块 `{f['main_mod_count']}` 个（其中 `#[cfg]` 门控 `{f['cfg_gated_mod_count']}` 个）",
        "",
        "## 1. 按架构分层拆解（Flash / 静态 RAM / unsafe）",
        "",
        "| 分层 | Flash (B) | Flash 占比 | RAM (B) | RAM 占比 | Rust LOC | ASM LOC | `unsafe` 处 |",
        "|---|---:|---:|---:|---:|---:|---:|---:|",
    ]
    for b in BUCKETS:
        fb = m["flash_by_bucket"][b]
        rb = m["ram_by_bucket"][b]
        ub = u["by_bucket"][b]
        fp = (fb * 100.0 / t_flash) if t_flash else 0.0
        rp = (rb * 100.0 / t_ram) if t_ram else 0.0
        lines.append(
            f"| `{b}` | {fb:,} | {fp:.1f}% | {rb:,} | {rp:.1f}% | {ub['rs_loc']:,} | {ub['asm_loc']} | {ub['unsafe_total']} |"
        )

    lines += ["", "## 2. Top 15 RAM 占用符号", "", "| 大小 (B) | 节 | 分层 | 符号 |", "|---:|---|---|---|"]
    for item in m["top_ram"][:15]:
        lines.append(f"| {item['size']:,} | `{item['section']}` | `{item['bucket']}` | `{item['symbol']}` |")

    lines += ["", "## 3. Top 15 Flash 占用符号", "", "| 大小 (B) | 节 | 分层 | 符号 |", "|---:|---|---|---|"]
    for item in m["top_flash"][:15]:
        lines.append(f"| {item['size']:,} | `{item['section']}` | `{item['bucket']}` | `{item['symbol']}` |")

    lines += ["", "## 4. Top 15 `unsafe` 热点文件", "", "| `unsafe` 总计 | `block` / `fn` / `impl` / `attr` | 分层 | 文件 |", "|---:|---|---|---|"]
    for row in u["top_unsafe_files"]:
        detail = f"{row['unsafe_block']} / {row['unsafe_fn']} / {row['unsafe_impl']} / {row['unsafe_attr']}"
        lines.append(f"| {row['unsafe_total']} | {detail} | `{row['bucket']}` | `{row['file']}` |")

    return "\n".join(lines) + "\n"


def main() -> int:
    ap = argparse.ArgumentParser(description="Analyze CortexOS static TCB, memory, unsafe, and feature coupling.")
    ap.add_argument("--map", required=True, type=Path, help="Path to LLD CortexOS.map")
    ap.add_argument("--src-dir", default=Path("src"), type=Path)
    ap.add_argument("--cargo-toml", default=Path("Cargo.toml"), type=Path)
    ap.add_argument("--out-json", type=Path)
    ap.add_argument("--out-md", type=Path)
    args = ap.parse_args()

    report = {
        "map": parse_lld_map(args.map),
        "unsafe": scan_unsafe(args.src_dir),
        "coupling": scan_feature_coupling(args.cargo_toml, args.src_dir / "main.rs"),
    }
    md = render_markdown(report)
    if args.out_json:
        args.out_json.parent.mkdir(parents=True, exist_ok=True)
        args.out_json.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    if args.out_md:
        args.out_md.parent.mkdir(parents=True, exist_ok=True)
        args.out_md.write_text(md, encoding="utf-8")
    print(md)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
