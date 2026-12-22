//! Cobertura MagicFinder, faixa C (mec26), cartas jogadas pelo motor.
//!
//! - **Wonderscape Sage**: "{T}, Return a land you control to its owner's
//!   hand: Draw a card. Then discard a card unless that land had a nonbasic
//!   land type." O terreno devolvido como custo é lido com as características
//!   do momento do pagamento (CR 205.3i, CR 608.2k, CR 602.2).
//! - **Crown of Doom**: "Target player other than this artifact's owner gains
//!   control of it." O dono nunca é alvo, mesmo quando outro jogador a
//!   controla (CR 108.3, CR 115.1, CR 608.2k).
//! - **Seeker of Slaanesh** / **Trove of Temptation**: "Each opponent must
//!   attack [you or a planeswalker you control] with at least one creature each
//!   combat if able." Exigência de ataque do jogador (CR 508.1d).
//! - **Dragon Hunter**: "This creature can block Dragons as though it had
//!   reach." Só a restrição de voar é levantada, sem conceder alcance
//!   (CR 609.4, CR 702.9b).
//! - **Devoted Caretaker** / **Emrakul, the Aeons Torn**: proteção contra
//!   mágicas ("instant spells", "spells that are one or more colors"): a fonte
//!   tem de estar na pilha (CR 112.1, CR 702.16a).
//! - **Riders of Gavony**: "protection from creatures of the chosen type" lê o
//!   tipo escolhido pela fonte da concessão (CR 607.2d, CR 702.16a).
//! - **Haktos the Unscarred**: "protection from each mana value other than the
//!   chosen number" (CR 607.2d, CR 702.16i, CR 202.3).
//! - **Sanctuary Blade**: "protection from the last chosen color" lê a escolha
//!   de cor mais recente do Equipamento (CR 607.2d, CR 702.16a).

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const WONDERSCAPE_SAGE: &str = "Flying\n{T}, Return a land you control to its owner's hand: Draw a card. Then discard a card unless that land had a nonbasic land type.";

