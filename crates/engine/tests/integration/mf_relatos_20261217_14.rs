//! Relatos da mesa de 17/12/2026 (rodada das 14h UTC).

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const BURN_TOGETHER: &str =
    "Target creature you control deals damage equal to its power to any other target. Then sacrifice it.";

/// Burn Together (aventura de Callous Sell-Sword): "Then sacrifice it" é a
/// criatura que causou o dano. Relato: o robô mirou uma 2/2 do jogador com uma
/// 1/1 e as duas foram sacrificadas.
#[test]
fn burn_together_sacrifices_only_the_source_creature() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let scamp = scenario.add_creature(P0, "Scamp", 1, 1).id();
    let sniper = scenario.add_creature(P1, "Sniper", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Burn Together", false, BURN_TOGETHER)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .target_object(scamp)
        .target_object(sniper)
        .resolve();
    let state = runner.state();
    assert_eq!(
        state.objects[&scamp].zone,
        Zone::Graveyard,
        "a fonte é sacrificada"
    );
    assert_eq!(
        state.objects[&sniper].zone,
        Zone::Battlefield,
        "a 2/2 com 1 de dano fica"
    );
    assert_eq!(state.objects[&sniper].damage_marked, 1);
}

/// Controle: o dano que mata ainda mata, e a fonte segue sacrificada.
#[test]
fn burn_together_lethal_damage_still_kills_the_recipient() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let big = scenario.add_creature(P0, "Big", 3, 3).id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Burn Together", false, BURN_TOGETHER)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .target_object(big)
        .target_object(bear)
        .resolve();
    let state = runner.state();
    assert_eq!(state.objects[&big].zone, Zone::Graveyard);
    assert_eq!(state.objects[&bear].zone, Zone::Graveyard);
}

const GREAT_SYNTHESIS: &str = "(As this Saga enters and after your draw step, add a lore counter.)\nI — Draw cards equal to the number of cards in your hand. You have no maximum hand size for as long as you control this Saga.\nII — Return all non-Phyrexian creatures to their owners' hands.\nIII — You may cast any number of spells from your hand without paying their mana costs. Exile this Saga, then return it to the battlefield (front face up).";

/// The Great Synthesis, capítulo III: "You may cast any number of spells from
/// your hand without paying their mana costs." Relato: o capítulo não abria a
/// janela de conjuração grátis (lacuna do parser) e a Saga era sacrificada.
#[test]
fn great_synthesis_chapter_three_opens_free_cast_window() {
    use engine::game::triggers::drain_order_triggers_with_identity;
    use engine::types::actions::GameAction;
    use engine::types::counter::CounterType;
    use engine::types::game_state::{CastOfferKind, WaitingFor};

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Island", "Island", "Island", "Island"]);
    let saga = scenario
        .add_creature(P0, "The Great Synthesis", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(GREAT_SYNTHESIS)
        .id();
    scenario.with_counter(saga, CounterType::Lore, 2);
    let bear = scenario.add_creature_to_hand(P0, "Big Bear", 4, 4).id();
    let prolif = scenario
        .add_spell_to_hand_from_oracle(P0, "Steady Progress", true, "Proliferate.")
        .id();
    let mut runner = scenario.build();
    runner.cast(prolif).resolve();

    let mut offered = false;
    for _ in 0..64 {
        match runner.state().waiting_for.clone() {
            WaitingFor::CastOffer {
                kind: CastOfferKind::FreeCastWindow { candidates, .. },
                ..
            } => {
                let pick = if !offered && candidates.contains(&bear) {
                    offered = true;
                    Some(bear)
                } else {
                    None
                };
                runner
                    .act(GameAction::FreeCastWindowChoice { selection: pick })
                    .expect("escolha da janela");
            }
            WaitingFor::OrderTriggers { .. } => {
                drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            WaitingFor::ProliferateChoice { .. } => {
                // Prolifera a Saga (a maior seleção listada).
                let legal = engine::ai_support::legal_actions(runner.state());
                let pick = legal
                    .into_iter()
                    .max_by_key(|a| format!("{a:?}").len())
                    .expect("proliferar");
                runner.act(pick).expect("proliferar a Saga");
            }
            other => {
                // Escolhas de rotina: aceita o padrão do motor.
                let legal = engine::ai_support::legal_actions(runner.state());
                let Some(action) = legal.into_iter().next() else {
                    panic!("sem ação para {other:?}");
                };
                runner.act(action).expect("ação legal");
            }
        }
    }
    assert!(
        offered,
        "o capítulo III oferece a mão para conjurar de graça"
    );
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    assert_ne!(
        runner.state().objects[&saga].zone,
        Zone::Graveyard,
        "a Saga é exilada e volta, não vai para o cemitério"
    );
}

fn red_mana(n: usize) -> Vec<engine::types::mana::ManaUnit> {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaType, ManaUnit};
    std::iter::repeat_with(|| ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]))
        .take(n)
        .collect()
}

