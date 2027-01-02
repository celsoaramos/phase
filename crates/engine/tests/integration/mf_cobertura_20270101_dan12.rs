//! Cobertura de cartas, 01/01/2027: permissões com limite, substituições que olham a causa,
//! o próximo feitiço e a próxima adaptação.

use engine::game::combat::AttackTarget;
use engine::game::deck_loading::DeckEntry;
use engine::game::game_object::BackFaceData;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::{CastChoice, GameAction};
use engine::types::card::CardFace;
use engine::types::card_type::{CardType, CoreType};
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, ExileLink, ExileLinkKind, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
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

/// Chega à fase `phase` do turno de `player`, com a pilha já resolvida.
fn at(player: PlayerId, phase: Phase) -> impl Fn(&GameRunner) -> bool {
    move |runner| {
        quiet(runner) && runner.state().active_player == player && runner.state().phase == phase
    }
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

fn counters(runner: &GameRunner, id: ObjectId, kind: &CounterType) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(kind)
        .copied()
        .unwrap_or(0)
}

fn colorless(amount: usize) -> Vec<ManaUnit> {
    pool(ManaType::Colorless, amount)
}

fn pool(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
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

/// Conjura escolhendo os alvos dados, na ordem.
fn cast_at(runner: &mut GameRunner, spell: ObjectId, targets: &[TargetRef]) {
    cast(runner, spell);
    let mut targets = targets.iter();
    settle(runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => Some(GameAction::ChooseTarget {
            target: Some(targets.next().expect("one more target").clone()),
        }),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        _ => None,
    });
}

fn mana(generic: u32, shards: Vec<ManaCostShard>) -> ManaCost {
    ManaCost::Cost { generic, shards }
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

fn accept() -> Option<GameAction> {
    Some(GameAction::DecideOptionalEffect { accept: true })
}

fn aim(target: TargetRef) -> Option<GameAction> {
    Some(GameAction::ChooseTarget {
        target: Some(target),
    })
}

fn to_attack(runner: &mut GameRunner, player: PlayerId) {
    play_until(
        runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::DeclareAttackers { player: p, .. } if p == player),
        |_| None,
    );
}

fn attack(runner: &mut GameRunner, attacks: Vec<(ObjectId, AttackTarget)>) {
    runner
        .act(GameAction::DeclareAttackers {
            attacks,
            bands: vec![],
        })
        .expect("declares");
}

fn other_face(name: &str, core_types: Vec<CoreType>) -> BackFaceData {
    BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: name.to_string(),
        power: Some(4),
        toughness: Some(4),
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types,
            subtypes: vec![],
        },
        mana_cost: ManaCost::default(),
        keywords: vec![],
        abilities: vec![],
        trigger_definitions: Default::default(),
        replacement_definitions: Default::default(),
        static_definitions: Default::default(),
        color: vec![],
        printed_ref: None,
        modal: None,
        additional_cost: None,
        strive_cost: None,
        casting_restrictions: vec![],
        casting_options: vec![],
        layout_kind: None,
        parse_warnings: vec![],
    }
}

fn give(runner: &mut GameRunner, player: PlayerId, mana: Vec<ManaUnit>) {
    for unit in mana {
        runner.state_mut().players[usize::from(player.0)]
            .mana_pool
            .add(unit);
    }
}

fn names(runner: &GameRunner, player: PlayerId, zone: Zone) -> Vec<String> {
    let mut names: Vec<String> = runner
        .state()
        .objects
        .values()
        .filter(|object| object.zone == zone && object.owner == player)
        .map(|object| object.name.clone())
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------------------
// Autumn's Veil
// ---------------------------------------------------------------------------

const VEIL: &str = "Spells you control can't be countered by blue or black spells this turn, and creatures you control can't be the targets of blue or black spells this turn.";

/// CR 101.2 + CR 611.2c: só feitiços azuis ou pretos param de anular e de dar alvo; a criatura que
/// entra depois também está protegida, e no turno seguinte nada mais vale.
#[test]
fn autumns_veil_stops_only_blue_and_black_spells() {
    for (color, stopped) in [(ManaColor::Blue, true), (ManaColor::Red, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let veil = scenario
            .add_spell_to_hand_from_oracle(P0, "Autumn's Veil", true, VEIL)
            .id();
        let bear = scenario.add_creature_to_hand(P0, "Quiet Bear", 2, 2).id();
        let halt = scenario
            .add_spell_to_hand_from_oracle(P1, "Quiet Halt", true, "Counter target spell.")
            .with_color(vec![color])
            .id();
        let sting = scenario
            .add_spell_to_hand_from_oracle(P1, "Quiet Sting", true, "Destroy target creature.")
            .with_color(vec![color])
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, veil);
        settle(&mut runner, |_| None);
        cast(&mut runner, bear);
        runner.act(GameAction::PassPriority).expect("passes");
        cast(&mut runner, halt);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(bear)),
            _ => None,
        });
        assert_eq!(
            zone(&runner, bear),
            if stopped {
                Zone::Battlefield
            } else {
                Zone::Graveyard
            }
        );
        if !stopped {
            continue;
        }
        runner.act(GameAction::PassPriority).expect("passes");
        let card_id = runner.state().objects[&sting].card_id;
        let blocked = runner
            .act(GameAction::CastSpell {
                object_id: sting,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_err();
        assert!(blocked, "no legal target this turn");
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        cast_at(&mut runner, sting, &[TargetRef::Object(bear)]);
        assert_eq!(zone(&runner, bear), Zone::Graveyard);
    }
}

// ---------------------------------------------------------------------------
// Zabaz, the Glimmerwasp
// ---------------------------------------------------------------------------