/// Answers prompts until the stack is empty: pays the return cost with
/// `land`, discards the first offered card. Returns whether a discard was
/// asked for.
fn resolve_activation(runner: &mut GameRunner, land: ObjectId) -> bool {
    let mut discarded = false;
    for _ in 0..30 {
        let st = runner.state();
        if st.stack.is_empty() && matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            return discarded;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::PayCost { choices, .. } => {
                assert!(choices.contains(&land), "o terreno é pagável: {choices:?}");
                GameAction::SelectCards { cards: vec![land] }
            }
            other => {
                if format!("{other:?}").contains("Discard") {
                    discarded = true;
                }
                engine::ai_support::legal_actions(st)
                    .into_iter()
                    .find(|a| !matches!(a, GameAction::SelectCards { cards } if cards.is_empty()))
                    .expect("ação legal")
            }
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("a ativação não terminou");
}

/// Activates the Sage returning a land with `subtypes`. Returns (asked to
/// discard, cards in P0's graveyard, the land's zone).
fn wonderscape_sage(subtypes: Vec<&str>) -> (bool, usize, Zone) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E"]);
    let sage = sc
        .add_creature(P0, "Wonderscape Sage", 1, 3)
        .from_oracle_text_with_keywords(&["Flying"], WONDERSCAPE_SAGE)
        .id();
    let land = sc
        .add_land(P0, "Returned Land")
        .with_subtypes(subtypes)
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&sage)
        .unwrap()
        .summoning_sick = false;
    let graveyard_before = runner.state().players[0].graveyard.len();
    let result = runner
        .act(GameAction::ActivateAbility {
            source_id: sage,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("ativa o Sage");
    let _ = result;
    let asked = resolve_activation(&mut runner, land);
    let st = runner.state();
    (
        asked,
        st.players[0].graveyard.len() - graveyard_before,
        st.objects[&land].zone,
    )
}

/// Um Deserto tem tipo de terreno não-básico: compra sem descartar.
#[test]
fn wonderscape_sage_keeps_the_card_when_the_land_had_a_nonbasic_type() {
    assert_eq!(wonderscape_sage(vec!["Desert"]), (false, 0, Zone::Hand));
}

/// Controle: uma Floresta (tipo básico) e um terreno sem tipo obrigam o
/// descarte.
#[test]
fn wonderscape_sage_discards_after_returning_a_basic_typed_or_untyped_land() {
    assert_eq!(wonderscape_sage(vec!["Forest"]), (true, 1, Zone::Hand));
    assert_eq!(wonderscape_sage(vec![]), (true, 1, Zone::Hand));
}

// ---------------------------------------------------------------------------
// Crown of Doom: "{2}: Target player other than this artifact's owner gains
// control of it. Activate only during your turn." O alvo exclui o DONO (não o
// controlador) e "it" é o próprio artefato (CR 108.3, CR 115.1, CR 608.2k).
// ---------------------------------------------------------------------------

const CROWN_OF_DOOM: &str = "Whenever a creature attacks you or a planeswalker you control, it gets +2/+0 until end of turn.\n{2}: Target player other than this artifact's owner gains control of it. Activate only during your turn.";

/// Activates the Crown for the active player (with {2} in pool) and returns
/// the legal targets offered (or, with a single legal target, the one the
/// engine declared), after choosing the first.
fn activate_crown(
    runner: &mut GameRunner,
    crown: ObjectId,
) -> Vec<engine::types::ability::TargetRef> {
    let mut offered = Vec::new();
    runner
        .act(GameAction::ActivateAbility {
            source_id: crown,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("ativa a Crown");
    for _ in 0..20 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => {
                // CR 601.2c: a slot with a single legal target is chosen
                // without a prompt; read the declared target off the stack.
                if offered.is_empty() {
                    offered = st.stack[0].ability().expect("habilidade").targets.clone();
                }
                GameAction::PassPriority
            }
            WaitingFor::TargetSelection { target_slots, .. } => {
                offered = target_slots[0].legal_targets.clone();
                GameAction::SelectTargets {
                    targets: vec![offered[0].clone()],
                }
            }
            other => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("sem ação para {other:?}")),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("a ativação não terminou");
}

fn colorless(n: usize) -> Vec<engine::types::mana::ManaUnit> {
    (0..n)
        .map(|_| {
            engine::types::mana::ManaUnit::new(
                engine::types::mana::ManaType::Colorless,
                ObjectId(0),
                false,
                Vec::new(),
            )
        })
        .collect()
}

/// O dono passa a coroa: só o oponente é alvo legal e passa a controlá-la.
#[test]
fn crown_of_doom_owner_gives_it_to_the_only_other_player() {
    use engine::types::ability::TargetRef;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    sc.with_mana_pool(P0, colorless(2));
    let crown = sc
        .add_artifact_from_oracle(P0, "Crown of Doom", CROWN_OF_DOOM)
        .id();
    let mut runner = sc.build();
    let offered = activate_crown(&mut runner, crown);
    assert_eq!(offered, vec![TargetRef::Player(P1)], "o dono não é alvo");
    assert_eq!(runner.state().objects[&crown].controller, P1);
}

/// Controle: com a coroa nas mãos do oponente, no turno dele o dono (P0)
/// continua excluído — o único alvo é o próprio controlador; o filtro lê o
/// dono, não o controlador.
#[test]
fn crown_of_doom_never_offers_its_owner_even_to_a_new_controller() {
    use engine::types::ability::TargetRef;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    sc.with_mana_pool(P0, colorless(2));
    sc.with_mana_pool(P1, colorless(2));
    let crown = sc
        .add_artifact_from_oracle(P0, "Crown of Doom", CROWN_OF_DOOM)
        .id();
    let mut runner = sc.build();
    activate_crown(&mut runner, crown);
    assert_eq!(runner.state().objects[&crown].controller, P1);
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let offered = activate_crown(&mut runner, crown);
    assert_eq!(
        offered,
        vec![TargetRef::Player(P1)],
        "o dono segue excluído"
    );
    assert_eq!(runner.state().objects[&crown].controller, P1);
}

// ---------------------------------------------------------------------------
// Seeker of Slaanesh / Trove of Temptation: exigência de ataque do JOGADOR —
// "Each opponent must attack [you or a planeswalker you control] with at least
// one creature each combat if able." (CR 508.1d).
// ---------------------------------------------------------------------------

const SEEKER_OF_SLAANESH: &str = "Haste\nAllure of Slaanesh — Each opponent must attack with at least one creature each combat if able.";
const TROVE_OF_TEMPTATION: &str = "Each opponent must attack you or a planeswalker you control with at least one creature each combat if able.\nAt the beginning of your end step, create a Treasure token. (It's an artifact with \"{T}, Sacrifice this token: Add one mana of any color.\")";

/// `players` jogadores; o portador (P0) tem `card`; P1 é o jogador ativo na
/// declaração de atacantes com duas criaturas que podem atacar.
fn attack_requirement_board(
    players: u8,
    card: (&str, &str),
    carrier_is_creature: bool,
) -> (GameRunner, [ObjectId; 2]) {
    use engine::game::combat::build_declare_attackers_waiting_for;
    let mut s = GameScenario::new_n_player(players, 7);
    s.at_phase(Phase::DeclareAttackers);
    for p in 0..players {
        s.with_library_top(engine::types::player::PlayerId(p), &["Island"; 6]);
    }
    if carrier_is_creature {
        s.add_creature_from_oracle(P0, card.0, 2, 2, card.1);
    } else {
        s.add_enchantment_from_oracle(P0, card.0, card.1);
    }
    let raiders = [
        s.add_creature(P1, "Raider A", 2, 2).id(),
        s.add_creature(P1, "Raider B", 2, 2).id(),
    ];
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    let prompt = build_declare_attackers_waiting_for(runner.state());
    runner.state_mut().waiting_for = prompt;
    (runner, raiders)
}

/// O oponente de quem controla Seeker não pode deixar de atacar; uma criatura
/// basta, e a IA que propõe não atacar completa com um atacante.
#[test]
fn seeker_of_slaanesh_forces_at_least_one_attacker() {
    use engine::game::combat::{
        complete_attacker_proposal, validate_attack_declaration, AttackTarget, CombatTaxPosture,
    };
    let (runner, [a, b]) =
        attack_requirement_board(2, ("Seeker of Slaanesh", SEEKER_OF_SLAANESH), true);
    let state = runner.state();
    assert!(validate_attack_declaration(state, &[], &[]).is_err());
    assert!(validate_attack_declaration(state, &[(a, AttackTarget::Player(P0))], &[]).is_ok());
    assert!(validate_attack_declaration(
        state,
        &[(a, AttackTarget::Player(P0)), (b, AttackTarget::Player(P0))],
        &[]
    )
    .is_ok());
    match complete_attacker_proposal(state, &[], &[], CombatTaxPosture::Refuse) {
        GameAction::DeclareAttackers { attacks, .. } => assert_eq!(attacks.len(), 1),
        other => panic!("esperava declaração de atacantes, veio {other:?}"),
    }
}

/// Controle: com as duas criaturas viradas, ninguém pode atacar e a
/// declaração vazia é legal.
#[test]
fn seeker_of_slaanesh_asks_nothing_when_no_creature_can_attack() {
    use engine::game::combat::{build_declare_attackers_waiting_for, validate_attack_declaration};
    let (mut runner, [a, b]) =
        attack_requirement_board(2, ("Seeker of Slaanesh", SEEKER_OF_SLAANESH), true);
    for id in [a, b] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    let prompt = build_declare_attackers_waiting_for(runner.state());
    runner.state_mut().waiting_for = prompt;
    assert!(validate_attack_declaration(runner.state(), &[], &[]).is_ok());
}

/// Trove of Temptation, três jogadores: atacar só o terceiro jogador não
/// obedece; atacar quem controla o Trove obedece.
#[test]
fn trove_of_temptation_requires_attacking_its_controller() {
    use engine::game::combat::{validate_attack_declaration, AttackTarget};
    let p2 = engine::types::player::PlayerId(2);
    let (runner, [a, b]) =
        attack_requirement_board(3, ("Trove of Temptation", TROVE_OF_TEMPTATION), false);
    let state = runner.state();
    assert!(validate_attack_declaration(state, &[], &[]).is_err());
    assert!(validate_attack_declaration(state, &[(a, AttackTarget::Player(p2))], &[]).is_err());
    assert!(validate_attack_declaration(
        state,
        &[(a, AttackTarget::Player(p2)), (b, AttackTarget::Player(P0))],
        &[]
    )
    .is_ok());
    assert!(validate_attack_declaration(state, &[(b, AttackTarget::Player(P0))], &[]).is_ok());
}

// ---------------------------------------------------------------------------
// Dragon Hunter: "This creature can block Dragons as though it had reach."
// (CR 509.1b + CR 609.4 + CR 702.9b + CR 702.17b).
// ---------------------------------------------------------------------------

const DRAGON_HUNTER: &str =
    "Protection from Dragons\nThis creature can block Dragons as though it had reach.";

struct HunterBoard {
    runner: GameRunner,
    hunter: ObjectId,
    dragon: ObjectId,
    bird: ObjectId,
    soldier: ObjectId,
}

/// P0 ataca com um Dragão voador e um Pássaro voador; P1 tem Dragon Hunter e
/// um soldado sem alcance.
fn hunter_board() -> HunterBoard {
    let mut s = GameScenario::new();
    let dragon = {
        let mut b = s.add_creature(P0, "Shivan Test Dragon", 5, 5);
        b.flying().with_subtypes(vec!["Dragon"]);
        b.id()
    };
    let bird = {
        let mut b = s.add_creature(P0, "Test Bird", 1, 1);
        b.flying().with_subtypes(vec!["Bird"]);
        b.id()
    };
    let hunter = s
        .add_creature_from_oracle(P1, "Dragon Hunter", 2, 1, DRAGON_HUNTER)
        .id();
    let soldier = s.add_creature(P1, "Test Soldier", 2, 2).id();
    HunterBoard {
        runner: s.build(),
        hunter,
        dragon,
        bird,
        soldier,
    }
}

#[test]
fn dragon_hunter_blocks_a_flying_dragon() {
    use engine::game::combat::{can_block_pair, validate_blockers};
    let b = hunter_board();
    let state = b.runner.state();
    assert!(can_block_pair(state, b.hunter, b.dragon));
    assert!(validate_blockers(state, &[(b.hunter, b.dragon)]).is_ok());
    // "As though" não concede alcance (CR 609.4).
    assert!(!state.objects[&b.hunter].has_keyword(&engine::types::keywords::Keyword::Reach));
}

/// Controle: o Pássaro voador não é Dragão, e o soldado não tem a permissão.
#[test]
fn dragon_hunter_cannot_block_other_fliers_and_lends_nothing() {
    use engine::game::combat::{can_block_pair, validate_blockers};
    let b = hunter_board();
    let state = b.runner.state();
    assert!(!can_block_pair(state, b.hunter, b.bird));
    assert!(validate_blockers(state, &[(b.hunter, b.bird)]).is_err());
    assert!(!can_block_pair(state, b.soldier, b.dragon));
    assert!(validate_blockers(state, &[(b.soldier, b.dragon)]).is_err());
}

// ---------------------------------------------------------------------------
// Proteção contra MÁGICAS (CR 112.1 + CR 702.16a): Devoted Caretaker ("gains
// protection from instant spells and from sorcery spells until end of turn")
// e Emrakul, the Aeons Torn ("protection from spells that are one or more
// colors"). Uma mágica é um objeto na pilha; a permanente do mesmo tipo e as
// habilidades não são.
// ---------------------------------------------------------------------------

const DEVOTED_CARETAKER: &str = "{W}, {T}: Target permanent you control gains protection from instant spells and from sorcery spells until end of turn.";
const EMRAKUL_AEONS_TORN: &str =
    "Flying, protection from spells that are one or more colors, annihilator 6";
const BOLT: &str = "Lightning Bolt deals 3 damage to any target.";
const PINGER: &str = "{T}: This creature deals 1 damage to target creature.";

/// Joga `action` (conjurar ou ativar) e devolve os alvos legais oferecidos no
/// primeiro alvo; escolhe `prefer` quando oferecido (senão o primeiro) e
/// resolve a pilha.
fn offered_targets(
    runner: &mut GameRunner,
    action: GameAction,
    prefer: engine::types::ability::TargetRef,
) -> Vec<engine::types::ability::TargetRef> {
    let mut offered = Vec::new();
    runner.act(action).expect("ação inicial aceita");
    for _ in 0..30 {
        let st = runner.state();
        let next = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => {
                // Uma mágica sem alvo (a criatura) não tem habilidade a ler.
                if offered.is_empty() {
                    if let Some(ability) = st.stack[0].ability() {
                        offered = ability.targets.clone();
                    }
                }
                GameAction::PassPriority
            }
            WaitingFor::TargetSelection { target_slots, .. } => {
                offered = target_slots[0].legal_targets.clone();
                let pick = if offered.contains(&prefer) {
                    prefer.clone()
                } else {
                    offered[0].clone()
                };
                GameAction::SelectTargets {
                    targets: vec![pick],
                }
            }
            other => engine::ai_support::legal_actions(st)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("sem ação para {other:?}")),
        };
        runner.act(next).expect("ação aceita");
    }
    panic!("a pilha não esvaziou");
}

