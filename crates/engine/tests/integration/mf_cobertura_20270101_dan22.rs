//! Custos declarados antes de pagar: o que ainda não foi pago conta na oferta seguinte.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

/// Joga até `done`, sem atacar nem bloquear, com respostas próprias para os outros pedidos.
fn play_until(
    runner: &mut GameRunner,
    done: impl Fn(&GameRunner) -> bool,
    mut answer: impl FnMut(&GameRunner) -> Option<GameAction>,
) {
    for _ in 0..400 {
        if done(runner) {
            return;
        }
        let action = answer(runner).unwrap_or_else(|| match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        });
        runner.act(action).expect("legal");
    }
    panic!("never got there");
}

fn quiet(runner: &GameRunner) -> bool {
    matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && runner.state().stack.is_empty()
}

fn settle(runner: &mut GameRunner, answer: impl FnMut(&GameRunner) -> Option<GameAction>) {
    play_until(runner, quiet, answer);
}

fn libraries(scenario: &mut GameScenario, players: &[PlayerId]) {
    for player in players {
        for index in 0..12 {
            scenario.add_card_to_library_top(*player, &format!("Quiet Card {index}"));
        }
    }
}

fn offered(runner: &GameRunner, wanted: impl Fn(&GameAction) -> bool) -> Option<GameAction> {
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(wanted)
}

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts");
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn activate(runner: &mut GameRunner, source: ObjectId, index: usize) -> bool {
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok()
}

/// Conjura `text` com `lands` Montanhas, aceita até `wanted` custos opcionais e devolve quantos
/// foram oferecidos e aceitos e quantas Montanhas ficaram viradas.
fn cast_taking(
    keyword: &str,
    text: &str,
    cost: ManaCost,
    free: bool,
    lands: usize,
    wanted: usize,
) -> (usize, usize, usize) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P1, P2]);
    let mut card = if free {
        scenario.add_spell_to_library_top(P0, "Offered Word", true)
    } else {
        scenario.add_spell_to_hand(P0, "Offered Word", true)
    };
    let spell = card
        .from_oracle_text_with_keywords(&[keyword], text)
        .with_mana_cost(cost)
        .id();
    let gift = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Found Word",
            false,
            "Exile the top card of your library. You may cast it without paying its mana cost.",
        )
        .id();
    let mountains: Vec<ObjectId> = (0..lands)
        .map(|_| scenario.add_basic_land(P0, ManaColor::Red))
        .collect();
    for player in [P0, P1, P2] {
        for _ in 0..4 {
            scenario.add_vanilla(player, 1, 9);
        }
    }
    let mut runner = scenario.build();
    cast(&mut runner, if free { gift } else { spell });
    let (mut offers, mut accepted) = (0, 0);
    for _ in 0..120 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => {
                offers += 1;
                let take = accepted < wanted;
                accepted += usize::from(take);
                GameAction::DecideOptionalCost {
                    index: usize::from(!take),
                }
            }
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 0 },
            WaitingFor::Priority { .. } if quiet(&runner) => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => offered(&runner, |action| !matches!(action, GameAction::CancelCast))
                .expect("an answer"),
        };
        runner.act(action).expect("legal");
    }
    assert!(
        quiet(&runner),
        "{:?}",
        runner.state().waiting_for.variant_name()
    );
    assert!(
        matches!(zone(&runner, spell), Zone::Graveyard | Zone::Battlefield),
        "{:?}",
        zone(&runner, spell)
    );
    let tapped = mountains
        .iter()
        .filter(|id| runner.state().objects[id].tapped)
        .count();
    (offers, accepted, tapped)
}

fn red(generic: u32, pips: usize, x: bool) -> ManaCost {
    let mut shards = vec![ManaCostShard::Red; pips];
    if x {
        shards.insert(0, ManaCostShard::X);
    }
    ManaCost::Cost { shards, generic }
}

const COMET: &str = "Multikicker {1}\nChoose any target, then choose another target for each time this spell was kicked. Comet Storm deals X damage to each of them.";

/// CR 601.2b + CR 601.2h: numa mágica com alvos, todo multikicker é declarado antes de ser pago;
/// o próximo só é oferecido se a mana der para todos juntos, pelo custo normal ou de graça.
#[test]
fn a_targeted_multikicker_is_offered_only_while_the_mana_lasts() {
    for (free, lands, most) in [(false, 2, 0), (false, 5, 3), (true, 0, 0), (true, 3, 3)] {
        let base = if free { 0 } else { 2 };
        for wanted in [0, 1, 50] {
            let taken = wanted.min(most);
            let offers = if taken < most { taken + 1 } else { most };
            assert_eq!(
                cast_taking("multikicker", COMET, red(0, 2, true), free, lands, wanted),
                (offers, taken, base + taken),
                "{free} {lands} {wanted}"
            );
        }
    }
}

/// O controle sem alvo e o replicar, que já somavam cada pagamento.
#[test]
fn untargeted_multikicker_and_replicate_stop_at_the_mana_too() {
    for (keyword, text) in [
        (
            "multikicker",
            "Multikicker {1}\nYou gain 1 life for each time this spell was kicked.",
        ),
        (
            "replicate",
            "Replicate {1}\nThis spell deals 1 damage to target creature.",
        ),
    ] {
        for wanted in [0, 1, 50] {
            let (_, taken, tapped) = cast_taking(keyword, text, red(0, 1, false), false, 4, wanted);
            assert_eq!(
                (taken, tapped),
                (wanted.min(3), 1 + wanted.min(3)),
                "{keyword}"
            );
        }
    }
}

/// CR 702.33b: dois kickers independentes numa mágica com alvo também são pagos juntos.
#[test]
fn two_kickers_of_a_targeted_spell_are_judged_together() {
    let text = "Kicker {1} and/or {2}\nThis spell deals 1 damage to target creature.";
    for (lands, taken, tapped) in [(1, 0, 1), (2, 1, 2), (3, 1, 2), (4, 2, 4)] {
        let (_, accepted, spent) = cast_taking("kicker", text, red(0, 1, false), false, lands, 50);
        assert_eq!((accepted, spent), (taken, tapped), "{lands}");
    }
}
