//! Cobertura 29/12, faixa A (jogadores e escolhas), bloco 33: cartas da triagem
//! cuja leitura parecia certa. Cada teste joga a carta pelo motor com o texto
//! Oracle verbatim, em mesa de três jogadores, para confirmar a leitura.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"));
}

fn add_mana(runner: &mut GameRunner, player: PlayerId, mana: &[(ManaType, usize)]) {
    for (kind, count) in mana {
        for _ in 0..*count {
            let unit = ManaUnit::new(*kind, ObjectId(0), false, vec![]);
            runner.state_mut().players[player.0 as usize]
                .mana_pool
                .add(unit);
        }
    }
}

/// Casts `spell`; when the cast asks for targets, answers with `targets`
/// (one per prompt slot, in order).
fn cast(runner: &mut GameRunner, spell: ObjectId, targets: Vec<TargetRef>) {
    let card_id = runner.state().objects[&spell].card_id;
    act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: CastPaymentMode::Auto,
        },
    );
    if matches!(
        runner.state().waiting_for,
        WaitingFor::TargetSelection { .. }
    ) && !targets.is_empty()
    {
        act(runner, GameAction::SelectTargets { targets });
    }
}

/// Answers every prompt until `done` holds: attackers come from `attacks`
/// (keyed by the attacking player), nobody blocks, priority is passed, and any
/// other prompt goes to `answer`, which returns the action to take.
fn drive(
    runner: &mut GameRunner,
    attacks: &[(ObjectId, AttackTarget)],
    mut answer: impl FnMut(&GameState, &WaitingFor) -> Option<GameAction>,
    done: impl Fn(&GameState) -> bool,
) {
    for _ in 0..300 {
        if done(runner.state()) {
            return;
        }
        let waiting = runner.state().waiting_for.clone();
        let action = match &waiting {
            WaitingFor::DeclareAttackers { player, .. } => GameAction::DeclareAttackers {
                attacks: attacks
                    .iter()
                    .filter(|(id, _)| runner.state().objects[id].controller == *player)
                    .filter(|(id, _)| runner.state().battlefield.contains(id))
                    .cloned()
                    .collect(),
                bands: Vec::new(),
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OrderTriggers { triggers, .. } => match answer(runner.state(), &waiting) {
                Some(action) => action,
                None => GameAction::OrderTriggers {
                    order: (0..triggers.len()).collect(),
                },
            },
            other => answer(runner.state(), other)
                .unwrap_or_else(|| panic!("unexpected prompt {other:?}")),
        };
        act(runner, action);
    }
    panic!("the game never reached the expected point");
}

/// Accepts a cast offer with the action its kind takes (CR 702.85a cascade,
/// CR 608.2g resolution casts).
/// `GameScenario::at_phase` starts the game on turn 2; a later turn of P0
/// is any turn past it.
const SCENARIO_TURN: u32 = 2;

fn accept_cast_offer(waiting: &WaitingFor) -> Option<GameAction> {
    use engine::types::actions::CastChoice;
    use engine::types::game_state::CastOfferKind;
    let WaitingFor::CastOffer { kind, .. } = waiting else {
        return None;
    };
    Some(match kind {
        CastOfferKind::Cascade { .. } => GameAction::CascadeChoice {
            choice: CastChoice::Cast,
        },
        CastOfferKind::Discover { .. } => GameAction::DiscoverChoice {
            choice: CastChoice::Cast,
        },
        CastOfferKind::GraveyardPaidCast { .. } => GameAction::GraveyardPaidCastChoice {
            choice: CastChoice::Cast,
        },
        CastOfferKind::FreeCastWindow { candidates, .. } => GameAction::FreeCastWindowChoice {
            selection: candidates.first().copied(),
        },
        _ => return None,
    })
}

fn no_prompts(_: &GameState, _: &WaitingFor) -> Option<GameAction> {
    None
}

fn stack_empty(state: &GameState) -> bool {
    state.stack.is_empty() && matches!(state.waiting_for, WaitingFor::Priority { .. })
}

// ---------------------------------------------------------------------------
// Steel Hellkite
// ---------------------------------------------------------------------------

const STEEL_HELLKITE: &str = "Flying\n\
{2}: This creature gets +1/+0 until end of turn.\n\
{X}: Destroy each nonland permanent with mana value X whose controller was dealt combat damage by this creature this turn. Activate only once each turn.";

/// CR 510.2 + CR 107.3a: after the Hellkite hits P1, X=2 destroys P1's 2-mana
/// permanents only; P2 (not hit) and the Hellkite's controller keep theirs, and
/// P1's 3-mana permanent survives.
#[test]
fn steel_hellkite_destroys_only_the_damaged_players_permanents_of_mana_value_x() {
    let mut sc = GameScenario::new_n_player(3, 301);
    sc.at_phase(Phase::PreCombatMain);
    let hellkite = sc
        .add_creature_from_oracle(P0, "Steel Hellkite", 5, 5, STEEL_HELLKITE)
        .with_mana_cost(ManaCost::generic(6))
        .id();
    let p1_two = sc
        .add_creature(P1, "Dois de P1", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let p1_three = sc
        .add_creature(P1, "Tres de P1", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let p2_two = sc
        .add_creature(P2, "Dois de P2", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mine_two = sc
        .add_creature(P0, "Dois Meu", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[(hellkite, AttackTarget::Player(P1))],
        no_prompts,
        |state| state.phase == Phase::PostCombatMain,
    );
    assert_eq!(runner.state().players[1].life, 15);
    add_mana(&mut runner, P0, &[(ManaType::Colorless, 2)]);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: hellkite,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 2 }),
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.objects[&p1_two].zone, Zone::Graveyard);
    assert_eq!(state.objects[&p1_three].zone, Zone::Battlefield);
    assert_eq!(state.objects[&p2_two].zone, Zone::Battlefield);
    assert_eq!(state.objects[&mine_two].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Deflecting Palm
// ---------------------------------------------------------------------------

const DEFLECTING_PALM: &str = "The next time a source of your choice would deal damage to you this turn, prevent that damage. If damage is prevented this way, Deflecting Palm deals that much damage to that source's controller.";

/// CR 615.7 + CR 615.5: P0 chooses P1's bolt as the source; the 3 damage to P0
/// is prevented and dealt back to P1. P2 is untouched.
#[test]
fn deflecting_palm_reflects_the_chosen_source_to_its_controller() {
    let mut sc = GameScenario::new_n_player(3, 311);
    sc.at_phase(Phase::PreCombatMain);
    let bolt = sc
        .add_spell_to_hand_from_oracle(P1, "Raio", true, "Raio deals 3 damage to target player.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let palm = sc
        .add_spell_to_hand_from_oracle(P0, "Deflecting Palm", true, DEFLECTING_PALM)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    act(&mut runner, GameAction::PassPriority);
    cast(&mut runner, bolt, vec![TargetRef::Player(P0)]);
    drive(
        &mut runner,
        &[],
        no_prompts,
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    cast(&mut runner, palm, Vec::new());
    let mut offered = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::DamageSourceChoice { options, .. } => {
                offered = options.clone();
                Some(GameAction::ChooseDamageSource { source: bolt })
            }
            _ => None,
        },
        stack_empty,
    );
    assert!(offered.contains(&bolt), "{offered:?}");
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 17, 20]);
}

// ---------------------------------------------------------------------------
// Theoretical Duplication
// ---------------------------------------------------------------------------

const THEORETICAL_DUPLICATION: &str = "Whenever a nontoken creature an opponent controls enters this turn, create a token that's a copy of that creature.";

/// CR 707.2 + CR 603.7a: this turn each nontoken creature entering under an
/// opponent (P1 or P2) gives P0 a token copy; P0's own creature does not, and
/// next turn the effect is gone.
#[test]
fn theoretical_duplication_copies_opponents_creatures_this_turn_only() {
    let mut sc = GameScenario::new_n_player(3, 321);
    sc.at_phase(Phase::PreCombatMain);
    let duplication = sc
        .add_spell_to_hand_from_oracle(P0, "Theoretical Duplication", true, THEORETICAL_DUPLICATION)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let flash_p1 = sc
        .add_creature_to_hand(P1, "Urso de P1", 2, 2)
        .with_mana_cost(ManaCost::generic(0))
        .with_keyword(engine::types::keywords::Keyword::Flash)
        .id();
    let mine = sc
        .add_creature_to_hand(P0, "Meu Urso", 2, 2)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 4]);
    }
    let mut runner = sc.build();
    cast(&mut runner, duplication, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    cast(&mut runner, mine, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    act(&mut runner, GameAction::PassPriority);
    cast(&mut runner, flash_p1, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let copies = |state: &GameState, name: &str| {
        state
            .battlefield
            .iter()
            .filter(|id| {
                let object = &state.objects[*id];
                object.is_token && object.name == name && object.controller == P0
            })
            .count()
    };
    assert_eq!(copies(runner.state(), "Urso de P1"), 1);
    assert_eq!(copies(runner.state(), "Meu Urso"), 0);
}

// ---------------------------------------------------------------------------
// Temporal Cleansing
// ---------------------------------------------------------------------------

const TEMPORAL_CLEANSING: &str = "Convoke (Your creatures can help cast this spell. Each creature you tap while casting this spell pays for {1} or one mana of that creature's color.)\n\
The owner of target nonland permanent puts it into their library second from the top or on the bottom.";

/// CR 401.7 + CR 608.2c: the owner (P1) — not the caster — chooses; picking
/// the top option puts the permanent second from the top of P1's library.
#[test]
fn temporal_cleansing_lets_the_owner_choose_second_from_top() {
    let mut sc = GameScenario::new_n_player(3, 331);
    sc.at_phase(Phase::PreCombatMain);
    let target = sc.add_creature(P1, "Alvo", 3, 3).id();
    sc.with_library_top(P1, &["Island", "Island", "Island"]);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Temporal Cleansing", false, TEMPORAL_CLEANSING)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast(&mut runner, spell, vec![TargetRef::Object(target)]);
    let mut chooser = None;
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::TopOrBottomChoice { player, .. } => {
                chooser = Some(*player);
                Some(GameAction::ChooseTopOrBottom { top: true })
            }
            _ => None,
        },
        stack_empty,
    );
    assert_eq!(chooser, Some(P1), "the owner chooses");
    let library = &runner.state().players[1].library;
    assert_eq!(library.get(1), Some(&target), "second from the top");
}

// ---------------------------------------------------------------------------
// Seal of the Guildpact
// ---------------------------------------------------------------------------

const SEAL_OF_THE_GUILDPACT: &str = "As this artifact enters, choose two colors.\n\
Each spell you cast costs {1} less to cast for each of the chosen colors it is.";

/// CR 601.2f + CR 105.2: with white and blue chosen, a white-and-blue spell
/// costs {2} less, a white one {1} less and a red one full price.
#[test]
fn seal_of_the_guildpact_discounts_per_chosen_color_of_the_spell() {
    use engine::types::mana::ManaCostShard;
    let mut sc = GameScenario::new_n_player(3, 341);
    sc.at_phase(Phase::PreCombatMain);
    let seal = sc
        .add_artifact_to_hand_from_oracle(P0, "Seal of the Guildpact", SEAL_OF_THE_GUILDPACT)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    // CR 202.2: a spell's colors come from its mana cost, so each spell's cost
    // carries its colored symbols; the Seal reduces only the generic part.
    let spells: Vec<(ObjectId, Vec<ManaCostShard>)> = [
        ("Azorio", vec![ManaCostShard::White, ManaCostShard::Blue]),
        ("Branco", vec![ManaCostShard::White]),
        ("Vermelho", vec![ManaCostShard::Red]),
    ]
    .into_iter()
    .map(|(name, shards)| {
        let id = sc
            .add_spell_to_hand_from_oracle(P0, name, false, "You gain 1 life.")
            .with_mana_cost(ManaCost::Cost {
                shards: shards.clone(),
                generic: 2,
            })
            .id();
        (id, shards)
    })
    .collect();
    let mut runner = sc.build();
    cast(&mut runner, seal, Vec::new());
    // CR 105.2: the two colors are chosen together, as one pair.
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::NamedChoice { options, .. } => {
                assert!(
                    options.iter().any(|option| option == "White, Blue"),
                    "{options:?}"
                );
                Some(GameAction::ChooseOption {
                    choice: "White, Blue".to_string(),
                })
            }
            _ => None,
        },
        stack_empty,
    );
    // Generic mana paid: {2} less for white-and-blue, {1} less for white, none
    // for red.
    for ((spell, shards), expected_generic) in spells.iter().zip([0usize, 1, 2]) {
        let colored: Vec<(ManaType, usize)> = shards
            .iter()
            .map(|shard| {
                let mana = match shard {
                    ManaCostShard::White => ManaType::White,
                    ManaCostShard::Blue => ManaType::Blue,
                    _ => ManaType::Red,
                };
                (mana, 1)
            })
            .collect();
        add_mana(&mut runner, P0, &colored);
        add_mana(&mut runner, P0, &[(ManaType::Colorless, 2)]);
        cast(&mut runner, *spell, Vec::new());
        let left = runner.state().players[0].mana_pool.total();
        assert_eq!(2 - left, expected_generic, "{spell:?}");
        drive(&mut runner, &[], no_prompts, stack_empty);
        runner.state_mut().players[0].mana_pool.clear();
    }
}

// ---------------------------------------------------------------------------
// Replicating Ring
// ---------------------------------------------------------------------------

const REPLICATING_RING: &str = "{T}: Add one mana of any color.\n\
At the beginning of your upkeep, put a night counter on this artifact. Then if it has eight or more night counters on it, remove all of them and create eight colorless snow artifact tokens named Replicated Ring with \"{T}: Add one mana of any color.\"";

/// The ring's upkeep with `night` counters already on it: returns the ring's
/// night counters afterwards and the Replicated Ring tokens P0 controls.
fn replicating_ring_upkeep(night: u32) -> (u32, usize) {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 351);
    sc.at_phase(Phase::Untap);
    let ring = sc
        .add_artifact_from_oracle(P0, "Replicating Ring", REPLICATING_RING)
        .id();
    sc.with_counter(ring, CounterType::Generic("night".to_string()), night);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.advance_until_stack_empty();
    let state = runner.state();
    let left = state.objects[&ring]
        .counters
        .get(&CounterType::Generic("night".to_string()))
        .copied()
        .unwrap_or_default();
    let tokens = state
        .battlefield
        .iter()
        .filter(|id| {
            let object = &state.objects[*id];
            object.is_token && object.name == "Replicated Ring" && object.controller == P0
        })
        .count();
    (left, tokens)
}

/// CR 122.1 + CR 111.4: the eighth night counter makes the ring remove them
/// all and create eight Replicated Ring tokens; the seventh does nothing more.
#[test]
fn replicating_ring_makes_eight_rings_on_the_eighth_night_counter() {
    assert_eq!(replicating_ring_upkeep(7), (0, 8));
    assert_eq!(replicating_ring_upkeep(5), (6, 0));
}

// ---------------------------------------------------------------------------
// Champion of Stray Souls
// ---------------------------------------------------------------------------

const CHAMPION_OF_STRAY_SOULS: &str = "{3}{B}{B}, {T}, Sacrifice X other creatures: Return X target creature cards from your graveyard to the battlefield.\n\
{5}{B}{B}: Put this card from your graveyard on top of your library.";

