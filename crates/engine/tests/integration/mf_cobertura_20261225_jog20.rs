//! Coverage block jog20 (lane A): engine tests that play each card.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::events::GameEvent;
use engine::types::game_state::WaitingFor;
use engine::types::mana::ManaColor;
use engine::types::phase::Phase;
use engine::types::zones::Zone;

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

// ---------------------------------------------------------------------------
// Thoughtcutter Agent {U}{B} Artifact Creature — Human Rogue 1/1, verbatim
// Scryfall Oracle text.
// ---------------------------------------------------------------------------

const THOUGHTCUTTER_AGENT: &str = "{U}{B}, {T}: Target player loses 1 life and reveals their hand.";

/// P0 activates Thoughtcutter Agent targeting `target`. Returns (P0 life, P1
/// life, the player whose hand was revealed and how many cards were shown).
fn thoughtcutter(target: engine::types::player::PlayerId) -> (i32, i32, Option<(u8, usize)>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Blue);
    sc.add_basic_land(P0, ManaColor::Black);
    sc.with_cards_in_hand(P0, &["Mine 1"]);
    sc.with_cards_in_hand(P1, &["Theirs 1", "Theirs 2", "Theirs 3"]);
    let agent = sc
        .add_creature_from_oracle(P0, "Thoughtcutter Agent", 1, 1, THOUGHTCUTTER_AGENT)
        .as_artifact_creature()
        .id();
    let mut runner = sc.build();
    let mut events = act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: agent,
            ability_index: 0,
            payment_mode: Default::default(),
        },
    );
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                events.extend(act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(target)],
                    },
                ));
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                events.extend(act(&mut runner, GameAction::PassPriority));
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let revealed = events.iter().find_map(|event| match event {
        GameEvent::CardsRevealed {
            player, card_ids, ..
        } => Some((player.0, card_ids.len())),
        _ => None,
    });
    let state = runner.state();
    (state.players[0].life, state.players[1].life, revealed)
}

#[test]
fn thoughtcutter_agent_drains_the_target_and_reveals_that_players_hand() {
    // CR 701.20a + CR 608.2c: the target loses 1 life, then reveals its hand.
    assert_eq!(thoughtcutter(P1), (20, 19, Some((1, 3))));
}

#[test]
fn thoughtcutter_agent_on_its_controller_reveals_their_own_hand() {
    assert_eq!(thoughtcutter(P0), (19, 20, Some((0, 1))));
}

// ---------------------------------------------------------------------------
// Even the Odds {2}{W} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const EVEN_THE_ODDS: &str = "Cast this spell only if you control fewer creatures than each \
opponent.\nCreate three 1/1 white Soldier creature tokens.";