fn white_mana() -> engine::types::mana::ManaUnit {
    engine::types::mana::ManaUnit::new(
        engine::types::mana::ManaType::White,
        ObjectId(0),
        false,
        vec![],
    )
}

fn cast(runner: &GameRunner, spell: ObjectId) -> GameAction {
    GameAction::CastSpell {
        object_id: spell,
        card_id: runner.state().objects[&spell].card_id,
        targets: vec![],
        payment_mode: CastPaymentMode::Auto,
    }
}

#[test]
fn devoted_caretaker_shields_a_permanent_from_instant_spells_not_abilities() {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    let caretaker = s
        .add_creature_from_oracle(P0, "Devoted Caretaker", 1, 2, DEVOTED_CARETAKER)
        .id();
    let bear = s.add_creature(P0, "Test Bear", 2, 2).id();
    let pinger = s
        .add_creature_from_oracle(P0, "Test Pinger", 1, 1, PINGER)
        .id();
    let bolt = {
        let mut b = s.add_spell_to_hand_from_oracle(P0, "Lightning Bolt", true, BOLT);
        b.with_color(vec![engine::types::mana::ManaColor::Red]);
        b.id()
    };
    s.with_mana_pool(P0, vec![white_mana()]);
    let mut runner = s.build();

    let offered = offered_targets(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: caretaker,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
        TargetRef::Object(bear),
    );
    assert!(offered.contains(&TargetRef::Object(bear)));

    // A mágica instantânea não pode mirar o urso protegido; o Caretaker, sem
    // proteção, continua alvo legal.
    let action = cast(&runner, bolt);
    let offered = offered_targets(&mut runner, action, TargetRef::Player(P1));
    assert!(!offered.contains(&TargetRef::Object(bear)), "{offered:?}");
    assert!(
        offered.contains(&TargetRef::Object(caretaker)),
        "{offered:?}"
    );

    // Controle: uma habilidade ainda mira o urso ("spells" não cobre
    // habilidades, CR 702.16a).
    let offered = offered_targets(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: pinger,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
        TargetRef::Object(bear),
    );
    assert!(offered.contains(&TargetRef::Object(bear)), "{offered:?}");
    assert_eq!(runner.state().objects[&bear].damage_marked, 1);
}