/// CR 107.3a + CR 601.2c: sacrificing two other creatures returns exactly two
/// targeted creature cards from P0's graveyard; the third stays, and P1's
/// graveyard card is not a legal target.
#[test]
fn champion_of_stray_souls_returns_as_many_cards_as_creatures_sacrificed() {
    let mut sc = GameScenario::new_n_player(3, 361);
    sc.at_phase(Phase::PreCombatMain);
    let champion = sc
        .add_creature_from_oracle(P0, "Champion of Stray Souls", 4, 4, CHAMPION_OF_STRAY_SOULS)
        .id();
    let fodder: Vec<ObjectId> = ["Isca A", "Isca B"]
        .iter()
        .map(|name| sc.add_creature(P0, name, 1, 1).id())
        .collect();
    let souls: Vec<ObjectId> = ["Alma A", "Alma B", "Alma C"]
        .iter()
        .map(|name| sc.add_creature_to_graveyard(P0, name, 2, 2).id())
        .collect();
    let foreign = sc.add_creature_to_graveyard(P1, "Alma de P1", 2, 2).id();
    let mut runner = sc.build();
    add_mana(&mut runner, P0, &[(ManaType::Black, 5)]);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: champion,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut legal = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 2 }),
            WaitingFor::TargetSelection { target_slots, .. } => {
                legal = target_slots[0].legal_targets.clone();
                Some(GameAction::SelectTargets {
                    targets: souls[..2].iter().map(|id| TargetRef::Object(*id)).collect(),
                })
            }
            WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
                cards: fodder.clone(),
            }),
            _ => None,
        },
        stack_empty,
    );
    assert!(!legal.contains(&TargetRef::Object(foreign)), "{legal:?}");
    let state = runner.state();
    for id in &fodder {
        assert_eq!(state.objects[id].zone, Zone::Graveyard, "sacrificed");
    }
    assert_eq!(state.objects[&souls[0]].zone, Zone::Battlefield);
    assert_eq!(state.objects[&souls[1]].zone, Zone::Battlefield);
    assert_eq!(state.objects[&souls[2]].zone, Zone::Graveyard);
    assert_eq!(state.objects[&champion].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Hostility
// ---------------------------------------------------------------------------

const HOSTILITY: &str = "Haste\n\
If a spell you control would deal damage to an opponent, prevent that damage. Create a 3/1 red Elemental Shaman creature token with haste for each 1 damage prevented this way.\n\
When Hostility is put into a graveyard from anywhere, shuffle it into its owner's library.";

/// CR 615.5 + CR 615.1: P0's 3-damage spell at P1 is prevented and becomes
/// three 3/1 Elemental Shamans with haste; the same spell aimed at a creature
/// is not prevented.
#[test]
fn hostility_turns_spell_damage_to_an_opponent_into_elementals() {
    let mut sc = GameScenario::new_n_player(3, 371);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Hostility", 6, 6, HOSTILITY);
    let bear = sc.add_creature(P2, "Urso", 2, 2).id();
    let shock_player = sc
        .add_spell_to_hand_from_oracle(P0, "Raio", true, "Raio deals 3 damage to any target.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let shock_bear = sc
        .add_spell_to_hand_from_oracle(P0, "Raio", true, "Raio deals 3 damage to any target.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast(&mut runner, shock_player, vec![TargetRef::Player(P1)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    cast(&mut runner, shock_bear, vec![TargetRef::Object(bear)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(state.players[1].life, 20, "prevented");
    assert_eq!(
        state.objects[&bear].zone,
        Zone::Graveyard,
        "creatures still take it"
    );
    let shamans: Vec<&engine::game::game_object::GameObject> = state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|object| object.is_token && object.controller == P0)
        .collect();
    assert_eq!(shamans.len(), 3);
    for shaman in shamans {
        assert_eq!((shaman.power, shaman.toughness), (Some(3), Some(1)));
        assert!(shaman.has_keyword(&engine::types::keywords::Keyword::Haste));
    }
}

// ---------------------------------------------------------------------------
// Citadel Siege
// ---------------------------------------------------------------------------

const CITADEL_SIEGE: &str = "As this enchantment enters, choose Khans or Dragons.\n\
• Khans — At the beginning of combat on your turn, put two +1/+1 counters on target creature you control.\n\
• Dragons — At the beginning of combat on each opponent's turn, tap target creature that player controls.";

/// CR 614.12 + CR 115.1: with Dragons chosen, at the beginning of combat on
/// P1's turn the Siege taps a creature P1 controls — P2's creature and P0's own
/// are not legal targets.
#[test]
fn citadel_siege_dragons_taps_a_creature_of_the_active_opponent() {
    let mut sc = GameScenario::new_n_player(3, 381);
    sc.at_phase(Phase::PreCombatMain);
    let siege = sc
        .add_enchantment_to_hand_from_oracle(P0, "Citadel Siege", CITADEL_SIEGE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mine = sc.add_creature(P0, "Meu", 2, 2).id();
    let p1_creature = sc.add_creature(P1, "De P1", 2, 2).id();
    // A second creature of P1 makes the target a real choice.
    let p1_second = sc.add_creature(P1, "Outro de P1", 2, 2).id();
    let p2_creature = sc.add_creature(P2, "De P2", 2, 2).id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 3]);
    }
    let mut runner = sc.build();
    cast(&mut runner, siege, Vec::new());
    let mut legal = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::NamedChoice { options, .. } => {
                assert!(
                    options.iter().any(|option| option == "Dragons"),
                    "{options:?}"
                );
                Some(GameAction::ChooseOption {
                    choice: "Dragons".to_string(),
                })
            }
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                legal = target_slots[0].legal_targets.clone();
                Some(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(p1_creature)),
                })
            }
            _ => None,
        },
        |state| state.active_player == P1 && state.phase == Phase::PostCombatMain,
    );
    legal.sort_by_key(|target| format!("{target:?}"));
    let mut expected = vec![TargetRef::Object(p1_creature), TargetRef::Object(p1_second)];
    expected.sort_by_key(|target| format!("{target:?}"));
    assert_eq!(legal, expected);
    let state = runner.state();
    assert!(state.objects[&p1_creature].tapped);
    assert!(!state.objects[&p2_creature].tapped);
    assert!(!state.objects[&mine].tapped);
}

// ---------------------------------------------------------------------------
// Become the Pilot
// ---------------------------------------------------------------------------

const BECOME_THE_PILOT: &str = "Enchant noncommander creature\n\
You control enchanted creature.\n\
Enchanted creature gets +2/+2 and can't be blocked unless it's attacking its owner or a permanent its owner controls.";

/// Steals P1's creature with the Aura and attacks `defender` with it next
/// turn; returns whether any creature of the defender may block it.
fn pilot_attack_is_blockable(defender: PlayerId) -> bool {
    let mut sc = GameScenario::new_n_player(3, 391);
    sc.at_phase(Phase::PreCombatMain);
    let stolen = sc.add_creature(P1, "Roubado", 3, 3).id();
    sc.add_creature(P1, "Guarda de P1", 1, 1);
    sc.add_creature(P2, "Guarda de P2", 1, 1);
    let aura = sc
        .add_enchantment_to_hand_from_oracle(P0, "Become the Pilot", BECOME_THE_PILOT)
        .with_mana_cost(ManaCost::generic(0))
        .with_subtypes(vec!["Aura"])
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 6]);
    }
    let mut runner = sc.build();
    cast(&mut runner, aura, vec![TargetRef::Object(stolen)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    {
        let state = runner.state();
        assert_eq!(state.objects[&stolen].controller, P0);
        assert_eq!(
            (
                state.objects[&stolen].power,
                state.objects[&stolen].toughness
            ),
            (Some(5), Some(5))
        );
    }
    // Next turn of P0: the stolen creature has been under P0's control since
    // the turn began, so it may attack (CR 302.6).
    drive(&mut runner, &[], no_prompts, |state| {
        state.active_player == P0
            && state.turn_number > SCENARIO_TURN
            && state.phase == Phase::PreCombatMain
    });
    drive(
        &mut runner,
        &[(stolen, AttackTarget::Player(defender))],
        no_prompts,
        |state| {
            matches!(state.waiting_for, WaitingFor::DeclareBlockers { .. })
                || state.phase == Phase::PostCombatMain
        },
    );
    match &runner.state().waiting_for {
        WaitingFor::DeclareBlockers {
            valid_block_targets,
            ..
        } => valid_block_targets
            .values()
            .any(|attackers| attackers.contains(&stolen)),
        _ => false,
    }
}

/// CR 303.4 + CR 509.1b: P0 steals P1's creature (+2/+2); attacking P2 it
/// can't be blocked, but attacking its owner P1 it can.
#[test]
fn become_the_pilot_steals_and_is_unblockable_except_against_its_owner() {
    assert!(!pilot_attack_is_blockable(P2), "unblockable against P2");
    assert!(pilot_attack_is_blockable(P1), "its owner may block it");
}

// ---------------------------------------------------------------------------
// The War Doctor
// ---------------------------------------------------------------------------

const THE_WAR_DOCTOR: &str = "Whenever one or more other permanents phase out and whenever one or more other cards are put into exile from anywhere, put a time counter on The War Doctor.\n\
Whenever The War Doctor attacks, it deals damage equal to the number of time counters on it to any target. If a creature dealt damage this way would die this turn, exile it instead.";

/// CR 122.1 + CR 614.6: a card exiled from a graveyard adds a time counter
/// (2 → 3); on attack the Doctor deals 3 damage to P2's 3/3, which is exiled
/// instead of dying — and that exile adds one more counter.
#[test]
fn the_war_doctor_counts_exiles_and_exiles_what_its_attack_kills() {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 401);
    sc.at_phase(Phase::PreCombatMain);
    let doctor = sc
        .add_creature_from_oracle(P0, "The War Doctor", 3, 5, THE_WAR_DOCTOR)
        .id();
    sc.with_counter(doctor, CounterType::Time, 2);
    let victim = sc.add_creature(P2, "Vitima", 3, 3).id();
    let corpse = sc.add_creature_to_graveyard(P1, "Cadaver", 1, 1).id();
    let exile = sc
        .add_spell_to_hand_from_oracle(P0, "Banir", true, "Exile target card from a graveyard.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast(&mut runner, exile, vec![TargetRef::Object(corpse)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    let time = |runner: &GameRunner| {
        runner.state().objects[&doctor]
            .counters
            .get(&CounterType::Time)
            .copied()
            .unwrap_or_default()
    };
    assert_eq!(time(&runner), 3, "the exiled card adds a counter");
    drive(
        &mut runner,
        &[(doctor, AttackTarget::Player(P1))],
        |_, waiting| match waiting {
            WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(victim)),
            }),
            _ => None,
        },
        |state| state.phase == Phase::PostCombatMain,
    );
    assert_eq!(
        runner.state().objects[&victim].zone,
        Zone::Exile,
        "exiled instead"
    );
    assert_eq!(time(&runner), 4, "its exile adds one more");
    assert_eq!(runner.state().players[1].life, 17);
}

// ---------------------------------------------------------------------------
// Vivien, Champion of the Wilds
// ---------------------------------------------------------------------------

const VIVIEN: &str = "You may cast creature spells as though they had flash.\n\
+1: Until your next turn, up to one target creature gains reach and vigilance.\n\
−2: Look at the top three cards of your library. Exile one face down and put the rest on the bottom of your library in any order. For as long as it remains exiled, you may cast it if it's a creature spell.";

/// CR 702.8a + CR 601.2: the −2 exiles one of the top three face down and
/// bottoms the other two; the exiled creature card can then be cast from exile,
/// at instant speed during an opponent's turn thanks to the static.
#[test]
fn vivien_exiles_a_creature_and_lets_it_be_cast_at_flash_speed() {
    let mut sc = GameScenario::new_n_player(3, 411);
    sc.at_phase(Phase::PreCombatMain);
    let vivien = sc
        .add_planeswalker_from_oracle(P0, "Vivien, Champion of the Wilds", "Vivien", 4, VIVIEN)
        .id();
    let land_a = sc.add_land_to_library_top(P0, "Forest").id();
    let beast = sc
        .add_creature_to_library_top(P0, "Fera", 4, 4)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let land_b = sc.add_land_to_library_top(P0, "Forest").id();
    sc.with_library_top(P0, &["Island"]);
    let mut runner = sc.build();
    // The Island was put on top last; move it below so the three on top are
    // Forest, Fera, Forest.
    let island = *runner.state().players[0].library.front().unwrap();
    {
        let library = &mut runner.state_mut().players[0].library;
        library.retain(|id| *id != island);
        library.push_back(island);
    }
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: vivien,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::DigChoice { .. } => Some(GameAction::SelectCards { cards: vec![beast] }),
            WaitingFor::DigBottomOrder { .. } => Some(GameAction::SelectCards {
                cards: vec![land_a, land_b],
            }),
            _ => None,
        },
        stack_empty,
    );
    {
        let state = runner.state();
        assert_eq!(state.objects[&beast].zone, Zone::Exile);
        assert!(state.objects[&beast].face_down);
        let library = &state.players[0].library;
        let bottom: Vec<ObjectId> = library.iter().rev().take(2).copied().collect();
        assert!(bottom.contains(&land_a) && bottom.contains(&land_b));
    }
    drive(&mut runner, &[], no_prompts, |state| {
        state.active_player == P1 && state.phase == Phase::PreCombatMain
    });
    add_mana(&mut runner, P0, &[(ManaType::Green, 4)]);
    drive(
        &mut runner,
        &[],
        no_prompts,
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    cast(&mut runner, beast, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(state.objects[&beast].zone, Zone::Battlefield);
    assert_eq!(state.objects[&beast].controller, P0);
}

// ---------------------------------------------------------------------------
// Desert Warfare
// ---------------------------------------------------------------------------

const DESERT_WARFARE: &str = "Whenever you sacrifice a Desert and whenever a Desert card is put into your graveyard from your hand or library, put that card onto the battlefield under your control at the beginning of your next end step.\n\
At the beginning of combat on your turn, if you control five or more Deserts, create that many 1/1 red, green, and white Sand Warrior creature tokens. They gain haste.";

fn desert_warfare_board(deserts: usize) -> (GameScenario, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 421);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Desert Warfare", DESERT_WARFARE);
    let lands = (0..deserts)
        .map(|i| {
            sc.add_land(P0, &format!("Deserto {i}"))
                .with_subtypes(vec!["Desert"])
                .id()
        })
        .collect();
    // An opponent's Desert never counts toward "you control".
    sc.add_land(P1, "Deserto de P1")
        .with_subtypes(vec!["Desert"]);
    (sc, lands)
}

fn sand_warriors(state: &GameState) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let object = &state.objects[id];
            object.is_token && object.controller == P0
        })
        .collect()
}

/// CR 603.4 + CR 111.4: with five Deserts the combat trigger makes five 1/1
/// Sand Warriors that gain haste; with four it makes none.
#[test]
fn desert_warfare_makes_a_warrior_per_desert_at_five_or_more() {
    use engine::types::keywords::Keyword;
    for (deserts, expected) in [(5usize, 5usize), (4, 0)] {
        let (sc, _) = desert_warfare_board(deserts);
        let mut runner = sc.build();
        drive(&mut runner, &[], no_prompts, |state| {
            state.phase == Phase::DeclareAttackers || state.phase == Phase::PostCombatMain
        });
        let state = runner.state();
        let warriors = sand_warriors(state);
        assert_eq!(warriors.len(), expected, "{deserts} Deserts");
        for id in warriors {
            let warrior = &state.objects[&id];
            assert_eq!((warrior.power, warrior.toughness), (Some(1), Some(1)));
            assert!(warrior.has_keyword(&Keyword::Haste));
        }
    }
}

