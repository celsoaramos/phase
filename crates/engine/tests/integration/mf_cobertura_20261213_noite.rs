//! Cartas da fila de cobertura do motor (sessão manual da noite de 13/12/2026).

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

// ---------------------------------------------------------------- Wrong Turn

const WRONG_TURN: &str = "Target opponent gains control of target creature. (If an attacking or blocking creature changes controllers, it's removed from combat.)";

fn wrong_turn_to(chosen: PlayerId) -> PlayerId {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let beast = scenario.add_creature(P1, "Beast", 4, 4).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Wrong Turn", true, WRONG_TURN)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_player(chosen)
        .target_objects(&[beast])
        .resolve();
    runner.state().objects[&beast].controller
}

#[test]
fn wrong_turn_hands_the_creature_to_the_chosen_opponent() {
    assert_eq!(wrong_turn_to(PlayerId(2)), PlayerId(2));
    assert_eq!(wrong_turn_to(P1), P1);
}

#[test]
fn wrong_turn_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Wrong Turn", &["Instant"], WRONG_TURN),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Jinxed Idol / Jinxed Ring

const JINXED_IDOL: &str = "At the beginning of your upkeep, this artifact deals 2 damage to you.\nSacrifice a creature: Target opponent gains control of this artifact.";
const JINXED_RING: &str = "Whenever a nontoken permanent is put into your graveyard from the battlefield, this artifact deals 1 damage to you.\nSacrifice a creature: Target opponent gains control of this artifact. (This effect lasts indefinitely.)";

/// Activates the "Sacrifice a creature" ability and returns (new controller,
/// whether the fodder was sacrificed).
fn jinxed_passes_to(oracle: &str, name: &str, chosen: PlayerId) -> (PlayerId, bool) {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let fodder = scenario.add_creature(P0, "Fodder", 1, 1).id();
    let jinx = scenario.add_artifact_from_oracle(P0, name, oracle).id();
    let mut runner = scenario.build();
    let idx = runner.state().objects[&jinx]
        .abilities
        .iter()
        .position(|a| format!("{a:?}").contains("Sacrifice"))
        .expect("the sacrifice ability");
    runner
        .activate(jinx, idx)
        .pay_with(&[fodder])
        .target_player(chosen)
        .resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    let gone = !state.battlefield.contains(&fodder);
    (state.objects[&jinx].controller, gone)
}

#[test]
fn jinxed_idol_and_ring_pass_to_the_chosen_opponent() {
    for (oracle, name) in [(JINXED_IDOL, "Jinxed Idol"), (JINXED_RING, "Jinxed Ring")] {
        assert_eq!(
            jinxed_passes_to(oracle, name, PlayerId(2)),
            (PlayerId(2), true),
            "{name}"
        );
        assert_eq!(jinxed_passes_to(oracle, name, P1), (P1, true), "{name}");
    }
}

#[test]
fn jinxed_idol_and_ring_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Jinxed Idol", &["Artifact"], JINXED_IDOL),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Jinxed Ring", &["Artifact"], JINXED_RING),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Zedruu / Bazaar Trader / Stiltzkin

const ZEDRUU: &str = "At the beginning of your upkeep, you gain X life and draw X cards, where X is the number of permanents you own that your opponents control.\n{U}{R}{W}: Target opponent gains control of target permanent you control.";
const BAZAAR_TRADER: &str =
    "{T}: Target player gains control of target artifact, creature, or land you control.";
const STILTZKIN: &str = "Lifelink\n{2}, {T}: Target opponent gains control of another target permanent you control. If they do, you draw a card.";

#[test]
fn zedruu_gives_a_permanent_to_the_chosen_opponent() {
    use engine::types::mana::ManaType;
    for chosen in [PlayerId(2), P1] {
        let mut scenario = GameScenario::new_n_player(3, 11);
        scenario.at_phase(Phase::PreCombatMain);
        let gift = scenario.add_creature(P0, "Gift", 1, 1).id();
        let zedruu = scenario
            .add_creature_from_oracle(P0, "Zedruu the Greathearted", 2, 4, ZEDRUU)
            .id();
        mana(
            &mut scenario,
            P0,
            &[ManaType::Blue, ManaType::Red, ManaType::White],
        );
        let mut runner = scenario.build();
        runner
            .activate(zedruu, 0)
            .target_player(chosen)
            .target_objects(&[gift])
            .resolve();
        runner.advance_until_stack_empty();
        assert_eq!(runner.state().objects[&gift].controller, chosen);
    }
}

