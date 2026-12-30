//! Cobertura MagicFinder, faixa C (mec24), cartas jogadas pelo motor.
//!
//! - **Axebane Ferox**: "Ward—Collect evidence 4." O custo do ward é coletar
//!   evidência: quem mirou exila do próprio cemitério cartas com valor de
//!   mana total 4 ou mais, ou a mágica é anulada (CR 702.21a, CR 701.59a,
//!   CR 701.59b, CR 118.12).
//! - **Ruthless Radrat**: "Squad—Exile four cards from your graveyard." O
//!   Squad passa a guardar `AbilityCost`; cada pagamento exila quatro cartas
//!   do cemitério e cria uma cópia (CR 702.157a, CR 601.2f).
//! - **Exquisite Archangel** e **The Golden Throne**: "If you would lose the
//!   game, instead …". A derrota (por ação de estado ou por efeito) passa pelo
//!   pipeline de substituição; a substituição troca a derrota pelo efeito
//!   (CR 104.3, CR 614.1a, CR 614.6) e, com as duas, o jogador escolhe qual
//!   aplica (CR 616.1).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CollectEvidenceResume, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{Keyword, WardCost};
use engine::types::mana::parse_mtgjson_mana_cost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const AXEBANE_FEROX: &str = "Deathtouch, haste\nWard\u{2014}Collect evidence 4. (Whenever this creature becomes the target of a spell or ability an opponent controls, counter it unless that player exiles cards with total mana value 4 or greater from their graveyard.)";

/// P1's main phase: P0 controls Axebane Ferox, P1 holds a destroy spell and
/// has graveyard cards of mana value `graveyard_values`.
fn ferox_board(graveyard_values: &[&str]) -> (GameRunner, ObjectId, ObjectId, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Forest", "Forest", "Forest"]);
    scenario.with_library_top(P1, &["Swamp", "Swamp", "Swamp"]);
    let ferox = scenario
        .add_creature_from_oracle(P0, "Axebane Ferox", 4, 4, AXEBANE_FEROX)
        .with_subtypes(vec!["Beast"])
        .with_mana_cost(parse_mtgjson_mana_cost("{2}{G}{G}"))
        .id();
    let destroy = scenario
        .add_spell_to_hand_from_oracle(P1, "Destroy Spell", true, "Destroy target creature.")
        .id();
    let evidence: Vec<ObjectId> = graveyard_values
        .iter()
        .enumerate()
        .map(|(i, cost)| {
            scenario
                .add_spell_to_graveyard(P1, &format!("Old Spell {i}"), true)
                .with_mana_cost(parse_mtgjson_mana_cost(cost))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    (runner, ferox, destroy, evidence)
}

/// CR 702.21a + CR 701.59a + CR 118.12: the targeting opponent pays the ward
/// by exiling graveyard cards worth 4 mana value; the destroy spell then
/// resolves.
#[test]
fn axebane_ferox_ward_is_paid_by_collecting_evidence() {
    let (mut runner, ferox, destroy, evidence) = ferox_board(&["{1}{B}", "{2}", "{R}"]);
    assert!(runner.state().objects[&ferox]
        .keywords
        .contains(&Keyword::Ward(WardCost::CollectEvidence(4))));
    runner.cast(destroy).target_objects(&[ferox]).commit();
    runner.advance_until_stack_empty();

    let WaitingFor::UnlessPayment { player, .. } = &runner.state().waiting_for else {
        panic!(
            "ward asks the targeting opponent: {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(*player, P1);
    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("the opponent chooses to collect evidence");
    let WaitingFor::CollectEvidenceChoice {
        player,
        minimum_mana_value,
        cards,
        resume,
    } = runner.state().waiting_for.clone()
    else {
        panic!("the evidence is chosen: {:?}", runner.state().waiting_for);
    };
    assert_eq!((player, minimum_mana_value), (P1, 4));
    assert!(matches!(
        *resume,
        CollectEvidenceResume::UnlessPayment { .. }
    ));
    assert_eq!(cards.len(), 3, "only P1's own graveyard is evidence");
    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![evidence[2]],
            })
            .is_err(),
        "a mana value of 1 is not enough evidence"
    );
    runner
        .act(GameAction::SelectCards {
            cards: vec![evidence[0], evidence[1]],
        })
        .expect("mana value 2 + 2 pays collect evidence 4");
    runner.advance_until_stack_empty();

    assert_eq!(runner.state().objects[&evidence[0]].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&evidence[1]].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&evidence[2]].zone, Zone::Graveyard);
    assert_eq!(
        runner.state().objects[&ferox].zone,
        Zone::Graveyard,
        "the ward was paid, so the destroy spell resolves"
    );
}

