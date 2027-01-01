//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 41: a peça "o jogador
//! ativa uma habilidade de mana de cada terreno que controla", a perda da mana
//! não gasta e "a mana perdida desta forma", jogadas pelo motor com o texto
//! Oracle verbatim (Drain Power e Pygmy Hippo).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, ManaChoice, ManaChoicePrompt, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

use engine::types::attack_target::AttackTarget;

const P2: PlayerId = PlayerId(2);

const DRAIN_POWER: &str = "Target player activates a mana ability of each land they control. Then that player loses all unspent mana and you add the mana lost this way.";

const PYGMY_HIPPO: &str = "Whenever this creature attacks and isn't blocked, you may have defending player activate a mana ability of each land they control and lose all unspent mana. If you do, this creature assigns no combat damage this turn and at the beginning of your next main phase this turn, you add an amount of {C} equal to the amount of mana that player lost this way.";

const DUAL_LAND: &str = "{T}: Add {W} or {U}.";

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn unit(color: ManaType) -> ManaUnit {
    ManaUnit::new(color, ObjectId(9_999), false, Vec::new())
}

fn seat(runner: &GameRunner, player: PlayerId) -> &engine::types::player::Player {
    &runner.state().players[usize::from(player.0)]
}

fn pool(runner: &GameRunner, player: PlayerId, color: ManaType) -> usize {
    seat(runner, player).mana_pool.count_color(color)
}

fn pool_total(runner: &GameRunner, player: PlayerId) -> usize {
    seat(runner, player).mana_pool.total()
}

fn tapped(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id].tapped
}

/// Answers the forced activation prompt for `dual` with its blue row, whichever
/// shape the land offers: one row per color, or one row and then a color choice.
fn answer_forced_activation(runner: &mut GameRunner, activator: PlayerId, dual: ObjectId) -> bool {
    match runner.state().waiting_for.clone() {
        WaitingFor::ForcedManaActivation {
            player,
            source_id,
            options,
            remaining,
        } => {
            assert_eq!(player, activator, "the named player activates");
            assert!(
                options.iter().all(|row| row.source.object_id == dual),
                "only the land with a choice prompts: {options:?}"
            );
            assert!(
                !remaining.contains(&dual),
                "the prompted land is not left over"
            );
            let _ = source_id;
            let row = options
                .iter()
                .find(|row| row.mana_type == ManaType::Blue)
                .unwrap_or(&options[0])
                .clone();
            act(runner, GameAction::ActivateManaSource { selection: row });
            true
        }
        WaitingFor::ChooseManaColor {
            player,
            choice: ManaChoicePrompt::SingleColor { options },
            ..
        } => {
            assert_eq!(player, activator);
            assert!(options.contains(&ManaType::Blue), "{options:?}");
            act(
                runner,
                GameAction::ChooseManaColor {
                    choice: ManaChoice::SingleColor(ManaType::Blue),
                    count: 1,
                },
            );
            true
        }
        _ => false,
    }
}

struct DrainTable {
    runner: GameRunner,
    forest: ObjectId,
    dual: ObjectId,
    tapped_island: ObjectId,
    bystander_land: ObjectId,
    drain: ObjectId,
}

fn drain_table() -> DrainTable {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_basic_land(P0, ManaColor::Blue);
    scenario.add_basic_land(P0, ManaColor::Blue);
    let forest = scenario.add_basic_land(P1, ManaColor::Green);
    let dual = scenario
        .add_land_from_oracle(P1, "Azure Meadow", DUAL_LAND)
        .id();
    let tapped_island = scenario.add_basic_land(P1, ManaColor::Blue);
    let bystander_land = scenario.add_basic_land(P2, ManaColor::Red);
    // CR 106.4: mana already in P1's pool is part of the unspent mana lost.
    scenario.with_mana_pool(P1, vec![unit(ManaType::Black)]);
    let drain = scenario
        .add_spell_to_hand_from_oracle(P0, "Drain Power", false, DRAIN_POWER)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 0,
        })
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&tapped_island)
        .unwrap()
        .tapped = true;
    DrainTable {
        runner,
        forest,
        dual,
        tapped_island,
        bystander_land,
        drain,
    }
}