/// Passes priority (declaring no attackers or blockers) until P0's upkeep in a
/// later turn has resolved its triggers.
fn pass_to_next_own_upkeep(runner: &mut GameRunner, from_turn: u32) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..400 {
        let state = runner.state();
        if state.turn_number > from_turn
            && state.active_player == P0
            && state.phase == Phase::Upkeep
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(state)
                .into_iter()
                .next()
                .expect("an action"),
        };
        runner.act(action).expect("the action is accepted");
    }
    panic!("did not reach P0's next upkeep");
}

#[test]
fn zedruu_upkeep_counts_permanents_you_own_that_opponents_control() {
    // P0 donates `given` of its permanents to P1 during its main phase; at its
    // next upkeep Zedruu gains that much life and draws that many cards.
    for given in [2usize, 0] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_library_top(P0, &["L1", "L2", "L3", "L4"]);
        scenario.with_library_top(P1, &["M1", "M2", "M3"]);
        scenario.add_creature_from_oracle(P0, "Zedruu the Greathearted", 2, 4, ZEDRUU);
        let gifts: Vec<_> = (0..given)
            .map(|i| scenario.add_creature(P0, &format!("Gift {i}"), 1, 1).id())
            .collect();
        let donations: Vec<_> = (0..given)
            .map(|_| {
                scenario
                    .add_spell_to_hand_from_oracle(
                        P0,
                        "Donate",
                        false,
                        "Target player gains control of target permanent you control.",
                    )
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        for (gift, spell) in gifts.iter().zip(&donations) {
            runner
                .cast(*spell)
                .free_cast()
                .target_objects(&[*gift])
                .target_player(P1)
                .resolve();
        }
        let life = runner.state().players[0].life;
        let hand = runner.state().players[0].hand.len();
        // Through P1's turn to P0's next upkeep, with nobody attacking.
        let turn = runner.state().turn_number;
        pass_to_next_own_upkeep(&mut runner, turn);
        let state = runner.state();
        assert_eq!(state.active_player, P0);
        assert_eq!(state.phase, Phase::Upkeep);
        // P0 also draws for its draw step only after the upkeep.
        assert_eq!(state.players[0].hand.len() - hand, given, "draws {given}");
        assert_eq!(state.players[0].life - life, given as i32, "gains {given}");
    }
}

#[test]
fn bazaar_trader_gives_the_permanent_to_the_chosen_player() {
    for chosen in [PlayerId(2), P1] {
        let mut scenario = GameScenario::new_n_player(3, 11);
        scenario.at_phase(Phase::PreCombatMain);
        let gift = scenario.add_creature(P0, "Gift", 1, 1).id();
        let trader = scenario
            .add_creature_from_oracle(P0, "Bazaar Trader", 1, 1, BAZAAR_TRADER)
            .id();
        let mut runner = scenario.build();
        runner
            .activate(trader, 0)
            .target_player(chosen)
            .target_objects(&[gift])
            .resolve();
        runner.advance_until_stack_empty();
        assert_eq!(runner.state().objects[&gift].controller, chosen);
    }
}

#[test]
fn stiltzkin_gives_another_permanent_and_draws() {
    use engine::types::mana::ManaType;
    for chosen in [PlayerId(2), P1] {
        let mut scenario = GameScenario::new_n_player(3, 11);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_library_top(P0, &["L1", "L2"]);
        let gift = scenario.add_creature(P0, "Gift", 1, 1).id();
        let moogle = scenario
            .add_creature_from_oracle(P0, "Stiltzkin, Moogle Merchant", 1, 2, STILTZKIN)
            .id();
        mana(
            &mut scenario,
            P0,
            &[ManaType::Colorless, ManaType::Colorless],
        );
        let mut runner = scenario.build();
        let hand = runner.state().players[0].hand.len();
        let idx = runner.state().objects[&moogle]
            .abilities
            .iter()
            .position(|a| format!("{a:?}").contains("GainControl"))
            .unwrap_or(0);
        runner
            .activate(moogle, idx)
            .target_player(chosen)
            .target_objects(&[gift])
            .resolve();
        runner.advance_until_stack_empty();
        let state = runner.state();
        assert_eq!(state.objects[&gift].controller, chosen);
        assert_eq!(
            state.objects[&moogle].controller, P0,
            "it gives ANOTHER permanent"
        );
        assert_eq!(state.players[0].hand.len() - hand, 1, "draws a card");
    }
}

#[test]
fn zedruu_bazaar_trader_stiltzkin_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Zedruu the Greathearted", &["Creature"], ZEDRUU),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Bazaar Trader", &["Creature"], BAZAAR_TRADER),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps_with_keywords(
            "Stiltzkin, Moogle Merchant",
            &["Creature"],
            &["Lifelink"],
            STILTZKIN
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Jinxed Choker / Witch Hunt

const JINXED_CHOKER: &str = "At the beginning of your end step, target opponent gains control of this artifact and puts a charge counter on it.\nAt the beginning of your upkeep, this artifact deals damage to you equal to the number of charge counters on it.\n{3}: Put a charge counter on this artifact or remove one from it.";
const WITCH_HUNT: &str = "Players can't gain life.\nAt the beginning of your upkeep, this enchantment deals 4 damage to you.\nAt the beginning of your end step, target opponent chosen at random gains control of this enchantment.";

#[test]
fn jinxed_choker_passes_at_end_step_with_a_charge_counter() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    let choker = scenario
        .add_artifact_from_oracle(P0, "Jinxed Choker", JINXED_CHOKER)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_end_step();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&choker].controller, P1);
    let charge: u32 = runner.state().objects[&choker]
        .counters
        .iter()
        .filter(|(k, _)| format!("{k:?}").to_lowercase().contains("charge"))
        .map(|(_, n)| *n)
        .sum();
    assert_eq!(charge, 1);
}