/// CR 603.7a + CR 701.21a: a Desert P0 sacrifices comes back under P0's
/// control at the beginning of P0's next end step.
#[test]
fn desert_warfare_returns_a_sacrificed_desert_at_the_end_step() {
    let (mut sc, lands) = desert_warfare_board(1);
    let sacrifice = sc
        .add_spell_to_hand_from_oracle(P0, "Oferenda", false, "Sacrifice a land.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    cast(&mut runner, sacrifice, Vec::new());
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::EffectZoneChoice { .. } | WaitingFor::PayCost { .. } => {
                Some(GameAction::SelectCards {
                    cards: vec![lands[0]],
                })
            }
            _ => None,
        },
        stack_empty,
    );
    assert_eq!(runner.state().objects[&lands[0]].zone, Zone::Graveyard);
    drive(&mut runner, &[], no_prompts, |state| {
        state.phase == Phase::Cleanup || state.active_player != P0
    });
    let desert = &runner.state().objects[&lands[0]];
    assert_eq!(desert.zone, Zone::Battlefield);
    assert_eq!(desert.controller, P0);
}

// ---------------------------------------------------------------------------
// Vault 101: Birthday Party
// ---------------------------------------------------------------------------

const VAULT_101: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\n\
I — Create a 1/1 white Human Soldier creature token and a Food token. (A Food token is an artifact with \"{2}, {T}, Sacrifice this token: You gain 3 life.\")\n\
II, III — You may put an Aura or Equipment card from your hand or graveyard onto the battlefield. If an Equipment is put onto the battlefield this way, you may attach it to a creature you control.";

/// CR 714.2b + CR 301.5: chapter II puts an Equipment card from P0's
/// graveyard onto the battlefield and attaches it to a creature P0 controls;
/// P1's Equipment card is not offered.
#[test]
fn vault_101_chapter_two_brings_back_an_equipment_and_attaches_it() {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 431);
    sc.at_phase(Phase::PreCombatMain);
    let saga = sc
        .add_enchantment_from_oracle(P0, "Vault 101: Birthday Party", VAULT_101)
        .with_subtypes(vec!["Saga"])
        // CR 714.2: the chapter abilities are read with the Saga subtype in place.
        .from_oracle_text(VAULT_101)
        .id();
    sc.with_counter(saga, CounterType::Lore, 1);
    let bear = sc.add_creature(P0, "Urso", 2, 2).id();
    let sword = sc
        .add_artifact_to_graveyard(P0, "Espada")
        .from_oracle_text("Equipped creature gets +2/+0.\nEquip {2}")
        .with_subtypes(vec!["Equipment"])
        .id();
    // A second Equipment card of P0's, so the pick is a real choice rather than
    // the single candidate the engine takes by itself.
    let dagger = sc
        .add_artifact_to_graveyard(P0, "Adaga")
        .from_oracle_text("Equipped creature gets +1/+0.\nEquip {1}")
        .with_subtypes(vec!["Equipment"])
        .id();
    let foreign = sc
        .add_artifact_to_graveyard(P1, "Espada de P1")
        .from_oracle_text("Equipped creature gets +2/+0.\nEquip {2}")
        .with_subtypes(vec!["Equipment"])
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 4]);
    }
    let mut runner = sc.build();
    // P0's next turn: the lore counter added after the draw step triggers II.
    let mut offered = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::ChooseFromZoneChoice { cards, .. }
            | WaitingFor::EffectZoneChoice { cards, .. } => {
                offered = cards.clone();
                Some(GameAction::SelectCards { cards: vec![sword] })
            }
            WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(bear)),
            }),
            _ => None,
        },
        |state| {
            state.active_player == P0
                && state.turn_number > SCENARIO_TURN
                && state.phase == Phase::PreCombatMain
                && stack_empty(state)
        },
    );
    assert!(
        offered.contains(&sword) && offered.contains(&dagger) && !offered.contains(&foreign),
        "{offered:?}"
    );
    let state = runner.state();
    assert_eq!(state.objects[&sword].zone, Zone::Battlefield);
    assert_eq!(state.objects[&dagger].zone, Zone::Graveyard);
    assert_eq!(state.objects[&bear].power, Some(4), "attached to the bear");
    assert_eq!(state.objects[&foreign].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Rain of Riches
// ---------------------------------------------------------------------------

const RAIN_OF_RICHES: &str = "When this enchantment enters, create two Treasure tokens.\n\
The first spell you cast each turn that mana from a Treasure was spent to cast has cascade. (When you cast the spell, exile cards from the top of your library until you exile a nonland card that costs less. You may cast it without paying its mana cost. Put the exiled cards on the bottom in a random order.)";

/// CR 702.85a + CR 601.2h: the Rain's two Treasures pay for two 1-mana spells;
/// only the first of them cascades (into the 0-mana life spell on top), the
/// second does not.
#[test]
fn rain_of_riches_gives_cascade_only_to_the_first_treasure_spell() {
    let mut sc = GameScenario::new_n_player(3, 441);
    sc.at_phase(Phase::PreCombatMain);
    let rain = sc
        .add_enchantment_to_hand_from_oracle(P0, "Rain of Riches", RAIN_OF_RICHES)
        .with_mana_cost(ManaCost::zero())
        .id();
    let spells: Vec<ObjectId> = ["Primeira", "Segunda"]
        .iter()
        .map(|name| {
            sc.add_spell_to_hand_from_oracle(P0, name, false, "You gain 1 life.")
                .with_mana_cost(ManaCost::generic(1))
                .id()
        })
        .collect();
    let hits: Vec<ObjectId> = ["Bonus A", "Bonus B"]
        .iter()
        .map(|name| {
            sc.add_spell_to_library_top(P0, name, false)
                .from_oracle_text("You gain 3 life.")
                .with_mana_cost(ManaCost::zero())
                .id()
        })
        .collect();
    let mut runner = sc.build();
    cast(&mut runner, rain, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let treasures = runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name == "Treasure")
        .count();
    assert_eq!(treasures, 2);
    let mut cascades = 0;
    for spell in &spells {
        cast(&mut runner, *spell, Vec::new());
        drive(
            &mut runner,
            &[],
            |_, waiting| match waiting {
                WaitingFor::CastOffer { .. } => {
                    cascades += 1;
                    accept_cast_offer(waiting)
                }
                _ => None,
            },
            stack_empty,
        );
    }
    assert_eq!(cascades, 1, "only the first Treasure spell cascades");
    assert_eq!(
        runner.state().players[0].life,
        25,
        "1 + 1 + 3 from the cascade"
    );
    let cast_hits = hits
        .iter()
        .filter(|id| runner.state().objects[*id].zone == Zone::Graveyard)
        .count();
    assert_eq!(cast_hits, 1);
}

// ---------------------------------------------------------------------------
// Belisarius Cawl
// ---------------------------------------------------------------------------

const BELISARIUS_CAWL: &str = "Ultima Founding — {T}, Tap two untapped artifacts you control: Create a 2/2 white Astartes Warrior creature token with vigilance.\n\
Master of Machines — {T}, Tap X untapped creatures you control: Look at the top X cards of your library. You may reveal an artifact card from among them and put it into your hand. Put the rest on the bottom of your library in a random order.";

/// CR 107.3a + CR 701.20a: tapping two other creatures looks at exactly the
/// top two cards; the artifact goes to the hand, the other to the bottom, and
/// the third card stays on top.
#[test]
fn belisarius_cawl_looks_at_as_many_cards_as_creatures_tapped() {
    let mut sc = GameScenario::new_n_player(3, 451);
    sc.at_phase(Phase::PreCombatMain);
    let cawl = sc
        .add_creature_from_oracle(P0, "Belisarius Cawl", 2, 4, BELISARIUS_CAWL)
        .id();
    let crew: Vec<ObjectId> = ["Servo A", "Servo B"]
        .iter()
        .map(|name| sc.add_creature(P0, name, 1, 1).id())
        .collect();
    let third = sc.add_land_to_library_top(P0, "Island").id();
    let miss = sc.add_land_to_library_top(P0, "Forest").id();
    let relic = sc
        .add_creature_to_library_top(P0, "Reliquia", 1, 1)
        .as_artifact()
        .id();
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: cawl,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut looked = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::ChooseXValue { .. } => Some(GameAction::ChooseX { value: 2 }),
            WaitingFor::PayCost { .. } => Some(GameAction::SelectCards {
                cards: crew.clone(),
            }),
            WaitingFor::DigChoice { cards, .. } => {
                looked = cards.clone();
                Some(GameAction::SelectCards { cards: vec![relic] })
            }
            _ => None,
        },
        stack_empty,
    );
    let mut looked_sorted = looked.clone();
    looked_sorted.sort();
    let mut expected = vec![relic, miss];
    expected.sort();
    assert_eq!(looked_sorted, expected, "exactly the top two");
    let state = runner.state();
    assert_eq!(state.objects[&relic].zone, Zone::Hand);
    assert_eq!(state.players[0].library.front(), Some(&third));
    assert_eq!(state.players[0].library.back(), Some(&miss));
    for id in &crew {
        assert!(state.objects[id].tapped);
    }
}

// ---------------------------------------------------------------------------
// Blue Mage's Cane
// ---------------------------------------------------------------------------

const BLUE_MAGES_CANE: &str = "Job select\n\
Equipped creature gets +0/+2, is a Wizard in addition to its other types, and has \"Whenever this creature attacks, exile up to one target instant or sorcery card from defending player's graveyard. If you do, copy it. You may cast the copy by paying {3} rather than paying its mana cost.\"\n\
Spirit of the Whalaqee — Equip {2}";

/// CR 702.6a + CR 707.12: equipped and attacking P1, the creature exiles an
/// instant from P1's graveyard (P2's sorcery is not a legal target) and P0
/// casts the copy for {3}, dealing 3 damage to P2.
#[test]
fn blue_mages_cane_casts_a_copy_of_the_defenders_instant_for_three() {
    let mut sc = GameScenario::new_n_player(3, 471);
    sc.at_phase(Phase::PreCombatMain);
    let bearer = sc.add_creature(P0, "Portador", 2, 2).id();
    let cane = {
        let mut builder = sc.add_artifact_from_oracle(P0, "Blue Mage's Cane", BLUE_MAGES_CANE);
        builder.with_subtypes(vec!["Equipment"]);
        builder.id()
    };
    let bolt = sc
        .add_spell_to_graveyard(P1, "Raio", true)
        .from_oracle_text("Raio deals 3 damage to target player.")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let other = sc
        .add_spell_to_graveyard(P2, "Feitico de P2", false)
        .from_oracle_text("You gain 5 life.")
        .id();
    // Two lands pay the equip cost, three more the copy.
    for _ in 0..5 {
        sc.add_basic_land(P0, engine::types::mana::ManaColor::Blue);
    }
    let mut runner = sc.build();
    // Job select makes a Hero token and attaches the Cane to it on entry; the
    // Cane here was put onto the battlefield directly, so equip it by hand.
    let equip_index = runner.state().objects[&cane].abilities.len() - 1;
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: cane,
            ability_index: equip_index,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::TargetSelection { .. } | WaitingFor::EquipTarget { .. } => {
                Some(GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(bearer)],
                })
            }
            _ => None,
        },
        stack_empty,
    );
    assert_eq!(
        runner.state().objects[&bearer].toughness,
        Some(4),
        "equipped"
    );
    let mut legal = Vec::new();
    drive(
        &mut runner,
        &[(bearer, AttackTarget::Player(P1))],
        |_, waiting| match waiting {
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                legal = target_slots[0].legal_targets.clone();
                Some(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(bolt)),
                })
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P2)],
            }),
            WaitingFor::CastOffer { .. } => accept_cast_offer(waiting),
            _ => None,
        },
        |state| state.phase == Phase::CombatDamage || state.phase == Phase::PostCombatMain,
    );
    assert!(legal.contains(&TargetRef::Object(bolt)));
    assert!(!legal.contains(&TargetRef::Object(other)), "{legal:?}");
    assert_eq!(runner.state().objects[&bolt].zone, Zone::Exile);
    assert_eq!(
        runner.state().players[2].life,
        17,
        "the copy was cast for {{3}}"
    );
}

// ---------------------------------------------------------------------------
// Indulge // Excess
// ---------------------------------------------------------------------------

const INDULGE: &str = "Whenever a creature you control attacks this turn, create a 1/1 green and white Citizen creature token that's tapped and attacking.";
const EXCESS: &str = "Aftermath (Cast this spell only from your graveyard. Then exile it.)\n\
Create a Treasure token for each creature you controlled that dealt combat damage to a player this turn.";

/// CR 603.7a + CR 506.3: after Indulge, each of P0's two attackers brings a
/// tapped and attacking Citizen; all four deal combat damage to players, so
/// Excess (each half played as its own card here) makes four Treasures. A
/// creature that stayed home adds nothing.
#[test]
fn indulge_makes_attacking_citizens_and_excess_counts_the_damage_dealers() {
    let mut sc = GameScenario::new_n_player(3, 481);
    sc.at_phase(Phase::PreCombatMain);
    let attackers: Vec<ObjectId> = ["Atacante A", "Atacante B"]
        .iter()
        .map(|name| sc.add_creature(P0, name, 2, 2).id())
        .collect();
    sc.add_creature(P0, "Em Casa", 2, 2);
    let indulge = sc
        .add_spell_to_hand_from_oracle(P0, "Indulge", false, INDULGE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let excess = sc
        .add_spell_to_graveyard(P0, "Excess", false)
        .from_oracle_text_with_keywords(&["Aftermath"], EXCESS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    cast(&mut runner, indulge, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    drive(
        &mut runner,
        &[
            (attackers[0], AttackTarget::Player(P1)),
            (attackers[1], AttackTarget::Player(P2)),
        ],
        // CR 508.4: each Citizen enters attacking a player its controller picks.
        |_, waiting| match waiting {
            WaitingFor::EntryAttackTargetChoice { valid_targets, .. } => {
                Some(GameAction::ChooseEntryAttackTarget {
                    target: valid_targets[0].clone(),
                })
            }
            _ => None,
        },
        |state| state.phase == Phase::PostCombatMain && stack_empty(state),
    );
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life.iter().sum::<i32>(), 60 - 2 - 2 - 1 - 1, "{life:?}");
    cast(&mut runner, excess, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    let treasures = state
        .battlefield
        .iter()
        .filter(|id| state.objects[*id].name == "Treasure" && state.objects[*id].controller == P0)
        .count();
    assert_eq!(treasures, 4);
    assert_eq!(
        state.objects[&excess].zone,
        Zone::Exile,
        "aftermath exiles it"
    );
}

// ---------------------------------------------------------------------------
// Bigger on the Inside
// ---------------------------------------------------------------------------

const BIGGER_ON_THE_INSIDE: &str = "Enchant artifact or land\n\
Enchanted permanent has \"{T}: Target player adds two mana of any one color. The next spell they cast this turn has cascade.\" (When they cast their next spell, they exile cards from the top of their library until they exile a nonland card that costs less. They may cast it without paying its mana cost. They put the exiled cards on the bottom in a random order.)";

/// CR 605.1a + CR 702.85a: P0 taps the enchanted land targeting P1; P1 gets
/// two mana and P1's next spell this turn (an instant cast with that mana)
/// cascades into the free life spell on top of P1's library.
#[test]
fn bigger_on_the_inside_gives_the_target_player_mana_and_a_cascade() {
    let mut sc = GameScenario::new_n_player(3, 491);
    sc.at_phase(Phase::PreCombatMain);
    let land = sc.add_basic_land(P0, engine::types::mana::ManaColor::Green);
    let aura = sc
        .add_enchantment_to_hand_from_oracle(P0, "Bigger on the Inside", BIGGER_ON_THE_INSIDE)
        .with_mana_cost(ManaCost::zero())
        .with_subtypes(vec!["Aura"])
        .id();
    let p1_spell = sc
        .add_spell_to_hand_from_oracle(P1, "Instantaneo", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let hit = sc
        .add_spell_to_library_top(P1, "Premio", false)
        .from_oracle_text("You gain 3 life.")
        .with_mana_cost(ManaCost::generic(1))
        .id();
    let mut runner = sc.build();
    cast(&mut runner, aura, vec![TargetRef::Object(land)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    let granted = runner.state().objects[&land].abilities.len() - 1;
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: land,
            ability_index: granted,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P1)],
            }),
            WaitingFor::ChooseManaColor { .. } => Some(GameAction::ChooseManaColor {
                choice: engine::types::game_state::ManaChoice::SingleColor(ManaType::Red),
                count: 2,
            }),
            _ => None,
        },
        stack_empty,
    );
    assert_eq!(runner.state().players[1].mana_pool.total(), 2);
    act(&mut runner, GameAction::PassPriority);
    cast(&mut runner, p1_spell, Vec::new());
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::CastOffer { .. } => accept_cast_offer(waiting),
            _ => None,
        },
        stack_empty,
    );
    assert_eq!(runner.state().players[1].life, 24, "1 + 3 from the cascade");
    assert_eq!(runner.state().objects[&hit].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Murkfiend Liege
// ---------------------------------------------------------------------------

const MURKFIEND_LIEGE: &str = "Other green creatures you control get +1/+1.\n\
Other blue creatures you control get +1/+1.\n\
Untap all green and/or blue creatures you control during each other player's untap step.";

/// CR 502.3 + CR 613.4c: a green-and-blue creature gets +2/+2, a red one
/// nothing; P0's tapped green and blue creatures untap in P1's untap step,
/// while the red one stays tapped.
#[test]
fn murkfiend_liege_pumps_by_color_and_untaps_on_other_players_turns() {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 501);
    sc.at_phase(Phase::End);
    sc.add_creature_from_oracle(P0, "Murkfiend Liege", 4, 4, MURKFIEND_LIEGE)
        .with_color(vec![ManaColor::Green, ManaColor::Blue]);
    let hybrid = sc
        .add_creature(P0, "Simic", 2, 2)
        .with_color(vec![ManaColor::Green, ManaColor::Blue])
        .id();
    let red = sc
        .add_creature(P0, "Vermelho", 2, 2)
        .with_color(vec![ManaColor::Red])
        .id();
    let foreign = sc
        .add_creature(P2, "Verde de P2", 2, 2)
        .with_color(vec![ManaColor::Green])
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 3]);
    }
    let mut runner = sc.build();
    for id in [hybrid, red, foreign] {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    drive(&mut runner, &[], no_prompts, |state| {
        state.active_player == P1 && state.phase == Phase::Upkeep
    });
    let state = runner.state();
    assert_eq!(
        (
            state.objects[&hybrid].power,
            state.objects[&hybrid].toughness
        ),
        (Some(4), Some(4))
    );
    assert_eq!(state.objects[&red].power, Some(2));
    assert_eq!(
        state.objects[&foreign].power,
        Some(2),
        "only creatures you control"
    );
    assert!(
        !state.objects[&hybrid].tapped,
        "untapped in P1's untap step"
    );
    assert!(state.objects[&red].tapped);
    assert!(state.objects[&foreign].tapped);
}

