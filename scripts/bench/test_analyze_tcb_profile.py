#!/usr/bin/env python3
"""Unit tests for scripts/bench/analyze_tcb_profile.py."""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

from analyze_tcb_profile import (
    classify_src_file,
    classify_symbol,
    parse_lld_map,
    scan_feature_coupling,
    scan_unsafe,
)

SAMPLE_MAP = """     VMA      LMA     Size Align Out     In      Symbol
 8000000  8000000      10     4 .vector_table
 8000000  8000000      10     4         app.o:(.vector_table.reset)
 8000000  8000000      10     1                 __RESET_VECTOR
 8000010  8000010      30     4 .text
 8000010  8000010      14     2         app.o:(.text.sched)
 8000010  8000010       0     1                 $t
 8000011  8000011      14     1                 CortexOS::task::scheduler::tick::h1
 8000028  8000028      18     4         app.o:(.text.mpu)
 8000028  8000028      18     1                 CortexOS::arch::cortex_m::mpu::apply::h2
20000000  8000040      20     4 .data
20000000  8000040      20     4         app.o:(.data.channels)
20000000  8000040      20     1                 CortexOS::task::protection::channels::STATE::h3
20000024 20000024      40     4 .bss
20000024 20000024      40     4         app.o:(.bss.cnc)
20000024 20000024      40     1                 CortexOS::bsp::f411_nucleo::uart::CNC_RX_RING::h4
       0        0     100     1 .debug_info
       0        0     100     1         app.o:(.debug_info)
"""


