//! Relatos da mesa de 18/12/2026 (rodada das 14h UTC).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const BONEHOARD_DRACOSAUR: &str = "Flying, first strike\nAt the beginning of your upkeep, exile the top two cards of your library. You may play them this turn. If you exiled a land card this way, create a 3/1 red Dinosaur creature token. If you exiled a nonland card this way, create a Treasure token.";

/// P0's upkeep with Bonehoard Dracosaur; `lands` marks which of the two top
/// cards are lands. Returns (Dinosaur tokens, Treasure tokens).
fn dracosaur_upkeep(lands: [bool; 2]) -> (usize, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::Untap);
    scenario.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    scenario.with_library_top(P1, &["Filler", "Filler"]);
    // Pushed bottom-up: the second card first, then the top one.
    for (i, land) in lands.iter().enumerate().rev() {
        if *land {
            scenario.add_land_to_library_top(P0, &format!("Top Land {i}"));
        } else {
            scenario.add_spell_to_library_top(P0, &format!("Top Spell {i}"), true);
        }
    }
    scenario
        .add_creature(P0, "Bonehoard Dracosaur", 5, 5)
        .from_oracle_text_with_keywords(&["Flying", "First Strike"], BONEHOARD_DRACOSAUR);
    let mut runner = scenario.build();
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    let names = runner.battlefield_names();
    let count = |n: &str| names.iter().filter(|x| x.as_str() == n).count();
    (count("Dinosaur"), count("Treasure"))
}

/// Relato: duas mágicas exiladas e nenhum Tesouro.
#[test]
fn bonehoard_dracosaur_two_nonlands_make_a_treasure() {
    assert_eq!(dracosaur_upkeep([false, false]), (0, 1));
}

#[test]
fn bonehoard_dracosaur_land_and_nonland_make_both_tokens() {
    assert_eq!(dracosaur_upkeep([true, false]), (1, 1));
}

#[test]
fn bonehoard_dracosaur_two_lands_make_only_the_dinosaur() {
    assert_eq!(dracosaur_upkeep([true, true]), (1, 0));
}

const BOLT: &str = "Lightning Bolt deals 3 damage to any target.";

const CHAOS_WARP: &str = "The owner of target permanent shuffles it into their library, then reveals the top card of their library. If it's a permanent card, they put it onto the battlefield.";

/// Chaos Warp num criatura do oponente cujo grimório só tem mágicas
/// não-permanentes. Relato: a criatura mirada sempre voltava ao campo.
#[test]
fn chaos_warp_puts_the_revealed_card_not_the_target() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..30 {
        scenario.add_spell_to_library_top(P1, &format!("Instant {i}"), true);
    }
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let warp = scenario
        .add_spell_to_hand_from_oracle(P0, "Chaos Warp", true, CHAOS_WARP)
        .id();
    let mut runner = scenario.build();
    runner.cast(warp).target_object(bear).resolve();
    let state = runner.state();
    assert_eq!(
        state.objects[&bear].zone,
        Zone::Library,
        "a criatura embaralhada fica no grimório; o topo revelado é uma instantânea"
    );
    assert!(state
        .battlefield
        .iter()
        .all(|id| state.objects[id].owner != P1));
}

/// Controle: com grimório só de criaturas, a carta revelada entra no campo.
#[test]
fn chaos_warp_revealed_permanent_enters() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..30 {
        scenario.add_creature_to_library_top(P1, &format!("Lib Creature {i}"), 1, 1);
    }
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let warp = scenario
        .add_spell_to_hand_from_oracle(P0, "Chaos Warp", true, CHAOS_WARP)
        .id();
    let mut runner = scenario.build();
    runner.cast(warp).target_object(bear).resolve();
    let state = runner.state();
    let p1_on_field = state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].owner == P1)
        .count();
    assert_eq!(p1_on_field, 1, "exatamente uma criatura revelada entra");
}

const FELONIOUS_RAGE: &str = "Target creature you control gets +2/+0 and gains haste until end of turn. When that creature dies this turn, create a 2/2 white and blue Detective creature token.";
const ZADA: &str = "Whenever you cast an instant or sorcery spell that targets only Zada, copy that spell for each other creature you control that the spell could target. Each copy targets a different one of those creatures.";

fn detectives(runner: &engine::game::scenario::GameRunner) -> usize {
    runner
        .battlefield_names()
        .iter()
        .filter(|n| n.as_str() == "Detective")
        .count()
}

/// Controle: sem cópia, a criatura mirada morre e o Detetive sai.
#[test]
fn felonious_rage_original_target_dies_makes_detective() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bird = scenario.add_creature(P0, "Bird", 1, 1).id();
    let rage = scenario
        .add_spell_to_hand_from_oracle(P0, "Felonious Rage", true, FELONIOUS_RAGE)
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Bolt", true, BOLT)
        .id();
    let mut runner = scenario.build();
    runner.cast(rage).target_object(bird).resolve();
    runner.cast(bolt).target_object(bird).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&bird].zone, Zone::Graveyard);
    assert_eq!(detectives(&runner), 1);
}

/// Relato: a cópia da Zada foi para uma ficha de Pássaro; a ficha morreu e
/// nenhum Detetive saiu.
#[test]
fn felonious_rage_copy_target_dies_makes_detective() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let zada = scenario
        .add_creature_from_oracle(P0, "Zada", 3, 3, ZADA)
        .id();
    let bird = scenario.add_creature(P0, "Bird", 1, 1).id();
    let rage = scenario
        .add_spell_to_hand_from_oracle(P0, "Felonious Rage", true, FELONIOUS_RAGE)
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Bolt", true, BOLT)
        .id();
    let mut runner = scenario.build();
    runner.cast(rage).target_object(zada).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&bird].power,
        Some(3),
        "a cópia deu +2/+0 ao Pássaro"
    );
    runner.cast(bolt).target_object(bird).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&bird].zone, Zone::Graveyard);
    assert_eq!(detectives(&runner), 1, "o Pássaro da cópia morreu");
}