// ---------------------------------------------------------------------------
// Port Razer
// ---------------------------------------------------------------------------

const PORT_RAZER: &str = "Whenever this creature deals combat damage to a player, untap each creature you control. After this phase, there is an additional combat phase.\n\
This creature can't attack a player it has already attacked this turn.";

/// CR 500.8 + CR 508.1c: after hitting P1, Port Razer untaps and gets an extra
/// combat in which P1 is no longer a legal player to attack but P2 is.
#[test]
fn port_razer_attacks_again_but_only_a_player_it_has_not_attacked() {
    let mut sc = GameScenario::new_n_player(3, 511);
    sc.at_phase(Phase::PreCombatMain);
    let razer = sc
        .add_creature_from_oracle(P0, "Port Razer", 4, 4, PORT_RAZER)
        .id();
    let mut runner = sc.build();
    let mut combats = 0;
    let mut second_targets = Vec::new();
    let mut third_targets = vec![AttackTarget::Player(P1)];
    for _ in 0..200 {
        let state = runner.state();
        if combats >= 2 && state.phase == Phase::PostCombatMain && stack_empty(state) {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::DeclareAttackers {
                valid_attack_targets_by_attacker,
                ..
            } => {
                combats += 1;
                if combats == 1 {
                    GameAction::DeclareAttackers {
                        attacks: vec![(razer, AttackTarget::Player(P1))],
                        bands: Vec::new(),
                    }
                } else if combats >= 3 {
                    // Hitting P2 earned a third combat, but both players have
                    // now been attacked this turn.
                    third_targets = valid_attack_targets_by_attacker
                        .as_ref()
                        .and_then(|map| map.get(&razer).cloned())
                        .unwrap_or_default();
                    GameAction::DeclareAttackers {
                        attacks: Vec::new(),
                        bands: Vec::new(),
                    }
                } else {
                    second_targets = valid_attack_targets_by_attacker
                        .as_ref()
                        .and_then(|map| map.get(&razer).cloned())
                        .unwrap_or_default();
                    GameAction::DeclareAttackers {
                        attacks: vec![(razer, AttackTarget::Player(P2))],
                        bands: Vec::new(),
                    }
                }
            }
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut runner, action);
    }
    assert_eq!(combats, 3, "each hit adds an additional combat phase");
    assert!(
        !second_targets.contains(&AttackTarget::Player(P1)),
        "{second_targets:?}"
    );
    assert!(second_targets.contains(&AttackTarget::Player(P2)));
    assert!(third_targets.is_empty(), "{third_targets:?}");
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 16, 16]);
}

// ---------------------------------------------------------------------------
// Vizkopa Guildmage
// ---------------------------------------------------------------------------

const VIZKOPA_GUILDMAGE: &str = "{1}{W}{B}: Target creature gains lifelink until end of turn.\n\
{1}{W}{B}: Whenever you gain life this turn, each opponent loses that much life.";

/// CR 603.7a + CR 119.3: after the second ability, gaining 3 life makes each
/// opponent (P1 and P2) lose 3; the next turn the effect is gone.
#[test]
fn vizkopa_guildmage_drains_each_opponent_for_life_gained_this_turn() {
    let mut sc = GameScenario::new_n_player(3, 521);
    sc.at_phase(Phase::PreCombatMain);
    let mage = sc
        .add_creature_from_oracle(P0, "Vizkopa Guildmage", 2, 2, VIZKOPA_GUILDMAGE)
        .id();
    let gains: Vec<ObjectId> = (0..2)
        .map(|i| {
            sc.add_spell_to_hand_from_oracle(P0, &format!("Vida {i}"), true, "You gain 3 life.")
                .with_mana_cost(ManaCost::zero())
                .id()
        })
        .collect();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 4]);
    }
    let mut runner = sc.build();
    add_mana(
        &mut runner,
        P0,
        &[
            (ManaType::Colorless, 1),
            (ManaType::White, 1),
            (ManaType::Black, 1),
        ],
    );
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: mage,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    cast(&mut runner, gains[0], Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![23, 17, 17]);
    drive(&mut runner, &[], no_prompts, |state| {
        state.active_player == P1 && state.phase == Phase::PreCombatMain
    });
    drive(
        &mut runner,
        &[],
        no_prompts,
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    cast(&mut runner, gains[1], Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![26, 17, 17], "the effect ended with the turn");
}

// ---------------------------------------------------------------------------
// Massacre Girl
// ---------------------------------------------------------------------------

const MASSACRE_GIRL: &str = "Menace\n\
When Massacre Girl enters, each other creature gets -1/-1 until end of turn. Whenever a creature dies this turn, each creature other than Massacre Girl gets -1/-1 until end of turn.";

/// CR 603.7a + CR 704.5f: the entry gives -1/-1, killing the 1/1; that death
/// gives another -1/-1, killing the 2/2s; those deaths finish the 3/3 and
/// 4/4. Massacre Girl survives.
#[test]
fn massacre_girl_chains_deaths_across_the_table() {
    let mut sc = GameScenario::new_n_player(3, 531);
    sc.at_phase(Phase::PreCombatMain);
    let girl = sc
        .add_creature_to_hand_from_oracle(P0, "Massacre Girl", 4, 4, MASSACRE_GIRL)
        .with_mana_cost(ManaCost::zero())
        .id();
    let victims: Vec<ObjectId> = [
        (P1, "Um", 1),
        (P2, "Dois A", 2),
        (P0, "Dois B", 2),
        (P1, "Tres", 3),
        (P2, "Quatro", 4),
    ]
    .iter()
    .map(|(seat, name, size)| sc.add_creature(*seat, name, *size, *size).id())
    .collect();
    let mut runner = sc.build();
    cast(&mut runner, girl, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    for id in &victims {
        assert_eq!(
            state.objects[id].zone,
            Zone::Graveyard,
            "{}",
            state.objects[id].name
        );
    }
    assert_eq!(state.objects[&girl].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Prophetic Bolt
// ---------------------------------------------------------------------------

const PROPHETIC_BOLT: &str = "Prophetic Bolt deals 4 damage to any target. Look at the top four cards of your library. Put one of those cards into your hand and the rest on the bottom of your library in any order.";

/// CR 120.3 + CR 701.20a: 4 damage to P2, then one of the top four cards goes
/// to the hand and the other three to the bottom; the fifth card is now on top.
#[test]
fn prophetic_bolt_deals_four_and_keeps_one_of_four() {
    let mut sc = GameScenario::new_n_player(3, 541);
    sc.at_phase(Phase::PreCombatMain);
    let fifth = sc.add_land_to_library_top(P0, "Quinta").id();
    let top: Vec<ObjectId> = ["A", "B", "C", "D"]
        .iter()
        .map(|name| sc.add_land_to_library_top(P0, name).id())
        .collect();
    let bolt = sc
        .add_spell_to_hand_from_oracle(P0, "Prophetic Bolt", true, PROPHETIC_BOLT)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    cast(&mut runner, bolt, vec![TargetRef::Player(P2)]);
    let keep = top[1];
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::DigChoice { cards, .. } => {
                assert_eq!(cards.len(), 4);
                Some(GameAction::SelectCards { cards: vec![keep] })
            }
            WaitingFor::DigBottomOrder { cards, .. } => Some(GameAction::SelectCards {
                cards: cards.clone(),
            }),
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.players[2].life, 16);
    assert_eq!(state.objects[&keep].zone, Zone::Hand);
    assert_eq!(state.players[0].library.front(), Some(&fifth));
    assert_eq!(state.players[0].library.len(), 4);
}

// ---------------------------------------------------------------------------
// Ulasht, the Hate Seed
// ---------------------------------------------------------------------------

const ULASHT: &str = "Ulasht enters with a +1/+1 counter on it for each other red creature you control and a +1/+1 counter on it for each other green creature you control.\n\
{1}, Remove a +1/+1 counter from Ulasht: Choose one —\n\
• Ulasht deals 1 damage to target creature.\n\
• Create a 1/1 green Saproling creature token.";

/// CR 614.1c + CR 122.6: a red-and-green creature counts twice, a red one
/// once, an opponent's red creature not at all: three counters.
#[test]
fn ulasht_enters_with_a_counter_per_other_red_and_per_other_green_creature() {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 551);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Gruul", 2, 2)
        .with_color(vec![ManaColor::Red, ManaColor::Green]);
    sc.add_creature(P0, "Rubro", 2, 2)
        .with_color(vec![ManaColor::Red]);
    sc.add_creature(P1, "Rubro de P1", 2, 2)
        .with_color(vec![ManaColor::Red]);
    let ulasht = sc
        .add_creature_to_hand_from_oracle(P0, "Ulasht, the Hate Seed", 0, 0, ULASHT)
        .with_mana_cost(ManaCost::zero())
        .with_color(vec![ManaColor::Red, ManaColor::Green])
        .id();
    let mut runner = sc.build();
    cast(&mut runner, ulasht, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(state.objects[&ulasht].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&ulasht]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(3)
    );
}

// ---------------------------------------------------------------------------
// Ulamog's Nullifier
// ---------------------------------------------------------------------------

const ULAMOGS_NULLIFIER: &str = "Devoid (This card has no color.)\n\
Flash\n\
Flying\n\
When this creature enters, you may put two cards your opponents own from exile into their owners' graveyards. If you do, counter target spell.";

/// CR 701.6a + CR 608.2c: with one card exiled from each opponent, the
/// Nullifier puts both into their owners' graveyards and counters P1's spell;
/// P0's own exiled card is not a choice.
#[test]
fn ulamogs_nullifier_processes_two_opponent_cards_to_counter_a_spell() {
    let mut sc = GameScenario::new_n_player(3, 561);
    sc.at_phase(Phase::PreCombatMain);
    let p1_exiled = sc.add_creature_to_exile(P1, "Exilado de P1", 1, 1).id();
    let p2_exiled = sc.add_creature_to_exile(P2, "Exilado de P2", 1, 1).id();
    let mine = sc.add_creature_to_exile(P0, "Exilado Meu", 1, 1).id();
    let bolt = sc
        .add_spell_to_hand_from_oracle(P1, "Raio", true, "Raio deals 3 damage to target player.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let nullifier = sc
        .add_creature_to_hand_from_oracle(P0, "Ulamog's Nullifier", 2, 3, ULAMOGS_NULLIFIER)
        .with_mana_cost(ManaCost::zero())
        .with_keyword(engine::types::keywords::Keyword::Flash)
        .id();
    let mut runner = sc.build();
    act(&mut runner, GameAction::PassPriority);
    cast(&mut runner, bolt, vec![TargetRef::Player(P0)]);
    drive(
        &mut runner,
        &[],
        no_prompts,
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    cast(&mut runner, nullifier, Vec::new());
    let mut offered = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::TriggerTargetSelection { .. } => Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(bolt)),
            }),
            WaitingFor::PayCost { choices, .. }
            | WaitingFor::EffectZoneChoice { cards: choices, .. } => {
                offered = choices.clone();
                Some(GameAction::SelectCards {
                    cards: vec![p1_exiled, p2_exiled],
                })
            }
            _ => None,
        },
        stack_empty,
    );
    assert!(!offered.contains(&mine), "{offered:?}");
    let state = runner.state();
    assert_eq!(state.objects[&p1_exiled].zone, Zone::Graveyard);
    assert_eq!(state.objects[&p2_exiled].zone, Zone::Graveyard);
    assert_eq!(state.objects[&mine].zone, Zone::Exile);
    assert_eq!(state.players[0].life, 20, "the bolt was countered");
    assert_eq!(state.objects[&bolt].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Krang, the All-Powerful
// ---------------------------------------------------------------------------

const KRANG: &str = "If a player drawing a card causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.\n\
Whenever a player draws their second card each turn, put a +1/+1 counter on Krang.";

/// CR 603.2d + CR 121.2: P1 drawing two cards triggers P0's "whenever a
/// player draws a card" twice per card (4 life) and Krang's second-card
/// trigger twice (two counters); P1's own draw trigger is not doubled.
#[test]
fn krang_doubles_draw_triggers_of_its_controllers_permanents() {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 571);
    sc.at_phase(Phase::PreCombatMain);
    let krang = sc
        .add_creature_from_oracle(P0, "Krang, the All-Powerful", 3, 3, KRANG)
        .as_artifact_creature()
        .id();
    sc.add_enchantment_from_oracle(
        P0,
        "Biblioteca",
        "Whenever a player draws a card, you gain 1 life.",
    );
    sc.add_enchantment_from_oracle(
        P1,
        "Biblioteca de P1",
        "Whenever a player draws a card, you gain 1 life.",
    );
    let draw = sc
        .add_spell_to_hand_from_oracle(P1, "Saber", true, "Draw two cards.")
        .with_mana_cost(ManaCost::zero())
        .id();
    sc.with_library_top(P1, &["Island"; 4]);
    let mut runner = sc.build();
    act(&mut runner, GameAction::PassPriority);
    cast(&mut runner, draw, Vec::new());
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.players[0].life, 24, "two draws, each trigger doubled");
    assert_eq!(state.players[1].life, 22, "P1's trigger is not doubled");
    assert_eq!(
        state.objects[&krang]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(2)
    );
}