/// P0 controls `mine` creatures and P1 controls `theirs`; P0 tries to cast
/// Even the Odds. Returns the Soldier tokens P0 controls afterwards, or `None`
/// when the cast is refused.
fn even_the_odds(mine: usize, theirs: usize) -> Option<usize> {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    for i in 0..mine {
        sc.add_creature(P0, &format!("My Bear {i}"), 2, 2);
    }
    for i in 0..theirs {
        sc.add_creature(P1, &format!("Their Bear {i}"), 2, 2);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Even the Odds", true, EVEN_THE_ODDS)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 2,
            shards: vec![engine::types::mana::ManaCostShard::White],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .ok()?;
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    Some(
        state
            .battlefield
            .iter()
            .filter(|id| {
                let obj = &state.objects[id];
                obj.controller == P0 && obj.name == "Soldier" && obj.zone == Zone::Battlefield
            })
            .count(),
    )
}

#[test]
fn even_the_odds_with_fewer_creatures_creates_three_soldiers() {
    // CR 601.3 + CR 102.2: one creature against two — fewer than the opponent.
    assert_eq!(even_the_odds(1, 2), Some(3));
}

#[test]
fn even_the_odds_with_as_many_creatures_cannot_be_cast() {
    // An equal count is not fewer; more is not either.
    assert_eq!(even_the_odds(2, 2), None);
    assert_eq!(even_the_odds(3, 1), None);
}

// ---------------------------------------------------------------------------
// Freelance Muscle {4}{G} Creature — Rhino Warrior 4/4, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const FREELANCE_MUSCLE: &str = "Whenever this creature attacks or blocks, it gets +X/+X until \
end of turn, where X is the greatest power and/or toughness among other creatures you control.";

/// P0 attacks with Freelance Muscle next to creatures of the given
/// (power, toughness). Returns the Muscle's power and toughness after its
/// attack trigger resolves.
fn freelance_muscle(others: &[(i32, i32)]) -> (i32, i32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1", "Card 2"]);
    sc.with_library_top(P1, &["Their Card 1", "Their Card 2"]);
    let muscle = sc
        .add_creature_from_oracle(P0, "Freelance Muscle", 4, 4, FREELANCE_MUSCLE)
        .id();
    for (i, (power, toughness)) in others.iter().enumerate() {
        sc.add_creature(P0, &format!("Friend {i}"), *power, *toughness);
    }
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(muscle, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declare attackers");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let obj = &runner.state().objects[&muscle];
    (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0))
}

#[test]
fn freelance_muscle_reads_the_greatest_toughness_when_it_beats_every_power() {
    // CR 208.1: a 1/5 and a 3/2 — the greatest of those numbers is 5.
    assert_eq!(freelance_muscle(&[(1, 5), (3, 2)]), (9, 9));
}

#[test]
fn freelance_muscle_reads_the_greatest_power_and_ignores_itself() {
    // A 3/1 and a 2/2 give 3; the Muscle's own 4/4 is not "other".
    assert_eq!(freelance_muscle(&[(3, 1), (2, 2)]), (7, 7));
}

// ---------------------------------------------------------------------------
// Berg Strider {4}{U} Snow Creature — Giant Wizard 4/4, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const BERG_STRIDER: &str = "When this creature enters, tap target artifact or creature an \
opponent controls. If {S} was spent to cast this spell, that permanent doesn't untap during its \
controller's next untap step. ({S} is mana from a snow source.)";

/// P0 casts Berg Strider from five Islands (snow-covered when `snow`) and
/// taps one of P1's two creatures. Returns whether that creature is tapped
/// right after the trigger and again in P1's next upkeep.
fn berg_strider(snow: bool) -> (bool, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1", "Card 2", "Card 3"]);
    sc.with_library_top(P1, &["Their Card 1", "Their Card 2", "Their Card 3"]);
    for _ in 0..5 {
        if snow {
            sc.add_land_from_oracle(P0, "Snow-Covered Island", "({T}: Add {U}.)")
                .as_snow()
                .with_subtypes(vec!["Island"]);
        } else {
            sc.add_basic_land(P0, ManaColor::Blue);
        }
    }
    let victim = sc.add_creature(P1, "Victim", 2, 2).id();
    sc.add_creature(P1, "Bystander", 2, 2);
    let strider = sc
        .add_creature_to_hand_from_oracle(P0, "Berg Strider", 4, 4, BERG_STRIDER)
        .as_snow()
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 4,
            shards: vec![engine::types::mana::ManaCostShard::Blue],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&strider].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: strider,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(victim)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let tapped_now = runner.state().objects[&victim].tapped;
    // CR 502.3: P1's untap step untaps the creature unless it was told not to.
    runner.advance_to_phase(Phase::Upkeep);
    assert_eq!(
        runner.state().active_player,
        P1,
        "P1's turn must have begun"
    );
    (tapped_now, runner.state().objects[&victim].tapped)
}

#[test]
fn berg_strider_cast_with_snow_mana_keeps_the_permanent_tapped() {
    // CR 107.4h + CR 106.3: snow mana was spent, so it skips its next untap.
    assert_eq!(berg_strider(true), (true, true));
}

#[test]
fn berg_strider_cast_without_snow_mana_only_taps() {
    assert_eq!(berg_strider(false), (true, false));
}

// ---------------------------------------------------------------------------
// Unified Strike {W} Instant, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const UNIFIED_STRIKE: &str = "Exile target attacking creature if its power is less than or equal \
to the number of Soldiers on the battlefield.";

