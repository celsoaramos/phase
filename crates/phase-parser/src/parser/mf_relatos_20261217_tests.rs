//! Relatos da mesa de 16-17/12/2026.

use super::test_helpers::parse;
use crate::types::ability::{AttachmentReferent, FilterProp};

const TETSUO: &str = "Whenever Tetsuo attacks, if it's equipped, choose one —\n• Tetsuo deals damage equal to the greatest mana value among Equipment attached to it to any target.\n• You may cast an instant or sorcery spell from your hand with mana value less than or equal to the greatest mana value among Equipment attached to Tetsuo without paying its mana cost.";

/// Tetsuo, Imperial Champion: o gatilho modal com "if it's equipped" é lido,
/// os dois modos têm efeito e a contagem é só dos Equipamentos ANEXADOS.
#[test]
fn tetsuo_modal_equipped_trigger_parses() {
    let parsed = parse(
        TETSUO,
        "Tetsuo, Imperial Champion",
        &[],
        &["Creature"],
        &["Human", "Samurai"],
    );
    assert_eq!(parsed.triggers.len(), 1, "{parsed:#?}");
    let trigger = &parsed.triggers[0];
    assert!(
        trigger.condition.is_some(),
        "if it's equipped: {trigger:#?}"
    );
    let json = serde_json::to_string(trigger).unwrap();
    assert!(!json.contains("Unimplemented"), "{json}");
    let attached = serde_json::to_string(&FilterProp::AttachedTo {
        to: AttachmentReferent::Source,
    })
    .unwrap();
    let attached_it = serde_json::to_string(&FilterProp::AttachedTo {
        to: AttachmentReferent::Recipient,
    })
    .unwrap();
    let hits = json.matches(&attached).count() + json.matches(&attached_it).count();
    assert_eq!(
        hits, 2,
        "os dois modos contam só Equipamento anexado: {json}"
    );
}