fn cast_drain_power(t: &mut DrainTable, target: PlayerId) {
    let card_id = t.runner.state().objects[&t.drain].card_id;
    act(
        &mut t.runner,
        GameAction::CastSpell {
            object_id: t.drain,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut prompted = false;
    for _ in 0..40 {
        if answer_forced_activation(&mut t.runner, target, t.dual) {
            prompted = true;
            continue;
        }
        match t.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { target_slots, .. } => {
                assert!(target_slots[0]
                    .legal_targets
                    .contains(&TargetRef::Player(target)));
                act(
                    &mut t.runner,
                    GameAction::ChooseTarget {
                        target: Some(TargetRef::Player(target)),
                    },
                );
            }
            WaitingFor::Priority { .. } if t.runner.state().stack.is_empty() => {
                assert!(prompted, "the land with two colors asks its controller");
                return;
            }
            WaitingFor::Priority { .. } => act(&mut t.runner, GameAction::PassPriority),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("Drain Power did not finish resolving");
}

/// CR 605.3 + CR 106.4 + CR 608.2c: o jogador-alvo ativa uma habilidade de mana
/// de cada terreno (escolhendo a cor do terreno duplo), perde toda a mana não
/// gasta — inclusive a que já estava na reserva — e quem conjurou adiciona essa
/// mana. O terceiro jogador não é tocado.
#[test]
fn drain_power_taps_each_land_and_moves_the_lost_mana() {
    let mut t = drain_table();
    cast_drain_power(&mut t, P1);
    let r = &t.runner;
    assert!(
        tapped(r, t.forest) && tapped(r, t.dual),
        "each untapped land was activated"
    );
    assert!(tapped(r, t.tapped_island), "the tapped land stays tapped");
    assert_eq!(pool_total(r, P1), 0, "P1 lost all unspent mana");
    assert_eq!(
        (
            pool(r, P0, ManaType::Green),
            pool(r, P0, ManaType::Blue),
            pool(r, P0, ManaType::Black),
        ),
        (1, 1, 1),
        "the caster adds exactly the mana lost: {{G}} {{U}} and the pooled {{B}}"
    );
    assert_eq!(pool_total(r, P0), 3);
    assert!(
        !tapped(r, t.bystander_land),
        "the other opponent is untouched"
    );
    assert_eq!(pool_total(r, P2), 0);
}

/// Controle: mirando em si mesmo, o conjurador não tem terreno desvirado (as duas
/// Ilhas pagaram {U}{U}), nada perde e nada recebe; os terrenos e a reserva dos
/// oponentes ficam intocados.
#[test]
fn drain_power_on_yourself_leaves_opponents_alone() {
    let mut t = drain_table();
    let card_id = t.runner.state().objects[&t.drain].card_id;
    act(
        &mut t.runner,
        GameAction::CastSpell {
            object_id: t.drain,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    for _ in 0..40 {
        match t.runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => act(
                &mut t.runner,
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P0)),
                },
            ),
            WaitingFor::Priority { .. } if t.runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut t.runner, GameAction::PassPriority),
            other => panic!("no land of P0 has a choice to make: {other:?}"),
        }
    }
    let r = &t.runner;
    assert!(
        !tapped(r, t.forest) && !tapped(r, t.dual),
        "P1's lands stay untapped"
    );
    assert_eq!(pool(r, P1, ManaType::Black), 1, "P1 keeps its pooled mana");
    assert!(!tapped(r, t.bystander_land));
    assert_eq!(
        pool_total(r, P0),
        0,
        "nothing was lost, so nothing is added"
    );
}

struct HippoTable {
    runner: GameRunner,
    hippo: ObjectId,
    forest: ObjectId,
    island: ObjectId,
    bystander_land: ObjectId,
}

fn hippo_table() -> HippoTable {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let hippo = scenario
        .add_creature_from_oracle(P0, "Pygmy Hippo", 2, 2, PYGMY_HIPPO)
        .id();
    let forest = scenario.add_basic_land(P1, ManaColor::Green);
    let island = scenario.add_basic_land(P1, ManaColor::Blue);
    // An idle defender so the declare-blockers prompt appears; it blocks nothing.
    scenario.add_creature(P1, "Idle Bystander", 1, 1);
    let bystander_land = scenario.add_basic_land(P2, ManaColor::Red);
    HippoTable {
        runner: scenario.build(),
        hippo,
        forest,
        island,
        bystander_land,
    }
}

/// Attacks P1 with the Hippo, declares no blockers, answers the "you may" with
/// `accept`, and plays on until P0's postcombat main phase with an empty stack.
fn attack_unblocked(t: &mut HippoTable, accept: bool) {
    for _ in 0..80 {
        let state = t.runner.state();
        let at_post_combat = state.phase == Phase::PostCombatMain && state.stack.is_empty();
        match state.waiting_for.clone() {
            WaitingFor::Priority { .. } if at_post_combat => return,
            WaitingFor::Priority { .. } => act(&mut t.runner, GameAction::PassPriority),
            WaitingFor::DeclareAttackers { .. } => act(
                &mut t.runner,
                GameAction::DeclareAttackers {
                    attacks: vec![(t.hippo, AttackTarget::Player(P1))],
                    bands: vec![],
                },
            ),
            WaitingFor::DeclareBlockers { .. } => act(
                &mut t.runner,
                GameAction::DeclareBlockers {
                    assignments: vec![],
                },
            ),
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P0, "the Hippo's controller decides");
                act(&mut t.runner, GameAction::DecideOptionalEffect { accept });
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the turn did not reach the postcombat main phase");
}

/// CR 605.3 + CR 106.4 + CR 603.7a: o jogador defensor ativa os terrenos e perde
/// toda a mana não gasta ({G} e {U}); o Hippo não causa dano de
/// combate e, no início da fase principal seguinte, o controlador adiciona {C}
/// igual à mana perdida. O terceiro jogador não é tocado.
#[test]
fn pygmy_hippo_drains_the_defender_and_adds_colorless_later() {
    let mut t = hippo_table();
    attack_unblocked(&mut t, true);
    let r = &t.runner;
    assert!(
        tapped(r, t.forest) && tapped(r, t.island),
        "the defender's lands were activated"
    );
    assert_eq!(pool_total(r, P1), 0, "the defender lost all unspent mana");
    assert_eq!(seat(r, P1).life, 20, "the Hippo assigned no combat damage");
    assert_eq!(
        pool(r, P0, ManaType::Colorless),
        2,
        "two mana were lost, so the controller adds {{C}}{{C}}"
    );
    assert!(
        !tapped(r, t.bystander_land),
        "the other opponent is untouched"
    );
}

/// Controle: recusando o "you may", nada é ativado, o Hippo causa dano normalmente
/// e nenhuma mana é adicionada.
#[test]
fn pygmy_hippo_declined_deals_damage_and_adds_nothing() {
    let mut t = hippo_table();
    attack_unblocked(&mut t, false);
    let r = &t.runner;
    assert!(!tapped(r, t.forest) && !tapped(r, t.island));
    assert_eq!(seat(r, P1).life, 18, "the Hippo dealt its combat damage");
    assert_eq!(pool_total(r, P0), 0, "no mana is added");
}
