//! Cobertura MagicFinder, faixa C (mec25), cartas jogadas pelo motor.
//!
//! - **Chancellor of the Annex**: "You may reveal this card from your opening
//!   hand. If you do, when each opponent casts their first spell of the game,
//!   counter that spell unless that player pays {1}." A revelação cria um
//!   gatilho atrasado que vale o jogo todo e só olha a primeira mágica de cada
//!   oponente na partida (CR 103.6, CR 603.7b, CR 603.2, CR 118.12).
//! - **Kassandra, Eagle Bearer**: "Whenever a creature you control with a
//!   legendary Equipment attached to it deals combat damage to a player, draw a
//!   card." O supertipo qualifica o Equipamento, não a criatura (CR 205.4a,
//!   CR 301.5, CR 510.3a).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const CHANCELLOR_OF_THE_ANNEX: &str = "You may reveal this card from your opening hand. If you do, when each opponent casts their first spell of the game, counter that spell unless that player pays {1}.\nFlying\nWhenever an opponent casts a spell, counter it unless that player pays {1}.";

const SPARK: &str = "This spell deals 1 damage to target player.";

/// Answers every prompt until `done` holds: keeps both opening hands, decides
/// the Chancellor's reveal, declines every unless-payment (P1 has no mana) and
/// otherwise passes priority. Returns whether P1 was asked to pay.
fn drive(
    runner: &mut GameRunner,
    reveal: bool,
    done: impl Fn(&engine::types::game_state::GameState) -> bool,
) -> bool {
    let mut asked_to_pay = false;
    for _ in 0..200 {
        let st = runner.state();
        if done(st) {
            return asked_to_pay;
        }
        let action = match &st.waiting_for {
            WaitingFor::MulliganDecision { .. } => GameAction::MulliganDecision {
                choice: engine::types::actions::MulliganChoice::Keep,
            },
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(*player, P0, "só o dono da Chancellor decide revelar");
                GameAction::DecideOptionalEffect { accept: reveal }
            }
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P1, "quem paga é quem conjurou a mágica");
                asked_to_pay = true;
                GameAction::PayUnlessCost { pay: false }
            }
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Player(P0)),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(st)
                .into_iter()
                .next()
                .expect("ação"),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("o jogo não chegou ao ponto esperado");
}

fn p1_main_phase_with_priority(st: &engine::types::game_state::GameState) -> bool {
    st.active_player == P1
        && st.phase == Phase::PreCombatMain
        && st.stack.is_empty()
        && matches!(st.waiting_for, WaitingFor::Priority { player } if player == P1)
}

/// P1 casts `spark` at P0 on its main phase and the stack resolves.
/// Returns whether P1 was asked to pay {1}.
fn cast_spark(runner: &mut GameRunner, spark: ObjectId, reveal: bool) -> bool {
    let card_id = runner.state().objects[&spark].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spark,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P1 conjura a Faísca");
    drive(runner, reveal, p1_main_phase_with_priority)
}

/// P0 (o primeiro jogador) começa com a Chancellor na mão inicial; P1 começa
/// com duas Faíscas de custo zero. No turno 2, P1 conjura as duas em P0.
/// Devolve, para cada Faísca, se P1 teve de pagar {1} e a vida de P0 depois.
fn chancellor_of_the_annex(reveal: bool) -> [(bool, i32); 2] {
    let mut s = GameScenario::new();
    for _ in 0..6 {
        s.add_land_to_library_top(P0, "Plains");
    }
    s.add_creature_to_library_top(P0, "Chancellor of the Annex", 5, 6)
        .with_mana_cost(engine::types::mana::parse_mtgjson_mana_cost("{4}{W}{W}{W}"))
        .from_oracle_text_with_keywords(&["Flying"], CHANCELLOR_OF_THE_ANNEX);
    for _ in 0..6 {
        s.add_land_to_library_top(P0, "Plains");
    }
    for _ in 0..8 {
        s.add_land_to_library_top(P1, "Island");
    }
    let mut sparks = Vec::new();
    for name in ["Faísca", "Outra Faísca"] {
        let id = s
            .add_spell_to_library_top(P1, name, true)
            .from_oracle_text(SPARK)
            .with_mana_cost(ManaCost::zero())
            .id();
        sparks.push(id);
    }
    for _ in 0..5 {
        s.add_land_to_library_top(P1, "Island");
    }
    let mut runner = s.build();
    let result = engine::game::start_game_with_starting_player(runner.state_mut(), P0);
    runner.state_mut().waiting_for = result.waiting_for;

    drive(&mut runner, reveal, |st| {
        st.turn_number == 2 && p1_main_phase_with_priority(st)
    });
    for spark in &sparks {
        assert_eq!(
            runner.state().objects[spark].zone,
            Zone::Hand,
            "as Faíscas estão na mão inicial de P1"
        );
    }

    let mut out = [(false, 0); 2];
    for (slot, spark) in out.iter_mut().zip(&sparks) {
        let asked = cast_spark(&mut runner, *spark, reveal);
        *slot = (asked, runner.state().players[0].life);
    }
    assert_eq!(runner.state().turn_number, 2, "tudo no turno de P1");
    out
}