// ---------------------------------------------------------------------------
// Green Slime
// ---------------------------------------------------------------------------

const GREEN_SLIME: &str = "Flash\n\
When this creature enters, counter target activated or triggered ability from an artifact or enchantment source. If a permanent's ability is countered this way, destroy that permanent.\n\
Foretell {G} (During your turn, you may pay {2} and exile this card from your hand face down. Cast it on a later turn for its foretell cost.)";

/// CR 701.6b + CR 113.7a: P1 activates an artifact's ability; P0 flashes in
/// Green Slime, which counters that ability and destroys the artifact.
#[test]
fn green_slime_counters_an_artifacts_ability_and_destroys_it() {
    let mut sc = GameScenario::new_n_player(3, 581);
    sc.at_phase(Phase::PreCombatMain);
    let relic = sc
        .add_artifact_from_oracle(P1, "Reliquia", "{T}: You gain 2 life.")
        .id();
    let slime = sc
        .add_creature_to_hand_from_oracle(P0, "Green Slime", 2, 2, GREEN_SLIME)
        .with_mana_cost(ManaCost::zero())
        .with_keyword(engine::types::keywords::Keyword::Flash)
        .id();
    let mut runner = sc.build();
    act(&mut runner, GameAction::PassPriority);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: relic,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        no_prompts,
        |state| matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0),
    );
    cast(&mut runner, slime, Vec::new());
    drive(
        &mut runner,
        &[],
        |state, waiting| match waiting {
            WaitingFor::TriggerTargetSelection { target_slots, .. } => {
                let ability = state
                    .stack
                    .iter()
                    .find(|entry| entry.source_id == relic)
                    .expect("the relic's ability is on the stack")
                    .id;
                assert!(target_slots[0]
                    .legal_targets
                    .contains(&TargetRef::Object(ability)));
                Some(GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(ability)),
                })
            }
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.players[1].life, 20, "countered");
    assert_eq!(state.objects[&relic].zone, Zone::Graveyard, "destroyed");
}

// ---------------------------------------------------------------------------
// Skyhunter Strike Force
// ---------------------------------------------------------------------------

const SKYHUNTER_STRIKE_FORCE: &str = "Flying\n\
Melee (Whenever this creature attacks, it gets +1/+1 until end of turn for each opponent you attacked this combat.)\n\
Lieutenant — As long as you control your commander, other creatures you control have melee.";

/// CR 702.121a + CR 506.2: attacking P1 with the Strike Force and P2 with
/// another creature, melee counts two opponents: +2/+2. Without a commander
/// the other creature has no melee and stays 2/2.
#[test]
fn skyhunter_strike_force_melee_counts_each_opponent_attacked() {
    let mut sc = GameScenario::new_n_player(3, 591);
    sc.at_phase(Phase::PreCombatMain);
    let force = sc
        .add_creature_from_oracle(P0, "Skyhunter Strike Force", 2, 2, SKYHUNTER_STRIKE_FORCE)
        .id();
    let partner = sc.add_creature(P0, "Parceiro", 2, 2).id();
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[
            (force, AttackTarget::Player(P1)),
            (partner, AttackTarget::Player(P2)),
        ],
        no_prompts,
        |state| {
            (state.phase == Phase::DeclareBlockers || state.phase == Phase::CombatDamage)
                && state.stack.is_empty()
        },
    );
    let state = runner.state();
    assert_eq!(
        (state.objects[&force].power, state.objects[&force].toughness),
        (Some(4), Some(4))
    );
    assert_eq!(
        state.objects[&partner].power,
        Some(2),
        "no melee without a commander"
    );
}

// ---------------------------------------------------------------------------
// Wulfgar of Icewind Dale
// ---------------------------------------------------------------------------

const WULFGAR: &str = "Melee (Whenever this creature attacks, it gets +1/+1 until end of turn for each opponent you attacked this combat.)\n\
If a creature you control attacking causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.";

/// CR 603.2d + CR 702.121a: Wulfgar's melee triggers twice (+2/+2 per
/// opponent attacked: one opponent → 6/6), and another permanent's attack
/// trigger ("you gain 1 life") also triggers twice.
#[test]
fn wulfgar_doubles_attack_triggers_including_its_own_melee() {
    let mut sc = GameScenario::new_n_player(3, 601);
    sc.at_phase(Phase::PreCombatMain);
    // The card's keywords list names "Melee", as the card data does.
    let wulfgar = sc
        .add_creature(P0, "Wulfgar of Icewind Dale", 4, 4)
        .from_oracle_text_with_keywords(&["Melee"], WULFGAR)
        .id();
    sc.add_enchantment_from_oracle(
        P0,
        "Grito",
        "Whenever a creature you control attacks, you gain 1 life.",
    );
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[(wulfgar, AttackTarget::Player(P1))],
        no_prompts,
        |state| {
            (state.phase == Phase::DeclareBlockers || state.phase == Phase::CombatDamage)
                && state.stack.is_empty()
        },
    );
    let state = runner.state();
    assert_eq!(
        (
            state.objects[&wulfgar].power,
            state.objects[&wulfgar].toughness
        ),
        (Some(6), Some(6))
    );
    assert_eq!(state.players[0].life, 22);
}

// ---------------------------------------------------------------------------
// Primaris Chaplain
// ---------------------------------------------------------------------------

const PRIMARIS_CHAPLAIN: &str = "Battle cry (Whenever this creature attacks, each other attacking creature gets +1/+0 until end of turn.)\n\
Rosarius — Whenever this creature attacks, it gains indestructible until end of turn.";

/// CR 702.91a: battle cry pumps each other attacker +1/+0 (not the Chaplain),
/// and Rosarius makes the Chaplain indestructible this turn.
#[test]
fn primaris_chaplain_battle_cries_and_turns_indestructible() {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new_n_player(3, 611);
    sc.at_phase(Phase::PreCombatMain);
    // The card's keywords list names "Battle cry", as the card data does.
    let chaplain = sc
        .add_creature(P0, "Primaris Chaplain", 3, 3)
        .from_oracle_text_with_keywords(&["Battle cry"], PRIMARIS_CHAPLAIN)
        .id();
    let other = sc.add_creature(P0, "Irmao", 2, 2).id();
    let home = sc.add_creature(P0, "Em Casa", 2, 2).id();
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[
            (chaplain, AttackTarget::Player(P1)),
            (other, AttackTarget::Player(P2)),
        ],
        no_prompts,
        |state| {
            (state.phase == Phase::DeclareBlockers || state.phase == Phase::CombatDamage)
                && state.stack.is_empty()
        },
    );
    let state = runner.state();
    assert_eq!(state.objects[&other].power, Some(3));
    assert_eq!(state.objects[&home].power, Some(2), "not attacking");
    assert_eq!(
        state.objects[&chaplain].power,
        Some(3),
        "battle cry skips itself"
    );
    assert!(state.objects[&chaplain].has_keyword(&Keyword::Indestructible));
}

// ---------------------------------------------------------------------------
// Raffine's Guidance
// ---------------------------------------------------------------------------

const RAFFINES_GUIDANCE: &str = "Enchant creature\n\
Enchanted creature gets +1/+1.\n\
You may cast this card from your graveyard by paying {2}{W} rather than paying its mana cost.";

/// CR 601.2b + CR 118.9: the Aura is cast from P0's graveyard for {2}{W} and
/// gives +1/+1.
#[test]
fn raffines_guidance_is_cast_from_the_graveyard_for_its_alternative_cost() {
    let mut sc = GameScenario::new_n_player(3, 621);
    sc.at_phase(Phase::PreCombatMain);
    let bear = sc.add_creature(P0, "Urso", 2, 2).id();
    let aura = sc
        .add_spell_to_graveyard(P0, "Raffine's Guidance", false)
        .from_oracle_text(RAFFINES_GUIDANCE)
        .with_mana_cost(ManaCost::generic(0))
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .id();
    let mut runner = sc.build();
    add_mana(
        &mut runner,
        P0,
        &[(ManaType::Colorless, 2), (ManaType::White, 1)],
    );
    cast(&mut runner, aura, vec![TargetRef::Object(bear)]);
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(bear)],
            }),
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.objects[&aura].zone, Zone::Battlefield);
    assert_eq!(state.objects[&bear].power, Some(3));
    assert_eq!(state.players[0].mana_pool.total(), 0, "paid {{2}}{{W}}");
}

// ---------------------------------------------------------------------------
// Spellbinding Soprano
// ---------------------------------------------------------------------------

const SPELLBINDING_SOPRANO: &str = "Whenever this creature attacks, instant and sorcery spells you cast this turn cost {1} less to cast.\n\
Encore {3}{R} ({3}{R}, Exile this card from your graveyard: For each opponent, create a token copy that attacks that opponent this turn if able. They gain haste. Sacrifice them at the beginning of the next end step. Activate only as a sorcery.)";

/// CR 601.2f + CR 611.2a: after the Soprano attacks, a {2} instant costs {1}
/// for the rest of the turn; a creature spell does not get cheaper.
#[test]
fn spellbinding_soprano_discounts_instants_and_sorceries_after_attacking() {
    let mut sc = GameScenario::new_n_player(3, 631);
    sc.at_phase(Phase::PreCombatMain);
    let soprano = sc
        .add_creature_from_oracle(P0, "Spellbinding Soprano", 2, 2, SPELLBINDING_SOPRANO)
        .id();
    let instant = sc
        .add_spell_to_hand_from_oracle(P0, "Instantaneo", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let creature = sc
        .add_creature_to_hand(P0, "Criatura", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[(soprano, AttackTarget::Player(P1))],
        no_prompts,
        |state| state.phase == Phase::PostCombatMain && stack_empty(state),
    );
    add_mana(&mut runner, P0, &[(ManaType::Colorless, 4)]);
    cast(&mut runner, instant, Vec::new());
    assert_eq!(runner.state().players[0].mana_pool.total(), 3, "paid {{1}}");
    drive(&mut runner, &[], no_prompts, stack_empty);
    cast(&mut runner, creature, Vec::new());
    assert_eq!(runner.state().players[0].mana_pool.total(), 1, "paid {{2}}");
}

// ---------------------------------------------------------------------------
// Herald of Amity
// ---------------------------------------------------------------------------

const HERALD_OF_AMITY: &str = "Flying\n\
When this creature enters, exile the top eight cards of your library. You may cast an Aura spell from among them without paying its mana cost. Then put the rest on the bottom of your library in a random order.\n\
Whenever this creature attacks, it gets +X/+X until end of turn, where X is the number of Auras you control.";

/// CR 601.2 + CR 401.4: the Herald exiles eight cards, casts the Aura among
/// them for free on itself, and the other seven go to the bottom; the ninth
/// card is now on top.
#[test]
fn herald_of_amity_casts_a_free_aura_from_the_top_eight() {
    let mut sc = GameScenario::new_n_player(3, 641);
    sc.at_phase(Phase::PreCombatMain);
    let ninth = sc.add_land_to_library_top(P0, "Nona").id();
    let mut eight = Vec::new();
    for i in 0..7 {
        eight.push(sc.add_land_to_library_top(P0, &format!("Terra {i}")).id());
    }
    let aura = sc
        .add_spell_to_library_top(P0, "Bencao", false)
        .from_oracle_text("Enchant creature\nEnchanted creature gets +1/+1.")
        .with_mana_cost(ManaCost::generic(3))
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .id();
    let herald = sc
        .add_creature_to_hand_from_oracle(P0, "Herald of Amity", 2, 2, HERALD_OF_AMITY)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    cast(&mut runner, herald, Vec::new());
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::EffectZoneChoice { .. } | WaitingFor::ChooseFromZoneChoice { .. } => {
                Some(GameAction::SelectCards { cards: vec![aura] })
            }
            WaitingFor::CastOffer { .. } => accept_cast_offer(waiting),
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(herald)],
            }),
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.objects[&aura].zone, Zone::Battlefield);
    assert_eq!(state.objects[&herald].power, Some(3));
    assert_eq!(state.players[0].library.front(), Some(&ninth));
    for id in &eight {
        assert_eq!(state.objects[id].zone, Zone::Library);
    }
}

// ---------------------------------------------------------------------------
// Showdown of the Skalds
// ---------------------------------------------------------------------------

const SHOWDOWN_OF_THE_SKALDS: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\n\
I — Exile the top four cards of your library. Until the end of your next turn, you may play those cards.\n\
II, III — Whenever you cast a spell this turn, put a +1/+1 counter on target creature you control.";

/// CR 714.2b + CR 611.2a: chapter I exiles the top four cards and P0 may play
/// them this turn (a land and a spell are played); the next card stays on top.
#[test]
fn showdown_of_the_skalds_lets_the_four_exiled_cards_be_played() {
    let mut sc = GameScenario::new_n_player(3, 651);
    sc.at_phase(Phase::PreCombatMain);
    let fifth = sc.add_land_to_library_top(P0, "Quinta").id();
    let spell = sc
        .add_spell_to_library_top(P0, "Exilado", true)
        .from_oracle_text("You gain 2 life.")
        .with_mana_cost(ManaCost::zero())
        .id();
    sc.add_land_to_library_top(P0, "Plains");
    sc.add_land_to_library_top(P0, "Plains");
    let land = sc.add_land_to_library_top(P0, "Mountain").id();
    let saga = sc
        .add_enchantment_to_hand_from_oracle(P0, "Showdown of the Skalds", SHOWDOWN_OF_THE_SKALDS)
        .with_mana_cost(ManaCost::zero())
        .with_subtypes(vec!["Saga"])
        // CR 714.2: the chapter abilities are read with the Saga subtype in place.
        .from_oracle_text(SHOWDOWN_OF_THE_SKALDS)
        .id();
    let mut runner = sc.build();
    cast(&mut runner, saga, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Exile);
    assert_eq!(runner.state().players[0].library.front(), Some(&fifth));
    let card_id = runner.state().objects[&land].card_id;
    act(
        &mut runner,
        GameAction::PlayLand {
            object_id: land,
            card_id,
        },
    );
    cast(&mut runner, spell, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(state.objects[&land].zone, Zone::Battlefield);
    assert_eq!(state.players[0].life, 22);
}

// ---------------------------------------------------------------------------
// Tato Farmer
// ---------------------------------------------------------------------------

const TATO_FARMER: &str = "Landfall — Whenever a land you control enters, you may get two rad counters.\n\
{T}: Put target land card in a graveyard that was milled this turn onto the battlefield tapped under your control.";

/// CR 701.17a + CR 115.1: a land card P1 milled this turn is a legal target
/// and enters tapped under P0's control; a land card that was already in a
/// graveyard is not a legal target.
#[test]
fn tato_farmer_takes_a_land_card_milled_this_turn() {
    let mut sc = GameScenario::new_n_player(3, 661);
    sc.at_phase(Phase::PreCombatMain);
    let farmer = sc
        .add_creature_from_oracle(P0, "Tato Farmer", 1, 4, TATO_FARMER)
        .id();
    let old = sc.add_land_to_graveyard(P2, "Velha").id();
    let milled = sc.add_land_to_library_top(P1, "Moida").id();
    let mill = sc
        .add_spell_to_hand_from_oracle(P0, "Moer", true, "Target player mills a card.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    cast(&mut runner, mill, vec![TargetRef::Player(P1)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    assert_eq!(runner.state().objects[&milled].zone, Zone::Graveyard);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: farmer,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut legal = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::TargetSelection { target_slots, .. } => {
                legal = target_slots[0].legal_targets.clone();
                Some(GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(milled)],
                })
            }
            // Landfall: the stolen land entering under P0's control offers the
            // two rad counters.
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        },
        stack_empty,
    );
    assert!(!legal.contains(&TargetRef::Object(old)), "{legal:?}");
    let state = runner.state();
    assert_eq!(state.objects[&milled].zone, Zone::Battlefield);
    assert_eq!(state.objects[&milled].controller, P0);
    assert!(state.objects[&milled].tapped);
}