const ZABAZ: &str = "Modular 1\nIf a modular triggered ability would put one or more +1/+1 counters on a creature you control, that many plus one +1/+1 counters are put on it instead.\n{R}: Destroy target artifact you control.\n{W}: Zabaz gains flying until end of turn.";

/// CR 614.1a + CR 702.43a: só os marcadores de uma habilidade desencadeada de modular ganham mais
/// um, e só numa criatura sua.
#[test]
fn zabaz_adds_one_only_to_modular_counters_on_your_creature() {
    for (mine, expected) in [(true, 3), (false, 2)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario
            .add_creature(P0, "Zabaz, the Glimmerwasp", 0, 0)
            .as_artifact_creature()
            .with_plus_counters(1)
            .from_oracle_text_with_keywords(&["Modular 1"], ZABAZ);
        let crawler = scenario
            .add_creature(P0, "Quiet Crawler", 0, 0)
            .as_artifact_creature()
            .with_plus_counters(2)
            .from_oracle_text_with_keywords(&["Modular 2"], "Modular 2")
            .id();
        let heir = scenario
            .add_creature(if mine { P0 } else { P1 }, "Quiet Heir", 1, 1)
            .as_artifact_creature()
            .id();
        let rot = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Rot", true, "Destroy target creature.")
            .id();
        let gift = scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Quiet Gift",
                true,
                "Put a +1/+1 counter on target creature.",
            )
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, rot);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(crawler)),
            WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Object(heir)),
            WaitingFor::OptionalEffectChoice { .. } => accept(),
            _ => None,
        });
        assert_eq!(counters(&runner, heir, &CounterType::Plus1Plus1), expected);
        cast_at(&mut runner, gift, &[TargetRef::Object(heir)]);
        assert_eq!(
            counters(&runner, heir, &CounterType::Plus1Plus1),
            expected + 1
        );
    }
}

// ---------------------------------------------------------------------------
// March of Reckless Joy
// ---------------------------------------------------------------------------

const MARCH: &str = "As an additional cost to cast this spell, you may exile any number of red cards from your hand. This spell costs {2} less to cast for each card exiled this way.\nExile the top X cards of your library. You may play up to two of those cards until the end of your next turn.";

/// CR 611.2a: duas das três cartas exiladas, contando a jogada no turno seguinte; a terceira fica.
#[test]
fn march_of_reckless_joy_allows_two_plays_across_both_turns() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let march = scenario
        .add_spell_to_hand_from_oracle(P0, "March of Reckless Joy", true, MARCH)
        .with_mana_cost(mana(0, vec![ManaCostShard::X]))
        .id();
    let exiled: Vec<ObjectId> = (0..3)
        .map(|index| {
            scenario
                .add_creature_to_library_top(P0, &format!("Quiet Bear {index}"), 2, 2)
                .id()
        })
        .collect();
    scenario.with_mana_pool(P0, colorless(3));
    let mut runner = scenario.build();
    cast(&mut runner, march);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 3 }),
        WaitingFor::OptionalCostChoice { .. } => Some(GameAction::DecideOptionalCost { index: 1 }),
        WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
        _ => None,
    });
    assert!(exiled
        .iter()
        .all(|card| zone(&runner, *card) == Zone::Exile));
    let attempt = |runner: &mut GameRunner, card: ObjectId| {
        let card_id = runner.state().objects[&card].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: card,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok()
    };
    assert!(attempt(&mut runner, exiled[0]));
    settle(&mut runner, |_| None);
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert!(attempt(&mut runner, exiled[1]));
    settle(&mut runner, |_| None);
    assert!(!attempt(&mut runner, exiled[2]));
    assert_eq!(zone(&runner, exiled[1]), Zone::Battlefield);
    assert_eq!(zone(&runner, exiled[2]), Zone::Exile);
}

// ---------------------------------------------------------------------------
// Drain Life
// ---------------------------------------------------------------------------

const DRAIN: &str = "Spend only black mana on X.\nDrain Life deals X damage to any target. You gain life equal to the damage dealt, but not more life than the player's life total before the damage was dealt, the planeswalker's loyalty before the damage was dealt, or the creature's toughness.";

/// CR 608.2h: cinco de dano rendem só o que o alvo tinha — vida, lealdade ou resistência.
#[test]
fn drain_life_gains_only_what_the_target_had() {
    #[derive(Clone, Copy, PartialEq)]
    enum Aim {
        Healthy,
        Dying,
        Creature,
        Walker,
    }
    for (aimed, gained) in [
        (Aim::Healthy, 5),
        (Aim::Dying, 3),
        (Aim::Creature, 2),
        (Aim::Walker, 4),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_life(P0, 20);
        scenario.with_life(P1, if aimed == Aim::Dying { 3 } else { 20 });
        let bear = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
        let walker = scenario
            .add_planeswalker_from_oracle(P1, "Quiet Walker", "Jace", 4, "+1: You gain 1 life.")
            .id();
        let drain = scenario
            .add_spell_to_hand_from_oracle(P0, "Drain Life", false, DRAIN)
            .with_mana_cost(mana(0, vec![ManaCostShard::X]))
            .id();
        scenario.with_mana_pool(P0, pool(ManaType::Black, 5));
        let mut runner = scenario.build();
        cast(&mut runner, drain);
        play_until(
            &mut runner,
            |runner| quiet(runner) || runner.state().players[0].life != 20,
            |runner| match &runner.state().waiting_for {
                WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 5 }),
                WaitingFor::TargetSelection { .. } => aim(match aimed {
                    Aim::Healthy | Aim::Dying => TargetRef::Player(P1),
                    Aim::Creature => TargetRef::Object(bear),
                    Aim::Walker => TargetRef::Object(walker),
                }),
                WaitingFor::ManaPayment { .. } => Some(GameAction::PassPriority),
                _ => None,
            },
        );
        assert_eq!(runner.life(P0), 20 + gained);
    }
}

