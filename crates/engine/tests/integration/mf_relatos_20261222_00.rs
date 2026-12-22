//! Relatos da mesa, rodada de 22/12/2026 00h.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastPaymentMode, PileSide, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaType};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the cast is announced");
}

fn play_land(runner: &mut GameRunner, land: ObjectId) {
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the land is played");
}

fn tokens_named(runner: &GameRunner, name: &str) -> Vec<ObjectId> {
    runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| {
            let object = &runner.state().objects[id];
            object.is_token && object.name == name
        })
        .collect()
}

const ASCENSION: &str = "Landfall — Whenever a land you control enters, put a quest counter on this enchantment. When you do, if it has four or more quest counters on it, put a +1/+1 counter on target creature you control. It gains trample until end of turn.";
const ALL_WILL_BE_ONE: &str = "Whenever you put one or more counters on a permanent or player, this enchantment deals that much damage to target opponent, creature an opponent controls, or planeswalker an opponent controls.";

/// Earthbender Ascension + All Will Be One (relato cca2d6d4): the quest counter
/// triggers All Will Be One while the player is asked for the reflexive's target.
/// CR 603.3b + CR 603.3d: All Will Be One waits for that choice; it used to take
/// over the pending trigger, and every answer was refused.
#[test]
fn a_counter_trigger_waits_while_the_reflexive_chooses_its_target() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ascension = scenario
        .add_enchantment_from_oracle(P0, "Earthbender Ascension", ASCENSION)
        .id();
    scenario.add_enchantment_from_oracle(P0, "All Will Be One", ALL_WILL_BE_ONE);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    scenario.add_creature(P0, "Other Bear", 2, 2);
    let land = scenario.add_land_to_hand(P0, "Forest").id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&ascension)
        .unwrap()
        .counters
        .insert(CounterType::Generic("quest".into()), 8);
    let life = runner.life(P1);

    play_land(&mut runner, land);
    let mut asked = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::TriggerTargetSelection { source_id, .. } => {
                let target = if source_id == Some(ascension) {
                    TargetRef::Object(bear)
                } else {
                    TargetRef::Player(P1)
                };
                asked.push(source_id == Some(ascension));
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(target),
                    })
                    .expect("the offered target is accepted");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(runner.state().stack.is_empty());
    assert_eq!(asked.first(), Some(&true), "the reflexive asks first");
    assert_eq!(
        runner.state().objects[&bear]
            .counters
            .get(&CounterType::Plus1Plus1),
        Some(&1)
    );
    // One damage for the quest counter, one for the +1/+1 counter.
    assert_eq!(runner.life(P1), life - 2);
}

const SPIRES: &str = "As you create your deck, circle two of the colors below.\nThis land enters tapped.\n{T}: Add one mana of either of the circled colors.";

/// Cryptic Spires (relato 2a3aebfd): no colors were ever circled and the land gave
/// no mana. CR 207.5: the two colors are asked for as it enters, and its ability
/// adds one mana of either of them — not of a third.
#[test]
fn cryptic_spires_adds_either_circled_color() {
    for (color, castable) in [
        (ManaColor::Blue, true),
        (ManaColor::White, true),
        (ManaColor::Red, false),
    ] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let spires = {
            let mut card = scenario.add_land_to_hand(P0, "Cryptic Spires");
            card.from_oracle_text(SPIRES);
            card.id()
        };
        let mut runner = scenario.build();
        play_land(&mut runner, spires);
        let WaitingFor::NamedChoice { options, .. } = runner.state().waiting_for.clone() else {
            panic!(
                "the two colors are asked for: {:?}",
                runner.state().waiting_for
            );
        };
        let choice = options
            .iter()
            .find(|option| option.contains("White") && option.contains("Blue"))
            .expect("white and blue are offered")
            .clone();
        runner
            .act(GameAction::ChooseOption { choice })
            .expect("the colors are circled");
        let object = runner.state_mut().objects.get_mut(&spires).unwrap();
        assert!(object.tapped, "it still enters tapped");
        object.tapped = false;

        let offered =
            engine::game::mana_sources::activatable_land_mana_options(runner.state(), spires, P0);
        assert_eq!(
            offered
                .iter()
                .any(|option| option.mana_type == ManaType::from(color)),
            castable,
            "{color:?}: {offered:?}"
        );
    }
}

