#[path = "../../tests/qemu_mpu/src/domain_case.rs"]
mod domain_case;
#[path = "../../tests/qemu_mpu/src/case_kind.rs"]
mod case_kind;
use domain_case::Case;

#[test]
fn compile_time_success_classification_preserves_all_existing_case_decisions(){
    let accepted=["core","rpc","rpc-deadline","rpc-wrap","rpc-accept","rpc-submit","sender","uart","uart-wrap","queue-wrap","wait-wrap","uart-multi","output","health","rx-stats","health-worker","tx-worker","sender-worker","rx-worker","command-worker","boot-pending","boot-rollback","protected-startup","fp-context"];
    let rejected=["kernel","cross-domain","peripheral","guard","execute","stale-region","normal-abi","fp-denied","fp-revoked","domain-matrix","fault-matrix","irq-context","msp-watermark"];
    assert_eq!(accepted.len()+rejected.len(),37);
    assert!(case_kind::reports_success("reference-app"));
    assert!(case_kind::reports_success("rpc-identity"));
    for name in accepted{assert!(case_kind::reports_success(name),"{name}");}
    for name in rejected{assert!(!case_kind::reports_success(name),"{name}");}
    for name in ["","CORE","normal","future-case","core ","core\0"]{assert!(!case_kind::reports_success(name),"{name:?}");}
}

#[test]
fn forty_selectors_cover_each_directed_pair_and_both_accesses_exactly_once() {
    let mut seen = [[[0u8; 2]; 5]; 5];
    for index in 0..domain_case::COUNT {
        let case = Case::from_index(index).unwrap();
        assert_eq!(case.index, index);
        assert_ne!(case.source, case.target);
        seen[case.source][case.target][usize::from(case.write)] += 1;
    }
    for source in 0..5 {
        for target in 0..5 {
            assert_eq!(
                seen[source][target],
                if source == target { [0, 0] } else { [1, 1] }
            );
        }
    }
}

#[test]
fn matrix_command_line_accepts_only_the_canonical_bounded_selector() {
    for index in 0..40 {
        assert_eq!(
            Case::parse(format!("domain-matrix {index}").as_bytes()),
            Case::from_index(index)
        );
    }
    for value in [
        b"".as_slice(),
        b"domain-matrix",
        b"domain-matrix ",
        b"domain-matrix 00",
        b"domain-matrix +1",
        b"domain-matrix -1",
        b"domain-matrix 40",
        b"domain-matrix 256",
        b"domain-matrix 0 ",
        b"domain-matrix 0\0",
        b"domain-matrix 0 extra",
        b"other 0",
        b"domain-matrix \xff",
    ] {
        assert_eq!(Case::parse(value), None, "{value:?}");
    }
}

#[test]
fn invalid_selector_bytes_never_alias_another_pair() {
    for index in 40..=u8::MAX {
        assert_eq!(Case::from_index(index), None);
    }
}
