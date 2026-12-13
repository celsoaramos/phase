//! Cartas da fila de cobertura do motor (sessão manual de 13/12/2026, 19h–21h).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

#[allow(dead_code)]
fn answer_prompts(runner: &mut GameRunner) {
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

#[allow(dead_code)]
fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    gaps_with_keywords(name, types, &[], oracle)
}

/// `gaps` for a card with printed keywords ("Reach"), which the card data lists
/// apart from the rules text.
fn gaps_with_keywords(name: &str, types: &[&str], printed: &[&str], oracle: &str) -> Vec<String> {
    use engine::types::keywords::Keyword;
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let printed: Vec<String> = printed.iter().map(|k| k.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &printed, &types, &[]);
    let mut keywords: Vec<Keyword> = printed
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

fn mana(p: &mut GameScenario, player: PlayerId, colors: &[engine::types::mana::ManaType]) {
    use engine::types::mana::ManaUnit;
    p.with_mana_pool(
        player,
        colors
            .iter()
            .map(|c| ManaUnit::new(*c, engine::types::identifiers::ObjectId(0), false, vec![]))
            .collect(),
    );
}


// ---------------------------------------------------------------- Twisted Sewer-Witch

const SEWER_WITCH: &str = "When this creature enters, create a 1/1 black Rat creature token with \"This creature can't block.\" Then for each Rat you control, create a Wicked Role token attached to that Rat. (If you control another Role on it, put that one into the graveyard. Enchanted creature gets +1/+1. When this token is put into a graveyard, each opponent loses 1 life.)";

#[test]
fn twisted_sewer_witch_puts_a_wicked_role_on_each_rat() {
    // One Rat already on the battlefield + the new token = two Rats, two Roles.
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let old_rat = scenario.add_creature(P0, "Old Rat", 1, 1).with_subtypes(vec!["Rat"]).id();
    let other = scenario.add_creature(P0, "Not a Rat", 1, 1).id();
    let witch = scenario
        .add_creature_to_hand_from_oracle(P0, "Twisted Sewer-Witch", 3, 3, SEWER_WITCH)
        .id();
    let mut runner = scenario.build();
    runner.cast(witch).free_cast().resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let state = runner.state();
    let roles: Vec<_> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].name.contains("Wicked"))
        .collect();
    assert_eq!(roles.len(), 2, "one Role per Rat");
    let hosts: Vec<_> = roles
        .iter()
        .filter_map(|r| match state.objects[r].attached_to {
            Some(engine::types::object_data::AttachTarget::Object(id)) => Some(id),
            _ => None,
        })
        .collect();
    assert!(hosts.contains(&old_rat));
    assert!(!hosts.contains(&other));
    assert_eq!(state.objects[&old_rat].power, Some(2), "the Role gives +1/+1");
}

#[test]
fn twisted_sewer_witch_has_no_coverage_gaps() {
    assert_eq!(gaps("Twisted Sewer-Witch", &["Creature"], SEWER_WITCH), Vec::<String>::new());
}

// ---------------------------------------------------------------- Kaya, Geist Hunter

const KAYA: &str = "[+1]: Creatures you control gain deathtouch until end of turn. Put a +1/+1 counter on up to one target creature token you control.\n[−2]: Until end of turn, if one or more tokens would be created under your control, twice that many of those tokens are created instead.\n[−6]: Exile all cards from all graveyards, then create a 1/1 white Spirit creature token with flying for each card exiled this way.";

fn spirits(runner: &GameRunner) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| state.objects[id].name.contains("Spirit") && state.objects[id].controller == P0)
        .count()
}

#[test]
fn kaya_minus_six_makes_a_spirit_per_exiled_card() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_graveyard(P0, &["G1", "G2"]);
    scenario.with_graveyard(P1, &["H1"]);
    let kaya = scenario
        .add_planeswalker_from_oracle(P0, "Kaya, Geist Hunter", "Kaya", 7, KAYA)
        .id();
    // Loyalty 7, so Kaya survives the −6 (at 6 she would die as the cost is
    // paid and her own card would be exiled too — a fourth Spirit).
    let mut runner = scenario.build();
    runner.activate(kaya, 2).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(spirits(&runner), 3);
    assert!(runner.state().players.iter().all(|p| p.graveyard.is_empty()));
}

#[test]
fn kaya_minus_two_doubles_tokens_this_turn() {
    for minus_two in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let kaya = scenario
            .add_planeswalker_from_oracle(P0, "Kaya, Geist Hunter", "Kaya", 6, KAYA)
            .id();
        let spell = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Probe Spirits",
                false,
                "Create a 1/1 white Spirit creature token with flying.",
            )
            .id();
        let mut runner = scenario.build();
        if minus_two {
            runner.activate(kaya, 1).resolve();
            runner.advance_until_stack_empty();
        }
        runner.cast(spell).free_cast().resolve();
        runner.advance_until_stack_empty();
        assert_eq!(spirits(&runner), if minus_two { 2 } else { 1 });
    }
}