/// CR 103.6 + CR 603.7b + CR 118.12: revelada, a Chancellor anula a primeira
/// mágica de P1 no jogo (que não paga {1}), já no turno seguinte ao da
/// revelação. A segunda mágica de P1 não é a primeira do jogo e resolve.
#[test]
fn chancellor_of_the_annex_counters_each_opponents_first_spell_of_the_game() {
    assert_eq!(chancellor_of_the_annex(true), [(true, 20), (false, 19)]);
}

/// Controle: sem revelar, nenhuma das mágicas é taxada e as duas resolvem.
#[test]
fn chancellor_of_the_annex_kept_hidden_taxes_nothing() {
    assert_eq!(chancellor_of_the_annex(false), [(false, 19), (false, 18)]);
}

// ------------------------------------------------------------ Kassandra

const KASSANDRA: &str = "Haste\nWhen Kassandra enters, search your graveyard, hand, and library for a card named The Spear of Leonidas, put it onto the battlefield, then shuffle.\nWhenever a creature you control with a legendary Equipment attached to it deals combat damage to a player, draw a card.";

/// P0 controls Kassandra and a 2/2 carrying an Equipment, and attacks P1 with
/// the 2/2 alone. Returns how many cards P0 drew from combat damage and P1's
/// life afterwards.
fn kassandra_attack(legendary_equipment: bool, legendary_bearer: bool) -> (usize, i32) {
    use engine::game::combat::AttackTarget;
    use engine::types::card_type::Supertype;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E"]);
    sc.add_creature(P0, "Kassandra, Eagle Bearer", 2, 2)
        .from_oracle_text(KASSANDRA);
    let bearer = sc.add_creature(P0, "Bearer", 2, 2).id();
    let gear = sc
        .add_artifact_from_oracle(P0, "Gear", "")
        .with_subtypes(vec!["Equipment"])
        .id();
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&bearer).unwrap().summoning_sick = false;
        if legendary_equipment {
            let gear = st.objects.get_mut(&gear).unwrap();
            gear.card_types.supertypes.push(Supertype::Legendary);
            gear.base_card_types.supertypes.push(Supertype::Legendary);
        }
        if legendary_bearer {
            let bearer = st.objects.get_mut(&bearer).unwrap();
            bearer.card_types.supertypes.push(Supertype::Legendary);
            bearer.base_card_types.supertypes.push(Supertype::Legendary);
        }
    }
    engine::game::effects::attach::attach_to(runner.state_mut(), gear, bearer);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bearer, AttackTarget::Player(P1))])
        .expect("declara o ataque");
    for _ in 0..40 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("passa a prioridade");
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    let st = runner.state();
    (st.players[0].hand.len() - hand_before, st.players[1].life)
}

#[test]
fn kassandra_draws_when_a_creature_with_a_legendary_equipment_connects() {
    assert_eq!(kassandra_attack(true, false), (1, 18));
}

/// Controle: o Equipamento não é lendário. Uma criatura lendária carregando
/// um Equipamento comum também não conta — o "legendary" é do Equipamento.
#[test]
fn kassandra_ignores_a_nonlegendary_equipment() {
    assert_eq!(kassandra_attack(false, false), (0, 18));
    assert_eq!(kassandra_attack(false, true), (0, 18));
}