#[test]
fn witch_hunt_passes_to_an_opponent_at_end_step() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    let hunt = scenario
        .add_enchantment_from_oracle(P0, "Witch Hunt", WITCH_HUNT)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_end_step();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&hunt].controller, P1);
}

#[test]
fn jinxed_choker_and_witch_hunt_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Jinxed Choker", &["Artifact"], JINXED_CHOKER),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Witch Hunt", &["Enchantment"], WITCH_HUNT),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Chandra, Flame's Fury

const CHANDRA_FLAMES_FURY: &str = "[+1]: Chandra deals 2 damage to any target.\n[−2]: Chandra deals 4 damage to target creature and 2 damage to that creature's controller.\n[−8]: Chandra deals 10 damage to target player and each creature that player controls.";

#[test]
fn chandra_flames_fury_minus_two_hits_the_creature_and_its_controller() {
    for (owner, other) in [(P1, P0), (P0, P1)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let chandra = scenario
            .add_planeswalker_from_oracle(
                P0,
                "Chandra, Flame's Fury",
                "Chandra",
                4,
                CHANDRA_FLAMES_FURY,
            )
            .id();
        let beast = scenario.add_creature(owner, "Beast", 3, 5).id();
        let mut runner = scenario.build();
        runner
            .activate(chandra, 1)
            .target_objects(&[beast])
            .resolve();
        runner.advance_until_stack_empty();
        let state = runner.state();
        assert_eq!(state.objects[&beast].damage_marked, 4);
        assert_eq!(
            state.players[owner.0 as usize].life, 18,
            "its controller takes 2"
        );
        assert_eq!(state.players[other.0 as usize].life, 20);
    }
}

#[test]
fn chandra_flames_fury_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Chandra, Flame's Fury",
            &["Legendary", "Planeswalker", "Chandra"],
            CHANDRA_FLAMES_FURY
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Chandra's Flame Wave

const CHANDRAS_FLAME_WAVE: &str = "Chandra's Flame Wave deals 2 damage to target player and each creature that player controls. Search your library and/or graveyard for a card named Chandra, Flame's Fury, reveal it, and put it into your hand. If you search your library this way, shuffle.";