/// Control (CR 701.59b): with only mana value 3 in the graveyard the opponent
/// can't collect evidence 4, so the ward counters the destroy spell.
#[test]
fn axebane_ferox_ward_counters_without_enough_evidence() {
    let (mut runner, ferox, destroy, evidence) = ferox_board(&["{1}{B}", "{R}"]);
    runner.cast(destroy).target_objects(&[ferox]).commit();
    runner.advance_until_stack_empty();
    if matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { .. }) {
        runner
            .act(GameAction::PayUnlessCost { pay: true })
            .expect("choosing to pay an unpayable ward falls through");
        runner.advance_until_stack_empty();
    }
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::CollectEvidenceChoice { .. }
        ),
        "no evidence prompt when the graveyard can't reach 4"
    );
    assert_eq!(runner.state().objects[&ferox].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&destroy].zone, Zone::Graveyard);
    for card in evidence {
        assert_eq!(runner.state().objects[&card].zone, Zone::Graveyard);
    }
}

const RUTHLESS_RADRAT: &str = "Squad\u{2014}Exile four cards from your graveyard. (As an additional cost to cast this spell, you may pay its squad cost any number of times. When this creature enters, create that many tokens that are copies of it.)\nMenace (This creature can't be blocked except by two or more creatures.)";