// ---------------------------------------------------------------------------
// Soulfire Grand Master
// ---------------------------------------------------------------------------

const SOULFIRE: &str = "Lifelink\nInstant and sorcery spells you control have lifelink.\n{2}{U/R}{U/R}: The next time you cast an instant or sorcery spell from your hand this turn, put that card into your hand instead of into your graveyard as it resolves.";

/// CR 608.2n: volta à mão só o próximo feitiço de instantânea ou feitiço conjurado da mão; uma
/// criatura não gasta o efeito, e a segunda conjuração já vai ao cemitério.
#[test]
fn soulfire_grand_master_returns_only_the_next_spell() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let master = scenario
        .add_creature_from_oracle(P0, "Soulfire Grand Master", 2, 2, SOULFIRE)
        .id();
    let balm = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 1 life.")
        .id();
    let bear = scenario.add_creature_to_hand(P0, "Quiet Bear", 2, 2).id();
    let mut runner = scenario.build();
    give(&mut runner, P0, pool(ManaType::Red, 4));
    assert!(activate(&mut runner, master, 0));
    settle(&mut runner, |_| None);
    cast(&mut runner, bear);
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, bear), Zone::Battlefield);
    cast(&mut runner, balm);
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, balm), Zone::Hand);
    cast(&mut runner, balm);
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, balm), Zone::Graveyard);
    assert_eq!(runner.life(P0), 22);
}

/// CR 701.6a: anulado, o feitiço não resolve e vai ao cemitério.
#[test]
fn a_countered_spell_does_not_come_back_to_hand() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let master = scenario
        .add_creature_from_oracle(P0, "Soulfire Grand Master", 2, 2, SOULFIRE)
        .id();
    let balm = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Balm", true, "You gain 1 life.")
        .id();
    let halt = scenario
        .add_spell_to_hand_from_oracle(P1, "Quiet Halt", true, "Counter target spell.")
        .id();
    let mut runner = scenario.build();
    give(&mut runner, P0, pool(ManaType::Blue, 4));
    assert!(activate(&mut runner, master, 0));
    settle(&mut runner, |_| None);
    cast(&mut runner, balm);
    runner.act(GameAction::PassPriority).expect("passes");
    cast_at(&mut runner, halt, &[TargetRef::Object(balm)]);
    assert_eq!(zone(&runner, balm), Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Dominion Saboteur
// ---------------------------------------------------------------------------

const SABOTEUR: &str = "You may have this creature enter as a copy of any artifact or creature on the battlefield, except it isn't legendary. If you do, it enters with additional counters on it equal to the same number and kinds of counters the copied permanent has on it.";

/// CR 707.2: a cópia não leva marcadores; os que o texto dá vêm à parte, e o original fica com os seus.
#[test]
fn dominion_saboteur_enters_with_the_same_counters() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let hydra = scenario
        .add_creature(P1, "Quiet Hydra", 0, 0)
        .as_legendary()
        .with_plus_counters(3)
        .id();
    scenario.with_counter(hydra, CounterType::Generic("charge".to_string()), 2);
    let saboteur = scenario
        .add_creature_to_hand_from_oracle(P0, "Dominion Saboteur", 1, 1, SABOTEUR)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, saboteur);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ReplacementChoice { .. } => Some(GameAction::ChooseReplacement { index: 0 }),
        WaitingFor::CopyTargetChoice { .. } => aim(TargetRef::Object(hydra)),
        _ => None,
    });
    let charge = CounterType::Generic("charge".to_string());
    for id in [hydra, saboteur] {
        assert_eq!(counters(&runner, id, &CounterType::Plus1Plus1), 3);
        assert_eq!(counters(&runner, id, &charge), 2);
    }
    assert_eq!(runner.state().objects[&saboteur].name, "Quiet Hydra");
    assert!(runner.state().objects[&saboteur]
        .card_types
        .supertypes
        .is_empty());
}

// ---------------------------------------------------------------------------
// Hama, the Bloodbender
// ---------------------------------------------------------------------------

const HAMA: &str = "When Hama enters, target opponent mills three cards. Exile up to one noncreature, nonland card from that player's graveyard. For as long as you control Hama, you may cast the exiled card during your turn by waterbending {X} rather than paying its mana cost, where X is its mana value. (While paying a waterbend cost, you can tap your artifacts and creatures to help. Each one pays for {1}.)";

/// CR 118.9 + CR 701.67a: a carta vem só do cemitério do oponente escolhido, e é conjurada no seu
/// turno, virando criaturas para pagar; no turno de outro jogador, não.
#[test]
fn hama_casts_the_exiled_card_on_your_turn_by_waterbending() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let hama = scenario
        .add_creature_to_hand_from_oracle(P0, "Hama, the Bloodbender", 2, 2, HAMA)
        .id();
    for index in 0..2 {
        scenario.add_creature(P0, &format!("Quiet Hand {index}"), 1, 1);
    }
    let balm = scenario
        .add_spell_to_graveyard(P1, "Quiet Balm", true)
        .from_oracle_text("You gain 5 life.")
        .with_mana_cost(mana(1, vec![ManaCostShard::White]))
        .id();
    let other = scenario
        .add_spell_to_graveyard(P2, "Quiet Salve", true)
        .from_oracle_text("You gain 9 life.")
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, hama);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Player(P1)),
        WaitingFor::ChooseFromZoneChoice { cards, .. } => {
            assert!(cards.contains(&balm) && !cards.contains(&other));
            Some(GameAction::SelectCards { cards: vec![balm] })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, balm), Zone::Exile);
    let attempt = |runner: &mut GameRunner| {
        let card_id = runner.state().objects[&balm].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: balm,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok()
    };
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    runner.act(GameAction::PassPriority).expect("passes");
    runner.act(GameAction::PassPriority).expect("passes");
    assert!(!attempt(&mut runner));
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    {
        let card_id = runner.state().objects[&balm].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: balm,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("casts");
    }
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ManaPayment { .. } => {
            let helper = runner.state().battlefield.iter().copied().find(|id| {
                let object = &runner.state().objects[id];
                object.controller == P0 && !object.tapped
            });
            let paid = runner
                .state()
                .battlefield
                .iter()
                .filter(|id| runner.state().objects[id].tapped)
                .count();
            Some(match helper {
                Some(object_id) if paid < 2 => GameAction::TapForConvoke {
                    object_id,
                    mana_type: ManaType::Colorless,
                },
                _ => GameAction::PassPriority,
            })
        }
        _ => None,
    });
    assert_eq!(runner.life(P0), 25);
}

