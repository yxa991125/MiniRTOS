import argparse
import importlib.util
import json
import struct
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

sys.dont_write_bytecode = True
ROOT = Path(__file__).resolve().parents[2]
spec = importlib.util.spec_from_file_location("stack_audit", ROOT / "scripts/lib/stack_audit.py")
stack_audit = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = stack_audit
spec.loader.exec_module(stack_audit)


class StackAuditTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.audit = stack_audit.Audit(cls.image)
        cls.addresses = {name: f.address for f in cls.audit.functions.values() for name in f.names}
        cls.report = cls.audit.run([{"name": name, "address": address} for name, address in cls.addresses.items()])
        cls.roots = {r["name"]: r for r in cls.report["roots"]}
        cls.functions = {f["address"]: f for f in cls.report["functions"]}

    def bound(self, name):
        return self.roots[name]["ordinary_call_chain_upper_bytes"]

    def gaps(self, name):
        return {g["reason"] for g in self.functions[self.addresses[name]]["gaps"]}

    def test_parent_combines_live_caller_and_callee_not_only_largest_frame(self):
        self.assertEqual(self.bound("leaf32"), 32)
        self.assertEqual(self.bound("parent48"), 48)

    def test_tail_after_restore_does_not_double_count_old_frame(self):
        self.assertEqual(self.bound("tail32"), 32)

    def test_readonly_literal_resolves_indirect_call(self):
        self.assertEqual(self.bound("literal40"), 40)

    def test_aliases_do_not_duplicate_stack_or_functions(self):
        self.assertEqual(self.addresses["leaf_alias"], self.addresses["leaf32"])
        self.assertEqual(self.bound("leaf_alias"), 32)

    def test_unknown_call_is_not_zero(self):
        self.assertIsNone(self.bound("unknown_target"))
        self.assertIn("unresolved_call", self.gaps("unknown_target"))

    def prefix(self, name, boundary):
        return self.audit.prefix_report(self.addresses[name], self.audit.symbol_entries[boundary])

    def test_prefix_preserves_known_prelude_cost_and_live_callback_frame(self):
        before = dict(self.audit.functions[self.addresses["prefix56"]].gaps)
        prefix = self.prefix("prefix56", "prefix56_callback")
        self.assertEqual(prefix["prefix_upper_bytes"], 56)
        self.assertEqual(prefix["callback_live_bytes"], 24)
        self.assertEqual(len(prefix["calls"]), 1)
        self.assertEqual(prefix["calls"][0]["target"], self.addresses["leaf32"])
        self.assertIsNone(self.bound("prefix56"))
        self.assertEqual(self.audit.functions[self.addresses["prefix56"]].gaps, before)
        self.assertFalse(prefix["callback_target_resolved"])
        self.assertFalse(prefix["full_entry_verified"])

    def test_prefix_unknown_prelude_is_not_hidden_by_cutting_later_callback(self):
        prefix = self.prefix("prefix_unknown_prelude", "prefix_unknown_callback")
        self.assertIsNone(prefix["prefix_upper_bytes"])
        self.assertEqual(prefix["callback_live_bytes"], 8)
        self.assertEqual(prefix["reachable_gap_sites"], 1)

    def test_prefix_rejects_bad_entry_direct_call_or_it_boundary(self):
        cases = ((self.addresses["prefix56"] + 2, self.audit.symbol_entries["prefix56_callback"]),
                 (self.addresses["prefix56"], self.addresses["prefix56"] + 4),
                 (self.addresses["prefix56"], self.audit.symbol_entries["prefix56_callback"] + 1),
                 (self.addresses["prefix_it"], self.audit.symbol_entries["prefix_it_callback"]))
        for entry, boundary in cases:
            with self.subTest(entry=entry, boundary=boundary), self.assertRaises(ValueError):
                self.audit.prefix_report(entry, boundary)

    def test_prefix_exception_is_reported_and_blocks_candidate(self):
        prefix = self.prefix("prefix_exception", "prefix_exception_callback")
        self.assertEqual(prefix["reachable_exception_sites"], 1)
        result = stack_audit.compose_entry_candidate([prefix], 100, 2016, self.context())
        self.assertIsNone(result["conditional_reserve_bytes"])

    @staticmethod
    def context():
        return stack_audit.parse_context_layout(struct.pack("<8I", 0x43584652, 1, 40, 32, 104, 104, 4, 0))

    def test_context_descriptor_rejects_every_field_drift_and_wrong_length(self):
        words = [0x43584652, 1, 40, 32, 104, 104, 4, 0]
        self.assertEqual(self.context()["extended_software_bytes"], 104)
        for i in range(8):
            changed = list(words)
            changed[i] ^= 1
            with self.subTest(field=i), self.assertRaises(ValueError):
                stack_audit.parse_context_layout(struct.pack("<8I", *changed))
        for data in (None, b"", struct.pack("<8I", *words)[:-1], struct.pack("<8I", *words) + b"\0"):
            with self.subTest(length=None if data is None else len(data)), self.assertRaises(ValueError):
                stack_audit.parse_context_layout(data)

    def test_candidate_adds_live_entry_and_basic_context_once(self):
        prefix = self.prefix("prefix56", "prefix56_callback")
        result = stack_audit.compose_entry_candidate([prefix], 100, 2016, self.context())
        self.assertEqual(result["software_peak_bytes"], 124)
        self.assertEqual(result["conditional_reserve_bytes"], 200)
        self.assertEqual(result["remaining_bytes"], 1816)
        self.assertEqual(result["status"], "within_conditional_envelope")
        for key in ("header_binding_verified", "runtime_peak_verified", "complete_budget_verified"):
            self.assertFalse(result[key])

    def test_candidate_uses_largest_prelude_and_largest_resident_not_symbol_order(self):
        prefix = self.prefix("prefix56", "prefix56_callback")
        other = {**prefix, "prefix_upper_bytes": 300, "callback_live_bytes": 8}
        for prefixes in ([prefix, other], [other, prefix]):
            result = stack_audit.compose_entry_candidate(prefixes, 100, 2016, self.context())
            self.assertEqual(result["conditional_reserve_bytes"], 376)
            result = stack_audit.compose_entry_candidate(prefixes, 400, 2016, self.context())
            self.assertEqual(result["conditional_reserve_bytes"], 500)

    def test_candidate_unknown_worker_prefix_policy_or_empty_set_is_not_finite(self):
        prefix = self.prefix("prefix56", "prefix56_callback")
        for prefixes, worker, permission in (([], 100, 0), ([prefix], None, 0),
                                             ([prefix], 100, 1),
                                             ([{**prefix, "prefix_upper_bytes": None}], 100, 0),
                                             ([{**prefix, "callback_live_bytes": None}], 100, 0)):
            result = stack_audit.compose_entry_candidate(prefixes, worker, 2016, self.context(), permission)
            self.assertEqual(result["status"], "unknown")
            self.assertIsNone(result["remaining_bytes"])

    def test_candidate_over_budget_is_explicit_and_arithmetic_never_wraps(self):
        prefix = self.prefix("prefix56", "prefix56_callback")
        result = stack_audit.compose_entry_candidate([prefix], 2000, 2016, self.context())
        self.assertEqual(result["status"], "exceeds_frozen_stack")
        self.assertEqual(result["remaining_bytes"], -84)
        for worker in (-1, True, stack_audit.U32_MAX):
            with self.subTest(worker=worker), self.assertRaises(ValueError):
                stack_audit.compose_entry_candidate([prefix], worker, 2016, self.context())

    def test_fixture_without_production_metadata_does_not_invent_candidates(self):
        self.assertIsNone(self.report["context_layout"])
        self.assertEqual(self.report["conditional_psp_candidates"], [])
        self.assertEqual(self.report["first_entry_prefixes"], [])
        self.assertEqual(self.report["static_first_entries"], [])

    def test_static_entry_root_counts_resident_caller_and_preserves_unverified_binding(self):
        audit = stack_audit.Audit(self.image)
        audit.functions[self.addresses["parent48"]].names.append("CortexOS::task::image::enter_static")
        report = audit.run([])
        self.assertEqual(len(report["static_first_entries"]), 1)
        entry = report["static_first_entries"][0]
        self.assertEqual(entry["ordinary_call_chain_upper_bytes"], 48)
        self.assertFalse(entry["binding_verified"])
        self.assertFalse(entry["full_entry_verified"])
        self.assertEqual(report["first_entry_prefixes"], [])
        self.assertFalse(report["complete_budget_verified"])

    def test_static_entry_name_does_not_turn_unknown_indirect_call_into_zero(self):
        audit = stack_audit.Audit(self.image)
        audit.functions[self.addresses["unknown_target"]].names.append("CortexOS::task::image::enter_static")
        entry = audit.run([])["static_first_entries"][0]
        self.assertIsNone(entry["ordinary_call_chain_upper_bytes"])
        self.assertTrue(entry["gaps"])
        self.assertFalse(entry["binding_verified"])

    def test_dynamic_stack_is_not_a_small_static_frame(self):
        self.assertIsNone(self.bound("dynamic_stack"))
        self.assertIn("unmodeled_or_invalid_stack_write", self.gaps("dynamic_stack"))

    def test_invalid_stack_at_return_is_rejected(self):
        self.assertIsNone(self.bound("bad_return"))
        self.assertIn("return_with_nonzero_stack", self.gaps("bad_return"))

    def test_growth_cycle_has_no_bound_but_balanced_loop_does(self):
        self.assertIsNone(self.bound("growth_cycle"))
        self.assertEqual(self.bound("balanced_loop"), 0)

    def test_fp_register_widths_are_counted(self):
        self.assertEqual(self.bound("fp80"), 80)

    def test_frame_pointer_restore_retains_actual_local_allocation(self):
        self.assertEqual(self.bound("frame_pointer32"), 32)

    def test_conditional_call_path_is_included(self):
        self.assertEqual(self.bound("conditional48"), 48)

    def test_balanced_it_stack_paths_keep_their_flag_correlation(self):
        self.assertEqual(self.bound("predicated_stack"), 16)

    def test_recursion_does_not_receive_a_finite_bound(self):
        self.assertIsNone(self.bound("recursive_call"))

    def test_svc_is_explicit_not_an_ordinary_hidden_zero_cost_call(self):
        f = self.functions[self.addresses["svc_leaf"]]
        self.assertEqual(f["exceptions"][0]["instruction"], "svc")
        self.assertFalse(self.report["complete_budget_verified"])
        self.assertFalse(self.report["interrupt_nesting_verified"])

    def test_stack_bank_change_requires_separate_architecture_model(self):
        self.assertIsNone(self.bound("stack_bank"))
        self.assertIn("stack_bank_or_control_write", self.gaps("stack_bank"))

    def test_truncated_instruction_never_counts_as_a_leaf(self):
        self.assertIsNone(self.bound("malformed"))
        self.assertIn("instruction_decode_failure", self.gaps("malformed"))

    def test_jump_table_is_explicitly_unresolved(self):
        self.assertIsNone(self.bound("table_branch"))
        self.assertIn("unresolved_jump_table", self.gaps("table_branch"))

    def test_interior_call_target_is_not_assumed_to_be_the_entry(self):
        self.assertIsNone(self.bound("interior_call"))
        self.assertIn("unresolved_entry", self.gaps("interior_call"))

    def test_constant_word_stack_writeback_is_counted(self):
        self.assertEqual(self.bound("writeback_stack"), 4)

    def test_wrong_elf_is_rejected_before_decoding(self):
        with self.assertRaises(Exception):
            stack_audit.Audit(b"not an elf")

    def test_missing_root_is_not_an_empty_graph(self):
        with self.assertRaises(ValueError):
            stack_audit.Audit(self.image).run([{"name": "missing", "address": 0x1234}])

    def test_writable_memory_is_not_a_constant_function_pointer(self):
        self.assertIsNone(self.bound("writable_pointer"))
        self.assertIn("unresolved_call", self.gaps("writable_pointer"))

    def test_unsized_assembly_entry_is_explicitly_missing_not_zero(self):
        report = stack_audit.Audit(self.image).run([{"name": "unsized", "symbol": "unsized_entry"}])
        self.assertEqual(report["roots"][0]["gap"], "missing_sized_function_extent")
        self.assertIsNone(report["roots"][0]["ordinary_call_chain_upper_bytes"])

    def test_dependency_version_drift_is_rejected(self):
        with patch.object(stack_audit.importlib.metadata, "version", return_value="unvalidated"):
            with self.assertRaisesRegex(ValueError, "Unvalidated analysis dependency"):
                stack_audit.Audit(self.image)

    def test_analysis_limit_is_a_gap_not_partial_success(self):
        report = stack_audit.Audit(self.image, max_steps=1).run([{"name": "limited", "symbol": "leaf32"}])
        self.assertIsNone(report["roots"][0]["ordinary_call_chain_upper_bytes"])
        self.assertTrue(any(g["reason"] == "analysis_step_limit" for f in report["functions"] for g in f["gaps"]))

    def test_cli_never_overwrites_existing_evidence(self):
        target = self.output / "do-not-overwrite.json"
        target.write_text("original evidence", encoding="utf-8")
        roots = self.output / "cli-roots.json"
        roots.write_text(json.dumps([{"name": "leaf", "symbol": "leaf32"}]), encoding="utf-8")
        result = subprocess.run([sys.executable, str(ROOT / "scripts/lib/stack_audit.py"),
                                 "--elf", str(self.output / "fixture.elf"), "--roots", str(roots),
                                 "--output", str(target)], capture_output=True, text=True)
        (self.output / "existing-output.stderr.log").write_text(result.stderr, encoding="utf-8")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(target.read_text(encoding="utf-8"), "original evidence")

    def test_wide_immediates_have_the_same_stack_semantics(self):
        self.assertEqual(self.bound("wide_immediate260"), 260)

    def test_concrete_noreturn_contract_keeps_the_callee_stack_cost(self):
        audit = stack_audit.Audit((self.output / "noreturn.elf").read_bytes())
        report = audit.run([{"name": "caller", "symbol": "calls_noreturn"}])
        caller = audit.functions[audit.symbol_entries["calls_noreturn"]]
        callee = audit.functions[audit.symbol_entries["holds_stack_forever"]]
        self.assertIn(callee.address, audit.noreturn)
        self.assertFalse(caller.gaps)
        self.assertGreater(callee.observed_peak, 0)
        self.assertEqual(report["roots"][0]["ordinary_call_chain_upper_bytes"],
                         caller.observed_peak + callee.observed_peak)
        self.assertTrue(any(c["noreturn_contract"] for c in caller.calls.values()))

    def test_stripped_metadata_does_not_guess_noreturn_from_names(self):
        audit = stack_audit.Audit((self.output / "noreturn-stripped.elf").read_bytes())
        report = audit.run([{"name": "caller", "symbol": "calls_noreturn"}])
        self.assertFalse(audit.noreturn)
        self.assertIsNone(report["roots"][0]["ordinary_call_chain_upper_bytes"])

    def test_returning_function_is_not_pruned_as_noreturn(self):
        audit = stack_audit.Audit((self.output / "noreturn.elf").read_bytes())
        self.assertNotIn(audit.symbol_entries["returns_normally"], audit.noreturn)

    def test_noreturn_evidence_always_matches_a_sized_named_entry(self):
        audit = stack_audit.Audit((self.output / "noreturn.elf").read_bytes())
        self.assertTrue(audit.noreturn)
        for address, contract in audit.noreturn.items():
            self.assertIn(contract["linkage_name"], audit.functions[address].names)
            self.assertGreaterEqual(contract["die_offset"], contract["cu_offset"])

    def test_llvm_single_register_save_and_postindexed_restore(self):
        self.assertEqual(self.bound("llvm_single_save40"), 40)
        self.assertEqual(self.bound("negative_postindex4"), 4)
        self.assertIsNone(self.bound("indexed_stack_unknown"))

    def test_unsigned_guarded_byte_table_includes_all_case_costs(self):
        self.assertEqual(self.bound("guarded_tbb40"), 40)
        tables = self.functions[self.addresses["guarded_tbb40"]]["jump_tables"]
        self.assertEqual(len(tables), 1)
        table = tables[0]
        self.assertEqual((table["index_min"], table["index_max"]), (0, 1))
        self.assertEqual(table["base"], table["pc"] + 4)
        self.assertEqual(table["base"] % 4, 2)
        self.assertEqual(len({e["target"] for e in table["entries"]}), 2)
        constraints = self.functions[self.addresses["guarded_tbb40"]]["range_constraints"]
        guard = next(c for c in constraints if not c["taken"])
        self.assertLess(guard["comparison_pc"], guard["branch_pc"])
        self.assertLess(guard["branch_pc"], table["pc"])
        self.assertEqual(tuple(guard["after"]), (0, 1))

    def test_halfword_table_uses_unsigned_halfwords_and_pc_plus_four(self):
        self.assertEqual(self.bound("guarded_tbh40"), 40)
        table = self.functions[self.addresses["guarded_tbh40"]]["jump_tables"][0]
        self.assertEqual(table["element_bytes"], 2)
        self.assertTrue(all(e["offset"] > 255 for e in table["entries"]))
        for entry in table["entries"]:
            self.assertEqual(entry["target"], table["base"] + entry["offset"] * 2)

    def test_unsigned_taken_branch_also_refines_index(self):
        self.assertEqual(self.bound("taken_guard40"), 40)

    def test_index_join_takes_hull_instead_of_one_predecessor(self):
        self.assertEqual(self.bound("joined_indices40"), 40)
        table = self.functions[self.addresses["joined_indices40"]]["jump_tables"][0]
        self.assertEqual((table["index_min"], table["index_max"]), (0, 1))

    def test_table_guard_does_not_survive_changed_flags_or_index_or_call(self):
        for name in ("stale_flags_table", "changed_index_table", "call_flags_table"):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn("unresolved_jump_table", self.gaps(name))

    def test_guard_must_cover_every_incoming_path(self):
        self.assertIsNone(self.bound("bypass_guard_table"))
        self.assertIn("unresolved_jump_table", self.gaps("bypass_guard_table"))

    def test_wrapping_or_signed_constraint_is_not_a_small_unsigned_range(self):
        for name in ("wrap_index_table", "signed_guard_table"):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn("unresolved_jump_table", self.gaps(name))

    def test_table_targets_must_be_thumb_inside_current_function(self):
        for name in ("data_target_table", "outside_target_table", "too_short_table"):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn("unresolved_jump_table", self.gaps(name))

    def test_table_requires_readonly_data_and_mapping_evidence(self):
        for field in ("readonly", "mapping_ranges"):
            with self.subTest(field=field):
                audit = stack_audit.Audit(self.image)
                setattr(audit, field, [])
                report = audit.run([{"name": "table", "symbol": "guarded_tbb40"}])
                self.assertIsNone(report["roots"][0]["ordinary_call_chain_upper_bytes"])

    def test_unsigned_branch_refinement_boundary_conditions(self):
        arm = stack_audit.arm
        for condition, taken, expected in (
            (arm.ARM_CC_HI, False, (0, 1)), (arm.ARM_CC_HS, False, (0, 0)),
            (arm.ARM_CC_LO, True, (0, 0)), (arm.ARM_CC_LS, True, (0, 1)),
            (arm.ARM_CC_EQ, True, (1, 1)), (arm.ARM_CC_NE, False, (1, 1)),
        ):
            with self.subTest(condition=condition, taken=taken):
                env = {stack_audit.COMPARISON: ("cmp", arm.ARM_REG_R0, 1)}
                result = stack_audit.Audit.refine_branch(env, condition, taken)
                self.assertEqual(stack_audit.unsigned_bounds(result[arm.ARM_REG_R0]), expected)
        impossible = {stack_audit.COMPARISON: ("cmp", arm.ARM_REG_R0, 0)}
        self.assertIsNone(stack_audit.Audit.refine_branch(impossible, arm.ARM_CC_LO, True))

    def test_integer_growth_widens_conservatively_without_a_step_limit(self):
        self.assertEqual(self.bound("integer_counter_loop"), 0)
        function = self.functions[self.addresses["integer_counter_loop"]]
        self.assertTrue(function["range_widenings"])
        self.assertTrue(any(w["max"] == stack_audit.U32_MAX for w in function["range_widenings"]))
        self.assertNotIn("analysis_step_limit", self.gaps("integer_counter_loop"))
        self.assertIsNone(self.bound("growth_cycle"))

    def test_it_guard_keeps_original_flags_after_narrow_subtraction(self):
        self.assertEqual(self.bound("it_guard40"), 40)
        function = self.functions[self.addresses["it_guard40"]]
        body = function["it_blocks"][0]["instructions"]
        self.assertFalse(body[0]["updates_flags"])
        self.assertTrue(body[1]["updates_flags"])
        self.assertEqual(function["jump_tables"][0]["index_max"], 1)
        self.assertTrue(function["predicate_edges"])

    def test_it_else_keeps_all_table_cases_and_costs(self):
        self.assertEqual(self.bound("ite_cases40"), 40)
        table = self.functions[self.addresses["ite_cases40"]]["jump_tables"][0]
        self.assertEqual((table["index_min"], table["index_max"]), (0, 1))

    def test_it_rechecks_predicates_after_an_explicit_flag_write(self):
        self.assertEqual(self.bound("it_changed_flags40"), 40)
        self.assertIsNone(self.bound("it_unknown_after_flag_write"))

    def test_it_retains_flags_but_not_a_changed_register_comparison(self):
        self.assertIsNone(self.bound("it_changed_compare_register"))
        self.assertIn("unresolved_jump_table", self.gaps("it_changed_compare_register"))

    def test_conditional_call_at_it_end_includes_callee_cost(self):
        self.assertEqual(self.bound("it_conditional_call40"), 40)

    def test_one_call_pc_keeps_largest_live_stack_across_flag_paths(self):
        calls = self.functions[self.addresses["it_call_live_stack"]]["calls"]
        self.assertEqual(len(calls), 1)
        self.assertEqual(calls[0]["caller_live_bytes"], 24)

    def test_malformed_or_entered_it_blocks_never_get_a_bound(self):
        for name, gap in (("it_bad_early_branch", "control_transfer_before_it_end"),
                          ("it_truncated", "truncated_it_block"),
                          ("it_nested", "nested_it_block"),
                          ("it_enter_body", "entry_into_it_block")):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn(gap, self.gaps(name))

    def test_breakpoint_is_not_skipped_by_it_condition(self):
        function = self.functions[self.addresses["it_breakpoint"]]
        self.assertEqual(self.bound("it_breakpoint"), 0)
        self.assertEqual(len(function["exceptions"]), 1)
        self.assertEqual(function["exceptions"][0]["instruction"], "bkpt")
        self.assertFalse(function["predicate_edges"])

    def test_cmp_flag_approximation_contains_actual_subtraction_flags(self):
        samples = (0, 1, 2, 19, 20, 0x7FFFFFFF, 0x80000000, 0xFFFFFFFE, 0xFFFFFFFF)
        for left in samples:
            for right in samples:
                result = (left - right) & 0xFFFFFFFF
                actual = ((8 if result & 0x80000000 else 0)
                          | (4 if result == 0 else 0) | (2 if left >= right else 0)
                          | (1 if (left ^ right) & (left ^ result) & 0x80000000 else 0))
                flags = stack_audit.comparison_flags(stack_audit.number(left), right)[1]
                self.assertTrue(flags & (1 << actual), (left, right, actual))
                for condition, expected in ((stack_audit.arm.ARM_CC_EQ, left == right),
                                             (stack_audit.arm.ARM_CC_HI, left > right),
                                             (stack_audit.arm.ARM_CC_LO, left < right)):
                    actual_conditions = {stack_audit.condition_holds(condition, bit)
                                         for bit in range(16) if flags & (1 << bit)}
                    self.assertEqual(actual_conditions, {expected})

    def test_all_arm_predicates_match_flag_truth_tables(self):
        arm = stack_audit.arm
        pairs = ((arm.ARM_CC_EQ, arm.ARM_CC_NE), (arm.ARM_CC_HS, arm.ARM_CC_LO),
                 (arm.ARM_CC_MI, arm.ARM_CC_PL), (arm.ARM_CC_VS, arm.ARM_CC_VC),
                 (arm.ARM_CC_HI, arm.ARM_CC_LS), (arm.ARM_CC_GE, arm.ARM_CC_LT),
                 (arm.ARM_CC_GT, arm.ARM_CC_LE))
        for flags in range(16):
            n, z, c, v = [(flags >> shift) & 1 for shift in (3, 2, 1, 0)]
            expected = (z == 1, c == 1, n == 1, v == 1,
                        (c, z) == (1, 0), n == v, z == 0 and n == v)
            for (condition, inverse), value in zip(pairs, expected):
                self.assertEqual(stack_audit.condition_holds(condition, flags), value)
                self.assertEqual(stack_audit.condition_holds(inverse, flags), not value)
                env = {stack_audit.FLAGS: ("nzcv", 1 << flags)}
                result = stack_audit.Audit.refine_branch(env, condition, value)
                self.assertEqual(result[stack_audit.FLAGS][1], 1 << flags)
                self.assertIsNone(stack_audit.Audit.refine_branch(env, condition, not value))

    def test_local_word_copy_spill_and_debug_reload_keep_checked_range(self):
        self.assertEqual(self.bound("spill_copy56"), 56)
        self.assertEqual(self.bound("spill_debug56"), 56)
        function = self.functions[self.addresses["spill_debug56"]]
        load = next(e for e in function["memory_events"] if e["kind"] == "word_load")
        self.assertEqual(load["entry_sp_offset"], -24)
        self.assertEqual(stack_audit.unsigned_bounds(load["value"]), (0, 1))
        self.assertTrue(any("stack[entry_sp-24]" in c["equal_locations"]
                            for c in function["range_constraints"]))

    def test_frame_pointer_local_spill_has_same_memory_boundary(self):
        self.assertEqual(self.bound("spill_frame_pointer64"), 64)

    def test_nonoverlapping_stores_do_not_destroy_a_proven_spill(self):
        self.assertEqual(self.bound("spill_disjoint56"), 56)
        self.assertEqual(self.bound("spill_disjoint_double56"), 56)

    def test_partial_and_unaligned_overwrites_invalidate_whole_word(self):
        for name in ("spill_byte_overwrite", "spill_halfword_overwrite",
                     "spill_double_overwrite", "spill_unaligned_store"):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn("unresolved_jump_table", self.gaps(name))

    def test_wrapping_stack_pointer_address_cannot_hide_overlap(self):
        self.assertIsNone(self.bound("spill_wrapped_overlap"))
        self.assertIn("unresolved_jump_table", self.gaps("spill_wrapped_overlap"))

    def test_wrapped_known_disjoint_store_preserves_saved_word(self):
        self.assertEqual(self.bound("spill_wrapped_disjoint56"), 56)

    def test_unknown_explicit_indexed_or_implicit_store_invalidates_memory(self):
        for name in ("spill_unknown_pointer", "spill_unknown_index", "spill_implicit_store"):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn("unresolved_jump_table", self.gaps(name))

    def test_conditional_store_keeps_unchecked_path_unknown(self):
        self.assertIsNone(self.bound("spill_conditional_overwrite"))

    def test_calls_and_exceptions_invalidate_even_callee_saved_spill_alias(self):
        for name in ("spill_call_invalidates", "spill_svc_invalidates", "spill_bkpt_invalidates"):
            with self.subTest(name=name):
                self.assertIsNone(self.bound(name))
                self.assertIn("unresolved_jump_table", self.gaps(name))

    def test_reallocation_does_not_reuse_an_old_stack_fact(self):
        self.assertIsNone(self.bound("spill_reallocated"))
        events = self.functions[self.addresses["spill_reallocated"]]["memory_events"]
        self.assertTrue(any(e.get("reason") == "stack_lifetime" for e in events))

    def test_register_reassignment_does_not_change_saved_snapshot(self):
        self.assertEqual(self.bound("spill_register_reassigned56"), 56)
        self.assertIsNone(self.bound("spill_old_register_value"))
        self.assertIsNone(self.bound("spill_unrelated_register"))

    def test_merge_requires_memory_proof_on_every_predecessor(self):
        self.assertIsNone(self.bound("spill_missing_predecessor"))
        self.assertEqual(self.bound("spill_both_predecessors56"), 56)
        self.assertIsNone(self.bound("spill_join_then_unknown_store"))

    def test_explicit_known_replacement_is_not_the_old_saved_value(self):
        self.assertEqual(self.bound("spill_known_replacement24"), 24)

    def test_memory_fact_capacity_discards_facts_not_unknown_bounds(self):
        with patch.object(stack_audit, "MAX_STACK_WORDS", 1):
            audit = stack_audit.Audit(self.image)
            report = audit.run([{"name": "limited", "symbol": "spill_disjoint56"}])
            self.assertIsNone(report["roots"][0]["ordinary_call_chain_upper_bytes"])
            function = audit.functions[audit.symbol_entries["spill_disjoint56"]]
            self.assertTrue(any(e.get("reason") == "stack_fact_capacity" for e in function.memory_events.values()))

    def test_equality_join_retains_only_must_equal_pairs(self):
        a, b, c = (0, stack_audit.arm.ARM_REG_R0), (0, stack_audit.arm.ARM_REG_R1), (1, -4)
        first = ("equalities", frozenset((tuple(sorted((a, b))), tuple(sorted((a, c))), tuple(sorted((b, c))))))
        second = ("equalities", frozenset((tuple(sorted((a, c))),)))
        joined = stack_audit.join_value(first, second)
        self.assertEqual(joined, second)
        self.assertIsNone(stack_audit.join_value(first, None))


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    obj = args.output / "fixture.o"
    elf = args.output / "fixture.elf"
    cobj = args.output / "noreturn.o"
    celf = args.output / "noreturn.elf"
    commands = (["arm-none-eabi-as", "-mcpu=cortex-m4", "-mthumb", "-o", str(obj), str(Path(__file__).with_name("fixture.S"))],
                ["arm-none-eabi-ld", "-Ttext=0x08000000", "-e", "leaf32", "-o", str(elf), str(obj)],
                ["arm-none-eabi-gcc", "-g", "-O1", "-ffreestanding", "-fno-builtin", "-mcpu=cortex-m4", "-mthumb", "-c", str(Path(__file__).with_name("noreturn.c")), "-o", str(cobj)],
                ["arm-none-eabi-ld", "-Ttext=0x08010000", "-e", "calls_noreturn", "-o", str(celf), str(cobj)],
                ["arm-none-eabi-objcopy", "--strip-debug", str(celf), str(args.output / "noreturn-stripped.elf")])
    tools = []
    for index, command in enumerate(commands):
        result = subprocess.run(command, capture_output=True, text=True)
        (args.output / (str(index) + "-" + Path(command[0]).name + ".stdout.log")).write_text(result.stdout, encoding="utf-8")
        (args.output / (str(index) + "-" + Path(command[0]).name + ".stderr.log")).write_text(result.stderr, encoding="utf-8")
        tools.append({"command": command, "exit_code": result.returncode,
                      "version": subprocess.run([command[0], "--version"], capture_output=True, text=True).stdout})
        if result.returncode:
            raise RuntimeError("Fixture tool failed: " + result.stderr)
    (args.output / "tools.json").write_text(json.dumps(tools, indent=2), encoding="utf-8")
    StackAuditTests.image = elf.read_bytes()
    StackAuditTests.output = args.output
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(StackAuditTests)
    result = unittest.TextTestRunner(verbosity=2).run(suite)
    summary = {"tests": result.testsRun, "failures": len(result.failures), "errors": len(result.errors),
               "passed": result.wasSuccessful()}
    (args.output / "result.json").write_text(json.dumps(summary, indent=2), encoding="utf-8")
    raise SystemExit(0 if result.wasSuccessful() else 1)


if __name__ == "__main__":
    main()