/// Passa prioridade e responde as perguntas com a primeira ação legal, exceto
/// as que o teste decide em `answer`. Devolve quantas vezes `answer` respondeu.
fn drive(
    runner: &mut engine::game::scenario::GameRunner,
    mut answer: impl FnMut(
        &engine::game::scenario::GameRunner,
    ) -> Option<engine::types::actions::GameAction>,
) -> u32 {
    use engine::game::triggers::drain_order_triggers_with_identity;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut answered = 0;
    for _ in 0..64 {
        if let Some(action) = answer(runner) {
            answered += 1;
            runner.act(action).expect("resposta do teste");
            continue;
        }
        match runner.state().waiting_for.clone() {
            WaitingFor::OrderTriggers { .. } => {
                drain_order_triggers_with_identity(runner.state_mut());
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => {
                let legal = engine::ai_support::legal_actions(runner.state());
                let Some(action) = legal.into_iter().next() else {
                    panic!("sem ação para {other:?}");
                };
                runner.act(action).expect("ação legal");
            }
        }
    }
    answered
}

fn give_priority_to(
    runner: &mut engine::game::scenario::GameRunner,
    player: engine::types::player::PlayerId,
) {
    use engine::types::game_state::WaitingFor;
    let state = runner.state_mut();
    state.active_player = player;
    state.priority_player = player;
    state.waiting_for = WaitingFor::Priority { player };
}

const AMULET: &str = "Whenever you become the target of a spell or ability an opponent controls, counter that spell or ability unless its controller pays {1}.\nCreature tokens get -1/-0.";

/// Amulet of Safekeeping: habilidade do oponente que mira o dono do Amuleto é
/// anulada se o controlador não paga {1}. Relato: o robô moeu uma carta do
/// jogador sem pagar nada.
#[test]
fn amulet_of_safekeeping_counters_unpaid_ability() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Island", "Island", "Island"]);
    scenario.add_artifact_from_oracle(P0, "Amulet of Safekeeping", AMULET);
    let miller = scenario
        .add_creature_from_oracle(P1, "Miller", 1, 1, "{T}: Target player mills a card.")
        .id();
    let mut runner = scenario.build();
    give_priority_to(&mut runner, P1);
    let before = runner.state().players[0].library.len();
    let r = runner.activate(miller, 0).target_player(P0).try_resolve();
    assert!(r.is_ok());
    drive(&mut runner, |r| match &r.state().waiting_for {
        engine::types::game_state::WaitingFor::UnlessPayment { .. } => {
            Some(engine::types::actions::GameAction::PayUnlessCost { pay: false })
        }
        _ => None,
    });

    assert_eq!(
        runner.state().players[0].library.len(),
        before,
        "sem pagar {{1}}, a habilidade é anulada"
    );
}

/// Controle: pagando {1}, a habilidade resolve.
#[test]
fn amulet_of_safekeeping_paid_ability_resolves() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Island", "Island", "Island"]);
    scenario.add_artifact_from_oracle(P0, "Amulet of Safekeeping", AMULET);
    let miller = scenario
        .add_creature_from_oracle(P1, "Miller", 1, 1, "{T}: Target player mills a card.")
        .id();
    scenario.with_mana_pool(P1, red_mana(1));
    let mut runner = scenario.build();
    give_priority_to(&mut runner, P1);
    let before = runner.state().players[0].library.len();
    let r = runner.activate(miller, 0).target_player(P0).try_resolve();
    assert!(r.is_ok());
    drive(&mut runner, |r| match &r.state().waiting_for {
        engine::types::game_state::WaitingFor::UnlessPayment { .. } => {
            Some(engine::types::actions::GameAction::PayUnlessCost { pay: true })
        }
        _ => None,
    });
    assert_eq!(
        runner.state().players[0].library.len(),
        before - 1,
        "pagou: moeu 1"
    );
}