#[test]
fn kaya_has_no_coverage_gaps() {
    assert_eq!(gaps("Kaya, Geist Hunter", &["Legendary", "Planeswalker", "Kaya"], KAYA), Vec::<String>::new());
}

// ---------------------------------------------------------------- Sokrates

const SOKRATES: &str = "Defender\nSokrates has hexproof as long as it's untapped.\nSokratic Dialogue — {T}: Until end of turn, target creature gains \"If this creature would deal combat damage to a player, prevent that damage. This creature's controller and that player each draw half that many cards, rounded down.\"";

#[test]
fn sokrates_has_hexproof_only_while_untapped() {
    for tapped in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let sokrates = scenario
            .add_creature_from_oracle(P1, "Sokrates, Athenian Teacher", 1, 5, SOKRATES)
            .id();
        let bolt = scenario.add_bolt_to_hand(P0);
        let mut runner = scenario.build();
        if tapped {
            runner.state_mut().objects.get_mut(&sokrates).unwrap().tapped = true;
        }
        // The scenario driver refuses (panics on) a declared target outside the
        // legal set.
        let hit = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            runner.cast(bolt).free_cast().target_objects(&[sokrates]).resolve();
        }))
        .is_ok();
        assert_eq!(hit, tapped, "targetable only when tapped (tapped={tapped})");
    }
}

// ---------------------------------------------------------------- Rottenmouth Viper

const ROTTENMOUTH_VIPER: &str = "As an additional cost to cast this spell, you may sacrifice any number of nonland permanents. This spell costs {1} less to cast for each permanent sacrificed this way.\nWhenever this creature enters or attacks, put a blight counter on it. Then for each blight counter on it, each opponent loses 4 life unless that player sacrifices a nonland permanent of their choice or discards a card.";

#[test]
fn rottenmouth_viper_drains_an_opponent_with_nothing_to_give() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let viper = scenario
        .add_creature_to_hand_from_oracle(P0, "Rottenmouth Viper", 6, 6, ROTTENMOUTH_VIPER)
        .id();
    let mut runner = scenario.build();
    runner.cast(viper).free_cast().resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.players[1].life, 16, "no permanent and no card: loses 4");
    let blight: u32 = state.objects[&viper]
        .counters
        .iter()
        .filter(|(k, _)| format!("{k:?}").to_lowercase().contains("blight"))
        .map(|(_, n)| *n)
        .sum();
    assert_eq!(blight, 1);
}

#[test]
fn rottenmouth_viper_lets_the_opponent_pay_instead() {
    // With a creature to sacrifice, the opponent keeps its life.
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let fodder = scenario.add_creature(P1, "Fodder", 1, 1).id();
    let viper = scenario
        .add_creature_to_hand_from_oracle(P0, "Rottenmouth Viper", 6, 6, ROTTENMOUTH_VIPER)
        .id();
    let mut runner = scenario.build();
    runner.cast(viper).free_cast().resolve();
    for _ in 0..12 {
        let wf = format!("{:?}", runner.state().waiting_for);
        if wf.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        // P1 accepts to pay (sacrifice) whenever asked.
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| format!("{a:?}").contains("Pay { index: 0 }"))
            .or_else(|| actions.iter().find(|a| format!("{a:?}").contains(&format!("{fodder:?}"))))
            .cloned()
            .or_else(|| actions.into_iter().next());
        runner.act(pick.unwrap()).expect("accepted");
    }
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert!(!state.battlefield.contains(&fodder), "the opponent sacrificed");
    assert_eq!(state.players[1].life, 20);
}

#[test]
fn rottenmouth_viper_has_no_coverage_gaps() {
    assert_eq!(gaps("Rottenmouth Viper", &["Creature"], ROTTENMOUTH_VIPER), Vec::<String>::new());
}

// ------------------------------------- Getaway Car / Subterranean Schooner / Turtle Van
// The crew relation is exercised in `balthier_and_fran_crew_history.rs`; the
// "crewed it this turn" suffix was flagged as a swallowed duration.

#[test]
fn crewed_it_this_turn_vehicles_have_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords("Getaway Car", &["Artifact", "Vehicle"], &["Haste"], "Haste\nWhenever this Vehicle attacks or blocks, return up to one target creature that crewed it this turn to its owner's hand.\nCrew 1"),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Subterranean Schooner", &["Artifact", "Vehicle"], "Whenever this Vehicle attacks, target creature that crewed it this turn explores. (Reveal the top card of your library. Put that card into your hand if it's a land. Otherwise, put a +1/+1 counter on that creature, then put the card back or put it into your graveyard.)\nCrew 1"),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Turtle Van", &["Artifact", "Vehicle"], "Whenever this Vehicle attacks, put a +1/+1 counter on target creature that crewed it this turn. Then if that creature is a Mutant, Ninja, or Turtle, double the number of +1/+1 counters on it.\nCrew 1 (Tap any number of creatures you control with total power 1 or more: This Vehicle becomes an artifact creature until end of turn.)"),
        Vec::<String>::new()
    );
}