/// P0 attacks with a 2/2 while `soldiers` Soldiers (one of them P1's) stay
/// home, then casts Unified Strike on the attacker. Returns the attacker's
/// zone afterwards.
fn unified_strike(soldiers: usize) -> Zone {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1", "Card 2"]);
    sc.with_library_top(P1, &["Their Card 1", "Their Card 2"]);
    sc.add_basic_land(P0, ManaColor::White);
    let attacker = sc.add_creature(P0, "Attacker", 2, 2).id();
    for i in 0..soldiers {
        let owner = if i == 0 { P1 } else { P0 };
        sc.add_creature(owner, &format!("Soldier {i}"), 1, 1)
            .with_subtypes(vec!["Soldier"]);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Unified Strike", true, UNIFIED_STRIKE)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 0,
            shards: vec![engine::types::mana::ManaCostShard::White],
        })
        .id();
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(attacker, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declare attackers");
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(attacker)],
                    },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.state().objects[&attacker].zone
}

#[test]
fn unified_strike_exiles_an_attacker_no_stronger_than_the_soldier_count() {
    // CR 208.1 + CR 109.2: power 2 against two Soldiers on the battlefield,
    // whoever controls them.
    assert_eq!(unified_strike(2), Zone::Exile);
}

#[test]
fn unified_strike_spares_an_attacker_stronger_than_the_soldier_count() {
    assert_eq!(unified_strike(1), Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Disorder {1}{R} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const DISORDER: &str = "Disorder deals 2 damage to each white creature and each player who \
controls a white creature.";

/// P0 casts Disorder. P1 controls a 3/3 that is white when `white`; P0
/// controls a red 3/3. Returns (P0 life, P1 life, damage on P1's creature).
fn disorder(white: bool) -> (i32, i32, u32) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1"]);
    sc.with_library_top(P1, &["Their Card 1"]);
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let theirs = sc
        .add_creature(P1, "Their Creature", 3, 3)
        .with_color(vec![if white {
            ManaColor::White
        } else {
            ManaColor::Green
        }])
        .id();
    sc.add_creature(P0, "My Creature", 3, 3)
        .with_color(vec![ManaColor::Red]);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Disorder", false, DISORDER)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 1,
            shards: vec![engine::types::mana::ManaCostShard::Red],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..6 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    (
        state.players[0].life,
        state.players[1].life,
        state.objects[&theirs].damage_marked,
    )
}

#[test]
fn disorder_damages_white_creatures_and_their_controllers_only() {
    // CR 109.4 + CR 120.3: P1 controls a white creature; P0 does not.
    assert_eq!(disorder(true), (20, 18, 2));
}

#[test]
fn disorder_spares_players_without_a_white_creature() {
    assert_eq!(disorder(false), (20, 20, 0));
}

// ---------------------------------------------------------------------------
// Elephant Resurgence {1}{G} Sorcery, verbatim Scryfall Oracle text.
// ---------------------------------------------------------------------------

const ELEPHANT_RESURGENCE: &str = "Each player creates a green Elephant creature token. Those \
creatures have \"This token's power and toughness are each equal to the number of creature cards \
in its controller's graveyard.\"";

/// Each Elephant a player controls, as (power, toughness).
type ElephantSizes = Vec<(i32, i32)>;

/// P0 casts Elephant Resurgence with `mine` creature cards in P0's graveyard
/// and `theirs` in P1's. Returns each player's Elephants as (power, toughness).
fn elephant_resurgence(mine: usize, theirs: usize) -> (ElephantSizes, ElephantSizes) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1"]);
    sc.with_library_top(P1, &["Their Card 1"]);
    for _ in 0..2 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    for i in 0..mine {
        sc.add_creature_to_graveyard(P0, &format!("Dead {i}"), 1, 1);
    }
    for i in 0..theirs {
        sc.add_creature_to_graveyard(P1, &format!("Their Dead {i}"), 1, 1);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Elephant Resurgence", false, ELEPHANT_RESURGENCE)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 1,
            shards: vec![engine::types::mana::ManaCostShard::Green],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..6 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let state = runner.state();
    let elephants = |player| {
        state
            .battlefield
            .iter()
            .map(|id| &state.objects[id])
            .filter(|obj| obj.name == "Elephant" && obj.controller == player)
            .map(|obj| (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0)))
            .collect::<Vec<_>>()
    };
    (elephants(P0), elephants(P1))
}

#[test]
fn elephant_resurgence_sizes_each_elephant_by_its_controllers_graveyard() {
    // CR 111.4 + CR 604.3: each player's token counts its own controller's
    // creature cards.
    assert_eq!(elephant_resurgence(2, 1), (vec![(2, 2)], vec![(1, 1)]));
}

