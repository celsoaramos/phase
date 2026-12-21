//! Cobertura (MEC, bloco mec16): cartas da fila jogadas pelo motor.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

/// Cast `spell` (P0, free) and answer every prompt until the stack is empty:
/// each voter casts the vote `votes` gives it, and any other prompt takes the
/// first legal answer.
fn cast_and_vote(
    runner: &mut GameRunner,
    spell: ObjectId,
    votes: &[(engine::types::player::PlayerId, &str)],
) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the spell is cast");
    for _ in 0..60 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::VoteChoice { player, .. } => {
                let (_, choice) = votes
                    .iter()
                    .find(|(voter, _)| voter == player)
                    .unwrap_or_else(|| panic!("no vote scripted for {player:?}"));
                GameAction::ChooseOption {
                    choice: choice.to_string(),
                }
            }
            // CR 601.2c: each target slot takes its first legal target.
            WaitingFor::TargetSelection { target_slots, .. } => GameAction::SelectTargets {
                targets: target_slots
                    .iter()
                    .filter_map(|slot| slot.legal_targets.first().cloned())
                    .collect(),
            },
            // CR 701.23a: a search finds every card it can.
            WaitingFor::SearchChoice { cards, count, .. } => GameAction::SelectCards {
                cards: cards.iter().take(*count).copied().collect(),
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("legal action");
    }
}

const LIEUTENANTS: &str = "Council's dilemma \u{2014} When this creature enters, starting with you, each player votes for strength or numbers. Put a +1/+1 counter on this creature for each strength vote and create a 1/1 white Soldier creature token for each numbers vote.";

/// P0 casts Lieutenants of the Guard; P0 and P1 vote. Returns the
/// Lieutenants' +1/+1 counters and the number of Soldier tokens P0 controls.
fn lieutenants(p0_vote: &str, p1_vote: &str) -> (u32, usize) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let lieutenants = sc
        .add_creature_to_hand(P0, "Lieutenants of the Guard", 2, 2)
        .with_subtypes(vec!["Human", "Soldier"])
        .from_oracle_text(LIEUTENANTS)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    cast_and_vote(&mut runner, lieutenants, &[(P0, p0_vote), (P1, p1_vote)]);
    let state = runner.state();
    let counters = state.objects[&lieutenants]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let soldiers = state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[id];
            obj.controller == P0 && obj.is_token && obj.name == "Soldier"
        })
        .count();
    (counters, soldiers)
}

/// CR 701.38a + CR 122.1 + CR 111.1: "Put a +1/+1 counter on this creature for
/// each strength vote and create a 1/1 white Soldier creature token for each
/// numbers vote." One vote each gives one counter and one Soldier.
#[test]
fn lieutenants_of_the_guard() {
    assert_eq!(lieutenants("strength", "numbers"), (1, 1));
    // Control: two strength votes give two counters and no Soldier.
    assert_eq!(lieutenants("strength", "strength"), (2, 0));
}

const TRAVEL: &str = "Council's dilemma \u{2014} Starting with you, each player votes for Redhorn Pass or Mines of Moria. For each Redhorn Pass vote, search your library for a basic land card and put it onto the battlefield tapped. If you search your library this way, shuffle. For each Mines of Moria vote, return a card from your graveyard to your hand.\nExile Travel Through Caradhras.";

/// What Travel Through Caradhras left behind.
#[derive(Debug, PartialEq, Eq)]
struct TravelOutcome {
    forest: Zone,
    forest_tapped: bool,
    old_card: Zone,
    travel: Zone,
}

/// P0 casts Travel Through Caradhras with one basic Forest in the library and
/// one card in the graveyard; P0 and P1 vote.
fn travel(p0_vote: &str, p1_vote: &str) -> TravelOutcome {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let forest = sc.add_land_to_library_top(P0, "Forest").id();
    let old_card = sc.add_spell_to_graveyard(P0, "Old Spell", false).id();
    let travel = sc
        .add_spell_to_hand(P0, "Travel Through Caradhras", false)
        .from_oracle_text(TRAVEL)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&forest).unwrap();
        obj.card_types.supertypes.push(Supertype::Basic);
        obj.base_card_types.supertypes.push(Supertype::Basic);
    }
    cast_and_vote(&mut runner, travel, &[(P0, p0_vote), (P1, p1_vote)]);
    let state = runner.state();
    TravelOutcome {
        forest: state.objects[&forest].zone,
        forest_tapped: state.objects[&forest].tapped,
        old_card: state.objects[&old_card].zone,
        travel: state.objects[&travel].zone,
    }
}

/// CR 701.38a + CR 701.23a: "For each Redhorn Pass vote, search your library
/// for a basic land card and put it onto the battlefield tapped. … For each
/// Mines of Moria vote, return a card from your graveyard to your hand."
/// One vote each puts the Forest onto the battlefield tapped and returns the
/// graveyard card; the spell exiles itself.
#[test]
fn travel_through_caradhras() {
    assert_eq!(
        travel("redhorn pass", "mines of moria"),
        TravelOutcome {
            forest: Zone::Battlefield,
            forest_tapped: true,
            old_card: Zone::Hand,
            travel: Zone::Exile,
        }
    );
    // Control: two Mines of Moria votes search nothing.
    assert_eq!(
        travel("mines of moria", "mines of moria"),
        TravelOutcome {
            forest: Zone::Library,
            forest_tapped: false,
            old_card: Zone::Hand,
            travel: Zone::Exile,
        }
    );
}

const SPLIT_DECISION: &str = "Will of the council \u{2014} Choose target instant or sorcery spell. Starting with you, each player votes for denial or duplication. If denial gets more votes, counter the spell. If duplication gets more votes or the vote is tied, copy the spell. You may choose new targets for the copy.";

/// P0 casts a "You gain 3 life." instant, then Split Decision targeting it;
/// P0 and P1 vote. Returns P0's life and the zone of the life-gain spell.
fn cast_split_decision(p0_vote: &str, p1_vote: &str) -> (i32, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let salve = sc
        .add_spell_to_hand_from_oracle(P0, "Healing Salve", true, "You gain 3 life.")
        .with_mana_cost(free())
        .id();
    let split = sc
        .add_spell_to_hand_from_oracle(P0, "Split Decision", true, SPLIT_DECISION)
        .with_mana_cost(free())
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&salve].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: salve,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("the life-gain spell is cast");
    cast_and_vote(&mut runner, split, &[(P0, p0_vote), (P1, p1_vote)]);
    let state = runner.state();
    (state.players[0].life, state.objects[&salve].zone)
}

/// CR 701.38a + CR 701.6a + CR 707.10: "If denial gets more votes, counter the
/// spell. If duplication gets more votes or the vote is tied, copy the spell."
/// Two denial votes counter the targeted spell; a tied vote copies it, so the
/// life gain happens twice.
#[test]
fn split_decision() {
    assert_eq!(
        cast_split_decision("denial", "denial"),
        (20, Zone::Graveyard)
    );
    // Control: a tie copies the spell — the copy and the original each gain 3.
    assert_eq!(
        cast_split_decision("denial", "duplication"),
        (26, Zone::Graveyard)
    );
}