/// Cast Ruthless Radrat ({1}{B}{B}) with `graveyard` cards in P0's graveyard,
/// answering "pay" to every squad prompt and choosing the first offered cards
/// to exile. Returns (Radrats on the battlefield, squad prompts, cards left in
/// the graveyard).
fn radrat_paying_every_squad(graveyard: usize) -> (usize, usize, usize) {
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Swamp", "Swamp", "Swamp"]);
    sc.with_library_top(P1, &["Swamp", "Swamp", "Swamp"]);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    for i in 0..graveyard {
        sc.add_spell_to_graveyard(P0, &format!("Spent Spell {i}"), true);
    }
    let radrat = sc
        .add_creature_to_hand(P0, "Ruthless Radrat", 2, 2)
        .with_subtypes(vec!["Rat", "Mutant"])
        .with_mana_cost(parse_mtgjson_mana_cost("{1}{B}{B}"))
        .from_oracle_text_with_keywords(&["Menace", "Squad"], RUTHLESS_RADRAT)
        .id();
    let mut r = sc.build();
    let card_id = r.state().objects[&radrat].card_id;
    r.act(GameAction::CastSpell {
        object_id: radrat,
        card_id,
        targets: vec![],
        payment_mode: CastPaymentMode::Auto,
    })
    .expect("Ruthless Radrat is castable");
    let mut prompts = 0;
    for _ in 0..24 {
        match r.state().waiting_for.clone() {
            WaitingFor::OptionalCostChoice { .. } => {
                prompts += 1;
                r.act(GameAction::DecideOptionalCost { index: 0 })
                    .expect("an offered squad payment must be payable");
            }
            WaitingFor::PayCost { choices, count, .. } => {
                r.act(GameAction::SelectCards {
                    cards: choices.into_iter().take(count).collect(),
                })
                .expect("the squad exile is paid");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt while casting: {other:?}"),
        }
    }
    r.advance_until_stack_empty();
    let radrats = r
        .battlefield_names()
        .iter()
        .filter(|n| *n == "Ruthless Radrat")
        .count();
    let left = r.state().players[0].graveyard.len();
    (radrats, prompts, left)
}

/// CR 702.157a + CR 601.2f + CR 601.2h: Ruthless Radrat's squad cost is
/// "Exile four cards from your graveyard", paid once per declaration. With nine
/// cards it is paid twice (eight exiled), and two token copies enter.
#[test]
fn ruthless_radrat_squad_exiles_four_cards_per_copy() {
    let (radrats, prompts, left) = radrat_paying_every_squad(9);
    assert_eq!(prompts, 2, "a third payment needs four more cards");
    assert_eq!(left, 1, "eight cards exiled for two squad payments");
    assert_eq!(radrats, 3, "the Radrat and two token copies");
}

/// Control (CR 601.2f): with three cards in the graveyard the squad cost can't
/// be paid even once, so it isn't offered and the Radrat enters alone.
#[test]
fn ruthless_radrat_squad_needs_four_cards() {
    assert_eq!(radrat_paying_every_squad(3), (1, 0, 3));
}

const EXQUISITE_ARCHANGEL: &str = "Flying\nIf you would lose the game, instead exile this creature and your life total becomes equal to your starting life total.";
const GOLDEN_THRONE: &str = "Arcane Life-support \u{2014} If you would lose the game, instead exile The Golden Throne and your life total becomes 1.\nA Thousand Souls Die Every Day \u{2014} {T}, Sacrifice a creature: Add three mana in any combination of colors.";

fn add_archangel(sc: &mut GameScenario, controller: engine::types::player::PlayerId) -> ObjectId {
    sc.add_creature(controller, "Exquisite Archangel", 5, 5)
        .with_subtypes(vec!["Angel"])
        .with_mana_cost(parse_mtgjson_mana_cost("{5}{W}{W}"))
        .from_oracle_text_with_keywords(&["Flying"], EXQUISITE_ARCHANGEL)
        .id()
}

fn add_throne(sc: &mut GameScenario, controller: engine::types::player::PlayerId) -> ObjectId {
    sc.add_artifact_from_oracle(controller, "The Golden Throne", GOLDEN_THRONE)
        .id()
}

fn loss_board() -> GameScenario {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Swamp", "Swamp", "Swamp"]);
    sc.with_library_top(P1, &["Swamp", "Swamp", "Swamp"]);
    sc
}

fn run_sba(r: &mut GameRunner) {
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(r.state_mut(), &mut events);
}

/// CR 104.3b + CR 614.6: at 0 life its controller would lose; instead the
/// Archangel is exiled and the life total becomes the starting life total.
#[test]
fn exquisite_archangel_replaces_a_zero_life_loss() {
    let mut sc = loss_board();
    let angel = add_archangel(&mut sc, P0);
    let mut r = sc.build();
    let starting = r.state().format_config.starting_life;
    r.state_mut().players[0].life = 0;
    run_sba(&mut r);

    assert!(!r.state().players[0].is_eliminated, "the loss is replaced");
    assert_eq!(r.state().players[0].life, starting);
    assert_eq!(r.state().objects[&angel].zone, Zone::Exile);
    assert!(!matches!(
        r.state().waiting_for,
        WaitingFor::GameOver { .. }
    ));
}

/// Control (CR 614.1a, "If YOU would lose"): the opponent's Archangel doesn't
/// save P0, and it stays on the battlefield.
#[test]
fn exquisite_archangel_only_replaces_its_controllers_loss() {
    let mut sc = loss_board();
    let angel = add_archangel(&mut sc, P1);
    let mut r = sc.build();
    r.state_mut().players[0].life = 0;
    run_sba(&mut r);

    assert!(r.state().players[0].is_eliminated, "P0 still loses");
    assert_eq!(r.state().objects[&angel].zone, Zone::Battlefield);
}

/// CR 104.3e + CR 614.6: an effect-stated loss ("You lose the game.") is
/// replaced too: The Golden Throne is exiled and its controller's life total
/// becomes 1.
#[test]
fn the_golden_throne_replaces_a_lose_the_game_effect() {
    let mut sc = loss_board();
    let throne = add_throne(&mut sc, P0);
    let doom = sc
        .add_spell_to_hand_from_oracle(P0, "Test Doom", true, "You lose the game.")
        .id();
    let mut r = sc.build();
    r.state_mut().players[0].life = 15;
    r.cast(doom).resolve();

    assert!(!r.state().players[0].is_eliminated, "the loss is replaced");
    assert_eq!(r.state().players[0].life, 1);
    assert_eq!(r.state().objects[&throne].zone, Zone::Exile);
}

/// CR 616.1: with both replacements the losing player chooses which one
/// applies. Choosing the Throne exiles it and sets life to 1; the Archangel
/// stays to replace a later loss.
#[test]
fn losing_player_chooses_between_archangel_and_throne() {
    let mut sc = loss_board();
    let angel = add_archangel(&mut sc, P0);
    let throne = add_throne(&mut sc, P0);
    let mut r = sc.build();
    r.state_mut().players[0].life = 0;
    run_sba(&mut r);

    let WaitingFor::ReplacementChoice {
        player,
        candidate_count,
        ..
    } = r.state().waiting_for.clone()
    else {
        panic!(
            "expected a replacement choice, got {:?}",
            r.state().waiting_for
        );
    };
    assert_eq!(player, P0);
    assert_eq!(candidate_count, 2);
    let throne_index = r
        .state()
        .pending_replacement
        .as_ref()
        .expect("pending loss")
        .candidates
        .iter()
        .position(|c| c.source == throne)
        .expect("the Throne is a candidate");
    r.act(GameAction::ChooseReplacement {
        index: throne_index,
    })
    .expect("choice accepted");
    run_sba(&mut r);

    assert!(!r.state().players[0].is_eliminated);
    assert_eq!(r.state().players[0].life, 1);
    assert_eq!(r.state().objects[&throne].zone, Zone::Exile);
    assert_eq!(r.state().objects[&angel].zone, Zone::Battlefield);
}