#[test]
fn elephant_resurgence_token_with_an_empty_graveyard_dies() {
    // CR 704.5f: 0 toughness.
    assert_eq!(elephant_resurgence(3, 0), (vec![(3, 3)], vec![]));
}

// ---------------------------------------------------------------------------
// Wumpus Aberration {3}{G} Creature — Eldrazi Beast 6/6, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const WUMPUS_ABERRATION: &str = "Devoid (This card has no color.)\nWhen you cast this spell, if \
{C} wasn't spent to cast it, target opponent may put a creature card from their hand onto the \
battlefield.\nTrample";

/// P0 casts Wumpus Aberration, paying one of its generic mana with a Wastes
/// when `colorless`. P1 holds a creature card and accepts. Returns whether
/// P1's creature reached the battlefield.
fn wumpus_aberration(colorless: bool) -> bool {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1"]);
    sc.with_library_top(P1, &["Their Card 1"]);
    let forests = if colorless { 3 } else { 4 };
    for _ in 0..forests {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    if colorless {
        sc.add_land_from_oracle(P0, "Wastes", "{T}: Add {C}.");
    }
    let gift = sc.add_creature_to_hand(P1, "Gift Beast", 5, 5).id();
    let spell = sc
        .add_creature_to_hand_from_oracle(P0, "Wumpus Aberration", 6, 6, WUMPUS_ABERRATION)
        .with_mana_cost(engine::types::mana::ManaCost::Cost {
            generic: 3,
            shards: vec![engine::types::mana::ManaCostShard::Green],
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    for _ in 0..16 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(P1)],
                    },
                );
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                );
            }
            WaitingFor::EffectZoneChoice { .. } | WaitingFor::ChooseFromZoneChoice { .. } => {
                act(&mut runner, GameAction::SelectCards { cards: vec![gift] });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.state().objects[&gift].zone == Zone::Battlefield
}

#[test]
fn wumpus_aberration_without_colorless_mana_lets_the_opponent_put_a_creature() {
    // CR 106.3 + CR 601.2h: no {C} among the mana spent.
    assert!(wumpus_aberration(false));
}

#[test]
fn wumpus_aberration_paid_with_colorless_mana_gives_nothing() {
    assert!(!wumpus_aberration(true));
}

// ---------------------------------------------------------------------------
// Nimbus Champion {5}{U} Creature — Avatar Warrior 4/4, verbatim Scryfall
// Oracle text.
// ---------------------------------------------------------------------------

const NIMBUS_CHAMPION: &str = "Flying\nWhenever this creature attacks, you may return target \
creature to its owner's hand if that creature's power is less than or equal to the number of \
Warriors your team controls.";

/// Nimbus Champion attacks beside another Warrior; its trigger aims at P1's
/// creature of power `power`. Returns that creature's zone afterwards.
fn nimbus_champion(power: i32) -> Zone {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Card 1", "Card 2"]);
    sc.with_library_top(P1, &["Their Card 1", "Their Card 2"]);
    let champion = sc
        .add_creature_from_oracle(P0, "Nimbus Champion", 4, 3, NIMBUS_CHAMPION)
        .with_subtypes(vec!["Avatar", "Warrior"])
        .id();
    sc.add_creature(P0, "Warrior Friend", 1, 1)
        .with_subtypes(vec!["Warrior"]);
    let theirs = sc.add_creature(P1, "Their Creature", power, 4).id();
    let mut runner = sc.build();
    runner.advance_to_phase(Phase::DeclareAttackers);
    runner
        .declare_attackers(&[(champion, engine::game::combat::AttackTarget::Player(P1))])
        .expect("declare attackers");
    for _ in 0..12 {
        match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                act(
                    &mut runner,
                    GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(theirs)],
                    },
                );
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                act(
                    &mut runner,
                    GameAction::DecideOptionalEffect { accept: true },
                );
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                act(&mut runner, GameAction::PassPriority);
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.state().objects[&theirs].zone
}

#[test]
fn nimbus_champion_returns_a_creature_no_stronger_than_the_warrior_count() {
    // CR 102.4: outside a team game, "your team" is you — two Warriors.
    assert_eq!(nimbus_champion(2), Zone::Hand);
}

#[test]
fn nimbus_champion_spares_a_creature_stronger_than_the_warrior_count() {
    assert_eq!(nimbus_champion(3), Zone::Battlefield);
}