// ---------------------------------------------------------------------------
// Priority Boarding
// ---------------------------------------------------------------------------

const BOARDING: &str = "Whenever you roll a die, you may reveal the top card of your library. Do this only once each turn. Whenever you reveal a card with mana value less than the result this way, you may exile it. If you do, you may play it this turn.";

/// CR 706.2 + CR 603.12: só a carta de valor de mana menor que o resultado vai ao exílio, por uma
/// habilidade própria na pilha, que dá para responder; revelar conta uma vez por turno.
#[test]
fn priority_boarding_measures_the_card_against_the_roll() {
    for (value, leaves) in [(0, true), (20, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P0, "Priority Boarding", BOARDING);
        let die = scenario
            .add_artifact_from_oracle(P0, "Quiet Die", "{0}: Roll a six-sided die.")
            .id();
        let bear = scenario
            .add_creature_to_library_top(P0, "Quiet Bear", 2, 2)
            .with_mana_cost(mana(value, vec![]))
            .id();
        let mut runner = scenario.build();
        let (mut offers, mut answerable) = (0, false);
        assert!(activate(&mut runner, die, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                offers += 1;
                accept()
            }
            WaitingFor::Priority { .. } => {
                answerable |= offers == 1 && !runner.state().stack.is_empty();
                None
            }
            _ => None,
        });
        assert_eq!(offers, if leaves { 2 } else { 1 });
        assert_eq!(answerable, leaves);
        assert_eq!(
            zone(&runner, bear),
            if leaves { Zone::Exile } else { Zone::Library }
        );
        assert!(activate(&mut runner, die, 0));
        settle(&mut runner, |_| None);
        if leaves {
            cast(&mut runner, bear);
            settle(&mut runner, |_| None);
            assert_eq!(zone(&runner, bear), Zone::Battlefield);
        }
    }
}

// ---------------------------------------------------------------------------
// Alhammarret, High Arbiter
// ---------------------------------------------------------------------------

const ARBITER: &str = "Flying\nAs Alhammarret enters, each opponent reveals their hand. You choose the name of a nonland card revealed this way.\nYour opponents can't cast spells with the chosen name (as long as this creature is on the battlefield).";

/// CR 201.4: a escolha sai das mãos reveladas dos oponentes, sem terrenos nem a sua mão.
#[test]
fn alhammarret_silences_a_name_seen_in_an_opponents_hand() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let arbiter = scenario
        .add_creature_to_hand_from_oracle(P0, "Alhammarret, High Arbiter", 5, 5, ARBITER)
        .id();
    scenario.add_spell_to_hand_from_oracle(P0, "Quiet Secret", true, "You gain 1 life.");
    scenario.add_land_to_hand(P1, "Quiet Field");
    let balm = scenario
        .add_spell_to_hand_from_oracle(P1, "Quiet Balm", true, "You gain 1 life.")
        .id();
    let salve = scenario
        .add_spell_to_hand_from_oracle(P2, "Quiet Salve", true, "You gain 1 life.")
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, arbiter);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice { options, .. } => {
            assert_eq!(options, &["Quiet Balm", "Quiet Salve"]);
            Some(GameAction::ChooseOption {
                choice: "Quiet Balm".to_string(),
            })
        }
        _ => None,
    });
    assert_eq!(zone(&runner, arbiter), Zone::Battlefield);
    let attempt = |runner: &mut GameRunner, card: ObjectId| {
        let card_id = runner.state().objects[&card].card_id;
        runner
            .act(GameAction::CastSpell {
                object_id: card,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok()
    };
    runner.act(GameAction::PassPriority).expect("passes");
    assert!(!attempt(&mut runner, balm));
    runner.act(GameAction::PassPriority).expect("passes");
    assert!(attempt(&mut runner, salve));
}

// ---------------------------------------------------------------------------
// Advice from the Fae
// ---------------------------------------------------------------------------

const ADVICE: &str = "Look at the top five cards of your library. If you control more creatures than each other player, put two of those cards into your hand. Otherwise, put one of them into your hand. Then put the rest on the bottom of your library in any order.";

/// CR 608.2c: duas cartas só com mais criaturas que cada um dos outros; empatar com um deles basta
/// para levar uma.
#[test]
fn advice_from_the_fae_keeps_two_only_with_the_most_creatures() {
    for (rivals, kept) in [([1, 0], 2), ([1, 2], 1)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        for (player, amount) in [(P0, 2), (P1, rivals[0]), (P2, rivals[1])] {
            for index in 0..amount {
                scenario.add_creature(player, &format!("Quiet Bear {index}"), 2, 2);
            }
        }
        let advice = scenario
            .add_spell_to_hand_from_oracle(P0, "Advice from the Fae", false, ADVICE)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, advice);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::DigChoice {
                cards, keep_count, ..
            } => {
                assert_eq!((cards.len(), *keep_count), (5, kept));
                Some(GameAction::SelectCards {
                    cards: cards[..*keep_count].to_vec(),
                })
            }
            _ => None,
        });
        assert_eq!(runner.state().players[0].hand.len(), kept);
        assert_eq!(runner.state().players[0].library.len(), 12 - kept);
    }
}

