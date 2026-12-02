//! Relatos da mesa de 02/12/2026 (rodada das 14h UTC).
//!
//! Sazacap's Brew: "Gift a tapped Fish. As an additional cost to cast this spell,
//! discard a card. Target player draws two cards. If the gift was promised, target
//! creature you control gets +2/+0 until end of turn." O descarte obrigatório
//! satisfazia o "if the gift was promised" (lido como "qualquer custo adicional
//! pago"), então o alvo de criatura era sempre exigido: sem criatura, a mágica não
//! podia ser conjurada (CR 702.174a — o alvo só existe com o presente prometido).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const BREW: &str = "Gift a tapped Fish (You may promise an opponent a gift as you cast this spell. If you do, they create a tapped 1/1 blue Fish creature token before its other effects.)\n\
As an additional cost to cast this spell, discard a card.\n\
Target player draws two cards. If the gift was promised, target creature you control gets +2/+0 until end of turn.";

fn brew_scenario(with_creature: bool) -> (GameRunner, ObjectId, ObjectId, Option<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    let creature = with_creature.then(|| scenario.add_creature(P0, "Bear", 2, 2).id());
    let fodder = scenario.add_card_to_hand(P0, "Fodder");
    let brew = {
        let mut b = scenario.add_spell_to_hand(P0, "Sazacap's Brew", true);
        b.from_oracle_text_with_keywords(&["Gift"], BREW);
        b.with_mana_cost(ManaCost::zero());
        b.id()
    };
    (scenario.build(), brew, fodder, creature)
}

fn library_len(runner: &GameRunner) -> usize {
    runner.state().players[0].library.len()
}

fn power(runner: &GameRunner, id: ObjectId) -> i32 {
    runner.state().objects[&id].power.unwrap_or_default()
}

fn fish_count(runner: &GameRunner) -> usize {
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[*id];
            obj.controller == P1 && obj.name.contains("Fish")
        })
        .count()
}

/// Sem criatura e sem prometer o presente, a mágica sai e o jogador compra duas.
#[test]
fn brew_castable_without_creature_when_gift_not_promised() {
    let (mut runner, brew, fodder, _) = brew_scenario(false);
    let before = library_len(&runner);
    let outcome = runner
        .cast(brew)
        .target_player(P0)
        .decline_optional()
        .pay_cost_with(&[fodder])
        .resolve();
    assert!(matches!(
        outcome.final_waiting_for(),
        WaitingFor::Priority { .. }
    ));
    assert_eq!(runner.state().objects[&fodder].zone, Zone::Graveyard);
    assert_eq!(before - library_len(&runner), 2, "compra duas");
    assert_eq!(fish_count(&runner), 0, "sem presente, sem Peixe");
}

/// Com criatura e sem prometer: nada de +2/+0 (o descarte não é o presente).
#[test]
fn brew_discard_alone_does_not_count_as_gift() {
    let (mut runner, brew, fodder, creature) = brew_scenario(true);
    let creature = creature.unwrap();
    runner
        .cast(brew)
        .target_player(P0)
        .decline_optional()
        .pay_cost_with(&[fodder])
        .resolve();
    assert_eq!(
        power(&runner, creature),
        2,
        "sem presente a criatura não cresce"
    );
    assert_eq!(fish_count(&runner), 0);
}

/// Prometendo o presente: o oponente ganha o Peixe virado e a criatura +2/+0.
#[test]
fn brew_gift_promised_gives_fish_and_pump() {
    let (mut runner, brew, fodder, creature) = brew_scenario(true);
    let creature = creature.unwrap();
    let before = library_len(&runner);
    runner
        .cast(brew)
        .target_player(P0)
        .target_object(creature)
        .accept_optional()
        .pay_cost_with(&[fodder])
        .resolve();
    assert_eq!(before - library_len(&runner), 2, "compra duas");
    assert_eq!(power(&runner, creature), 4, "presente prometido: +2/+0");
    assert_eq!(fish_count(&runner), 1, "o oponente ganha o Peixe");
}
