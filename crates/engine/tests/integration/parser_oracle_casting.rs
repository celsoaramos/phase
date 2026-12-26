//! Tests relocated from `src/parser/oracle_casting.rs`'s test module.

use engine::types::ability::{CastingRestriction, Effect};

/// CR 601.3: Even the Odds (verbatim). Its "Cast this spell only if …" condition is a
/// casting restriction — never a conditional self-recast (`CastFromZone`) that drops the
/// restriction — and the spell's own instruction parses on its own. The restriction is
/// played in `mf_cobertura_20261225_jog20.rs`.
#[test]
fn cast_only_condition_is_a_restriction_not_a_self_recast() {
    let text = "Cast this spell only if you control fewer creatures than each opponent.\nCreate three 1/1 white Soldier creature tokens.";
    let parsed = engine::parser::oracle::parse_oracle_text(
        text,
        "Even the Odds",
        &[],
        &["Instant".to_string()],
        &[],
    );
    let mut effects = Vec::new();
    for ability in &parsed.abilities {
        let _ = engine::types::ability_visit::visit_ability_def(ability, &mut |effect| {
            effects.push(effect.clone());
            std::ops::ControlFlow::Continue(())
        });
    }
    // Reach-guard: the resolution instruction is still parsed.
    assert!(
        effects.iter().any(|e| matches!(e, Effect::Token { .. })),
        "{effects:?}"
    );
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::CastFromZone { .. })),
        "{effects:?}"
    );
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::Unimplemented { .. })),
        "{effects:?}"
    );
    assert!(
        matches!(
            parsed.casting_restrictions.as_slice(),
            [CastingRestriction::RequiresCondition { condition: Some(_) }]
        ),
        "{:?}",
        parsed.casting_restrictions
    );
}
