//! Tests relocated from `src/parser/oracle_casting.rs`'s test module.

use engine::types::ability::Effect;

/// CR 601.3 + CR 109.5: Even the Odds (verbatim). Its "Cast this spell only if
/// you control fewer creatures than each opponent" condition is now a casting
/// restriction (fork: the comparison against each opponent is read), and it must
/// never become a conditional self-recast (`CastFromZone`); the spell's own
/// instruction still parses on its own.
#[test]
fn cast_only_condition_against_each_opponent_is_a_restriction_not_a_self_recast() {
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
        !parsed.casting_restrictions.is_empty(),
        "{:?}",
        parsed.casting_restrictions
    );
}