// ---------------------------------------------------------------------------
// The Master, Transcendent
// ---------------------------------------------------------------------------

const THE_MASTER_TRANSCENDENT: &str = "When The Master enters, target player gets two rad counters.\n\
{T}: Put target creature card in a graveyard that was milled this turn onto the battlefield under your control. It's a green Mutant with base power and toughness 3/3. (It loses its other colors and creature types.)";

/// CR 613.1d + CR 613.4b: a creature card P2 milled this turn enters under
/// P0's control as a green 3/3 Mutant, losing its other colors and types.
#[test]
fn the_master_transcendent_reanimates_a_milled_creature_as_a_green_mutant() {
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 671);
    sc.at_phase(Phase::PreCombatMain);
    let master = sc
        .add_creature_from_oracle(
            P0,
            "The Master, Transcendent",
            2,
            4,
            THE_MASTER_TRANSCENDENT,
        )
        .id();
    let milled = sc
        .add_creature_to_library_top(P2, "Dragao Moido", 6, 6)
        .with_color(vec![ManaColor::Red])
        .with_subtypes(vec!["Dragon"])
        .id();
    let mill = sc
        .add_spell_to_hand_from_oracle(P0, "Moer", true, "Target player mills a card.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    // The creature-type catalog the card database supplies in a real game
    // (CR 205.3m), so "loses its other creature types" knows Dragon is one.
    runner.state_mut().all_creature_types = vec![
        "Dragon".into(),
        "Mutant".into(),
        "Time Lord".into(),
        "Rogue".into(),
    ];
    cast(&mut runner, mill, vec![TargetRef::Player(P2)]);
    drive(&mut runner, &[], no_prompts, stack_empty);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: master,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(milled)],
            }),
            _ => None,
        },
        stack_empty,
    );
    let mutant = &runner.state().objects[&milled];
    assert_eq!(mutant.zone, Zone::Battlefield);
    assert_eq!(mutant.controller, P0);
    assert_eq!((mutant.power, mutant.toughness), (Some(3), Some(3)));
    assert_eq!(mutant.color, vec![ManaColor::Green]);
    assert!(mutant.card_types.subtypes.iter().any(|s| s == "Mutant"));
    assert!(!mutant.card_types.subtypes.iter().any(|s| s == "Dragon"));
}

// ---------------------------------------------------------------------------
// Experimental Augury
// ---------------------------------------------------------------------------

const EXPERIMENTAL_AUGURY: &str = "Look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order. Proliferate. (Choose any number of permanents and/or players, then give each another counter of each kind already there.)";

/// CR 701.34a + CR 701.20a: one of three goes to the hand, two to the bottom;
/// proliferate adds a counter to the chosen permanent and player only (P2's
/// poison is left alone).
#[test]
fn experimental_augury_keeps_one_of_three_and_proliferates_the_chosen() {
    use engine::types::counter::CounterType;
    let mut sc = GameScenario::new_n_player(3, 681);
    sc.at_phase(Phase::PreCombatMain);
    let fourth = sc.add_land_to_library_top(P0, "Quarta").id();
    let top: Vec<ObjectId> = ["A", "B", "C"]
        .iter()
        .map(|name| sc.add_land_to_library_top(P0, name).id())
        .collect();
    let mine = sc.add_creature(P0, "Com Marcador", 2, 2).id();
    sc.with_counter(mine, CounterType::Plus1Plus1, 1);
    let theirs = sc.add_creature(P1, "Marcado de P1", 2, 2).id();
    sc.with_counter(theirs, CounterType::Plus1Plus1, 1);
    let augury = sc
        .add_spell_to_hand_from_oracle(P0, "Experimental Augury", true, EXPERIMENTAL_AUGURY)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.state_mut().players[2].poison_counters = 1;
    runner.state_mut().players[1].poison_counters = 1;
    cast(&mut runner, augury, Vec::new());
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::DigChoice { .. } => Some(GameAction::SelectCards {
                cards: vec![top[0]],
            }),
            WaitingFor::DigBottomOrder { cards, .. } => Some(GameAction::SelectCards {
                cards: cards.clone(),
            }),
            WaitingFor::ProliferateChoice { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(mine), TargetRef::Player(P1)],
            }),
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.objects[&top[0]].zone, Zone::Hand);
    assert_eq!(state.players[0].library.front(), Some(&fourth));
    assert_eq!(
        state.objects[&mine]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(2)
    );
    assert_eq!(
        state.objects[&theirs]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(1)
    );
    assert_eq!(state.players[1].poison_counters, 2);
    assert_eq!(state.players[2].poison_counters, 1);
}

// ---------------------------------------------------------------------------
// Territorial Hellkite
// ---------------------------------------------------------------------------

const TERRITORIAL_HELLKITE: &str = "Flying, haste\n\
At the beginning of combat on your turn, choose an opponent at random that this creature didn't attack during your last combat. This creature attacks that player this combat if able. If you can't choose an opponent this way, tap this creature.";

/// Plays P0's combat with the Hellkite: returns the opponent the engine
/// accepted as the attacked player after trying the other one first (which
/// the attack requirement refuses).
fn territorial_hellkite_combat(runner: &mut GameRunner, hellkite: ObjectId) -> PlayerId {
    drive(runner, &[], no_prompts, |state| {
        state.active_player == P0
            && matches!(state.waiting_for, WaitingFor::DeclareAttackers { .. })
    });
    let mut accepted = None;
    for defender in [P1, P2] {
        let attempt = runner.act(GameAction::DeclareAttackers {
            attacks: vec![(hellkite, AttackTarget::Player(defender))],
            bands: Vec::new(),
        });
        if attempt.is_ok() {
            accepted = Some(defender);
            break;
        }
    }
    let defender = accepted.expect("one of the two opponents is the chosen one");
    drive(runner, &[], no_prompts, |state| {
        state.phase == Phase::PostCombatMain && stack_empty(state)
    });
    defender
}

/// CR 508.1d: the Hellkite must attack the randomly chosen
/// opponent; on the next turn the chosen opponent is the other one, since the
/// first was attacked during P0's last combat.
#[test]
fn territorial_hellkite_attacks_a_different_opponent_each_turn() {
    let mut sc = GameScenario::new_n_player(3, 691);
    sc.at_phase(Phase::PreCombatMain);
    let hellkite = sc
        .add_creature_from_oracle(P0, "Territorial Hellkite", 6, 5, TERRITORIAL_HELLKITE)
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 6]);
    }
    let mut runner = sc.build();
    let first = territorial_hellkite_combat(&mut runner, hellkite);
    drive(&mut runner, &[], no_prompts, |state| {
        state.active_player == P1
    });
    let second = territorial_hellkite_combat(&mut runner, hellkite);
    assert_ne!(
        first, second,
        "it can't pick the opponent it attacked last combat"
    );
    let life: Vec<i32> = runner.state().players.iter().map(|p| p.life).collect();
    assert_eq!(life, vec![20, 14, 14]);
}

// ---------------------------------------------------------------------------
// Raven Familiar
// ---------------------------------------------------------------------------

const RAVEN_FAMILIAR: &str = "Flying\n\
Echo {2}{U} (At the beginning of your upkeep, if this came under your control since the beginning of your last upkeep, sacrifice it unless you pay its echo cost.)\n\
When this creature enters, look at the top three cards of your library. Put one of them into your hand and the rest on the bottom of your library in any order.";

/// CR 608.2c: the enters trigger looks at the top three, puts the
/// chosen one into the hand and the other two on the bottom; the fourth card
/// stays on top.
#[test]
fn raven_familiar_keeps_one_of_the_top_three_and_bottoms_the_rest() {
    let mut sc = GameScenario::new_n_player(3, 701);
    sc.at_phase(Phase::PreCombatMain);
    let raven = sc
        .add_creature_to_hand_from_oracle(P0, "Raven Familiar", 1, 2, RAVEN_FAMILIAR)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let fourth = sc.add_land_to_library_top(P0, "Quarta").id();
    let third = sc.add_land_to_library_top(P0, "Terceira").id();
    let second = sc.add_land_to_library_top(P0, "Segunda").id();
    let first = sc.add_land_to_library_top(P0, "Primeira").id();
    let mut runner = sc.build();
    add_mana(&mut runner, P0, &[(ManaType::Blue, 3)]);
    cast(&mut runner, raven, Vec::new());
    let mut offered = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::DigChoice { cards, .. } => {
                offered = cards.clone();
                Some(GameAction::SelectCards {
                    cards: vec![second],
                })
            }
            WaitingFor::DigBottomOrder { .. } => Some(GameAction::SelectCards {
                cards: vec![first, third],
            }),
            _ => None,
        },
        stack_empty,
    );
    offered.sort();
    let mut top_three = vec![first, second, third];
    top_three.sort();
    assert_eq!(offered, top_three, "only the top three are looked at");
    let state = runner.state();
    assert_eq!(state.objects[&raven].zone, Zone::Battlefield);
    assert_eq!(state.objects[&second].zone, Zone::Hand);
    let library: Vec<ObjectId> = state.players[0].library.iter().copied().collect();
    assert_eq!(
        library.first(),
        Some(&fourth),
        "the fourth card is now on top"
    );
    let bottom: Vec<ObjectId> = library.iter().rev().take(2).copied().collect();
    assert!(
        bottom.contains(&first) && bottom.contains(&third),
        "{library:?}"
    );
}

// ---------------------------------------------------------------------------
// Search for Azcanta
// ---------------------------------------------------------------------------

const SEARCH_FOR_AZCANTA: &str = "At the beginning of your upkeep, surveil 1. Then if you have seven or more cards in your graveyard, you may transform Search for Azcanta. (Look at the top card of your library. You may put that card into your graveyard.)";

/// Plays Search for Azcanta's upkeep with `graveyard` cards already in the
/// graveyard, surveiling the top card into it, and reports whether the
/// transform was offered.
/// CR 712.1: the back face, Azcanta, the Sunken Ruin — a legendary land. Only a
/// double-faced card can transform (CR 701.27c).
fn azcanta_back_face() -> engine::game::game_object::BackFaceData {
    use engine::types::card_type::{CardType, CoreType, Supertype};
    engine::game::game_object::BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "Azcanta, the Sunken Ruin".to_string(),
        power: None,
        toughness: None,
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![Supertype::Legendary],
            core_types: vec![CoreType::Land],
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

fn azcanta_offers_transform(graveyard: usize, seed: u64) -> bool {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::End);
    let azcanta = sc
        .add_enchantment_from_oracle(P0, "Search for Azcanta", SEARCH_FOR_AZCANTA)
        .as_legendary()
        .id();
    for i in 0..graveyard {
        sc.add_land_to_graveyard(P0, &format!("Cemiterio {i}"));
    }
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 3]);
    }
    let top = sc.add_land_to_library_top(P0, "Topo").id();
    sc.add_land_to_library_top(P0, "Abaixo");
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&azcanta)
        .unwrap()
        .back_face = Some(azcanta_back_face());
    // The second land was put on top last; keep "Topo" as the surveiled card.
    {
        let library = &mut runner.state_mut().players[0].library;
        library.retain(|id| *id != top);
        library.push_front(top);
    }
    let mut surveiled = Vec::new();
    let mut offered = false;
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            // CR 701.25a: the answer is the keep-on-top set; keeping none puts
            // the looked-at card into the graveyard.
            WaitingFor::SurveilChoice { cards, .. } => {
                surveiled = cards.clone();
                Some(GameAction::SelectCards { cards: Vec::new() })
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                offered = true;
                Some(GameAction::DecideOptionalEffect { accept: false })
            }
            _ => None,
        },
        |state| state.active_player == P0 && state.phase == Phase::PreCombatMain,
    );
    assert_eq!(surveiled, vec![top], "surveil 1 looks at the top card");
    assert_eq!(runner.state().objects[&top].zone, Zone::Graveyard);
    offered
}

/// CR 701.25a + CR 608.2c: with five cards in the graveyard, the surveiled card
/// makes six, so the "seven or more" check fails and no transform is offered.
#[test]
fn search_for_azcanta_with_six_cards_offers_no_transform() {
    assert!(!azcanta_offers_transform(5, 711));
}

/// CR 701.25a + CR 701.27a: with six in the graveyard, the surveiled card makes
/// seven; the check is made after the surveil, so the transform is offered.
#[test]
fn search_for_azcanta_with_seven_cards_offers_the_transform() {
    assert!(azcanta_offers_transform(6, 712));
}

// ---------------------------------------------------------------------------
// Sunforger
// ---------------------------------------------------------------------------

const SUNFORGER: &str = "Equipped creature gets +4/+0.\n\
{R}{W}, Unattach this Equipment: Search your library for a red or white instant card with mana value 4 or less and cast that card without paying its mana cost. Then shuffle.\n\
Equip {3}";

/// CR 301.5a + CR 701.23a + CR 118.9: the equipped creature gets +4/+0; the
/// ability unattaches Sunforger, offers only red or white instants of mana value
/// 4 or less, and casts the chosen one free (it hits P2 for 3).
#[test]
fn sunforger_unattaches_and_casts_a_cheap_red_or_white_instant_free() {
    use engine::game::game_object::AttachTarget;
    use engine::types::mana::ManaColor;
    let mut sc = GameScenario::new_n_player(3, 721);
    sc.at_phase(Phase::PreCombatMain);
    let bearer = sc.add_creature(P0, "Portador", 2, 2).id();
    let sunforger = sc
        .add_artifact_from_oracle(P0, "Sunforger", SUNFORGER)
        .with_subtypes(vec!["Equipment"])
        .id();
    let bolt = sc
        .add_spell_to_library_top(P0, "Raio", true)
        .from_oracle_text("Raio deals 3 damage to any target.")
        .with_mana_cost(ManaCost::generic(3))
        .with_color(vec![ManaColor::Red])
        .id();
    let big_red = sc
        .add_spell_to_library_top(P0, "Raio Grande", true)
        .from_oracle_text("Raio Grande deals 5 damage to any target.")
        .with_mana_cost(ManaCost::generic(5))
        .with_color(vec![ManaColor::Red])
        .id();
    let blue = sc
        .add_spell_to_library_top(P0, "Azul", true)
        .from_oracle_text("Draw a card.")
        .with_mana_cost(ManaCost::generic(1))
        .with_color(vec![ManaColor::Blue])
        .id();
    let red_sorcery = sc
        .add_spell_to_library_top(P0, "Feitico", false)
        .from_oracle_text("Feitico deals 2 damage to any target.")
        .with_mana_cost(ManaCost::generic(2))
        .with_color(vec![ManaColor::Red])
        .id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&sunforger).unwrap().attached_to = Some(AttachTarget::Object(bearer));
        state
            .objects
            .get_mut(&bearer)
            .unwrap()
            .attachments
            .push(sunforger);
        state.layers_dirty.mark_full();
        engine::game::layers::evaluate_layers(state);
    }
    drive(&mut runner, &[], no_prompts, stack_empty);
    assert_eq!(
        runner.state().objects[&bearer].power,
        Some(6),
        "+4/+0 while equipped"
    );
    add_mana(&mut runner, P0, &[(ManaType::Red, 1), (ManaType::White, 1)]);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: sunforger,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut offered = Vec::new();
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::SearchChoice { cards, .. } => {
                offered = cards.clone();
                Some(GameAction::SelectCards { cards: vec![bolt] })
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                Some(GameAction::SelectTargets {
                    targets: vec![TargetRef::Player(P2)],
                })
            }
            _ => None,
        },
        |state| stack_empty(state) && state.objects[&bolt].zone == Zone::Graveyard,
    );
    assert_eq!(
        offered,
        vec![bolt],
        "only the red instant of mana value 4 or less"
    );
    let state = runner.state();
    assert_eq!(state.players[2].life, 17, "the free bolt hits P2");
    assert_eq!(state.players[1].life, 20);
    assert!(
        state.objects[&sunforger].attached_to.is_none(),
        "unattached as a cost"
    );
    assert_eq!(state.objects[&bearer].power, Some(2));
    for card in [big_red, blue, red_sorcery] {
        assert_eq!(state.objects[&card].zone, Zone::Library);
    }
}

