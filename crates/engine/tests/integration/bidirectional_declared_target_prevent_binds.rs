//! "Prevent all [combat] damage that would be dealt to and dealt by target
//! <object> this turn" (Cephalid Illusionist, Soratami Cloud Chariot, Kiora the
//! Crashing Wave, Dovin Hand of Control) names one object chosen when the
//! ability is put on the stack. Both halves are scoped to it: the "to" shield
//! is hosted on the chosen object and the "by" shield reads that same object as
//! its damage source through `ParentTarget`, as the anaphoric form (Maze of
//! Ith) does. The runtime check lives in `mf_cobertura_20261218_cel1.rs`
//! (Cephalid Illusionist shielding one creature and not another).
//!
//! CR 601.2c + CR 608.2c + CR 615.1a.

use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::{Effect, TargetFilter};

const DECLARED: &[(&str, &str)] = &[
    (
        "Cephalid Illusionist",
        "{2}{U}, {T}: Prevent all combat damage that would be dealt to and dealt by target creature you control this turn.",
    ),
    (
        "Kiora, the Crashing Wave",
        "[+1]: Until your next turn, prevent all damage that would be dealt to and dealt by target permanent an opponent controls.",
    ),
];

#[test]
fn declared_target_bidirectional_prevent_binds_the_by_half_to_the_chosen_object() {
    for (name, oracle) in DECLARED {
        let parsed = parse_oracle_text(oracle, name, &[], &[], &[]);
        let ability = parsed
            .abilities
            .first()
            .unwrap_or_else(|| panic!("{name}: expected an ability"));
        assert!(
            matches!(
                &*ability.effect,
                Effect::PreventDamage {
                    damage_source_filter: None,
                    ..
                }
            ),
            "{name}: the to half prevents damage dealt to the chosen object, got {:?}",
            ability.effect
        );
        let by = ability
            .sub_ability
            .as_deref()
            .unwrap_or_else(|| panic!("{name}: expected the by half"));
        assert!(
            matches!(
                &*by.effect,
                Effect::PreventDamage {
                    damage_source_filter: Some(TargetFilter::ParentTarget),
                    ..
                }
            ),
            "{name}: the by half reads the chosen object, got {:?}",
            by.effect
        );
    }
}