const BEND_OR_BREAK: &str = "Each player separates all nontoken lands they control into two piles. For each player, one of their piles is chosen by one of their opponents of their choice. Destroy all lands in the chosen piles. Tap all lands in the other piles.";

fn bend_or_break(players: u8) {
    let mut scenario = if players == 2 {
        GameScenario::new()
    } else {
        GameScenario::new_n_player(players, 7)
    };
    scenario.at_phase(Phase::PreCombatMain);
    let lands: Vec<Vec<ObjectId>> = (0..players)
        .map(|seat| {
            (0..3)
                .map(|_| scenario.add_basic_land(PlayerId(seat), ManaColor::Green))
                .collect()
        })
        .collect();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Bend or Break", false, BEND_OR_BREAK)
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell);
    let (mut separated, mut chosen, mut named) = (vec![], vec![], vec![]);
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::SeparatePilesPartition {
                player, eligible, ..
            } => {
                assert_eq!(eligible.len(), 3, "only that player's lands");
                separated.push(player);
                runner
                    .act(GameAction::SubmitPilePartition {
                        pile_a: vec![lands[usize::from(player.0)][0]],
                    })
                    .expect("the piles are accepted");
            }
            WaitingFor::SeparatePilesChooseOpponent {
                player, candidates, ..
            } => {
                assert!(!candidates.contains(&player));
                named.push(player);
                runner
                    .act(GameAction::ChoosePileOpponent {
                        opponent: *candidates.last().unwrap(),
                    })
                    .expect("the opponent is accepted");
            }
            WaitingFor::SeparatePilesChoice {
                player, current, ..
            } => {
                assert_ne!(player, current.subject, "an opponent chooses");
                assert!(
                    lands
                        .iter()
                        .flatten()
                        .all(|id| runner.state().objects[id].zone == Zone::Battlefield),
                    "CR 608.2c: nothing is destroyed before every pile is chosen"
                );
                chosen.push(current.subject);
                runner
                    .act(GameAction::ChoosePile { pile: PileSide::B })
                    .expect("the pile is accepted");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let seats: Vec<PlayerId> = (0..players).map(PlayerId).collect();
    assert_eq!(separated, seats);
    assert_eq!(chosen, seats);
    assert_eq!(named, if players == 2 { vec![] } else { seats });
    for own in &lands {
        let state = runner.state();
        assert_eq!(state.objects[&own[0]].zone, Zone::Battlefield);
        assert!(state.objects[&own[0]].tapped, "the other pile is tapped");
        assert_eq!(state.objects[&own[1]].zone, Zone::Graveyard);
        assert_eq!(state.objects[&own[2]].zone, Zone::Graveyard);
    }
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
}

/// Bend or Break (relato aefd8fbc): the spell resolved with no effect.
/// CR 700.3 + CR 102.2: each player's piles are chosen by an opponent.
#[test]
fn bend_or_break_destroys_the_chosen_piles_and_taps_the_others() {
    bend_or_break(2);
}

/// With more than one opponent, each player also says which one chooses.
#[test]
fn bend_or_break_lets_each_player_name_the_choosing_opponent() {
    bend_or_break(3);
}

const ARNA: &str = "Flying, lifelink\nWard—Discard a card.\nWhenever a modified creature you control attacks, double the number of each kind of counter on it. Then for each nontoken permanent attached to it, create a token that's a copy of that permanent attached to that creature.";