#[test]
fn emrakul_ignores_colored_spells_but_not_colorless_ones() {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    // A linha de keywords pede os nomes MTGJSON, como no card-data.
    let emrakul = {
        let mut b = s.add_creature(P1, "Emrakul, the Aeons Torn", 15, 15);
        b.from_oracle_text_with_keywords(
            &["Flying", "Protection", "Annihilator"],
            EMRAKUL_AEONS_TORN,
        );
        b.id()
    };
    let bear = s.add_creature(P1, "Test Bear", 2, 2).id();
    // CR 105.2: a cor da mágica vem do custo de mana ({R}).
    let red_bolt = {
        let mut b = s.add_spell_to_hand_from_oracle(P0, "Lightning Bolt", true, BOLT);
        b.with_mana_cost(engine::types::mana::ManaCost::Cost {
            shards: vec![engine::types::mana::ManaCostShard::Red],
            generic: 0,
        })
        .with_color(vec![engine::types::mana::ManaColor::Red]);
        b.id()
    };
    s.with_mana_pool(
        P0,
        vec![engine::types::mana::ManaUnit::new(
            engine::types::mana::ManaType::Red,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let colorless_bolt = s
        .add_spell_to_hand_from_oracle(P0, "Lightning Bolt", true, BOLT)
        .id();
    let mut runner = s.build();

    let action = cast(&runner, red_bolt);
    let offered = offered_targets(&mut runner, action, TargetRef::Player(P1));
    assert!(
        !offered.contains(&TargetRef::Object(emrakul)),
        "{offered:?}"
    );
    assert!(offered.contains(&TargetRef::Object(bear)));

    // Controle: a mágica incolor mira a Emrakul.
    let action = cast(&runner, colorless_bolt);
    let offered = offered_targets(&mut runner, action, TargetRef::Player(P1));
    assert!(offered.contains(&TargetRef::Object(emrakul)), "{offered:?}");
}

// ---------------------------------------------------------------------------
// Riders of Gavony: "As this creature enters, choose a creature type. Human
// creatures you control have protection from creatures of the chosen type."
// (CR 607.2d + CR 702.16a). O tipo escolhido pela fonte da concessão vira um
// subtipo concreto.
// ---------------------------------------------------------------------------

const RIDERS_OF_GAVONY: &str = "Vigilance\nAs this creature enters, choose a creature type.\nHuman creatures you control have protection from creatures of the chosen type.";

/// P0 conjura Riders escolhendo "Goblin"; P0 tem um Humano e um Elfo; P1 tem
/// um Goblin e um Ogro.
fn riders_board() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    let riders = {
        let mut b =
            s.add_creature_to_hand_from_oracle(P0, "Riders of Gavony", 3, 3, RIDERS_OF_GAVONY);
        b.with_subtypes(vec!["Human", "Knight"]);
        b.id()
    };
    let human = {
        let mut b = s.add_creature(P0, "Test Human", 2, 2);
        b.with_subtypes(vec!["Human"]);
        b.id()
    };
    let elf = {
        let mut b = s.add_creature(P0, "Test Elf", 2, 2);
        b.with_subtypes(vec!["Elf"]);
        b.id()
    };
    let goblin = {
        let mut b = s.add_creature(P1, "Test Goblin", 2, 2);
        b.with_subtypes(vec!["Goblin"]);
        b.id()
    };
    let ogre = {
        let mut b = s.add_creature(P1, "Test Ogre", 3, 3);
        b.with_subtypes(vec!["Ogre"]);
        b.id()
    };
    let mut runner = s.build();
    let card_id = runner.state().objects[&riders].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: riders,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("conjura Riders");
    for _ in 0..20 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: "Goblin".to_string(),
            },
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    assert_eq!(
        runner.state().objects[&riders].zone,
        engine::types::zones::Zone::Battlefield
    );
    (runner, human, elf, goblin, ogre)
}

#[test]
fn riders_of_gavony_protects_humans_from_the_chosen_type() {
    use engine::game::combat::can_block_pair;
    let (runner, human, _elf, goblin, ogre) = riders_board();
    let state = runner.state();
    // CR 702.16f: o Humano protegido não pode ser bloqueado pelo Goblin.
    assert!(!can_block_pair(state, goblin, human));
    // O Ogro não é do tipo escolhido.
    assert!(can_block_pair(state, ogre, human));
}

/// Controle: o Elfo não é Humano e não recebe a proteção.
#[test]
fn riders_of_gavony_leaves_non_humans_unprotected() {
    use engine::game::combat::can_block_pair;
    let (runner, _human, elf, goblin, _ogre) = riders_board();
    assert!(can_block_pair(runner.state(), goblin, elf));
}

// ---------------------------------------------------------------------------
// Haktos the Unscarred: "As Haktos enters, choose 2, 3, or 4 at random. Haktos
// has protection from each mana value other than the chosen number."
// (CR 607.2d + CR 702.16i + CR 202.3).
// ---------------------------------------------------------------------------

const HAKTOS: &str = "Haktos attacks each combat if able.\nAs Haktos enters, choose 2, 3, or 4 at random.\nHaktos has protection from each mana value other than the chosen number.";

/// Bolt com custo genérico `mv` (valor de mana `mv`).
fn generic_bolt(s: &mut GameScenario, mv: u32) -> ObjectId {
    let mut b = s.add_spell_to_hand_from_oracle(P0, "Lightning Bolt", true, BOLT);
    b.with_mana_cost(engine::types::mana::ManaCost::Cost {
        shards: vec![],
        generic: mv,
    });
    b.id()
}

#[test]
fn haktos_is_targetable_only_by_its_chosen_mana_value() {
    use engine::types::ability::TargetRef;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    let haktos = s
        .add_creature_to_hand_from_oracle(P1, "Haktos the Unscarred", 6, 1, HAKTOS)
        .id();
    let bolts: Vec<(u32, ObjectId)> = (1..=4).map(|mv| (mv, generic_bolt(&mut s, mv))).collect();
    s.with_mana_pool(P0, colorless(10));
    let mut runner = s.build();
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let card_id = runner.state().objects[&haktos].card_id;
    let offered = offered_targets(
        &mut runner,
        GameAction::CastSpell {
            object_id: haktos,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
        TargetRef::Player(P0),
    );
    assert!(offered.is_empty());
    let chosen = runner.state().objects[&haktos]
        .chosen_number()
        .expect("Haktos escolheu um número ao entrar");
    assert!((2..=4).contains(&chosen), "{chosen}");

    // P0 recebe a prioridade para conjurar no turno de P1.
    runner.state_mut().priority_player = P0;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    for (mv, bolt) in bolts {
        let action = cast(&runner, bolt);
        let offered = offered_targets(&mut runner, action, TargetRef::Player(P1));
        assert_eq!(
            offered.contains(&TargetRef::Object(haktos)),
            mv == chosen,
            "MV {mv} com número escolhido {chosen}: {offered:?}"
        );
        runner.state_mut().priority_player = P0;
        runner.state_mut().waiting_for = WaitingFor::Priority { player: P0 };
    }
}

// ---------------------------------------------------------------------------
// Sanctuary Blade: "As this Equipment becomes attached to a creature, choose a
// color. Equipped creature gets +2/+0 and has protection from the last chosen
// color." (CR 607.2d + CR 702.16a). A ÚLTIMA cor escolhida vale.
// ---------------------------------------------------------------------------

const SANCTUARY_BLADE: &str = "As this Equipment becomes attached to a creature, choose a color.\nEquipped creature gets +2/+0 and has protection from the last chosen color.\nEquip {3}";

/// Equipa `blade` em `creature` respondendo `color` à escolha.
fn equip_choosing(runner: &mut GameRunner, blade: ObjectId, creature: ObjectId, color: &str) {
    use engine::types::ability::TargetRef;
    runner
        .act(GameAction::ActivateAbility {
            source_id: blade,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("ativa o equipar");
    for _ in 0..30 {
        let st = runner.state();
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Object(creature)],
            },
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: color.to_string(),
            },
            other => panic!("prompt inesperado: {other:?}"),
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("o equipar não terminou");
}

fn has_protection_from(
    state: &engine::types::game_state::GameState,
    id: ObjectId,
    color: engine::types::mana::ManaColor,
) -> bool {
    use engine::game::keywords::source_matches_protection_target;
    let mut probe = state.objects[&id].clone();
    probe.color = vec![color];
    state.objects[&id].keywords.iter().any(|kw| match kw {
        engine::types::keywords::Keyword::Protection(target) => {
            source_matches_protection_target(state, target, &state.objects[&id], &probe)
        }
        _ => false,
    })
}

#[test]
fn sanctuary_blade_protects_from_the_last_chosen_color() {
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Island"; 4]);
    s.with_library_top(P1, &["Island"; 4]);
    let blade = {
        let mut b = s.add_artifact_from_oracle(P0, "Sanctuary Blade", SANCTUARY_BLADE);
        b.with_subtypes(vec!["Equipment"]);
        b.id()
    };
    let first = s.add_creature(P0, "Test Squire", 1, 1).id();
    let second = s.add_creature(P0, "Test Knight", 2, 2).id();
    s.with_mana_pool(P0, colorless(6));
    let mut runner = s.build();

    equip_choosing(&mut runner, blade, first, "Red");
    assert!(has_protection_from(runner.state(), first, ManaColor::Red));
    assert!(!has_protection_from(runner.state(), first, ManaColor::Blue));

    // Reequipada: a nova escolha (azul) é a última; o vermelho não vale mais.
    equip_choosing(&mut runner, blade, second, "Blue");
    let state = runner.state();
    assert!(has_protection_from(state, second, ManaColor::Blue));
    assert!(!has_protection_from(state, second, ManaColor::Red));
    // Controle: a primeira criatura, desequipada, perdeu a proteção.
    assert!(!has_protection_from(state, first, ManaColor::Red));
}