class AnalyzeTcbProfileTest(unittest.TestCase):
    def test_map_reconciliation_and_dual_data_accounting(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            mp = Path(td) / "test.map"
            mp.write_text(SAMPLE_MAP, encoding="utf-8")
            res = parse_lld_map(mp)

        # Flash = .vector_table(16) + .text(48, incl 4B padding) + .data(32) = 96
        self.assertEqual(res["totals"]["flash_bytes"], 0x10 + 0x30 + 0x20)
        # RAM sections = .data(32) + .bss(64) = 96; inter-section gap = 4B -> span = 100
        self.assertEqual(res["totals"]["ram_section_bytes"], 0x20 + 0x40)
        self.assertEqual(res["totals"]["ram_inter_section_padding_bytes"], 4)
        self.assertEqual(res["totals"]["kernel_static_ram_span_bytes"], 0x64)
        # Child symbols must NOT double-count against input section sizes
        self.assertEqual(res["flash_by_bucket"]["core-sched"], 0x14)
        self.assertEqual(res["flash_by_bucket"]["arch-cm-mpu"], 0x10 + 0x18)
        self.assertEqual(res["flash_by_bucket"]["services-ipc-wait"], 0x20)
        self.assertEqual(res["flash_by_bucket"]["other"], 4)  # alignment padding in .text
        self.assertEqual(res["ram_by_bucket"]["services-ipc-wait"], 0x20)
        self.assertEqual(res["ram_by_bucket"]["cnc-legacy-residue"], 0x40)

    def test_malformed_map_fails_fast(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            mp = Path(td) / "bad.map"
            mp.write_text("not a map\n", encoding="utf-8")
            with self.assertRaises(ValueError):
                parse_lld_map(mp)

    def test_classification_rules(self) -> None:
        self.assertEqual(classify_symbol("CortexOS::task::protection::COPIES::h1"), "services-ipc-wait")
        self.assertEqual(classify_symbol("CortexOS::task::protection::SERVICES::h1"), "isolation-svc")
        self.assertEqual(classify_symbol("CortexOS::task::protection::health::STATE::h1"), "services-health-diag")
        self.assertEqual(classify_symbol("CortexOS::bsp::f411_nucleo::uart::CNC_TX_RING::h1"), "cnc-legacy-residue")

    def test_types_keep_their_source_and_linker_buckets(self) -> None:
        for module, bucket in (
            ("task_state", "core-sched"),
            ("startup_config", "arch-cm-mpu"),
            ("fault_text", "isolation-svc"),
            ("rx_spsc", "services-ipc-wait"),
            ("diagnostics", "services-health-diag"),
            ("backend", "bsp-platform-drv"),
        ):
            self.assertEqual(classify_src_file(f"crates/cortexos-types/src/{module}.rs"), bucket)
            self.assertEqual(classify_symbol(f"cortexos_types::{module}::item::h1"), bucket)
            self.assertEqual(classify_symbol(f"cortexos_types..{module}..item"), bucket)
        self.assertEqual(classify_symbol("", ".text._ZN14cortexos_types4wait18WaitTable"), "services-ipc-wait")

    def test_arch_sources_and_symbols(self) -> None:
        for source in ("src/critical.rs", "src/mpu.rs", "asm/pendsv.S"):
            self.assertEqual(classify_src_file(f"crates/cortexos-arch-cm/{source}"), "arch-cm-mpu")
        for symbol in ("cortexos_arch_cm::mpu::activate", "cortexos_arch_cm..critical..free",
                       "MemoryManagement", "libcortexos_asm.a(boot.o)"):
            self.assertEqual(classify_symbol(symbol), "arch-cm-mpu")
        self.assertEqual(classify_symbol("", ".text._ZN16cortexos_arch_cm3msp4step"), "arch-cm-mpu")

    def test_core_ownership(self) -> None:
        for module, bucket in (
            ("task/scheduler", "core-sched"), ("task/tcb", "core-sched"),
            ("task/image", "isolation-svc"), ("timer/soft_timer", "core-sched"),
            ("sync/mutex", "core-sched"), ("mem/layout", "core-sched"),
            ("ipc/ringbuf", "services-ipc-wait"),
        ):
            self.assertEqual(classify_src_file(f"crates/cortexos-core/src/{module}.rs"), bucket)
            for separator in ("::", ".."):
                symbol = separator.join(["cortexos_core", *module.split("/"), "item"])
                self.assertEqual(classify_symbol(symbol), bucket)
        self.assertEqual(classify_symbol("", ".data._ZN13cortexos_core4task9scheduler5TASKS"), "core-sched")
        self.assertEqual(classify_symbol("", ".text._ZN13cortexos_core4task5image10initialize"), "isolation-svc")
        self.assertEqual(classify_symbol("", ".text._ZN13cortexos_core3ipc7ringbuf"), "services-ipc-wait")

    def test_isolation_and_services_ownership(self) -> None:
        for crate, module, bucket in (
            ("isolation", "fault", "isolation-svc"), ("isolation", "gate", "isolation-svc"),
            ("services", "log", "services-ipc-wait"), ("services", "channel", "services-ipc-wait"),
            ("services", "rpc_runtime", "services-ipc-wait"), ("services", "uart_runtime", "services-ipc-wait"),
            ("services", "health_runtime", "services-health-diag"), ("services", "monitor", "services-health-diag"),
            ("services", "protection", "services-ipc-wait"),
        ):
            self.assertEqual(classify_src_file(f"crates/cortexos-{crate}/src/{module}.rs"), bucket)
            for sep in ("::", ".."):
                self.assertEqual(classify_symbol(f"cortexos_{crate}{sep}{module}{sep}item"), bucket)
        self.assertEqual(classify_symbol("", ".bss._ZN18cortexos_isolation5fault6RECORD"), "isolation-svc")
        self.assertEqual(classify_symbol("", ".data._ZN17cortexos_services10protection6health4SPEC"), "services-health-diag")
        self.assertEqual(classify_symbol("cortexos_services::protection::channels::rpc::reply"), "services-ipc-wait")

    def test_board_and_application_owners(self) -> None:
        for path, symbol, bucket in [
            ("crates/cortexos-bsp/src/uart.rs", "cortexos_bsp::uart::APP_RX_RING", "bsp-platform-drv"),
            ("apps/app-protected-ref/src/reference_boot.rs", "app_protected_ref::reference_boot::register", "workers-reference"),
            ("apps/app-default/src/app.rs", "app_default::app::register_default_app", "workers-reference"),
            ("apps/app-bench/src/bench.rs", "app_bench::bench::task_a", "probes-timing-bench"),
            ("apps/app-protected-bench/src/protected_bench.rs", "app_protected_bench::protected_bench::register", "probes-timing-bench"),
            ("apps/shared/context.rs", "app_protected_ref::task::context::SysTick", "core-sched"),
        ]:
            self.assertEqual(classify_src_file(path), bucket)
            self.assertEqual(classify_symbol(symbol), bucket)
        self.assertEqual(classify_symbol("UART4"), "bsp-platform-drv")

    def test_unsafe_and_feature_scanners_on_repo(self) -> None:
        repo = Path(__file__).resolve().parents[2]
        u = scan_unsafe(repo)
        sources = [p for p in (repo / "apps").rglob("*.rs") if p.name != "build.rs"]
        sources.extend((repo / "crates/cortexos-bsp/src").rglob("*.rs"))
        types = repo / "crates" / "cortexos-types" / "src"
        self.assertIn("#![forbid(unsafe_code)]", (types / "lib.rs").read_text(encoding="utf-8"))
        sources.extend(types.rglob("*.rs"))
        sources.extend((repo / "crates" / "cortexos-arch-cm" / "src").rglob("*.rs"))
        sources.extend((repo / "crates" / "cortexos-core" / "src").rglob("*.rs"))
        sources.extend((repo / "crates" / "cortexos-isolation" / "src").rglob("*.rs"))
        sources.extend((repo / "crates" / "cortexos-services" / "src").rglob("*.rs"))
        self.assertEqual(u["totals"]["rs_files"], len(sources))
        self.assertEqual(u["totals"]["forbid_unsafe_files"], sum(
            "#![forbid(unsafe_code)]" in path.read_text(encoding="utf-8") for path in sources
        ))
        self.assertEqual(u["totals"]["unsafe_constructs"], 188)
        self.assertEqual(u["totals"]["asm_files"], 4)
        self.assertEqual(u["totals"]["asm_loc"], 237)
        self.assertEqual(u["by_bucket"]["arch-cm-mpu"]["asm_loc"], 237)

        f = scan_feature_coupling(repo / "Cargo.toml")
        self.assertEqual(len(f["features"]), 10)
        self.assertEqual(f["feature_count"], 67)
        self.assertEqual(f["features"]["cortexos-types"]["trace-counters"], [])
        parent = "cortexos-types"
        for crate in ("cortexos-arch-cm", "cortexos-core", "cortexos-isolation", "cortexos-services"):
            self.assertEqual(f["features"][crate]["trace-counters"], [f"{parent}/trace-counters"])
            parent = crate
        self.assertEqual(f["features"]["cortexos-bsp"], {
            "trace-counters": ["cortexos-services/trace-counters"],
            "default": [],
            "f411": ["stm32f4xx-hal/stm32f411"],
            "f407": ["stm32f4xx-hal/stm32f407"],
            "f407-168mhz": ["f407"],
            "f303": ["dep:stm32f3"],
            "bench": ["cortexos-core/bench"],
            "mpu": ["cortexos-services/mpu"],
            "mpu-reference": ["mpu", "cortexos-services/mpu-reference"],
            "mpu-bench": ["mpu-reference", "cortexos-services/mpu-bench"],
            "uart-fixture": ["mpu-reference", "cortexos-services/uart-fixture"],
        })
        for app, mode in [("app-default", None), ("app-bench", "bench"),
                          ("app-protected-ref", "mpu"), ("app-protected-bench", None)]:
            expected = {"default": ["f411"], "f407-168mhz": ["f407", "cortexos-bsp/f407-168mhz"]}
            if app == "app-protected-ref":
                expected["trace-counters"] = ["cortexos-bsp/trace-counters"]
            if app == "app-protected-bench":
                expected["trace-counters"] = ["app-protected-ref/trace-counters"]
            if mode:
                expected[mode] = ["cortexos-bsp/bench" if mode == "bench" else "cortexos-bsp/mpu-reference"]
            boards = ("f411", "f407") if app == "app-bench" else ("f411", "f407", "f303")
            for board in boards:
                deps = [f"cortexos-bsp/{board}"]
                if mode:
                    deps.append(mode)
                if app == "app-protected-bench":
                    deps.append(f"app-protected-ref/{board}")
                expected[board] = deps
            self.assertEqual(f["features"][app], expected)
        self.assertEqual(f["main_mod_count"], 12)
        self.assertEqual(f["cfg_gated_mod_count"], 0)


if __name__ == "__main__":
    unittest.main()