/// Arna Kennerüd, Skycaptain (relato b8d22b2f): no copies were created. Each
/// nontoken Equipment and Aura on the ATTACKER is copied once, the copy enters
/// attached to that creature (CR 303.4f + CR 701.3a), and an attached token isn't
/// copied.
#[test]
fn arna_copies_each_nontoken_attachment_onto_the_attacker() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Arna Kennerüd, Skycaptain", 3, 5, ARNA);
    let attacker = scenario.add_creature(P0, "Attacker", 2, 2).id();
    let bystander = scenario.add_creature(P0, "Bystander", 2, 2).id();
    let sword = {
        let mut b = scenario.add_artifact_from_oracle(
            P0,
            "Plain Sword",
            "Equipped creature gets +1/+1.\nEquip {1}",
        );
        b.with_subtypes(vec!["Equipment"]);
        b.id()
    };
    let token_sword = {
        let mut b = scenario.add_artifact_from_oracle(
            P0,
            "Token Sword",
            "Equipped creature gets +1/+1.\nEquip {1}",
        );
        b.with_subtypes(vec!["Equipment"]);
        b.id()
    };
    let loose = {
        let mut b = scenario.add_artifact_from_oracle(P0, "Loose Sword", "Equip {1}");
        b.with_subtypes(vec!["Equipment"]);
        b.id()
    };
    let aura = {
        let mut b = scenario.add_enchantment_from_oracle(
            P0,
            "Plain Aura",
            "Enchant creature\nEnchanted creature gets +1/+1.",
        );
        b.with_subtypes(vec!["Aura"]);
        b.id()
    };
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&token_sword)
        .unwrap()
        .is_token = true;
    for (attachment, host) in [
        (sword, attacker),
        (token_sword, attacker),
        (aura, attacker),
        (loose, bystander),
    ] {
        engine::game::effects::attach::attach_to(runner.state_mut(), attachment, host);
    }

    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("the equipped creature attacks");
    for _ in 0..20 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }

    for name in ["Plain Sword", "Plain Aura"] {
        let copies = tokens_named(&runner, name);
        assert_eq!(copies.len(), 1, "one copy of {name}");
        assert_eq!(
            runner.state().objects[&copies[0]]
                .attached_to
                .and_then(|host| host.as_object()),
            Some(attacker),
            "the copy of {name} is attached to the attacker"
        );
    }
    assert_eq!(tokens_named(&runner, "Token Sword").len(), 1, "not copied");
    assert!(tokens_named(&runner, "Loose Sword").is_empty());
    // Base 2/2, three originals and two copies at +1/+1 each.
    assert_eq!(runner.state().objects[&attacker].power, Some(7));
}

/// Burn Together (jogada ruim 20fbcdf7): "any other target" is a creature, player,
/// planeswalker or battle (CR 115.4). The robot could aim the damage at a land.
#[test]
fn any_other_target_of_a_two_target_damage_spell_never_offers_a_land() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let own = scenario.add_creature(P0, "Swiftspear", 1, 2).id();
    let foe = scenario.add_creature(P1, "Foe", 2, 2).id();
    let land = scenario.add_basic_land(P1, ManaColor::White);
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Burn Together",
            false,
            "Target creature you control deals damage equal to its power to any other target. Then sacrifice it.",
        )
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, spell);
    let mut damage_targets = None;
    for _ in 0..3 {
        let WaitingFor::TargetSelection {
            target_slots,
            selection,
            ..
        } = runner.state().waiting_for.clone()
        else {
            break;
        };
        let legal = target_slots[selection.current_slot].legal_targets.clone();
        let target = if selection.current_slot == 0 {
            TargetRef::Object(own)
        } else {
            damage_targets = Some(legal);
            TargetRef::Object(foe)
        };
        runner
            .act(GameAction::ChooseTarget {
                target: Some(target),
            })
            .expect("the target is accepted");
    }
    let legal = damage_targets.expect("the damage asks for its own target");
    assert!(legal.contains(&TargetRef::Object(foe)) && legal.contains(&TargetRef::Player(P1)));
    assert!(!legal.contains(&TargetRef::Object(land)), "{legal:?}");
}