// ---------------------------------------------------------------------------
// Sivriss, Nightmare Speaker
// ---------------------------------------------------------------------------

const SIVRISS: &str = "{T}, Sacrifice another creature or an artifact: For each opponent, you mill a card, then return that card from your graveyard to your hand unless that player pays 3 life. (To mill a card, put the top card of your library into your graveyard.)\nChoose a Background (You can have a Background as a second commander.)";

/// CR 608.2c + CR 118.12a: uma carta por oponente; quem paga 3 de vida deixa a sua no cemitério.
#[test]
fn sivriss_returns_one_card_for_each_opponent_who_does_not_pay() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let sivriss = scenario
        .add_creature_from_oracle(P0, "Sivriss, Nightmare Speaker", 3, 3, SIVRISS)
        .id();
    scenario.add_creature(P0, "Quiet Bear", 2, 2);
    let mut runner = scenario.build();
    let before = [runner.life(P1), runner.life(P2)];
    runner
        .act(GameAction::ActivateAbility {
            source_id: sivriss,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activates");
    let mut asked = Vec::new();
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::UnlessPayment { player, .. } => {
            asked.push(*player);
            Some(GameAction::PayUnlessCost { pay: *player == P1 })
        }
        WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
            cards: choices.clone(),
        }),
        _ => None,
    });
    assert_eq!(asked, [P1, P2]);
    assert_eq!(runner.life(P1), before[0] - 3);
    assert_eq!(runner.life(P2), before[1]);
    assert_eq!(runner.state().players[0].library.len(), 10);
    assert_eq!(names(&runner, P0, Zone::Hand), ["Quiet Card 10"]);
    assert_eq!(
        names(&runner, P0, Zone::Graveyard),
        ["Quiet Bear", "Quiet Card 11"]
    );
}

// ---------------------------------------------------------------------------
// Mirror of Fate
// ---------------------------------------------------------------------------

const FATE: &str = "{T}, Sacrifice this artifact: Choose up to seven face-up exiled cards you own. Exile all the cards from your library, then put the chosen cards on top of your library.";

/// CR 608.2d: escolhe antes de a biblioteca sair, só cartas suas viradas para cima.
#[test]
fn mirror_of_fate_replaces_the_library_with_the_chosen_cards() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let mirror = scenario
        .add_artifact_from_oracle(P0, "Mirror of Fate", FATE)
        .id();
    let first = scenario.add_creature_to_exile(P0, "Quiet Bear", 2, 2).id();
    let second = scenario.add_creature_to_exile(P0, "Quiet Wolf", 2, 2).id();
    let hidden = scenario.add_creature_to_exile(P0, "Quiet Mole", 2, 2).id();
    let foreign = scenario.add_creature_to_exile(P1, "Quiet Crow", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&hidden)
        .expect("in exile")
        .face_down = true;
    assert!(activate(&mut runner, mirror, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::ChooseFromZoneChoice { cards, .. } => {
            let mut offered = cards.clone();
            offered.sort();
            assert_eq!(offered, [first, second]);
            Some(GameAction::SelectCards { cards: offered })
        }
        _ => None,
    });
    assert_eq!(
        names(&runner, P0, Zone::Library),
        ["Quiet Bear", "Quiet Wolf"]
    );
    assert_eq!(names(&runner, P0, Zone::Exile).len(), 13);
    assert_eq!(zone(&runner, foreign), Zone::Exile);
    assert_eq!(runner.state().players[1].library.len(), 12);
}

// ---------------------------------------------------------------------------
// Biomancer's Familiar
// ---------------------------------------------------------------------------

const FAMILIAR: &str = "Activated abilities of creatures you control cost {2} less to activate. This effect can't reduce the mana in that cost to less than one mana.\n{T}: The next time target creature adapts this turn, it adapts as though it had no +1/+1 counters on it.";

/// CR 701.46a: vale para a próxima adaptação daquela criatura, e só uma vez.
#[test]
fn biomancers_familiar_lets_one_adaptation_ignore_the_counters() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let familiar = scenario
        .add_creature_from_oracle(P0, "Biomancer's Familiar", 2, 2, FAMILIAR)
        .id();
    let shark = scenario
        .add_creature_from_oracle(P0, "Quiet Shark", 2, 2, "{1}: Adapt 2.")
        .with_plus_counters(1)
        .id();
    scenario.with_mana_pool(P0, colorless(3));
    let mut runner = scenario.build();
    let seen = |runner: &GameRunner| counters(runner, shark, &CounterType::Plus1Plus1);
    assert!(activate(&mut runner, shark, 0));
    settle(&mut runner, |_| None);
    assert_eq!(seen(&runner), 1);
    assert!(activate(&mut runner, familiar, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(shark)),
        _ => None,
    });
    for _ in 0..2 {
        assert!(activate(&mut runner, shark, 0));
        settle(&mut runner, |_| None);
        assert_eq!(seen(&runner), 3);
    }
}

// ---------------------------------------------------------------------------
// Saproling Burst
// ---------------------------------------------------------------------------

const BURST: &str = "Fading 7 (This enchantment enters with seven fade counters on it. At the beginning of your upkeep, remove a fade counter from it. If you can't, sacrifice it.)\nRemove a fade counter from this enchantment: Create a green Saproling creature token. It has \"This token's power and toughness are each equal to the number of fade counters on Saproling Burst.\"\nWhen this enchantment leaves the battlefield, destroy all tokens created with this enchantment. They can't be regenerated.";

