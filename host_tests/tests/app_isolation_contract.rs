#[path = "../../tests/fixtures/app_isolation_probe/src/contract.rs"]
mod c;

#[test]
fn reference_has_four_domains_and_distinct_watchdog_policies() {
    let mut seen = [false; 48];
    for (actor, name) in c::ACTORS[..4].iter().enumerate() {
        for (case, fault) in c::CASES.iter().enumerate() {
            for (policy, enabled) in [("disabled", false), ("enabled", true)] {
                let spec = c::ReferenceSpec::named(name, fault, policy).unwrap();
                assert_eq!(spec, c::ReferenceSpec { actor, case, watchdog: enabled });
                let variant = spec.variant().unwrap();
                assert_eq!(variant, 1 + actor as u32 * 6 + case as u32 + if enabled { 24 } else { 0 });
                assert!(!seen[variant as usize - 1]);
                seen[variant as usize - 1] = true;
                assert_eq!(c::ReferenceSpec::decode(variant), Some(spec));
                assert_eq!(spec.watchdog_ms(), if enabled { 1500 } else { 0 });
                assert_eq!(spec.domain(), [1, 3, 4, 2][actor]);
                assert_eq!(spec.peer_domain(), [1, 3, 4, 2][(actor + 1) % 4]);
            }
        }
    }
    assert!(seen.into_iter().all(|v| v));
    for variant in [0, 70, u32::MAX] { assert!(c::ReferenceSpec::decode(variant).is_none()); }
    for (actor, case, policy) in [("sender", "kernel", "disabled"), ("command", "bad", "enabled"),
        ("command", "kernel", ""), ("command", "kernel", "ENABLED")] {
        assert!(c::ReferenceSpec::named(actor, case, policy).is_none());
    }
    assert!(c::ReferenceSpec { actor: 4, case: 0, watchdog: false }.variant().is_none());
    assert!(c::ReferenceSpec { actor: 0, case: 11, watchdog: true }.variant().is_none());
}

#[test]
fn diagnostic_selections_append_without_reinterpreting_original_variants() {
    let mut seen = [false; 16];
    for (actor,name) in c::ACTORS[..4].iter().enumerate() {
        for (case,fault) in c::REFERENCE_CASES[6..8].iter().enumerate() {
            assert!(!c::CASES.contains(fault));
            for (policy,enabled) in [("disabled",false),("enabled",true)] {
                let spec = c::ReferenceSpec::named(name,fault,policy).unwrap();
                assert_eq!(spec,c::ReferenceSpec { actor,case:case+6,watchdog:enabled });
                let variant=49+actor as u32*2+case as u32+if enabled {8}else{0};
                assert_eq!(spec.variant(),Some(variant));
                assert_eq!(c::ReferenceSpec::decode(variant),Some(spec));
                assert!(!seen[(variant-49) as usize]);seen[(variant-49) as usize]=true;
            }
        }
    }
    assert!(seen.into_iter().all(|v|v));
}

#[test]
fn trusted_boundary_selections_are_explicit_and_do_not_claim_silent_watchdog_faults() {
    for variant in 65..=69 {
        let spec=c::ReferenceSpec::decode(variant).unwrap();
        assert_eq!(spec.actor,0);
        assert_eq!(spec.variant(),Some(variant));
        let name=c::REFERENCE_CASES[spec.case];
        assert_eq!(c::ReferenceSpec::named("command",name,if spec.watchdog {"enabled"}else{"disabled"}),Some(spec));
        assert!(!c::CASES.contains(&name));
        for actor in &c::ACTORS[1..] {assert!(c::ReferenceSpec::named(actor,name,"disabled").is_none());}
    }
    assert!(c::ReferenceSpec::named("command","uart-disabled","enabled").is_none());
}
