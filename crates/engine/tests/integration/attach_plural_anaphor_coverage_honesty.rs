//! CR 608.2c (rules of English — number agreement) + CR 400.7: an Attach
//! instruction whose ATTACHMENT operand is a plural anaphor ("attach them …")
//! names a SET. When the previous instruction publishes that set (Fumble's
//! `GainControlAll`, CR 611.2c) the clause attaches the tracked set; with no
//! publishing antecedent the singular `ParentTarget` fallback would bind the
//! wrong object, so the clause stays refused and the card reports as
//! UNSUPPORTED rather than silently claiming support.
//!
//! This file pins both outcomes through the PUBLIC coverage authority
//! (`card_face_gaps`), with a paired control that the SINGULAR form of the
//! same sentence is never refused as plural.

use engine::game::coverage::card_face_gaps;
use engine::parser::parse_oracle_text;
use engine::types::card::CardFace;

const FUMBLE: &str = "Return target creature to its owner's hand. Gain control of all Auras and Equipment that were attached to it, then attach them to another creature.";

/// The same sentence with a SINGULAR attachment anaphor ("attach it …") — the
/// form the engine models (the attachment is the source/prior referent, chosen
/// through the ordinary cascade).
const FUMBLE_SINGULAR: &str = "Return target creature to its owner's hand. Gain control of all Auras and Equipment that were attached to it, then attach it to another creature.";

fn spell_face(name: &str, oracle: &str) -> CardFace {
    let parsed = parse_oracle_text(oracle, name, &[], &["Sorcery".to_string()], &[]);
    CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        ..Default::default()
    }
}

/// Fumble's plural anaphor follows a set-publishing `GainControlAll`, so the
/// whole card is modelled: no coverage gap, and the attach reads the set.
#[test]
fn plural_anaphor_attachment_after_mass_control_is_modelled() {
    let face = spell_face("Fumble", FUMBLE);
    fn chain_attaches_tracked_set(def: &engine::types::ability::AbilityDefinition) -> bool {
        matches!(
            &*def.effect,
            engine::types::ability::Effect::Attach {
                attachment: engine::types::ability::TargetFilter::TrackedSet { .. },
                ..
            }
        ) || def
            .sub_ability
            .as_deref()
            .is_some_and(chain_attaches_tracked_set)
    }
    assert!(
        face.abilities.iter().any(chain_attaches_tracked_set),
        "the plural anaphor must attach the chain set, got {:?}",
        face.abilities
            .iter()
            .map(|d| format!("{:?}", d.effect))
            .collect::<Vec<_>>()
    );
    let gaps = card_face_gaps(&face);
    assert!(gaps.is_empty(), "Fumble is fully modelled, got {gaps:?}");
}

/// The honesty regression: with no set-publishing antecedent, the plural
/// anaphor is still refused and surfaces a coverage gap.
#[test]
fn plural_anaphor_attachment_without_a_published_set_reports_a_gap() {
    let face = spell_face(
        "Plural fixture",
        "Tap target creature, then attach them to another creature.",
    );
    let gaps = card_face_gaps(&face);
    assert!(
        gaps.iter()
            .any(|gap| gap.contains("plural_attachment_anaphor")),
        "the gap must name the pattern class, got {gaps:?}"
    );
}

/// Paired control: the SINGULAR form of the same sentence is fully modelled —
/// `GainControlAll` (with a `DeclaredTarget` attachment referent) and a singular
/// `Attach` — so it is gap-free and never reports the plural anaphor gap.
/// Without this row the plural gap above could come from the sentence's other
/// clauses rather than from plurality being refused.
#[test]
fn singular_attachment_anaphor_is_not_refused_as_plural() {
    let face = spell_face("Fumble (singular fixture)", FUMBLE_SINGULAR);
    // Reach-guard: BOTH modelled clauses parse, so the plural-refusal negative
    // below reads clauses that reached the parser.
    fn chain_has(def: &engine::types::ability::AbilityDefinition) -> (bool, bool) {
        let (mut attach, mut gain) = match &*def.effect {
            engine::types::ability::Effect::Attach { .. } => (true, false),
            engine::types::ability::Effect::GainControlAll { .. } => (false, true),
            _ => (false, false),
        };
        if let Some(sub) = def.sub_ability.as_deref() {
            let (sub_attach, sub_gain) = chain_has(sub);
            attach |= sub_attach;
            gain |= sub_gain;
        }
        (attach, gain)
    }
    let (attach, gain) = face
        .abilities
        .iter()
        .map(chain_has)
        .fold((false, false), |(a, g), (sa, sg)| (a || sa, g || sg));
    assert!(
        attach && gain,
        "reach-guard: the singular fixture lowers Attach + GainControlAll, got {:?}",
        face.abilities
            .iter()
            .map(|d| format!("{:?}", d.effect))
            .collect::<Vec<_>>()
    );
    let gaps = card_face_gaps(&face);
    assert!(
        gaps.is_empty(),
        "the singular fixture is fully modelled, got {gaps:?}"
    );
    assert!(
        !gaps
            .iter()
            .any(|gap| gap.contains("plural_attachment_anaphor")),
        "the singular attachment anaphor must not be refused as plural, got {gaps:?}"
    );
}