#[test]
fn chandras_flame_wave_hits_the_player_and_only_their_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let theirs = scenario.add_creature(P1, "Theirs", 2, 2).id();
    let mine = scenario.add_creature(P0, "Mine", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Chandra's Flame Wave", false, CHANDRAS_FLAME_WAVE)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).free_cast().target_player(P1).resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.players[1].life, 18);
    assert_eq!(state.players[0].life, 20);
    assert!(!state.battlefield.contains(&theirs), "their 2/2 dies");
    assert!(state.battlefield.contains(&mine), "mine is spared");
}

#[test]
fn chandras_flame_wave_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Chandra's Flame Wave", &["Sorcery"], CHANDRAS_FLAME_WAVE),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Inventive Wingsmith

const INVENTIVE_WINGSMITH: &str = "At the beginning of your end step, if you haven't cast a spell from your hand this turn and this creature doesn't have a flying counter on it, put a flying counter on it.";

fn wingsmith_flying_counters(cast_from_hand: bool) -> u32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    let smith = scenario
        .add_creature_from_oracle(P0, "Inventive Wingsmith", 2, 3, INVENTIVE_WINGSMITH)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Probe", false, "You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    if cast_from_hand {
        runner.cast(spell).free_cast().resolve();
    }
    runner.advance_to_end_step();
    runner.advance_until_stack_empty();
    runner.state().objects[&smith]
        .counters
        .iter()
        .filter(|(k, _)| format!("{k:?}").to_lowercase().contains("flying"))
        .map(|(_, n)| *n)
        .sum()
}

#[test]
fn inventive_wingsmith_gets_flying_only_without_a_spell_from_hand() {
    assert_eq!(wingsmith_flying_counters(false), 1);
    assert_eq!(wingsmith_flying_counters(true), 0);
}

#[test]
fn inventive_wingsmith_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Inventive Wingsmith", &["Creature"], INVENTIVE_WINGSMITH),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Phyrexian Devourer

const PHYREXIAN_DEVOURER: &str = "When this creature's power is 7 or greater, sacrifice it.\nExile the top card of your library: Put X +1/+1 counters on this creature, where X is the exiled card's mana value.";

fn devourer_after(top_costs: &[u32]) -> (bool, i32) {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let devourer = scenario
        .add_creature_from_oracle(P0, "Phyrexian Devourer", 1, 1, PHYREXIAN_DEVOURER)
        .id();
    // The first cost is the top card (added last).
    for (i, cost) in top_costs.iter().enumerate().rev() {
        scenario
            .add_spell_to_library_top(P0, &format!("Top {i}"), false)
            .with_mana_cost(ManaCost::generic(*cost));
    }
    let mut runner = scenario.build();
    for _ in top_costs {
        if !runner.state().battlefield.contains(&devourer) {
            break;
        }
        runner.activate(devourer, 0).resolve();
        runner.advance_until_stack_empty();
    }
    let state = runner.state();
    let alive = state.battlefield.contains(&devourer);
    let power = state.objects[&devourer].power.unwrap_or_default();
    (alive, power)
}

#[test]
fn phyrexian_devourer_grows_by_the_exiled_mana_value_and_dies_at_seven() {
    assert_eq!(devourer_after(&[3]), (true, 4));
    let (alive, _) = devourer_after(&[3, 3]);
    assert!(!alive, "at power 7 it sacrifices itself");
}

#[test]
fn phyrexian_devourer_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Phyrexian Devourer",
            &["Artifact", "Creature"],
            PHYREXIAN_DEVOURER
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------- Treacherous Pit-Dweller

const PIT_DWELLER: &str = "When this creature enters from a graveyard, target opponent gains control of it.\nUndying (When this creature dies, if it had no +1/+1 counters on it, return it to the battlefield under its owner's control with a +1/+1 counter on it.)";