/// CR 208.2a: a ficha acompanha os marcadores do encantamento, e some com ele.
#[test]
fn saproling_burst_sizes_its_tokens_by_the_counters_left() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let burst = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Saproling Burst", BURST)
        .from_oracle_text_with_keywords(&["Fading 7"], BURST)
        .id();
    let end = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet End", true, "Destroy target enchantment.")
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, burst);
    settle(&mut runner, |_| None);
    let sizes = |runner: &GameRunner| -> Vec<(Option<i32>, Option<i32>)> {
        runner
            .state()
            .objects
            .values()
            .filter(|object| object.is_token && object.zone == Zone::Battlefield)
            .map(|object| (object.power, object.toughness))
            .collect()
    };
    assert!(activate(&mut runner, burst, 0));
    settle(&mut runner, |_| None);
    assert_eq!(sizes(&runner), [(Some(6), Some(6))]);
    assert!(activate(&mut runner, burst, 0));
    settle(&mut runner, |_| None);
    assert_eq!(sizes(&runner), [(Some(5), Some(5)); 2]);
    cast_at(&mut runner, end, &[TargetRef::Object(burst)]);
    assert!(sizes(&runner).is_empty());
}

// ---------------------------------------------------------------------------
// Assemble the Team
// ---------------------------------------------------------------------------

const ASSEMBLE: &str = "Search the top third of your library, rounded up, for a card. Put that card into your hand, then shuffle.";

/// CR 701.23a + CR 107.1a: de 13 cartas, só as cinco de cima estão na busca.
#[test]
fn assemble_the_team_searches_only_the_top_third() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    scenario.add_card_to_library_top(P0, "Quiet Top");
    let assemble = scenario
        .add_spell_to_hand_from_oracle(P0, "Assemble the Team", false, ASSEMBLE)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, assemble);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::SearchChoice { cards, .. } => {
            let mut offered: Vec<&str> = cards
                .iter()
                .map(|card| runner.state().objects[card].name.as_str())
                .collect();
            offered.sort_unstable();
            assert_eq!(
                offered,
                [
                    "Quiet Card 10",
                    "Quiet Card 11",
                    "Quiet Card 8",
                    "Quiet Card 9",
                    "Quiet Top"
                ]
            );
            Some(GameAction::SelectCards {
                cards: vec![cards[0]],
            })
        }
        _ => None,
    });
    assert_eq!(runner.state().players[0].hand.len(), 1);
    assert_eq!(runner.state().players[0].library.len(), 12);
}

// ---------------------------------------------------------------------------
// Cosmos Charger
// ---------------------------------------------------------------------------

const CHARGER: &str = "Flash\nFlying\nForetelling cards from your hand costs {1} less and can be done on any player's turn.\nForetell {2}{U} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)";

/// CR 116.2h + CR 702.143a: com ela em jogo, prever custa {1} e vale no turno do oponente; sem
/// ela, só no seu.
#[test]
fn cosmos_charger_foretells_on_any_turn_for_one_less() {
    for present in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        if present {
            scenario.add_creature_from_oracle(P0, "Cosmos Charger", 3, 3, CHARGER);
        }
        let omen = scenario
            .add_spell_to_hand(P0, "Quiet Omen", true)
            .from_oracle_text_with_keywords(&["Foretell {1}"], "You gain 1 life.\nForetell {1}")
            .id();
        let mut runner = scenario.build();
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        runner.act(GameAction::PassPriority).expect("passes");
        give(&mut runner, P0, colorless(1));
        let card_id = runner.state().objects[&omen].card_id;
        let foretold = runner
            .act(GameAction::Foretell {
                object_id: omen,
                card_id,
            })
            .is_ok();
        assert_eq!(foretold, present);
        assert_eq!(
            zone(&runner, omen),
            if present { Zone::Exile } else { Zone::Hand }
        );
    }
}

// ---------------------------------------------------------------------------
// Elvish Refueler
// ---------------------------------------------------------------------------

const REFUELER: &str = "During your turn, as long as you haven't activated an exhaust ability this turn, you may activate exhaust abilities as though they haven't been activated.\nExhaust — {1}{G}: Put a +1/+1 counter on this creature. (Activate each exhaust ability only once.)";

/// CR 702.177a: uma ativação a mais por turno seu, para qualquer habilidade de exaustão sua.
#[test]
fn elvish_refueler_reuses_one_exhaust_ability_each_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1]);
    let refueler = scenario
        .add_creature_from_oracle(P0, "Elvish Refueler", 2, 3, REFUELER)
        .id();
    let engine = scenario
        .add_creature_from_oracle(
            P0,
            "Quiet Engine",
            2,
            2,
            "Exhaust — {0}: Put a +1/+1 counter on this creature.",
        )
        .id();
    let mut runner = scenario.build();
    assert!(activate(&mut runner, engine, 0));
    settle(&mut runner, |_| None);
    assert!(
        !activate(&mut runner, engine, 0),
        "already activated one this turn"
    );
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    runner.act(GameAction::PassPriority).expect("passes");
    assert!(!activate(&mut runner, engine, 0), "not your turn");
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert!(activate(&mut runner, engine, 0));
    settle(&mut runner, |_| None);
    assert!(!activate(&mut runner, engine, 0));
    assert_eq!(counters(&runner, engine, &CounterType::Plus1Plus1), 2);
    let mut purse = colorless(1);
    purse.extend(pool(ManaType::Green, 1));
    give(&mut runner, P0, purse);
    assert!(activate(&mut runner, refueler, 0), "its own was never used");
}

// ---------------------------------------------------------------------------
// Deification
// ---------------------------------------------------------------------------