const KARI_ZEV_EXPERTISE: &str = "Gain control of target creature or Vehicle until end of turn. Untap it. It gains haste until end of turn.\nYou may cast a spell with mana value 2 or less from your hand without paying its mana cost.";

/// Kari Zev's Expertise: depois de tomar a criatura, oferece conjurar de graça
/// uma mágica de valor de mana 2 ou menos da mão.
#[test]
fn kari_zevs_expertise_offers_free_cast_from_hand() {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Filler A", "Filler B"]);
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let expertise = scenario
        .add_spell_to_hand_from_oracle(P0, "Kari Zev's Expertise", false, KARI_ZEV_EXPERTISE)
        .id();
    let cheap = scenario
        .add_spell_to_hand(P0, "Cheap Draw", false)
        .with_mana_cost(ManaCost::generic(2))
        .from_oracle_text("Draw a card.")
        .id();
    let mut runner = scenario.build();
    runner.cast(expertise).target_object(bear).commit();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&bear].controller,
        P0,
        "tomou a criatura"
    );
    if matches!(
        runner.state().waiting_for,
        WaitingFor::OptionalEffectChoice { .. }
    ) {
        runner
            .act(GameAction::DecideOptionalEffect { accept: true })
            .expect("aceita conjurar");
    }
    match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { cards, .. } => {
            assert!(cards.contains(&cheap), "a mágica de valor 2 é oferecida");
        }
        other => panic!("esperava a escolha da mão, veio {other:?}"),
    }
    runner
        .act(GameAction::SelectCards { cards: vec![cheap] })
        .expect("escolhe a mágica");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&cheap].zone, Zone::Graveyard);
}

const DRAGON_EGG: &str = "Defender\nWhen this creature dies, create a 2/2 red Dragon creature token with flying and \"{R}: This token gets +1/+0 until end of turn.\"";

/// Dragon Egg: a ficha é 2/2, voa e tem "{R}: +1/+0".
#[test]
fn dragon_egg_token_has_flying_and_firebreathing() {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let egg = scenario
        .add_creature(P0, "Dragon Egg", 0, 2)
        .from_oracle_text_with_keywords(&["Defender"], DRAGON_EGG)
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Bolt", true, BOLT)
        .id();
    let mut runner = scenario.build();
    runner.cast(bolt).target_object(egg).resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    let token = state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .find(|o| o.name == "Dragon")
        .expect("a ficha de Dragão");
    assert_eq!((token.power, token.toughness), (Some(2), Some(2)));
    assert!(token.has_keyword(&Keyword::Flying));
    assert_eq!(token.abilities.len(), 1, "o {{R}}: +1/+0");
}

/// Como no relato: várias fichas de Pássaro recebem as cópias e uma delas morre.
#[test]
fn felonious_rage_copy_on_token_dies_makes_detective() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let zada = scenario
        .add_creature_from_oracle(P0, "Zada", 3, 3, ZADA)
        .id();
    let birds: Vec<_> = (0..3)
        .map(|i| scenario.add_creature(P0, &format!("Bird {i}"), 2, 2).id())
        .collect();
    let rage = scenario
        .add_spell_to_hand_from_oracle(P0, "Felonious Rage", true, FELONIOUS_RAGE)
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P0, "Bolt", true, BOLT)
        .id();
    let mut runner = scenario.build();
    for b in &birds {
        runner.state_mut().objects.get_mut(b).unwrap().is_token = true;
    }
    runner.cast(rage).target_object(zada).resolve();
    runner.advance_until_stack_empty();
    runner.cast(bolt).target_object(birds[1]).resolve();
    runner.advance_until_stack_empty();
    assert!(!runner.state().battlefield.contains(&birds[1]));
    assert_eq!(detectives(&runner), 1, "a ficha da cópia morreu");
}

/// Como no relato: a ficha que recebeu a cópia morre bloqueada no combate.
#[test]
fn felonious_rage_copy_on_token_dies_in_combat_makes_detective() {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let zada = scenario
        .add_creature_from_oracle(P0, "Zada", 3, 3, ZADA)
        .id();
    let bird = scenario.add_creature(P0, "Bird", 2, 2).id();
    let wall = scenario.add_creature(P1, "Wall", 0, 6).id();
    let rage = scenario
        .add_spell_to_hand_from_oracle(P0, "Felonious Rage", true, FELONIOUS_RAGE)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().objects.get_mut(&bird).unwrap().is_token = true;
    runner.state_mut().objects.get_mut(&wall).unwrap().power = Some(6);
    runner
        .state_mut()
        .objects
        .get_mut(&wall)
        .unwrap()
        .base_power = Some(6);
    runner.cast(rage).target_object(zada).resolve();
    runner.advance_until_stack_empty();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bird, AttackTarget::Player(P1))])
        .unwrap();
    while matches!(
        runner.state().waiting_for,
        engine::types::game_state::WaitingFor::Priority { .. }
    ) {
        runner
            .act(engine::types::actions::GameAction::PassPriority)
            .unwrap();
    }
    runner.declare_blockers(&[(wall, bird)]).unwrap();
    runner.combat_damage();
    runner.advance_until_stack_empty();
    assert!(!runner.state().battlefield.contains(&bird));
    assert_eq!(detectives(&runner), 1, "a ficha da cópia morreu em combate");
}
