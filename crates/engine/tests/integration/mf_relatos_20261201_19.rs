//! Relatos da mesa de 01/12/2026 (rodada das 19h UTC).
//!
//! Arachnogenesis ×2 (Riku de Two Reflections copiando a mágica): "Prevent all
//! combat damage that would be dealt this turn by non-Spider creatures." Duas
//! proteções "prevent all" sem efeito extra davam o mesmo resultado em qualquer
//! ordem, mas o motor perguntava `ReplacementChoice` ("Prevent damage" /
//! "Prevent damage") a cada dano de combate prevenido. CR 616.1 dá a escolha ao
//! jogador; quando toda ordem dá o mesmo resultado a pergunta é degenerada
//! (o motor já pula a de taplands iguais e de multiplicadores).

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;

const SHIELD: &str =
    "Prevent all combat damage that would be dealt this turn by non-Spider creatures.";

/// Passa até o combate, ataca com `attacker` (P0 → P1), P1 bloqueia com
/// `blocker`, e responde toda `ReplacementChoice` com o índice 0. Devolve
/// quantas perguntas de substituição apareceram e se o combate terminou.
fn run_combat(
    runner: &mut GameRunner,
    attacker: ObjectId,
    blocker: Option<ObjectId>,
) -> (usize, bool) {
    let mut prompts = 0;
    let mut attacked = false;
    let mut blocked = false;
    for _ in 0..400 {
        if matches!(
            runner.state().phase,
            Phase::EndCombat | Phase::PostCombatMain
        ) && attacked
        {
            return (prompts, true);
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => {
                if runner.act(GameAction::PassPriority).is_err() {
                    break;
                }
            }
            WaitingFor::DeclareAttackers { player, .. } if player == P0 && !attacked => {
                attacked = true;
                runner
                    .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
                    .expect("ataque");
            }
            WaitingFor::DeclareAttackers { .. } => {
                runner.declare_attackers(&[]).expect("sem ataque");
            }
            WaitingFor::DeclareBlockers { player, .. } if player == P1 && !blocked => {
                blocked = true;
                let blocks = blocker.map(|b| vec![(b, attacker)]).unwrap_or_default();
                runner.declare_blockers(&blocks).expect("bloqueio");
            }
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("sem bloqueio");
            }
            WaitingFor::ReplacementChoice { .. } => {
                prompts += 1;
                runner
                    .act(GameAction::ChooseReplacement { index: 0 })
                    .expect("escolha de substituição");
            }
            _ => break,
        }
    }
    (prompts, false)
}

fn cast_free(runner: &mut GameRunner, spell: ObjectId) {
    let outcome = runner.cast(spell).resolve();
    assert!(
        matches!(outcome.final_waiting_for(), WaitingFor::Priority { .. }),
        "a mágica tem de resolver sem pergunta"
    );
}

/// CR 616.1 + CR 615.1a: duas proteções "prevent all" sem efeito extra comutam —
/// a primeira zera o dano e a segunda não tem o que prevenir, em qualquer ordem.
/// O dano do atacante não-Aranha é prevenido sem pergunta; o da Aranha passa.
#[test]
fn two_identical_prevent_all_shields_do_not_prompt() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Bear", 3, 3).id();
    let spider = scenario
        .add_creature(P1, "Spider", 1, 2)
        .with_subtypes(vec!["Spider"])
        .id();
    let first = scenario
        .add_spell_to_hand_from_oracle(P0, "Arachnogenesis A", true, SHIELD)
        .with_mana_cost(ManaCost::zero())
        .id();
    let second = scenario
        .add_spell_to_hand_from_oracle(P0, "Arachnogenesis B", true, SHIELD)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    cast_free(&mut runner, first);
    cast_free(&mut runner, second);

    let (prompts, finished) = run_combat(&mut runner, bear, Some(spider));
    assert!(finished, "o combate tem de terminar");
    assert_eq!(prompts, 0, "duas proteções iguais não podem virar pergunta");
    let state = runner.state();
    assert_eq!(
        state.objects[&spider].damage_marked, 0,
        "o dano do urso é prevenido"
    );
    assert_eq!(
        state.objects[&bear].damage_marked, 1,
        "o dano da Aranha não é prevenido"
    );
}

/// Sem bloqueio: o dano do urso no jogador também é prevenido, sem pergunta.
#[test]
fn two_identical_prevent_all_shields_prevent_player_damage_without_prompt() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario.add_creature(P0, "Bear", 3, 3).id();
    let first = scenario
        .add_spell_to_hand_from_oracle(P0, "Arachnogenesis A", true, SHIELD)
        .with_mana_cost(ManaCost::zero())
        .id();
    let second = scenario
        .add_spell_to_hand_from_oracle(P0, "Arachnogenesis B", true, SHIELD)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = scenario.build();
    let life = runner.life(P1);
    cast_free(&mut runner, first);
    cast_free(&mut runner, second);

    let (prompts, finished) = run_combat(&mut runner, bear, None);
    assert!(finished, "o combate tem de terminar");
    assert_eq!(prompts, 0);
    assert_eq!(runner.life(P1), life, "todo o dano do urso é prevenido");
}