// ---------------------------------------------------------------------------
// Felix Five-Boots
// ---------------------------------------------------------------------------

const FELIX_FIVE_BOOTS: &str = "Menace, ward {2}\n\
If a creature you control dealing combat damage to a player causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.";

/// Attacks P1 with a creature whose own trigger gains 1 life on combat damage
/// to a player; P2 has a permanent that gains 1 life whenever any creature
/// deals combat damage to a player. Returns (P0 life, P2 life).
fn felix_combat_lives(with_felix: bool, seed: u64) -> (i32, i32) {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    if with_felix {
        sc.add_creature_from_oracle(P0, "Felix Five-Boots", 5, 4, FELIX_FIVE_BOOTS)
            .as_legendary();
    }
    let striker = sc
        .add_creature_from_oracle(
            P0,
            "Golpeador",
            2,
            2,
            "Whenever this creature deals combat damage to a player, you gain 1 life.",
        )
        .id();
    sc.add_enchantment_from_oracle(
        P2,
        "Vigia de P2",
        "Whenever a creature deals combat damage to a player, you gain 1 life.",
    );
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[(striker, AttackTarget::Player(P1))],
        no_prompts,
        |state| state.phase == Phase::PostCombatMain && stack_empty(state),
    );
    let state = runner.state();
    assert_eq!(state.players[1].life, 18, "the striker hits P1");
    (state.players[0].life, state.players[2].life)
}

/// CR 603.2d + CR 510.2: with Felix, the striker's own trigger (a permanent
/// P0 controls) triggers twice; P2's permanent still triggers once.
#[test]
fn felix_five_boots_doubles_only_its_controllers_combat_damage_triggers() {
    assert_eq!(
        felix_combat_lives(false, 731),
        (21, 21),
        "control: once each"
    );
    assert_eq!(felix_combat_lives(true, 732), (22, 21));
}

// ---------------------------------------------------------------------------
// Panoptic Projektor
// ---------------------------------------------------------------------------

const PANOPTIC_PROJEKTOR: &str = "{T}: The next face-down creature spell you cast this turn costs {3} less to cast.\n\
If turning a face-down permanent face up causes a triggered ability of a permanent you control to trigger, that ability triggers an additional time.";

/// Casts a morph creature face down (after tapping the Projektor when present)
/// and turns it face up; its "turned face up" trigger gains 2 life. Returns
/// (generic mana left after the face-down cast, P0 life at the end).
fn projektor_face_up(with_projektor: bool, seed: u64) -> (usize, i32) {
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let projektor = with_projektor.then(|| {
        sc.add_artifact_from_oracle(P0, "Panoptic Projektor", PANOPTIC_PROJEKTOR)
            .id()
    });
    let hidden = sc
        .add_creature_to_hand_from_oracle(
            P0,
            "Escondido",
            3,
            3,
            "Morph {1}\nWhen this creature is turned face up, you gain 2 life.",
        )
        .id();
    let mut runner = sc.build();
    if let Some(projektor) = projektor {
        act(
            &mut runner,
            GameAction::ActivateAbility {
                source_id: projektor,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            },
        );
        drive(&mut runner, &[], no_prompts, stack_empty);
    }
    add_mana(&mut runner, P0, &[(ManaType::Colorless, 3)]);
    let card_id = runner.state().objects[&hidden].card_id;
    act(
        &mut runner,
        GameAction::PlayFaceDown {
            object_id: hidden,
            card_id,
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    assert!(runner.state().objects[&hidden].face_down);
    let left = runner.state().players[0].mana_pool.total();
    runner.state_mut().players[0].mana_pool.clear();
    add_mana(&mut runner, P0, &[(ManaType::Colorless, 1)]);
    act(
        &mut runner,
        GameAction::TurnFaceUp {
            object_id: hidden,
            x: 0,
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    assert!(!runner.state().objects[&hidden].face_down);
    (left, runner.state().players[0].life)
}

/// CR 702.37c + CR 601.2f + CR 603.2d: the tapped Projektor makes the face-down
/// cast free ({3} less), and turning the creature face up triggers its ability
/// twice.
#[test]
fn panoptic_projektor_discounts_the_face_down_cast_and_doubles_the_face_up_trigger() {
    assert_eq!(projektor_face_up(false, 741), (0, 22), "control");
    assert_eq!(projektor_face_up(true, 742), (3, 24));
}

// ---------------------------------------------------------------------------
// Bloodthirster
// ---------------------------------------------------------------------------

const BLOODTHIRSTER: &str = "Flying, trample\n\
Whenever this creature deals combat damage to a player, untap it. After this phase, there is an additional combat phase.\n\
This creature can't attack a player it has already attacked this turn.";

/// CR 500.8 + CR 508.1c: after hitting P1, the Bloodthirster untaps and gets an
/// additional combat in which it may attack P2 but not P1 again; after hitting
/// P2 too, the third combat offers it no player at all.
#[test]
fn bloodthirster_attacks_each_player_once_across_extra_combats() {
    let mut sc = GameScenario::new_n_player(3, 751);
    sc.at_phase(Phase::PreCombatMain);
    let thirster = sc
        .add_creature_from_oracle(P0, "Bloodthirster", 6, 6, BLOODTHIRSTER)
        .id();
    let mut runner = sc.build();
    let mut offered: Vec<Vec<AttackTarget>> = Vec::new();
    for _ in 0..400 {
        let state = runner.state();
        if state.phase == Phase::End || state.active_player != P0 {
            break;
        }
        let waiting = state.waiting_for.clone();
        let action = match &waiting {
            WaitingFor::DeclareAttackers {
                valid_attack_targets_by_attacker,
                ..
            } => {
                let targets: Vec<AttackTarget> = valid_attack_targets_by_attacker
                    .as_ref()
                    .and_then(|by| by.get(&thirster).cloned())
                    .unwrap_or_default();
                offered.push(targets.clone());
                let pick = [P1, P2]
                    .into_iter()
                    .map(AttackTarget::Player)
                    .find(|target| targets.contains(target));
                GameAction::DeclareAttackers {
                    attacks: pick.map(|t| vec![(thirster, t)]).unwrap_or_default(),
                    bands: Vec::new(),
                }
            }
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: Vec::new(),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    assert_eq!(state.players[1].life, 14, "first combat hits P1");
    assert_eq!(state.players[2].life, 14, "second combat hits P2");
    // The third combat (from the second hit) may skip the declaration when
    // nothing can attack; when it is offered, neither player is.
    assert!((2..=3).contains(&offered.len()), "{offered:?}");
    assert!(offered[0].contains(&AttackTarget::Player(P1)));
    assert!(
        !offered[1].contains(&AttackTarget::Player(P1)),
        "{offered:?}"
    );
    assert!(offered[1].contains(&AttackTarget::Player(P2)));
    if let Some(third) = offered.get(2) {
        assert!(
            !third.contains(&AttackTarget::Player(P1))
                && !third.contains(&AttackTarget::Player(P2)),
            "{offered:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Captain Kirk, Boldly Going
// ---------------------------------------------------------------------------

const CAPTAIN_KIRK: &str = "Vigilance\n\
Spacecraft creatures you control get +3/+3.\n\
Whenever Captain Kirk enters or attacks, search your library and/or graveyard for a basic land card or a card named Starship Enterprise, reveal it, and put it into your hand. If you search your library this way, shuffle.";

/// CR 701.23a + CR 613.4c: the enters trigger finds a card named Starship
/// Enterprise in the graveyard or a basic land in the library (a nonbasic land
/// and another card are not offered); a Spacecraft creature gets +3/+3.
#[test]
fn captain_kirk_finds_a_basic_land_or_the_enterprise_in_library_or_graveyard() {
    use engine::types::card_type::Supertype;
    let mut sc = GameScenario::new_n_player(3, 761);
    sc.at_phase(Phase::PreCombatMain);
    let kirk = sc
        .add_creature_to_hand_from_oracle(P0, "Captain Kirk, Boldly Going", 3, 4, CAPTAIN_KIRK)
        .with_mana_cost(ManaCost::generic(4))
        .as_legendary()
        .id();
    // CR 205.3d: Spacecraft is an artifact subtype, so the ship is an
    // artifact creature.
    let ship = sc
        .add_creature(P0, "Nave", 2, 2)
        .as_artifact_creature()
        .with_subtypes(vec!["Spacecraft"])
        .id();
    let enterprise = sc.add_artifact_to_graveyard(P0, "Starship Enterprise").id();
    let other_grave = sc.add_artifact_to_graveyard(P0, "Outro Artefato").id();
    let rare_land = sc.add_land_to_library_top(P0, "Terreno Raro").id();
    let forest = sc.add_land_to_library_top(P0, "Forest").id();
    let mut runner = sc.build();
    {
        let obj = runner.state_mut().objects.get_mut(&forest).unwrap();
        obj.card_types.supertypes.push(Supertype::Basic);
        obj.base_card_types = obj.card_types.clone();
    }
    add_mana(&mut runner, P0, &[(ManaType::Green, 4)]);
    cast(&mut runner, kirk, Vec::new());
    let mut offered = Vec::new();
    let mut elections = 0;
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            // CR 701.23a + CR 608.2d: "library and/or graveyard" — P0 elects
            // to search both zones.
            WaitingFor::ChooseOneOfBranch { player, .. } => {
                assert_eq!(*player, P0);
                elections += 1;
                Some(GameAction::ChooseBranch { index: 0 })
            }
            WaitingFor::SearchChoice { cards, .. }
            | WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                offered.extend(cards.iter().copied());
                Some(GameAction::SelectCards {
                    cards: vec![enterprise],
                })
            }
            _ => None,
        },
        |state| stack_empty(state) && state.objects[&enterprise].zone == Zone::Hand,
    );
    let state = runner.state();
    assert_eq!(
        elections, 1,
        "the enters trigger asks for its zone election once"
    );
    assert!(offered.contains(&enterprise), "{offered:?}");
    assert!(offered.contains(&forest), "{offered:?}");
    assert!(!offered.contains(&other_grave), "{offered:?}");
    assert!(
        !offered.contains(&rare_land),
        "a nonbasic land is not offered: {offered:?}"
    );
    assert_eq!(state.objects[&ship].power, Some(5), "Spacecraft gets +3/+3");
    assert_eq!(state.objects[&enterprise].zone, Zone::Hand);
    assert_eq!(state.objects[&forest].zone, Zone::Library);
}

// ---------------------------------------------------------------------------
// Skyclave Shade
// ---------------------------------------------------------------------------

const SKYCLAVE_SHADE: &str = "Kicker {2}{B}\n\
This creature can't block.\n\
If this creature was kicked, it enters with two +1/+1 counters on it.\n\
Landfall — Whenever a land you control enters, if this card is in your graveyard and it's your turn, you may cast it from your graveyard this turn.";

/// CR 603.4 + CR 601.2: on P0's turn, a land entering while the Shade is in the
/// graveyard lets P0 cast it from there; cast unkicked, it enters with no
/// counters.
#[test]
fn skyclave_shade_landfall_lets_it_be_cast_from_the_graveyard_on_your_turn() {
    let mut sc = GameScenario::new_n_player(3, 771);
    sc.at_phase(Phase::PreCombatMain);
    let shade = sc
        .add_creature_to_graveyard(P0, "Skyclave Shade", 3, 1)
        .from_oracle_text(SKYCLAVE_SHADE)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let land = sc.add_land(P0, "Pantano").id();
    let mut runner = sc.build();
    // Move the land into the hand so it can be played this turn.
    {
        let state = runner.state_mut();
        state.battlefield.retain(|id| *id != land);
        state.objects.get_mut(&land).unwrap().zone = Zone::Hand;
        state.players[0].hand.push_back(land);
    }
    let card_id = runner.state().objects[&land].card_id;
    act(
        &mut runner,
        GameAction::PlayLand {
            object_id: land,
            card_id,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        },
        stack_empty,
    );
    add_mana(&mut runner, P0, &[(ManaType::Black, 2)]);
    cast(&mut runner, shade, Vec::new());
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalCostChoice { .. } => {
                Some(GameAction::DecideOptionalCost { index: 1 })
            }
            _ => None,
        },
        stack_empty,
    );
    let state = runner.state();
    assert_eq!(state.objects[&shade].zone, Zone::Battlefield);
    assert!(
        state.objects[&shade].counters.is_empty(),
        "not kicked: no counters"
    );
}

// ---------------------------------------------------------------------------
// Urianger Augurelt
// ---------------------------------------------------------------------------

const URIANGER: &str = "Whenever you play a land from exile or cast a spell from exile, you gain 2 life.\n\
Draw Arcanum — {T}: Look at the top card of your library. You may exile it face down.\n\
Play Arcanum — {T}: Until end of turn, you may play cards exiled with Urianger Augurelt. Spells you cast this way cost {2} less to cast.";

/// CR 406.3a + CR 601.2f: Draw Arcanum exiles the top card face down; on P0's
/// next turn Play Arcanum lets P0 cast it from exile for {2} less, and casting
/// it from exile gains 2 life.
#[test]
fn urianger_exiles_then_casts_the_card_from_exile_cheaper_and_gains_life() {
    let mut sc = GameScenario::new_n_player(3, 781);
    sc.at_phase(Phase::PreCombatMain);
    let urianger = sc
        .add_creature_from_oracle(P0, "Urianger Augurelt", 1, 3, URIANGER)
        .as_legendary()
        .id();
    for seat in [P0, P1, P2] {
        sc.with_library_top(seat, &["Forest"; 4]);
    }
    let bear = sc
        .add_creature_to_library_top(P0, "Urso", 2, 2)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&urianger)
        .unwrap()
        .summoning_sick = false;
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: urianger,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        },
        stack_empty,
    );
    assert_eq!(runner.state().objects[&bear].zone, Zone::Exile);
    assert!(runner.state().objects[&bear].face_down);
    // P0's next turn: P1 and P2 take theirs first.
    let first_turn = runner.state().turn_number;
    drive(&mut runner, &[], no_prompts, |state| {
        state.active_player == P0
            && state.turn_number > first_turn
            && state.phase == Phase::PreCombatMain
            && stack_empty(state)
    });
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: urianger,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    runner.state_mut().players[0].mana_pool.clear();
    add_mana(&mut runner, P0, &[(ManaType::Colorless, 1)]);
    let life = runner.state().players[0].life;
    cast(&mut runner, bear, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(
        state.objects[&bear].zone,
        Zone::Battlefield,
        "cast for {{1}}"
    );
    assert_eq!(state.players[0].life, life + 2, "cast from exile gains 2");
}

// ---------------------------------------------------------------------------
// Neriv, Crackling Vanguard
// ---------------------------------------------------------------------------

const NERIV: &str = "Flying, deathtouch\n\
When Neriv enters, create two 1/1 red Goblin creature tokens.\n\
Whenever Neriv attacks, exile a number of cards from the top of your library equal to the number of differently named tokens you control. During any turn you attacked with a commander, you may play those cards.";

/// CR 111.4 + CR 903.3: Neriv's two Goblin tokens share a name, so with a
/// differently named Treasure token the attack exiles two cards; Neriv is the
/// commander that attacked, so P0 may play the exiled land this turn.
#[test]
fn neriv_exiles_one_card_per_token_name_and_lets_them_be_played() {
    // CR 903.8: the commander is cast from the command zone in a Commander game.
    let mut sc =
        GameScenario::new_with_format(engine::types::format::FormatConfig::commander(), 3, 791);
    sc.at_phase(Phase::PreCombatMain);
    let neriv = sc
        .add_creature_to_hand_from_oracle(P0, "Neriv, Crackling Vanguard", 4, 4, NERIV)
        .with_mana_cost(ManaCost::generic(6))
        .as_legendary()
        .id();
    sc.with_commander(neriv);
    let treasure = sc
        .add_artifact_from_oracle(
            P0,
            "Treasure",
            "{T}, Sacrifice this token: Add one mana of any color.",
        )
        .id();
    let top = sc.add_land_to_library_top(P0, "Terra Exilada").id();
    let second = sc.add_land_to_library_top(P0, "Outra Terra").id();
    sc.add_land_to_library_top(P0, "Terceira Terra");
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&treasure)
        .unwrap()
        .is_token = true;
    // Order the library: "Terra Exilada" on top, "Outra Terra" second.
    {
        let library = &mut runner.state_mut().players[0].library;
        library.retain(|id| *id != top && *id != second);
        library.push_front(second);
        library.push_front(top);
    }
    add_mana(&mut runner, P0, &[(ManaType::Red, 6)]);
    cast(&mut runner, neriv, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let goblins: Vec<ObjectId> = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].is_token && *id != treasure)
        .collect();
    assert_eq!(goblins.len(), 2, "two Goblin tokens");
    runner
        .state_mut()
        .objects
        .get_mut(&neriv)
        .unwrap()
        .summoning_sick = false;
    drive(
        &mut runner,
        &[(neriv, AttackTarget::Player(P1))],
        no_prompts,
        |state| state.phase == Phase::PostCombatMain && stack_empty(state),
    );
    {
        let state = runner.state();
        assert_eq!(
            state.objects[&top].zone,
            Zone::Exile,
            "two names: two cards"
        );
        assert_eq!(state.objects[&second].zone, Zone::Exile);
    }
    let card_id = runner.state().objects[&top].card_id;
    act(
        &mut runner,
        GameAction::PlayLand {
            object_id: top,
            card_id,
        },
    );
    assert_eq!(runner.state().objects[&top].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Brenard, Ginger Sculptor
// ---------------------------------------------------------------------------

const BRENARD: &str = "Each creature you control that's a Food or a Golem gets +2/+2 and has trample.\n\
Whenever another nontoken creature you control dies, you may exile it. If you do, create a token that's a copy of that creature, except it's a 1/1 Food Golem artifact creature in addition to its other types and it has \"{2}, {T}, Sacrifice this token: You gain 3 life.\"";

/// CR 707.9b + CR 613.4c: when P0's nontoken creature dies, Brenard exiles it
/// and makes a token copy that is a 1/1 Food Golem artifact creature, which
/// Brenard's static then makes 3/3 with trample. P2's dying creature is not
/// P0's, so nothing happens for it.
#[test]
fn brenard_turns_a_dead_creature_into_a_food_golem_copy() {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new_n_player(3, 801);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Brenard, Ginger Sculptor", 3, 3, BRENARD)
        .as_legendary();
    let elf = sc
        .add_creature(P0, "Elfo", 4, 4)
        .with_subtypes(vec!["Elf"])
        .id();
    let foe = sc.add_creature(P2, "Inimigo", 2, 2).id();
    let kill = sc
        .add_spell_to_hand_from_oracle(P0, "Matar", true, "Destroy target creature.")
        .id();
    let kill_foe = sc
        .add_spell_to_hand_from_oracle(P0, "Matar Outro", true, "Destroy target creature.")
        .id();
    let mut runner = sc.build();
    let mut accepted = 0;
    for (spell, victim) in [(kill, elf), (kill_foe, foe)] {
        add_mana(&mut runner, P0, &[(ManaType::Black, 2)]);
        cast(&mut runner, spell, vec![TargetRef::Object(victim)]);
        drive(
            &mut runner,
            &[],
            |_, waiting| match waiting {
                WaitingFor::OptionalEffectChoice { .. } => {
                    accepted += 1;
                    Some(GameAction::DecideOptionalEffect { accept: true })
                }
                _ => None,
            },
            stack_empty,
        );
    }
    let state = runner.state();
    assert_eq!(accepted, 1, "only P0's own creature asks");
    assert_eq!(state.objects[&elf].zone, Zone::Exile);
    assert_eq!(state.objects[&foe].zone, Zone::Graveyard);
    let copy = state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .find(|obj| obj.is_token && obj.name == "Elfo")
        .expect("the token copy");
    for subtype in ["Elf", "Food", "Golem"] {
        assert!(
            copy.card_types.subtypes.iter().any(|s| s == subtype),
            "{subtype}: {:?}",
            copy.card_types
        );
    }
    assert_eq!(
        (copy.power, copy.toughness),
        (Some(3), Some(3)),
        "1/1 base, +2/+2"
    );
    assert!(copy.keywords.contains(&Keyword::Trample));
}

// ---------------------------------------------------------------------------
// The Master, Multiplied
// ---------------------------------------------------------------------------

const THE_MASTER_MULTIPLIED: &str = "Myriad\n\
The \"legend rule\" doesn't apply to creature tokens you control.\n\
Triggered abilities you control can't cause you to sacrifice or exile creature tokens you control.";

/// CR 702.116a + CR 704.5j: attacking P1 makes a token copy of the Master
/// attacking P2; the legend rule leaves both legendary Masters in play, and the
/// myriad token is not exiled at end of combat because the exile comes from a
/// triggered ability P0 controls.
#[test]
fn the_master_multiplied_keeps_its_legendary_myriad_tokens() {
    let mut sc = GameScenario::new_n_player(3, 811);
    sc.at_phase(Phase::PreCombatMain);
    let master = sc
        .add_creature_from_oracle(P0, "The Master, Multiplied", 4, 3, THE_MASTER_MULTIPLIED)
        .as_legendary()
        .id();
    let mut runner = sc.build();
    drive(
        &mut runner,
        &[(master, AttackTarget::Player(P1))],
        // CR 702.116a: "you may create" — P0 takes the myriad copy.
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        },
        |state| state.phase == Phase::PostCombatMain && stack_empty(state),
    );
    let state = runner.state();
    let masters: Vec<ObjectId> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].name == "The Master, Multiplied")
        .collect();
    assert_eq!(masters.len(), 2, "the myriad token stays: {masters:?}");
    assert_eq!(state.players[1].life, 16, "the Master hits P1");
    assert_eq!(state.players[2].life, 16, "its myriad token hits P2");
}