const DEIFICATION: &str = "As this enchantment enters, choose a planeswalker type.\nPlaneswalkers you control of the chosen type have hexproof.\nAs long as you control a creature, if damage dealt to a planeswalker you control of the chosen type would result in all loyalty counters on it being removed, instead all but one of those counters are removed.";

/// CR 120.3c: o dano letal deixa 1 de lealdade, só no tipo escolhido e enquanto houver criatura.
#[test]
fn deification_leaves_the_last_loyalty_counter() {
    for (creature, subtype, survives) in [
        (true, "Jace", true),
        (false, "Jace", false),
        (true, "Chandra", false),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        if creature {
            scenario.add_creature(P0, "Quiet Bear", 2, 2);
        }
        let walker = scenario
            .add_planeswalker_from_oracle(P0, "Quiet Walker", subtype, 4, "+1: You gain 1 life.")
            .id();
        let deification = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Deification", DEIFICATION)
            .id();
        let blast = scenario
            .add_spell_to_hand_from_oracle(
                P1,
                "Quiet Blast",
                true,
                "Quiet Blast deals 6 damage to target planeswalker.",
            )
            .id();
        let sweep = scenario
            .add_spell_to_hand_from_oracle(
                P1,
                "Quiet Sweep",
                true,
                "Quiet Sweep deals 6 damage to each planeswalker.",
            )
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, deification);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: "Jace".to_string(),
            }),
            _ => None,
        });
        runner.act(GameAction::PassPriority).expect("passes");
        let card_id = runner.state().objects[&blast].card_id;
        let aimed = runner
            .act(GameAction::CastSpell {
                object_id: blast,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok();
        assert_eq!(aimed, subtype != "Jace", "hexproof");
        if !aimed {
            cast(&mut runner, sweep);
        }
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => aim(TargetRef::Object(walker)),
            _ => None,
        });
        assert_eq!(
            (
                zone(&runner, walker),
                counters(&runner, walker, &CounterType::Loyalty)
            ),
            if survives {
                (Zone::Battlefield, 1)
            } else {
                (Zone::Graveyard, 0)
            }
        );
    }
}

// ---------------------------------------------------------------------------
// Cosmium Catalyst
// ---------------------------------------------------------------------------

const CATALYST: &str = "{1}{R}, {T}: Choose an exiled card used to craft this artifact at random. You may cast that card without paying its mana cost.";

/// CR 702.167c: só o material que fez o artefato, sorteado, e enquanto estiver no exílio.
#[test]
fn cosmium_catalyst_casts_one_of_its_materials() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let catalyst = scenario
        .add_artifact_from_oracle(P0, "Cosmium Catalyst", CATALYST)
        .id();
    let material = scenario
        .add_spell_to_exile(P0, "Quiet Balm", true)
        .from_oracle_text("You gain 5 life.")
        .with_mana_cost(mana(7, vec![]))
        .id();
    let other = scenario
        .add_spell_to_exile(P0, "Quiet Salve", true)
        .from_oracle_text("You gain 9 life.")
        .id();
    let mut purse = colorless(1);
    purse.extend(pool(ManaType::Red, 1));
    scenario.with_mana_pool(P0, purse);
    let mut runner = scenario.build();
    runner.state_mut().exile_links.push(ExileLink {
        exiled_id: material,
        source_id: catalyst,
        kind: ExileLinkKind::CraftMaterial,
        supplier: None,
    });
    assert!(activate(&mut runner, catalyst, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::OptionalEffectChoice { .. } => accept(),
        WaitingFor::CastOffer { .. } => Some(GameAction::CastSpell {
            object_id: material,
            card_id: runner.state().objects[&material].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        }),
        _ => None,
    });
    assert_eq!(runner.life(P0), 25);
    assert_eq!(zone(&runner, other), Zone::Exile);
}

// ---------------------------------------------------------------------------
// Volcano Hellion
// ---------------------------------------------------------------------------

const HELLION: &str = "This creature has echo {X}, where X is your life total. (At the beginning of your upkeep, if this came under your control since the beginning of your last upkeep, sacrifice it unless you pay its echo cost.)\nWhen this creature enters, it deals an amount of damage of your choice to you and target creature. The damage can't be prevented.";

/// CR 702.30a + CR 107.3c: o eco custa a vida que você tem na hora; só é cobrado uma vez.
#[test]
fn volcano_hellion_charges_your_life_total_as_echo() {
    for (floating, stays) in [(17, true), (16, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1]);
        let hellion = scenario
            .add_creature_to_hand_from_oracle(P0, "Volcano Hellion", 6, 5, HELLION)
            .id();
        let bear = scenario.add_creature(P1, "Quiet Bear", 4, 4).id();
        let mut runner = scenario.build();
        cast(&mut runner, hellion);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => aim(TargetRef::Object(bear)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: "3".to_string(),
            }),
            _ => None,
        });
        assert_eq!(runner.life(P0), 17);
        assert_eq!(runner.state().objects[&bear].damage_marked, 3);
        play_until(
            &mut runner,
            |runner| {
                runner.state().active_player == P0
                    && runner.state().phase == Phase::Upkeep
                    && !runner.state().stack.is_empty()
            },
            |_| None,
        );
        give(&mut runner, P0, colorless(floating));
        let mut asked = 0;
        play_until(
            &mut runner,
            at(P0, Phase::PreCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::UnlessPayment { .. } => {
                    asked += 1;
                    Some(GameAction::PayUnlessCost { pay: stays })
                }
                _ => None,
            },
        );
        assert!(asked <= 1);
        assert_eq!(zone(&runner, hellion) == Zone::Battlefield, stays);
    }
}

// ---------------------------------------------------------------------------
// Wheel of Potential
// ---------------------------------------------------------------------------