#[test]
fn treacherous_pit_dweller_returns_by_undying_to_the_opponent() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dweller = scenario
        .add_creature_from_oracle(P0, "Treacherous Pit-Dweller", 4, 3, PIT_DWELLER)
        .id();
    let bolt = scenario.add_bolt_to_hand(P0);
    let mut runner = scenario.build();
    runner
        .cast(bolt)
        .free_cast()
        .target_objects(&[dweller])
        .resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let state = runner.state();
    let back = state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name == "Treacherous Pit-Dweller")
        .expect("undying returns it");
    assert_eq!(
        state.objects[&back].controller, P1,
        "the opponent controls it"
    );
    assert_eq!(state.objects[&back].owner, P0);
}

#[test]
fn treacherous_pit_dweller_stays_when_cast_from_hand() {
    // Entering from anywhere but a graveyard does not trigger.
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let dweller = scenario
        .add_creature_to_hand_from_oracle(P0, "Treacherous Pit-Dweller", 4, 3, PIT_DWELLER)
        .id();
    let mut runner = scenario.build();
    runner.cast(dweller).free_cast().resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&dweller].controller, P0);
}

// ---------------------------------------------------------------- Iroh, Tea Master

const IROH: &str = "When Iroh enters, create a Food token.\nAt the beginning of combat on your turn, you may have target opponent gain control of target permanent you control. When you do, create a 1/1 white Ally creature token. Put a +1/+1 counter on that token for each permanent you own that your opponents control.";

#[test]
fn iroh_accepted_gives_the_permanent_and_makes_a_grown_ally() {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Iroh, Tea Master", 2, 2, IROH);
    let gift = scenario.add_creature(P0, "Gift", 1, 1).id();
    let mut runner = scenario.build();
    runner.advance_to_phase(Phase::BeginCombat);
    let mut wants = vec![TargetRef::Player(P1), TargetRef::Object(gift)].into_iter();
    for _ in 0..40 {
        let wf = runner.state().waiting_for.clone();
        let action = match wf {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: wants.next(),
                }
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .unwrap(),
        };
        runner.act(action).expect("accepted");
    }
    let state = runner.state();
    assert_eq!(state.objects[&gift].controller, P1);
    let ally = state
        .battlefield
        .iter()
        .copied()
        .find(|id| state.objects[id].name.contains("Ally") && state.objects[id].controller == P0)
        .expect("an Ally token");
    assert_eq!(
        state.objects[&ally].power,
        Some(2),
        "one +1/+1 counter for the gift"
    );
}

// ---------------------------------------------------------------- Chandra, Pyrogenius

const CHANDRA_PYROGENIUS: &str = "[+2]: Chandra deals 2 damage to each opponent.\n[−3]: Chandra deals 4 damage to target creature.\n[−10]: Chandra deals 6 damage to target player or planeswalker and each creature that player or that planeswalker's controller controls.";

#[test]
fn chandra_pyrogenius_plus_two_hits_each_opponent() {
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let chandra = scenario
        .add_planeswalker_from_oracle(P0, "Chandra, Pyrogenius", "Chandra", 5, CHANDRA_PYROGENIUS)
        .id();
    let mut runner = scenario.build();
    runner.activate(chandra, 0).resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.players[0].life, 20);
    assert_eq!(state.players[1].life, 18);
    assert_eq!(state.players[2].life, 18);
}

#[test]
fn chandra_pyrogenius_ultimate_hits_the_player_and_their_creatures() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let chandra = scenario
        .add_planeswalker_from_oracle(P0, "Chandra, Pyrogenius", "Chandra", 10, CHANDRA_PYROGENIUS)
        .id();
    let theirs = scenario.add_creature(P1, "Theirs", 5, 5).id();
    let mine = scenario.add_creature(P0, "Mine", 5, 5).id();
    let mut runner = scenario.build();
    runner.activate(chandra, 2).target_player(P1).resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.players[1].life, 14);
    assert!(!state.battlefield.contains(&theirs));
    assert!(state.battlefield.contains(&mine));
}

#[test]
fn second_batch_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Treacherous Pit-Dweller",
            &["Creature"],
            &["Undying"],
            PIT_DWELLER
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Iroh, Tea Master", &["Legendary", "Creature"], IROH),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Chandra, Pyrogenius",
            &["Legendary", "Planeswalker", "Chandra"],
            CHANDRA_PYROGENIUS
        ),
        Vec::<String>::new()
    );
}