// ---------------------------------------------------------------------------
// Saheeli, the Gifted
// ---------------------------------------------------------------------------

const SAHEELI_THE_GIFTED: &str = "+1: Create a 1/1 colorless Servo artifact creature token.\n\
+1: The next spell you cast this turn has affinity for artifacts. (It costs {1} less to cast for each artifact you control as you cast it.)\n\
−7: For each artifact you control, create a token that's a copy of it. Those tokens gain haste. Exile those tokens at the beginning of the next end step.\n\
Saheeli, the Gifted can be your commander.";

/// CR 702.41a + CR 601.2f: the second +1 gives the next spell affinity for
/// artifacts, so with two artifacts a {3} spell costs {1}.
#[test]
fn saheeli_gives_the_next_spell_affinity_for_artifacts() {
    let mut sc = GameScenario::new_n_player(3, 821);
    sc.at_phase(Phase::PreCombatMain);
    let saheeli = sc
        .add_planeswalker_from_oracle(P0, "Saheeli, the Gifted", "Saheeli", 4, SAHEELI_THE_GIFTED)
        .id();
    sc.add_artifact_from_oracle(P0, "Artefato A", "");
    sc.add_artifact_from_oracle(P0, "Artefato B", "");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Feitico", false, "You gain 4 life.")
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: saheeli,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    add_mana(&mut runner, P0, &[(ManaType::Colorless, 1)]);
    cast(&mut runner, spell, Vec::new());
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(
        state.players[0].life, 24,
        "cast for {{1}} with two artifacts"
    );
}

/// CR 707.2 + CR 603.7a: the −7 copies each artifact P0 controls (not P1's),
/// the copies have haste, and they are exiled at the next end step.
#[test]
fn saheeli_ultimate_copies_each_artifact_and_exiles_the_copies_at_end_step() {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new_n_player(3, 822);
    sc.at_phase(Phase::PreCombatMain);
    let saheeli = sc
        .add_planeswalker_from_oracle(P0, "Saheeli, the Gifted", "Saheeli", 7, SAHEELI_THE_GIFTED)
        .id();
    sc.add_creature(P0, "Golem de Metal", 3, 3)
        .as_artifact_creature();
    sc.add_artifact_from_oracle(P0, "Relogio", "");
    sc.add_artifact_from_oracle(P1, "Relogio de P1", "");
    let mut runner = sc.build();
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: saheeli,
            ability_index: 2,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    let tokens = |state: &GameState| -> Vec<ObjectId> {
        state
            .battlefield
            .iter()
            .copied()
            .filter(|id| state.objects[id].is_token)
            .collect()
    };
    {
        let state = runner.state();
        let copies = tokens(state);
        let mut names: Vec<&str> = copies
            .iter()
            .map(|id| state.objects[id].name.as_str())
            .collect();
        names.sort();
        assert_eq!(
            names,
            vec!["Golem de Metal", "Relogio"],
            "only P0's artifacts"
        );
        assert!(copies
            .iter()
            .all(|id| state.objects[id].keywords.contains(&Keyword::Haste)));
    }
    drive(&mut runner, &[], no_prompts, |state| {
        state.phase == Phase::Cleanup || state.active_player != P0
    });
    assert!(tokens(runner.state()).is_empty(), "exiled at the end step");
}

// ---------------------------------------------------------------------------
// Nethroi, Apex of Death
// ---------------------------------------------------------------------------

const NETHROI: &str = "Mutate {4}{G/W}{B}{B} (If you cast this spell for its mutate cost, put it over or under target non-Human creature you own. They mutate into the creature on top plus all abilities from under it.)\n\
Deathtouch, lifelink\n\
Whenever this creature mutates, return any number of target creature cards with total power 10 or less from your graveyard to the battlefield.";

/// CR 702.140a + CR 601.2c: cast for its mutate cost onto a non-Human, Nethroi
/// mutates and returns creature cards from P0's graveyard with total power 10
/// or less; a set over 10 is refused.
#[test]
fn nethroi_mutates_and_returns_creatures_with_total_power_ten_or_less() {
    use engine::types::actions::AlternativeCastDecision;
    let mut sc = GameScenario::new_n_player(3, 831);
    sc.at_phase(Phase::PreCombatMain);
    let nethroi = sc
        .add_creature_to_hand_from_oracle(P0, "Nethroi, Apex of Death", 5, 5, NETHROI)
        .with_mana_cost(ManaCost::generic(5))
        .as_legendary()
        .id();
    let host = sc
        .add_creature(P0, "Hospedeiro", 2, 2)
        .with_subtypes(vec!["Beast"])
        .id();
    let six = sc.add_creature_to_graveyard(P0, "Seis", 6, 6).id();
    let four = sc.add_creature_to_graveyard(P0, "Quatro", 4, 4).id();
    let five = sc.add_creature_to_graveyard(P0, "Cinco", 5, 5).id();
    let mut runner = sc.build();
    add_mana(
        &mut runner,
        P0,
        &[
            (ManaType::Colorless, 4),
            (ManaType::Green, 1),
            (ManaType::Black, 2),
        ],
    );
    cast(&mut runner, nethroi, Vec::new());
    let mut refused_over_ten = false;
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::AlternativeCastChoice { .. } => Some(GameAction::ChooseAlternativeCast {
                choice: AlternativeCastDecision::Alternative,
            }),
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(host)],
            }),
            WaitingFor::MutateMergeChoice { .. } => Some(GameAction::ChooseMutateMergeSide {
                side: engine::game::merge::MergeSide::Top,
            }),
            _ => None,
        },
        |state| matches!(state.waiting_for, WaitingFor::TriggerTargetSelection { .. }),
    );
    refused_over_ten |= runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(six), TargetRef::Object(five)],
        })
        .is_err();
    assert!(refused_over_ten, "6 + 5 is more than 10");
    act(
        &mut runner,
        GameAction::SelectTargets {
            targets: vec![TargetRef::Object(six), TargetRef::Object(four)],
        },
    );
    drive(&mut runner, &[], no_prompts, stack_empty);
    let state = runner.state();
    assert_eq!(state.objects[&host].merged_components.len(), 2, "mutated");
    assert_eq!(state.objects[&six].zone, Zone::Battlefield);
    assert_eq!(state.objects[&four].zone, Zone::Battlefield);
    assert_eq!(state.objects[&five].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Wondrous Crucible
// ---------------------------------------------------------------------------

const WONDROUS_CRUCIBLE: &str = "Permanents you control have ward {2}.\n\
At the beginning of your end step, mill two cards, then exile a nonland card at random from your graveyard. Copy it. You may cast the copy without paying its mana cost. (A copy of a permanent spell becomes a token.)";

/// CR 701.17a + CR 707.12 + CR 702.21a: at P0's end step the Crucible mills two (a land
/// and a sorcery), exiles the only nonland card, and P0 casts a copy of it
/// free; P0's permanents have ward {2}.
#[test]
fn wondrous_crucible_mills_exiles_a_nonland_card_and_casts_a_copy_free() {
    use engine::types::keywords::Keyword;
    let mut sc = GameScenario::new_n_player(3, 841);
    sc.at_phase(Phase::PreCombatMain);
    let crucible = sc
        .add_artifact_from_oracle(P0, "Wondrous Crucible", WONDROUS_CRUCIBLE)
        .id();
    let bear = sc.add_creature(P0, "Urso", 2, 2).id();
    let sorcery = sc
        .add_spell_to_library_top(P0, "Vida", false)
        .from_oracle_text("You gain 5 life.")
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let land = sc.add_land_to_library_top(P0, "Terra").id();
    let mut runner = sc.build();
    // CR 613.1f: the ward grant is a layer 6 effect; read the board after the
    // layers are applied.
    {
        let state = runner.state_mut();
        state.layers_dirty.mark_full();
        engine::game::layers::evaluate_layers(state);
    }
    {
        let state = runner.state();
        for id in [crucible, bear] {
            assert!(
                state.objects[&id]
                    .keywords
                    .iter()
                    .any(|k| matches!(k, Keyword::Ward(_))),
                "{:?}",
                state.objects[&id].keywords
            );
        }
    }
    drive(
        &mut runner,
        &[],
        |_, waiting| match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            WaitingFor::CastOffer { .. } => accept_cast_offer(waiting),
            // CR 707.12a: the copy of the exiled card is the one copy offered.
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                assert_eq!(cards, &vec![sorcery], "only the exiled card is copied");
                Some(GameAction::SelectCards {
                    cards: cards.clone(),
                })
            }
            _ => None,
        },
        |state| state.active_player != P0 || state.phase == Phase::Cleanup,
    );
    let state = runner.state();
    assert_eq!(state.objects[&land].zone, Zone::Graveyard, "milled");
    assert_eq!(
        state.objects[&sorcery].zone,
        Zone::Exile,
        "the only nonland card"
    );
    assert_eq!(state.players[0].life, 25, "the free copy resolved");
}
