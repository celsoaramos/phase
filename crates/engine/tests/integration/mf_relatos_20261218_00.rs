//! Relatos da mesa, rodada de 18/12/2026 00h.

use engine::game::combat::AttackTarget;
use engine::game::layers::evaluate_layers;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::mana::parse_mtgjson_mana_cost;
use engine::types::phase::Phase;

const LANTERN: &str =
    "Lands you control have \"{T}: Add one mana of any color.\"\n{T}: Add one mana of any color.";
const BALDURS_GATE: &str = "{T}: Add {C}.\n{2}, {T}: Add X mana of any one color, where X is the number of other Gates you control.";
const CATARACTS: &str =
    "Indestructible\n{T}: Add {C}.\n{5}, {T}: Add five mana in any combination of colors.";

/// Chromatic Lantern: "Lands you control have '{T}: Add one mana of any color.'"
/// Relato: com a Lanterna (virada) e dois terrenos que só geram {C} sozinhos
/// (Baldur's Gate, Cascading Cataracts), nenhum Sliver de {1}{G} ou {R} era
/// jogável: o pagamento automático escolhia o "{5}, {T}" da Cataracts para o
/// verde, antes da habilidade concedida, e o custo dela não tinha como sair.
#[test]
fn chromatic_lantern_lets_colorless_utility_lands_pay_colored_spells() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let lantern = s
        .add_artifact_from_oracle(P0, "Chromatic Lantern", LANTERN)
        .with_mana_cost(parse_mtgjson_mana_cost("{3}"))
        .id();
    let gate = s
        .add_land_from_oracle(P0, "Baldur's Gate", BALDURS_GATE)
        .id();
    let falls = s
        .add_land_from_oracle(P0, "Cascading Cataracts", CATARACTS)
        .id();
    let venom = s
        .add_creature_to_hand_from_oracle(
            P0,
            "Venom Sliver",
            1,
            1,
            "Sliver creatures you control have deathtouch.",
        )
        .with_subtypes(vec!["Sliver"])
        .with_mana_cost(parse_mtgjson_mana_cost("{1}{G}"))
        .id();
    s.add_creature(P1, "Bear", 2, 2);
    let mut r = s.build();
    r.state_mut().objects.get_mut(&lantern).unwrap().tapped = true;
    evaluate_layers(r.state_mut());

    let legal = engine::ai_support::legal_actions(r.state());
    assert!(
        legal
            .iter()
            .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == venom)),
        "Venom Sliver deve ser jogável: {legal:?}"
    );
    let cast = r.cast(venom).commit();
    assert!(cast.state().objects[&gate].tapped);
    assert!(cast.state().objects[&falls].tapped);
}

const PACT_WEAPON: &str = "As long as this Equipment is attached to a creature, you don't lose the game for having 0 or less life.\nWhenever equipped creature attacks, draw a card and reveal it. The creature gets +X/+X until end of turn and you lose X life, where X is that card's mana value.\nEquip—Discard a card.";

/// Pact Weapon: "Whenever equipped creature attacks, draw a card and reveal it.
/// The creature gets +X/+X until end of turn and you lose X life, where X is
/// that card's mana value." Relato: a vida caía, mas a criatura não crescia —
/// "the creature" virava um alvo qualquer sem escolha; agora é a criatura
/// equipada que atacou (CR 608.2k). As duas cartas do topo têm o mesmo valor de
/// mana: qual delas é revelada ("reveal it" relê o topo depois da compra) é outro
/// defeito, registrado à parte.
#[test]
fn pact_weapon_pumps_the_equipped_attacker_by_the_drawn_cards_mana_value() {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let weapon = s
        .add_artifact_from_oracle(P0, "Pact Weapon", PACT_WEAPON)
        .with_subtypes(vec!["Equipment"])
        .with_mana_cost(parse_mtgjson_mana_cost("{3}{B}"))
        .id();
    let tetsuo = s.add_creature(P0, "Tetsuo", 3, 3).id();
    s.with_library_top(P0, &["Three Drop", "Three Drop"]);
    let mut r = s.build();
    for i in 0..2 {
        let card = r.state().players[0].library[i];
        r.state_mut().objects.get_mut(&card).unwrap().mana_cost = parse_mtgjson_mana_cost("{2}{B}");
    }
    {
        let st = r.state_mut();
        st.objects.get_mut(&weapon).unwrap().attached_to =
            Some(engine::game::game_object::AttachTarget::Object(tetsuo));
        st.objects
            .get_mut(&tetsuo)
            .unwrap()
            .attachments
            .push(weapon);
    }
    evaluate_layers(r.state_mut());
    let life0 = r.state().players[0].life;

    r.advance_to_combat();
    r.declare_attackers(&[(tetsuo, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..32 {
        match &r.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            WaitingFor::TriggerTargetSelection { .. } => {
                r.choose_first_legal_target().expect("target");
            }
            _ if r.state().stack.is_empty() => break,
            _ => {
                r.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    assert_eq!(r.state().players[0].life, life0 - 3, "perde 3 de vida");
    evaluate_layers(r.state_mut());
    let t = &r.state().objects[&tetsuo];
    assert_eq!(
        (t.power, t.toughness),
        (Some(6), Some(6)),
        "Tetsuo ganha +3/+3"
    );
}