const WHEEL: &str = "You get {E}{E}{E} (three energy counters), then you may pay any amount of {E}.\nEach player may exile their hand and draw a number of cards equal to the amount of {E} paid this way. If seven or more {E} was paid this way, you may play cards you own exiled this way until the end of your next turn.";

/// CR 107.14 + CR 608.2c: cada um compra a energia que você pagou, e só quem exila a mão; com sete
/// ou mais, só as suas cartas exiladas podem ser jogadas, e só por você.
#[test]
fn wheel_of_potential_draws_the_energy_paid() {
    for (paid, playable) in [(7, true), (6, false)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let wheel = scenario
            .add_spell_to_hand_from_oracle(P0, "Wheel of Potential", false, WHEEL)
            .id();
        let held: Vec<ObjectId> = [P0, P1, P2]
            .into_iter()
            .map(|player| {
                scenario
                    .add_creature_to_hand(player, "Quiet Bear", 2, 2)
                    .id()
            })
            .collect();
        let mut runner = scenario.build();
        runner.state_mut().players[0].energy = 4;
        cast(&mut runner, wheel);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                Some(GameAction::DecideOptionalEffect {
                    accept: *player != P2,
                })
            }
            WaitingFor::PayAmountChoice { max, .. } => {
                assert_eq!(*max, 7);
                Some(GameAction::SubmitPayAmount { amount: paid })
            }
            _ => None,
        });
        let hands: Vec<usize> = runner
            .state()
            .players
            .iter()
            .map(|player| player.hand.len())
            .collect();
        assert_eq!(hands, [paid as usize, paid as usize, 1]);
        assert_eq!(zone(&runner, held[0]), Zone::Exile);
        assert_eq!(zone(&runner, held[1]), Zone::Exile);
        for (card, allowed) in [(held[0], playable), (held[1], false)] {
            let card_id = runner.state().objects[&card].card_id;
            let done = runner
                .act(GameAction::CastSpell {
                    object_id: card,
                    card_id,
                    targets: vec![],
                    payment_mode: CastPaymentMode::Auto,
                })
                .is_ok();
            assert_eq!(done, allowed);
            settle(&mut runner, |_| None);
        }
    }
}
// ---------------------------------------------------------------------------
// Damping Sphere
// ---------------------------------------------------------------------------

const SPHERE: &str = "If a land is tapped for two or more mana, it produces {C} instead of any other type and amount.\nEach spell a player casts costs {1} more to cast for each other spell that player has cast this turn.";
const CONTAMINATION: &str = "At the beginning of your upkeep, sacrifice this enchantment unless you sacrifice a creature.\nIf a land is tapped for mana, it produces {B} instead of any other type and amount.";

fn floating(runner: &GameRunner, player: PlayerId) -> Vec<ManaType> {
    let mut types: Vec<ManaType> = runner.state().players[usize::from(player.0)]
        .mana_pool
        .units()
        .map(|unit| unit.color)
        .collect();
    types.sort_by_key(|color| format!("{color:?}"));
    types
}

/// CR 106.12b + CR 614.1a: dois ou mais manas viram um {C}; um só, de qualquer cor, não muda, e
/// um artefato que dá dois também não. Com Contamination, qualquer quantidade vira um {B}.
#[test]
fn damping_sphere_turns_two_or_more_mana_into_one_colorless() {
    let setups: [(&str, [Vec<ManaType>; 3]); 3] = [
        (
            SPHERE,
            [
                vec![ManaType::Colorless],
                vec![ManaType::Green],
                vec![ManaType::Red; 2],
            ],
        ),
        (
            CONTAMINATION,
            [
                vec![ManaType::Black],
                vec![ManaType::Black],
                vec![ManaType::Red; 2],
            ],
        ),
        (
            "Quiet.",
            [
                vec![ManaType::Green; 2],
                vec![ManaType::Green],
                vec![ManaType::Red; 2],
            ],
        ),
    ];
    for (text, expected) in setups {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_artifact_from_oracle(P1, "Quiet Engine", text);
        let grove = scenario
            .add_land_from_oracle(P0, "Quiet Grove", "{T}: Add {G}{G}.")
            .id();
        let field = scenario
            .add_land_from_oracle(P0, "Quiet Field", "{T}: Add {G}.")
            .id();
        let rock = scenario
            .add_artifact_from_oracle(P0, "Quiet Rock", "{T}: Add {R}{R}.")
            .id();
        let mut runner = scenario.build();
        for (source, types) in [grove, field, rock].into_iter().zip(expected) {
            assert!(activate(&mut runner, source, 0));
            assert_eq!(floating(&runner, P0), types);
            runner.state_mut().players[0].mana_pool.clear();
        }
    }
}

/// CR 601.2h: o pagamento automático não conta com o segundo mana que o terreno não produz mais.
#[test]
fn damping_sphere_leaves_a_two_mana_land_short_of_a_two_mana_spell() {
    for (present, lands, casts) in [(true, 1, false), (true, 2, true), (false, 1, true)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        if present {
            scenario.add_artifact_from_oracle(P1, "Damping Sphere", SPHERE);
        }
        for index in 0..lands {
            scenario.add_land_from_oracle(P0, &format!("Quiet Grove {index}"), "{T}: Add {G}{G}.");
        }
        let bear = scenario
            .add_creature_to_hand(P0, "Quiet Bear", 2, 2)
            .with_mana_cost(mana(2, vec![]))
            .id();
        let mut runner = scenario.build();
        let card_id = runner.state().objects[&bear].card_id;
        let outcome = runner.act(GameAction::CastSpell {
            object_id: bear,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        });
        let paid = outcome.is_ok();
        assert_eq!(paid, casts);
    }
}
