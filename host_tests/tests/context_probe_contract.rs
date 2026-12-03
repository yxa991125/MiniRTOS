#[path = "../../tests/fixtures/context_probe/src/contract.rs"] mod contract;
use contract::{Case,State};

#[test]
fn explicit_fp_cases_have_no_default_or_aliases() {
    let names=["fp-context","fp-denied","fp-revoked","irq-policy",
        "irq-basic-aligned","irq-basic-padded","irq-fp-aligned","irq-fp-padded"];
    for variant in 0..=256 {
        assert_eq!(Case::decode(variant).is_some(),(1..=10).contains(&variant));
    }
    for (index,name) in names.into_iter().enumerate() {
        let case=Case::named(name).unwrap();
        assert_eq!(case.0,index as u32+1);
        assert_eq!(Case::decode(case.0),Some(case));
        assert_eq!(case.count(),if index>=4 {2}else if index==1 {1}else{3});
        for role in 0..3 {
            assert_eq!(case.floating(role),if index>=4 {role==0}else {index!=1 && (role==0 || role==1 && (index==0 || index==3))});
        }
        assert_eq!(case.positive(),index==0 || index>=3);
    }
    for bad in ["","core","fp-context 0","FP-CONTEXT","fp-revoked "] {assert_eq!(Case::named(bad),None);}
    for (name,variant,positive) in [("pendsv-legal",9,true),("pendsv-outside-stack",10,false)] {
        let case=Case::named(name).unwrap();
        assert_eq!(case,Case(variant));assert_eq!(case.count(),1);assert_eq!(case.positive(),positive);
        for role in 0..3{assert!(!case.floating(role));}
    }
}

#[test]
fn shared_assembly_offsets_and_register_patterns_are_fixed() {
    assert_eq!(core::mem::size_of::<State>(),300);
    assert_eq!(core::mem::offset_of!(State,actual),132);
    assert_eq!(core::mem::offset_of!(State,rounds),264);
    assert_eq!(core::mem::offset_of!(State,waiting),296);
    assert_eq!(contract::ROUNDS,64);
    assert_eq!(contract::PROOF_WORDS,256);
    for index in 0..32 {
        assert_eq!(contract::pattern(1,index),0x11000000+index as u32*0x10101);
        assert_eq!(contract::pattern(2,index),0x55000000+index as u32*0x10101);
        assert_ne!(contract::pattern(1,index),contract::pattern(2,index));
    }
    assert_eq!(contract::pattern(1,32),0x00400001);
    assert_eq!(contract::pattern(2,32),0x00800010);
}

#[test]
fn old_firmware_identity_words_are_unchanged_for_every_supported_selection() {
    #[path = "../../src/firmware_identity.rs"] mod id;
    for board in 1..=5 {
        for role in 1..=14 {
            for variant in 0..=69 {
                if let Some(bytes)=id::encode(board,role,variant) {
                    let flags=match role {1..=3=>1,5|6=>14,7|11=>3,9=>5,_=>7};
                    let words=[0x43584944u32,1,32,board,role,variant,flags,0];
                    let expected:Vec<u8>=words.into_iter().flat_map(u32::to_le_bytes).collect();
                    assert_eq!(bytes.as_slice(),expected);
                }
            }
        }
    }
}