const CHAIN_LIGHTNING: &str = "Chain Lightning deals 3 damage to any target. Then that player or that permanent's controller may pay {R}{R}. If the player does, they may copy this spell and may choose a new target for that copy.";

/// Chain Lightning: quem recebeu o dano paga {R}{R} e copia a mágica com novo
/// alvo. Relato: o jogador pagou e não veio a cópia nem o alvo.
#[test]
fn chain_lightning_paid_copy_deals_damage_to_new_target() {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bolt = scenario
        .add_spell_to_hand_from_oracle(P1, "Chain Lightning", false, CHAIN_LIGHTNING)
        .id();
    scenario.add_basic_land(P0, engine::types::mana::ManaColor::Red);
    scenario.add_basic_land(P0, engine::types::mana::ManaColor::Red);
    let mut runner = scenario.build();
    give_priority_to(&mut runner, P1);
    runner.cast(bolt).target_player(P0).commit();
    let mut seen = Vec::new();
    drive(&mut runner, |r| {
        let w = &r.state().waiting_for;
        seen.push(format!("{w:?}").chars().take(60).collect::<String>());
        match w {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::CopyRetarget { .. } => {
                Some(GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(P1)),
                })
            }
            _ => None,
        }
    });
    assert_eq!(
        runner.state().players[0].life,
        17,
        "o jogador levou 3; esperas: {seen:?}"
    );
    assert_eq!(
        runner.state().players[1].life,
        17,
        "a cópia paga causou 3 no robô; esperas: {seen:?}"
    );
}

const SOVEREIGNS: &str = "Exalted (Whenever a creature you control attacks alone, that creature gets +1/+1 until end of turn.)\nWhenever a creature you control attacks alone, you may search your library for an Aura card that could enchant that creature, put it onto the battlefield attached to that creature, then shuffle.";

/// Sovereigns of Lost Alara: a Aura buscada entra anexada à criatura que atacou
/// sozinha. Relato: "não consigo buscar a aura" — "that creature" não chegava
/// ao filtro da busca.
#[test]
fn sovereigns_of_lost_alara_fetches_aura_onto_lone_attacker() {
    use engine::game::combat::AttackTarget;
    use engine::game::game_object::AttachTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Sovereigns of Lost Alara", 4, 5, SOVEREIGNS);
    let attacker = scenario.add_creature(P0, "Rafiq", 3, 3).id();
    let aura = scenario
        .add_spell_to_library_top(P0, "Spirit Mantle", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text(
            "Enchant creature\nEnchanted creature gets +1/+1 and has protection from creatures.",
        )
        .id();
    let mut runner = scenario.build();
    {
        use engine::types::ability::{TargetFilter, TypeFilter, TypedFilter};
        use engine::types::keywords::Keyword;
        let enchant = Keyword::Enchant(TargetFilter::Typed(TypedFilter::new(TypeFilter::Creature)));
        let obj = runner.state_mut().objects.get_mut(&aura).unwrap();
        obj.keywords.push(enchant.clone());
        obj.base_keywords.push(enchant);
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("ataque sozinho");
    drive(&mut runner, |r| {
        use engine::types::actions::GameAction;
        use engine::types::game_state::WaitingFor;
        match &r.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::SearchChoice { .. } => engine::ai_support::legal_actions(r.state())
                .into_iter()
                .max_by_key(|a| format!("{a:?}").len()),
            _ => None,
        }
    });
    let obj = &runner.state().objects[&aura];
    assert_eq!(obj.zone, Zone::Battlefield, "a Aura saiu do grimório");
    assert_eq!(obj.attached_to, Some(AttachTarget::Object(attacker)));
}

const ANCESTRAL_ANGER: &str = "Target creature gains trample and gets +X/+0 until end of turn, where X is 1 plus the number of cards named Ancestral Anger in your graveyard.\nDraw a card.";

/// Ancestral Anger sem outra cópia no cemitério dá +1/+0 (a própria carta não
/// conta: ela ainda está na pilha quando o X é fixado).
#[test]
fn ancestral_anger_first_copy_gives_plus_one() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["Mountain"]);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let anger = scenario
        .add_spell_to_hand_from_oracle(P0, "Ancestral Anger", false, ANCESTRAL_ANGER)
        .id();
    let mut runner = scenario.build();
    runner.cast(anger).target_object(bear).resolve();
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert_eq!(runner.state().objects[&bear].power, Some(3));
}
