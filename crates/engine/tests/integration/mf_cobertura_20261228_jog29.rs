//! Cobertura 28/12, faixa A (jogadores e escolhas), bloco 29. Cada teste joga a
//! carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{CastOfferKind, WaitingFor};
use engine::types::identifiers::ObjectId;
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

const TURF_WAR: &str = "When this enchantment enters, for each player, put a contested counter \
on target land that player controls.\nWhenever a creature deals combat damage to a player, if \
that player controls one or more lands with contested counters on them, that creature's \
controller gains control of one of those lands of their choice and untaps it.";

/// What Turf War left on the board after one combat.
#[derive(Debug, PartialEq)]
struct TurfWar {
    /// The contested counters each land got, in [Forest, Island, Swamp, Mountain].
    contested: [u32; 4],
    /// Each "one of those lands" choice: who chose and among which lands.
    choices: Vec<(PlayerId, Vec<ObjectId>)>,
    /// Who controls [Forest, Island, Swamp, Mountain] after combat.
    controllers: [PlayerId; 4],
    /// Whether the Swamp is still tapped.
    swamp_tapped: bool,
    /// Whether the attacking 2/2 is still tapped.
    attacker_tapped: bool,
}

/// Three players. P0 casts Turf War and puts the counters on its Forest, P1's
/// Swamp and P2's Mountain (P1 also has an Island). Then `attacker`, on its own
/// turn, attacks P1 with a 2/2. `island_contested` adds a counter to P1's
/// Island before combat; `swamp_cleared` removes the Swamp's. The Swamp is
/// tapped going into combat; the chooser picks `pick`.
fn turf_war(
    attacker: PlayerId,
    island_contested: bool,
    swamp_cleared: bool,
    pick: usize,
) -> TurfWar {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let war = sc
        .add_enchantment_to_hand_from_oracle(P0, "Turf War", TURF_WAR)
        .id();
    let lands = [
        sc.add_land(P0, "Forest").id(),
        sc.add_land(P1, "Island").id(),
        sc.add_land(P1, "Swamp").id(),
        sc.add_land(P2, "Mountain").id(),
    ];
    let bear = sc.add_creature(attacker, "Urso", 2, 2).id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&war].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: war,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    // CR 115.1 + CR 603.3d: one target land for each player, each among the
    // lands that player controls.
    let mut seats = vec![lands[0], lands[2], lands[3]].into_iter();
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TriggerTargetSelection { selection, .. } => {
                offered.push(selection.current_legal_targets.clone());
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(seats.next().expect("a land per player"))),
                }
            }
            other => panic!("Turf War entering: {other:?}"),
        };
        act(&mut runner, action);
    }
    let own = |ids: &[ObjectId]| {
        ids.iter()
            .map(|id| TargetRef::Object(*id))
            .collect::<Vec<_>>()
    };
    assert_eq!(
        offered,
        vec![
            own(&[lands[0]]),
            own(&[lands[1], lands[2]]),
            own(&[lands[3]])
        ]
    );
    let contested = CounterType::Generic("contested".to_string());
    {
        let state = runner.state_mut();
        if island_contested {
            state
                .objects
                .get_mut(&lands[1])
                .unwrap()
                .counters
                .insert(contested.clone(), 1);
        }
        if swamp_cleared {
            state
                .objects
                .get_mut(&lands[2])
                .unwrap()
                .counters
                .remove(&contested);
        }
        state.objects.get_mut(&lands[2]).unwrap().tapped = true;
        state.objects.get_mut(&bear).unwrap().summoning_sick = false;
        state.active_player = attacker;
        state.priority_player = attacker;
        state.waiting_for = WaitingFor::Priority { player: attacker };
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("the 2/2 attacks P1");
    let mut choices = Vec::new();
    for _ in 0..80 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
                continue;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                let eligible: Vec<ObjectId> = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                let chosen = eligible[pick];
                choices.push((player, eligible));
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(chosen)],
                }
            }
            other => panic!("combat: {other:?}"),
        };
        act(&mut runner, action);
    }
    assert_eq!(runner.state().players[1].life, 18, "the 2/2 hit P1");
    let state = runner.state();
    TurfWar {
        contested: lands.map(|id| {
            state.objects[&id]
                .counters
                .get(&contested)
                .copied()
                .unwrap_or(0)
        }),
        choices,
        controllers: lands.map(|id| state.objects[&id].controller),
        swamp_tapped: state.objects[&lands[2]].tapped,
        attacker_tapped: state.objects[&bear].tapped,
    }
}

/// CR 603.4 + CR 613.1b: P2's creature hits P1, who controls a contested
/// Swamp. P2 — the creature's controller, not Turf War's — takes the Swamp and
/// untaps it; nothing else changes hands.
#[test]
fn turf_war_gives_the_attackers_controller_a_contested_land() {
    let war = turf_war(P2, false, false, 0);
    assert_eq!(war.contested, [1, 0, 1, 1]);
    assert_eq!(war.choices, vec![(P2, vec![ObjectId(4)])]);
    assert_eq!(war.controllers, [P0, P1, P2, P2]);
    assert!(!war.swamp_tapped, "the land is untapped");
    assert!(war.attacker_tapped, "the creature is not");
}

/// CR 608.2d: with two contested lands, the creature's controller chooses which
/// one; only the damaged player's contested lands are offered.
#[test]
fn turf_war_lets_the_attackers_controller_choose_among_the_contested_lands() {
    let war = turf_war(P0, true, false, 0);
    assert_eq!(war.choices, vec![(P0, vec![ObjectId(3), ObjectId(4)])]);
    assert_eq!(war.controllers, [P0, P0, P1, P2]);
    assert!(war.swamp_tapped);
}

/// CR 603.4: a player with no contested land loses nothing.
#[test]
fn turf_war_does_nothing_when_the_damaged_player_has_no_contested_land() {
    let war = turf_war(P2, false, true, 0);
    assert!(war.choices.is_empty());
    assert_eq!(war.controllers, [P0, P1, P1, P2]);
}

/// Elrond of the White Council {3}{G}{U}, verbatim Scryfall Oracle text.
const ELROND: &str = "Secret council — When Elrond enters, each player secretly votes for \
fellowship or aid, then those votes are revealed. For each fellowship vote, the voter chooses a \
creature they control. You gain control of each creature chosen this way, and they gain \"This \
creature can't attack its owner.\" Then for each aid vote, put a +1/+1 counter on each creature \
you control.";

/// What Elrond's enters trigger did.
#[derive(Debug, PartialEq)]
struct Council {
    /// Each "chooses a creature they control" prompt: the voter and its offer.
    choices: Vec<(PlayerId, Vec<ObjectId>)>,
    /// Who controls [Elrond, Guard, Wolf, Crow, Bull] afterwards.
    controllers: [PlayerId; 5],
    /// The +1/+1 counters on [Elrond, Guard, Wolf, Crow, Bull].
    counters: [u32; 5],
}

/// Three players: P0 has a Guard, P1 a Wolf, P2 a Crow and a Bull (all with
/// haste). P0 casts Elrond and the players vote `ballots` in turn order from
/// P0; each fellowship voter picks its creature at `pick[seat]` among those
/// offered. Returns the runner (in P0's precombat main) and the creatures.
fn cast_elrond(ballots: [&str; 3], pick: [usize; 3]) -> (GameRunner, [ObjectId; 5], Council) {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let elrond = sc
        .add_creature_to_hand_from_oracle(P0, "Elrond of the White Council", 3, 3, ELROND)
        .id();
    let guard = sc.add_creature(P0, "Guard", 2, 2).haste().id();
    let wolf = sc.add_creature(P1, "Wolf", 3, 3).haste().id();
    let crow = sc.add_creature(P2, "Crow", 1, 1).haste().id();
    let bull = sc.add_creature(P2, "Bull", 4, 4).haste().id();
    let ids = [elrond, guard, wolf, crow, bull];
    let mut runner = sc.build();
    let card_id = runner.state().objects[&elrond].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: elrond,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        },
    );
    let mut ballots = ballots.iter();
    let mut choices = Vec::new();
    for _ in 0..64 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { .. } => GameAction::ChooseOption {
                choice: ballots.next().expect("a ballot per player").to_string(),
            },
            WaitingFor::ChooseObjectsSelection {
                player, eligible, ..
            } => {
                // Sorted by id, so `pick` names the same creature whatever
                // order the prompt lists them in.
                let mut offered: Vec<ObjectId> = eligible
                    .iter()
                    .filter_map(|target| match target {
                        TargetRef::Object(id) => Some(*id),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                offered.sort();
                let chosen = offered[pick[player.0 as usize]];
                choices.push((player, offered));
                GameAction::SelectTargets {
                    targets: vec![TargetRef::Object(chosen)],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut runner, action);
    }
    assert!(ballots.next().is_none(), "every player voted");
    let state = runner.state();
    let council = Council {
        choices,
        controllers: ids.map(|id| state.objects[&id].controller),
        counters: ids.map(|id| {
            state.objects[&id]
                .counters
                .get(&CounterType::Plus1Plus1)
                .copied()
                .unwrap_or(0)
        }),
    };
    (runner, ids, council)
}

#[test]
fn elrond_takes_each_fellowship_voters_choice_then_counts_the_aid_votes() {
    // P0 aid, P1 fellowship (its Wolf), P2 fellowship (its Bull, not its Crow).
    let (mut runner, [_, _, wolf, crow, bull], council) =
        cast_elrond(["aid", "fellowship", "fellowship"], [0, 0, 1]);
    assert_eq!(
        council,
        Council {
            choices: vec![(P1, vec![wolf]), (P2, vec![crow, bull])],
            controllers: [P0, P0, P0, P2, P0],
            counters: [1, 1, 1, 0, 1],
        },
        "each fellowship voter picks one of its own creatures; P0 takes both, \
         then the one aid vote puts a counter on each creature P0 now controls"
    );
    // "This creature can't attack its owner": the Wolf can attack P2 but not P1,
    // and the Bull can attack P1 but not P2.
    runner.advance_to_combat();
    assert!(
        runner
            .declare_attackers(&[(wolf, AttackTarget::Player(P1))])
            .is_err(),
        "the Wolf can't attack its owner"
    );
    assert!(
        runner
            .declare_attackers(&[(bull, AttackTarget::Player(P2))])
            .is_err(),
        "the Bull can't attack its owner"
    );
    runner
        .declare_attackers(&[
            (wolf, AttackTarget::Player(P2)),
            (bull, AttackTarget::Player(P1)),
        ])
        .expect("each stolen creature attacks the other opponent");
}

#[test]
fn elrond_with_only_aid_votes_steals_nothing() {
    let (_, _, council) = cast_elrond(["aid", "aid", "aid"], [0, 0, 0]);
    assert_eq!(
        council,
        Council {
            choices: vec![],
            controllers: [P0, P0, P1, P2, P2],
            counters: [3, 3, 0, 0, 0],
        },
        "no fellowship vote, no choice; three aid votes put three counters on \
         each creature P0 controls"
    );
}

#[test]
fn elrond_lets_its_controller_vote_fellowship_for_its_own_creature() {
    // P0 fellowship (its Guard), P1 aid, P2 fellowship (its Crow).
    let (_, [elrond, guard, _, crow, bull], council) =
        cast_elrond(["fellowship", "aid", "fellowship"], [1, 0, 0]);
    assert_eq!(
        council,
        Council {
            choices: vec![(P0, vec![elrond, guard]), (P2, vec![crow, bull])],
            controllers: [P0, P0, P1, P0, P2],
            counters: [1, 1, 0, 1, 0],
        },
        "P0 keeps its own Guard and takes P2's Crow; the aid vote counts after"
    );
}

const BRUNA: &str = "Flying, vigilance\nWhenever Bruna attacks or blocks, you may attach to it \
any number of Auras on the battlefield and you may put onto the battlefield attached to it any \
number of Aura cards that could enchant it from your graveyard and/or hand.";

/// The Bruna table: Bruna (P0), and the Auras around it.
struct BrunaTable {
    runner: GameRunner,
    bruna: ObjectId,
    /// P2's Holy Strength, enchanting P2's Urso.
    p2_holy_strength: ObjectId,
    /// P0's Unholy Strength, in hand.
    unholy_strength: ObjectId,
    /// P0's Feast of the Unicorn, in P0's graveyard.
    feast: ObjectId,
    /// P0's Wild Growth, in hand: it can't enchant a creature.
    wild_growth: ObjectId,
    /// P1's Holy Strength, in P1's graveyard: not P0's.
    p1_holy_strength: ObjectId,
}

fn add_aura(sc: &mut GameScenario, owner: PlayerId, name: &str, text: &str) -> ObjectId {
    let mut card = sc.add_enchantment_to_hand_from_oracle(owner, name, text);
    card.with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["Enchant"], text);
    card.id()
}

fn bruna_table() -> BrunaTable {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let bruna = {
        let mut card = sc.add_creature(P0, "Bruna, Light of Alabaster", 5, 5);
        card.as_legendary()
            .with_subtypes(vec!["Angel"])
            .from_oracle_text_with_keywords(&["Flying", "Vigilance"], BRUNA);
        card.id()
    };
    let urso = sc.add_creature(P2, "Urso", 2, 2).id();
    const HOLY: &str = "Enchant creature\nEnchanted creature gets +1/+2.";
    let p2_holy_strength = add_aura(&mut sc, P2, "Holy Strength", HOLY);
    let unholy_strength = add_aura(
        &mut sc,
        P0,
        "Unholy Strength",
        "Enchant creature\nEnchanted creature gets +2/+1.",
    );
    let feast = add_aura(
        &mut sc,
        P0,
        "Feast of the Unicorn",
        "Enchant creature\nEnchanted creature gets +4/+0.",
    );
    let wild_growth = add_aura(
        &mut sc,
        P0,
        "Wild Growth",
        "Enchant land\nWhenever enchanted land is tapped for mana, its controller adds an \
additional {G}.",
    );
    let p1_holy_strength = add_aura(&mut sc, P1, "Holy Strength", HOLY);
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        let mut events = Vec::new();
        engine::game::zones::move_to_zone(state, p2_holy_strength, Zone::Battlefield, &mut events);
        engine::game::zones::move_to_zone(state, feast, Zone::Graveyard, &mut events);
        engine::game::zones::move_to_zone(state, p1_holy_strength, Zone::Graveyard, &mut events);
        engine::game::effects::attach::attach_to(state, p2_holy_strength, urso);
        state.objects.get_mut(&bruna).unwrap().summoning_sick = false;
    }
    BrunaTable {
        runner,
        bruna,
        p2_holy_strength,
        unholy_strength,
        feast,
        wild_growth,
        p1_holy_strength,
    }
}

/// What Bruna's trigger offered and did.
#[derive(Debug, PartialEq)]
struct BrunaRun {
    /// The cards each resolution choice offered, sorted.
    offered: Vec<Vec<ObjectId>>,
    /// The Auras attached to Bruna afterwards, sorted.
    attached: Vec<ObjectId>,
    /// Bruna's power and toughness afterwards.
    pt: (i32, i32),
}

/// Drives combat until it ends: answers Bruna's two "you may" with `accept` and
/// each resolution choice with the cards `picks` names, in order.
fn run_bruna_combat(
    table: &mut BrunaTable,
    blockers: &[(ObjectId, ObjectId)],
    accept: [bool; 2],
    mut picks: Vec<Vec<ObjectId>>,
) -> BrunaRun {
    picks.reverse();
    let mut accepts = accept.into_iter();
    let mut offered = Vec::new();
    let mut blocks = Some(blockers.to_vec());
    let mut trace = Vec::new();
    for _ in 0..80 {
        let st = table.runner.state();
        trace.push(format!("{:?}/{:?}", st.phase, st.waiting_for));
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                let blocks = blocks.take().expect("one block declaration");
                table.runner.declare_blockers(&blocks).expect("the blocks");
                continue;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => GameAction::DecideOptionalEffect {
                accept: accepts.next().expect("only two optional choices"),
            },
            WaitingFor::EffectZoneChoice { cards, .. } => {
                let mut cards = cards.clone();
                cards.sort();
                offered.push(cards);
                GameAction::SelectCards {
                    cards: picks.pop().expect("a pick for each choice"),
                }
            }
            other => panic!("Bruna combat: {other:?}"),
        };
        act(&mut table.runner, action);
    }
    assert!(picks.is_empty(), "every pick was asked for: {trace:#?}");
    let state = table.runner.state();
    let mut attached: Vec<ObjectId> = state
        .objects
        .values()
        .filter(|obj| {
            obj.zone == Zone::Battlefield
                && obj.attached_to == Some(AttachTarget::Object(table.bruna))
        })
        .map(|obj| obj.id)
        .collect();
    attached.sort();
    let bruna = &state.objects[&table.bruna];
    BrunaRun {
        offered,
        attached,
        pt: (bruna.power.unwrap_or(0), bruna.toughness.unwrap_or(0)),
    }
}

/// CR 508.1m + CR 603.2 + CR 303.4f + CR 701.3a: Bruna attacks P1. P0 takes
/// P2's Holy Strength off P2's creature and puts Unholy Strength (hand) and
/// Feast of the Unicorn (graveyard) onto the battlefield attached to Bruna. The
/// put offers only P0's Auras that could enchant Bruna: not Wild Growth (enchant
/// land), not P1's graveyard.
#[test]
fn bruna_attacking_gathers_auras_from_the_battlefield_hand_and_graveyard() {
    let mut table = bruna_table();
    table.runner.advance_to_combat();
    table
        .runner
        .declare_attackers(&[(table.bruna, AttackTarget::Player(P1))])
        .expect("Bruna attacks P1");
    let (holy, unholy, feast) = (table.p2_holy_strength, table.unholy_strength, table.feast);
    let run = run_bruna_combat(
        &mut table,
        &[],
        [true, true],
        vec![vec![holy], vec![unholy, feast]],
    );
    let mut put_offer = vec![unholy, feast];
    put_offer.sort();
    assert_eq!(run.offered.get(1), Some(&put_offer), "{run:?}");
    assert!(run.offered[0].contains(&holy), "{run:?}");
    let mut attached = vec![holy, unholy, feast];
    attached.sort();
    assert_eq!(run.attached, attached);
    assert_eq!(run.pt, (5 + 1 + 2 + 4, 5 + 2 + 1));
    let state = table.runner.state();
    assert_eq!(
        state.objects[&holy].controller, P2,
        "attaching moves no control"
    );
    assert_eq!(state.objects[&table.wild_growth].zone, Zone::Hand);
    assert_eq!(state.objects[&table.p1_holy_strength].zone, Zone::Graveyard);
    assert_eq!(
        state.players[1].life,
        20 - 12,
        "Bruna hit P1 with every Aura"
    );
}

/// CR 509.1i + CR 603.2: Bruna blocks P2's attacker. P0 declines the first "you
/// may" and puts only Feast of the Unicorn.
#[test]
fn bruna_blocking_puts_an_aura_from_the_graveyard() {
    let mut table = bruna_table();
    let attacker = {
        let state = table.runner.state_mut();
        let id = state
            .objects
            .values()
            .find(|obj| obj.name == "Urso")
            .map(|obj| obj.id)
            .unwrap();
        state.objects.get_mut(&id).unwrap().summoning_sick = false;
        state.active_player = P2;
        state.priority_player = P2;
        state.waiting_for = WaitingFor::Priority { player: P2 };
        id
    };
    table.runner.advance_to_combat();
    table
        .runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P0))])
        .expect("Urso attacks P0");
    let (feast, bruna) = (table.feast, table.bruna);
    let run = run_bruna_combat(
        &mut table,
        &[(bruna, attacker)],
        [false, true],
        vec![vec![feast]],
    );
    assert_eq!(run.attached, vec![feast]);
    assert_eq!(run.pt, (9, 5));
    let state = table.runner.state();
    assert_eq!(state.objects[&table.unholy_strength].zone, Zone::Hand);
    // Holy Strength stayed on Urso, and went to P2's graveyard when Bruna's
    // damage destroyed Urso.
    assert_eq!(state.objects[&attacker].zone, Zone::Graveyard);
    assert_eq!(state.objects[&table.p2_holy_strength].zone, Zone::Graveyard);
    assert_eq!(state.players[0].life, 20, "Bruna blocked Urso");
}

/// Control: declining both leaves every Aura where it was.
#[test]
fn bruna_declined_moves_nothing() {
    let mut table = bruna_table();
    table.runner.advance_to_combat();
    table
        .runner
        .declare_attackers(&[(table.bruna, AttackTarget::Player(P1))])
        .expect("Bruna attacks P1");
    let run = run_bruna_combat(&mut table, &[], [false, false], vec![]);
    assert_eq!(run.offered, Vec::<Vec<ObjectId>>::new());
    assert_eq!(run.attached, Vec::<ObjectId>::new());
    assert_eq!(run.pt, (5, 5));
    assert_eq!(table.runner.state().players[1].life, 15);
}

const CAIT: &str = "During your turn, Cait has indestructible.\nWhenever Cait attacks, you and \
defending player each draw a card, then discard a card. Put two +1/+1 counters on Cait if you \
discarded the card with the greatest mana value among those cards or tied for greatest.";

/// What Cait's attack left behind.
#[derive(Debug, PartialEq)]
struct CaitRun {
    /// Who chose a discard, in order.
    choosers: Vec<PlayerId>,
    /// Cait's +1/+1 counters.
    counters: u32,
    /// Each player's hand size afterwards.
    hands: [usize; 3],
    /// Each player's graveyard size afterwards.
    graveyards: [usize; 3],
}

/// Three players. P0 holds a mana value 5 card and a 4, P1 a 3, P2 a 2; their
/// libraries have a 1 (P0), a 4 (P1) and a 6 (P2) on top. Cait (P0) attacks P1;
/// P0 discards the card named `p0_pick` and P1 the one named `p1_pick`.
fn cait_attacks(p0_pick: &str, p1_pick: &str) -> CaitRun {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let cait = {
        let mut card = sc.add_creature(P0, "Cait, Cage Brawler", 1, 1);
        card.as_legendary()
            .with_subtypes(vec!["Human", "Warrior"])
            .from_oracle_text(CAIT);
        card.id()
    };
    for (player, name, mv, zone) in [
        (P0, "Cinco", 5, Zone::Hand),
        (P0, "Quatro de P0", 4, Zone::Hand),
        (P1, "Tres", 3, Zone::Hand),
        (P2, "Dois", 2, Zone::Hand),
        (P0, "Um", 1, Zone::Library),
        (P1, "Quatro de P1", 4, Zone::Library),
        (P2, "Seis", 6, Zone::Library),
    ] {
        let mut card = if zone == Zone::Hand {
            sc.add_spell_to_hand(player, name, false)
        } else {
            sc.add_spell_to_library_top(player, name, false)
        };
        card.with_mana_cost(ManaCost::generic(mv));
    }
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&cait)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(cait, AttackTarget::Player(P1))])
        .expect("Cait attacks P1");
    let mut choosers = Vec::new();
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match st.waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
                continue;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DiscardChoice { player, cards, .. } => {
                // CR 101.4: every choice is made before any card is discarded.
                assert!(
                    st.players.iter().all(|seat| seat.graveyard.is_empty()),
                    "no discard happens before {player:?} chooses"
                );
                choosers.push(player);
                let name = if player == P0 { p0_pick } else { p1_pick };
                let pick = cards
                    .iter()
                    .copied()
                    .find(|id| st.objects[id].name == name)
                    .unwrap_or_else(|| panic!("{name} is offered to {player:?}"));
                GameAction::SelectCards { cards: vec![pick] }
            }
            other => panic!("Cait combat: {other:?}"),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    let plus = CounterType::Plus1Plus1;
    CaitRun {
        choosers,
        counters: state.objects[&cait]
            .counters
            .get(&plus)
            .copied()
            .unwrap_or(0),
        hands: [0, 1, 2].map(|i| state.players[i].hand.len()),
        graveyards: [0, 1, 2].map(|i| state.players[i].graveyard.len()),
    }
}

/// CR 508.1m + CR 101.4 + CR 202.3: P0 discards the 5, the greatest of the
/// two discards: Cait gets two counters. P2, not the defending player, neither
/// draws nor discards.
#[test]
fn cait_grows_when_its_controller_discards_the_greatest_card() {
    let run = cait_attacks("Cinco", "Quatro de P1");
    assert_eq!(run.choosers, vec![P0, P1]);
    assert_eq!(run.counters, 2);
    assert_eq!(run.hands, [2, 1, 1]);
    assert_eq!(run.graveyards, [1, 1, 0]);
}

/// CR 202.3: a tie for the greatest counts.
#[test]
fn cait_grows_on_a_tie_for_greatest() {
    let run = cait_attacks("Quatro de P0", "Quatro de P1");
    assert_eq!(run.counters, 2);
}

/// Control: P1 discards the greater card, so Cait gets nothing.
#[test]
fn cait_stays_small_when_the_defender_discards_the_greater_card() {
    let run = cait_attacks("Um", "Quatro de P1");
    assert_eq!(run.choosers, vec![P0, P1]);
    assert_eq!(run.counters, 0);
    assert_eq!(run.graveyards, [1, 1, 0]);
}

const TRADE_SECRETS: &str = "Target opponent draws two cards, then you draw up to four cards. \
That opponent may repeat this process as many times as they choose.";

/// Three players. P0 casts Trade Secrets targeting P1 and draws `p0_draws`
/// cards on every pass; P1 answers each repeat prompt with the next entry of
/// `repeats`. Returns each player's hand size afterwards and who was asked.
fn trade_secrets(repeats: &[bool], p0_draws: usize) -> ([usize; 3], Vec<PlayerId>) {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Trade Secrets", false, TRADE_SECRETS)
        .id();
    for player in [P0, P1, P2] {
        for n in 0..20 {
            sc.add_card_to_library_top(player, &format!("Carta {n}"));
        }
    }
    let mut runner = sc.build();
    runner.cast(spell).target_player(P1).commit();
    let mut answers = repeats.iter().copied();
    let mut asked = Vec::new();
    for _ in 0..80 {
        let st = runner.state();
        let action = match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            // CR 608.2d: the drawing player announces how many of "up to
            // four" cards they draw.
            WaitingFor::ChooseOneOfBranch { player, .. } => {
                assert_eq!(player, P0, "the controller chooses its own draw");
                GameAction::ChooseBranch { index: p0_draws }
            }
            WaitingFor::RepeatDecision { player, .. } => {
                asked.push(player);
                GameAction::DecideOptionalEffect {
                    accept: answers.next().expect("an answer for each prompt"),
                }
            }
            other => panic!("Trade Secrets: {other:?}"),
        };
        act(&mut runner, action);
    }
    assert!(answers.next().is_none(), "every answer was asked for");
    let state = runner.state();
    ([0, 1, 2].map(|i| state.players[i].hand.len()), asked)
}

/// CR 107.1c + CR 608.2d: the targeted opponent, not the caster, decides each
/// repetition; each pass draws them two cards and the caster up to four. The
/// third player is never asked and draws nothing.
#[test]
fn trade_secrets_repeats_while_the_target_opponent_chooses() {
    let (hands, asked) = trade_secrets(&[true, true, false], 4);
    assert_eq!(asked, vec![P1, P1, P1]);
    assert_eq!(hands, [12, 6, 0]);
}

/// Control: the opponent stops after the first pass.
#[test]
fn trade_secrets_runs_once_when_the_opponent_declines() {
    let (hands, asked) = trade_secrets(&[false], 4);
    assert_eq!(asked, vec![P1]);
    assert_eq!(hands, [4, 2, 0]);
}

/// CR 608.2d: "up to four" lets the caster draw fewer.
#[test]
fn trade_secrets_caster_may_draw_fewer() {
    let (hands, _) = trade_secrets(&[true, false], 1);
    assert_eq!(hands, [2, 4, 0]);
}

const BIOMANTIC_MASTERY: &str = "Draw a card for each creature target player controls, then draw \
a card for each creature another target player controls.";

/// Three players: P0 controls one creature, P1 two and P2 three. P0 casts
/// Biomantic Mastery at `first` and then `second`, and the hand P0 ends with
/// is returned.
fn biomantic_mastery(first: PlayerId, second: PlayerId) -> usize {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Biomantic Mastery", false, BIOMANTIC_MASTERY)
        .id();
    for (player, creatures) in [(P0, 1), (P1, 2), (P2, 3)] {
        for n in 0..creatures {
            sc.add_creature(player, &format!("Criatura {} {n}", player.0), 2, 2);
        }
        for n in 0..10 {
            sc.add_card_to_library_top(player, &format!("Carta {n}"));
        }
    }
    let mut runner = sc.build();
    runner.cast(spell).target_players(&[first, second]).commit();
    for _ in 0..20 {
        let st = runner.state();
        match st.waiting_for {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            ref other => panic!("Biomantic Mastery: {other:?}"),
        }
    }
    let state = runner.state();
    assert_eq!(state.players[1].hand.len(), 0, "only the caster draws");
    assert_eq!(state.players[2].hand.len(), 0, "only the caster draws");
    state.players[0].hand.len()
}

/// CR 115.1 + CR 601.2c: each count reads its own target player — two
/// creatures for P1 and three for P2.
#[test]
fn biomantic_mastery_draws_for_both_target_players() {
    assert_eq!(biomantic_mastery(P1, P2), 5);
    assert_eq!(biomantic_mastery(P2, P1), 5);
}

/// Control: "another target player" may be the caster, whose one creature
/// counts instead of P2's three.
#[test]
fn biomantic_mastery_counts_the_caster_as_the_other_player() {
    assert_eq!(biomantic_mastery(P1, P0), 3);
}

const JACE: &str = "+1: Until your next turn, whenever a creature an opponent controls attacks, \
it gets -1/-0 until end of turn.\n\u{2212}2: Reveal the top three cards of your library. An \
opponent separates those cards into two piles. Put one pile into your hand and the other on the \
bottom of your library in any order.\n\u{2212}8: For each player, search that player's library \
for a nonland card and exile it, then that player shuffles. You may cast those cards without \
paying their mana costs.";

struct JaceRun {
    runner: GameRunner,
    /// Each player's nonland card, by seat.
    spells: [ObjectId; 3],
    /// (searcher, searched library) of every search prompt, in order.
    searches: Vec<(PlayerId, Option<PlayerId>)>,
    /// Who was offered each cast.
    offers: Vec<PlayerId>,
}

/// Three players. P0 activates Jace's −8; every library holds one creature
/// card (the only nonland card) under two lands. The searcher picks the
/// creature in each search, and every cast offer is answered with `cast`.
fn jace_ultimate(cast: bool) -> JaceRun {
    use engine::types::ability::AbilityCost;
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let jace = sc
        .add_planeswalker_from_oracle(P0, "Jace, Architect of Thought", "Jace", 8, JACE)
        .id();
    let spells = [P0, P1, P2].map(|player| {
        sc.add_land_to_library_top(player, "Plains");
        let spell = sc
            .add_creature_to_library_top(player, &format!("Criatura {}", player.0), 4, 4)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Green],
                generic: 5,
            })
            .id();
        sc.add_land_to_library_top(player, "Island");
        spell
    });
    let mut runner = sc.build();
    let ultimate = runner.state().objects[&jace]
        .abilities
        .iter()
        .position(|ability| ability.cost == Some(AbilityCost::Loyalty { amount: -8 }))
        .expect("a −8 loyalty ability");
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: jace,
            ability_index: ultimate,
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        },
    );
    let mut searches = Vec::new();
    let mut offers = Vec::new();
    for _ in 0..80 {
        let st = runner.state();
        let action = match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::SearchChoice {
                player,
                library_owner,
                cards,
                ..
            } => {
                searches.push((player, library_owner));
                assert_eq!(cards.len(), 1, "only the creature card is nonland");
                GameAction::SelectCards { cards }
            }
            WaitingFor::CastOffer {
                player,
                kind: CastOfferKind::FreeCastWindow { candidates, .. },
            } => {
                offers.push(player);
                GameAction::FreeCastWindowChoice {
                    selection: if cast {
                        candidates.first().copied()
                    } else {
                        None
                    },
                }
            }
            WaitingFor::CastOffer { player, .. }
            | WaitingFor::OptionalEffectChoice { player, .. } => {
                offers.push(player);
                GameAction::DecideOptionalEffect { accept: cast }
            }
            WaitingFor::EffectZoneChoice { player, cards, .. } => {
                offers.push(player);
                GameAction::SelectCards {
                    cards: if cast { cards } else { Vec::new() },
                }
            }
            other => panic!("Jace −8: {other:?}"),
        };
        act(&mut runner, action);
    }
    JaceRun {
        runner,
        spells,
        searches,
        offers,
    }
}

/// CR 701.23a + CR 109.5: "search that player's library" is the controller's
/// search of each player's library in turn; the three exiled cards form one
/// set, and the controller may cast all of them (CR 608.2c).
#[test]
fn jace_ultimate_searches_every_library_and_casts_all_three() {
    let run = jace_ultimate(true);
    assert_eq!(
        run.searches,
        vec![(P0, Some(P0)), (P0, Some(P1)), (P0, Some(P2))],
        "the controller searches each player's library"
    );
    assert!(
        run.offers.iter().all(|&p| p == P0),
        "offers: {:?}",
        run.offers
    );
    let state = run.runner.state();
    for spell in run.spells {
        let obj = &state.objects[&spell];
        assert_eq!(obj.zone, Zone::Battlefield, "{} was cast", obj.name);
        assert_eq!(obj.controller, P0, "{} is the caster's", obj.name);
    }
}

/// Control: declining leaves every found card in exile.
#[test]
fn jace_ultimate_declined_leaves_the_cards_exiled() {
    let run = jace_ultimate(false);
    assert_eq!(run.searches.len(), 3);
    let state = run.runner.state();
    for spell in run.spells {
        assert_eq!(state.objects[&spell].zone, Zone::Exile);
    }
}

const OLORINS_SEARING_LIGHT: &str = "Each opponent exiles a creature with the greatest power \
among creatures that player controls.\nSpell mastery \u{2014} If there are two or more instant \
and/or sorcery cards in your graveyard, Olórin's Searing Light deals damage to each opponent equal \
to the power of the creature they exiled.";

struct OlorinRun {
    /// Each player's life total afterwards.
    life: [i32; 3],
    /// The names of the cards in exile, sorted.
    exiled: Vec<String>,
    /// Who was asked to choose a creature to exile, in order.
    choosers: Vec<PlayerId>,
}

/// Three players. P0 controls a 5/5 and casts Olórin's Searing Light with
/// `instants` instant cards in its graveyard. P1 controls a 3/3 and a 5/2;
/// P2 controls two 4/4s and a 1/1, so P2 picks which 4/4 it exiles.
fn olorins_searing_light(instants: usize) -> OlorinRun {
    let mut sc = GameScenario::new_n_player(3, 28);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Olórin's Searing Light", true, OLORINS_SEARING_LIGHT)
        .id();
    for n in 0..instants {
        sc.add_spell_to_graveyard(P0, &format!("Instante {n}"), true);
    }
    sc.add_creature(P0, "Leão de P0", 5, 5);
    sc.add_creature(P1, "Urso de P1", 3, 3);
    sc.add_creature(P1, "Lança de P1", 5, 2);
    sc.add_creature(P2, "Golem A de P2", 4, 4);
    sc.add_creature(P2, "Golem B de P2", 4, 4);
    sc.add_creature(P2, "Rato de P2", 1, 1);
    let mut runner = sc.build();
    runner.cast(spell).commit();
    let mut choosers = Vec::new();
    for _ in 0..40 {
        let st = runner.state();
        let action = match st.waiting_for.clone() {
            WaitingFor::Priority { .. } if st.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::EffectZoneChoice { player, cards, .. } => {
                choosers.push(player);
                for id in &cards {
                    let object = &st.objects[id];
                    assert_eq!(object.controller, player, "{} is offered", object.name);
                    assert_eq!(object.power, Some(4), "{} is offered", object.name);
                }
                let pick = cards
                    .iter()
                    .copied()
                    .find(|id| st.objects[id].name == "Golem B de P2")
                    .expect("P2 may pick either 4/4");
                GameAction::SelectCards { cards: vec![pick] }
            }
            other => panic!("Olórin's Searing Light: {other:?}"),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    let mut exiled: Vec<String> = state
        .exile
        .iter()
        .map(|id| state.objects[id].name.clone())
        .collect();
    exiled.sort();
    OlorinRun {
        life: [0, 1, 2].map(|i| state.players[i].life),
        exiled,
        choosers,
    }
}

/// CR 608.2c + CR 109.5: each opponent exiles its own creature with the
/// greatest power (P0's 5/5 is never theirs to exile), and spell mastery
/// deals each opponent damage equal to the power of the creature that
/// opponent exiled: 5 to P1, 4 to P2.
#[test]
fn olorins_searing_light_with_spell_mastery_burns_each_opponent_by_its_creature() {
    let run = olorins_searing_light(2);
    assert_eq!(run.choosers, vec![P2], "only P2 has a tie to break");
    assert_eq!(run.exiled, vec!["Golem B de P2", "Lança de P1"]);
    assert_eq!(run.life, [20, 15, 16]);
}

/// Control: with one instant in the graveyard, spell mastery is off, so the
/// creatures are exiled and nobody takes damage.
#[test]
fn olorins_searing_light_without_spell_mastery_only_exiles() {
    let run = olorins_searing_light(1);
    assert_eq!(run.exiled, vec!["Golem B de P2", "Lança de P1"]);
    assert_eq!(run.life, [20, 20, 20]);
}

const RIP_SPAWN_HUNTER: &str = "Survival \u{2014} At the beginning of your second main phase, if \
Rip is tapped, reveal the top X cards of your library, where X is its power. Put any number of \
creature and/or Vehicle cards with different powers from among them into your hand. Put the rest \
on the bottom of your library in a random order.";

/// P0 controls Rip (4/4), tapped when `tapped`. The top four cards of P0's
/// library are, top first, a 2/2 creature, a 2/3 creature, a Vehicle with
/// power 3 and a land; a fifth card sits under them. The game advances to
/// P0's second main phase and stops at the first prompt, which is returned
/// with the runner and the five library cards.
fn rip_second_main(tapped: bool) -> (GameRunner, [ObjectId; 5]) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let rip = sc
        .add_creature_from_oracle(P0, "Rip, Spawn Hunter", 4, 4, RIP_SPAWN_HUNTER)
        .as_legendary()
        // It can't attack, so the turn reaches the second main phase with
        // Rip as tapped or untapped as the test set it.
        .with_summoning_sickness()
        .id();
    // Added bottom first: the last one added is the top card.
    let under = sc.add_creature_to_library_top(P0, "Quinta", 1, 1).id();
    let land = sc.add_land_to_library_top(P0, "Plains").id();
    let vehicle = sc
        .add_creature_to_library_top(P0, "Carroça", 3, 3)
        .as_artifact()
        .with_subtypes(vec!["Vehicle"])
        .id();
    let bear = sc.add_creature_to_library_top(P0, "Urso Alto", 2, 3).id();
    let cub = sc.add_creature_to_library_top(P0, "Filhote", 2, 2).id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&rip)
        .expect("Rip is on the battlefield")
        .tapped = tapped;
    runner.advance_to_phase(Phase::PostCombatMain);
    for _ in 0..10 {
        let st = runner.state();
        match st.waiting_for {
            WaitingFor::Priority { .. } if !st.stack.is_empty() => {
                act(&mut runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
    (runner, [cub, bear, vehicle, land, under])
}

/// CR 608.2c + CR 208.1: the creature and Vehicle cards Rip puts into hand
/// must have different powers. The 2/2 and the power-3 Vehicle go together;
/// the 2/3 and the land go to the bottom.
#[test]
fn rip_keeps_cards_with_different_powers() {
    let (mut runner, [cub, bear, vehicle, land, under]) = rip_second_main(true);
    let WaitingFor::DigChoice {
        selectable_cards, ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected Rip's choice, got {:?}",
            runner.state().waiting_for
        );
    };
    let mut offered = selectable_cards.clone();
    offered.sort();
    let mut expected = vec![cub, bear, vehicle];
    expected.sort();
    assert_eq!(
        offered, expected,
        "the land is not a creature or Vehicle card"
    );
    // Control: two cards with power 2 are refused.
    assert!(
        runner
            .act(GameAction::SelectCards {
                cards: vec![cub, bear],
            })
            .is_err(),
        "two cards with the same power cannot both be put into hand"
    );
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![cub, vehicle],
        },
    );
    for _ in 0..10 {
        let st = runner.state();
        match st.waiting_for {
            WaitingFor::Priority { .. } if !st.stack.is_empty() => {
                act(&mut runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
    let state = runner.state();
    let hand = &state.players[0].hand;
    assert!(
        hand.contains(&cub) && hand.contains(&vehicle),
        "hand: {hand:?}"
    );
    assert!(!hand.contains(&bear));
    let library = &state.players[0].library;
    assert_eq!(library.len(), 3);
    assert_eq!(library[0], under, "the rest go under the fifth card");
    assert!(library.contains(&bear) && library.contains(&land));
}

/// Control: an untapped Rip does nothing at the second main phase.
#[test]
fn rip_untapped_does_nothing() {
    let (runner, cards) = rip_second_main(false);
    let state = runner.state();
    assert!(
        matches!(state.waiting_for, WaitingFor::Priority { .. }) && state.stack.is_empty(),
        "no trigger: {:?}",
        state.waiting_for
    );
    assert_eq!(state.players[0].library.len(), 5);
    assert!(state.players[0].hand.iter().all(|id| !cards.contains(id)));
}

const OVER_THE_TOP: &str = "Each player reveals a number of cards from the top of their library \
equal to the number of nonland permanents they control, puts all permanent cards they revealed \
this way onto the battlefield, and puts the rest into their graveyard.";

/// Where each named card ended up, and the library sizes, after Over the Top.
struct OverTheTop {
    zones: Vec<(&'static str, Zone, PlayerId)>,
    libraries: [usize; 3],
}

/// Three players. P0 controls two nonland permanents (two creatures) and a
/// land; P1 controls one nonland permanent; P2 controls only a land. The top
/// of each library, top first: P0 — a creature card, an instant card, a card
/// that stays; P1 — a land card, a card that stays; P2 — a card that stays.
fn over_the_top() -> OverTheTop {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Urso de P0", 2, 2);
    sc.add_creature(P0, "Lobo de P0", 3, 3);
    sc.add_land(P0, "Forest");
    sc.add_creature(P1, "Urso de P1", 2, 2);
    sc.add_land(P2, "Swamp");
    // Added bottom first: the last one added is the top card.
    let names: Vec<(&'static str, ObjectId)> = vec![
        (
            "Fica de P0",
            sc.add_creature_to_library_top(P0, "Fica de P0", 1, 1).id(),
        ),
        (
            "Raio de P0",
            sc.add_spell_to_library_top(P0, "Raio de P0", true).id(),
        ),
        (
            "Golem de P0",
            sc.add_creature_to_library_top(P0, "Golem de P0", 4, 4).id(),
        ),
        (
            "Fica de P1",
            sc.add_creature_to_library_top(P1, "Fica de P1", 1, 1).id(),
        ),
        (
            "Plains de P1",
            sc.add_land_to_library_top(P1, "Plains de P1").id(),
        ),
        (
            "Fica de P2",
            sc.add_creature_to_library_top(P2, "Fica de P2", 1, 1).id(),
        ),
    ];
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Over the Top", false, OVER_THE_TOP)
        .with_mana_cost(engine::types::mana::ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).resolve();
    for _ in 0..10 {
        let st = runner.state();
        match st.waiting_for {
            WaitingFor::Priority { .. } if !st.stack.is_empty() => {
                act(&mut runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
    let state = runner.state();
    OverTheTop {
        zones: names
            .iter()
            .map(|(name, id)| {
                let obj = &state.objects[id];
                (*name, obj.zone, obj.controller)
            })
            .collect(),
        libraries: [0, 1, 2].map(|i| state.players[i].library.len()),
    }
}

/// CR 701.20a + CR 608.2c: each player reveals as many cards as nonland
/// permanents they control, their own permanent cards enter under their
/// control and their other revealed cards go to their graveyard; cards they
/// did not reveal stay in the library.
#[test]
fn over_the_top_each_player_reveals_their_own_count() {
    let run = over_the_top();
    let zone_of = |name: &str| {
        run.zones
            .iter()
            .find(|(n, ..)| *n == name)
            .map(|(_, zone, controller)| (*zone, *controller))
            .unwrap()
    };
    assert_eq!(zone_of("Golem de P0"), (Zone::Battlefield, P0));
    assert_eq!(zone_of("Raio de P0").0, Zone::Graveyard);
    assert_eq!(zone_of("Plains de P1"), (Zone::Battlefield, P1));
    // Control: the cards under each revealed count stay, and P2, who
    // controls no nonland permanent, reveals nothing.
    assert_eq!(zone_of("Fica de P0").0, Zone::Library);
    assert_eq!(zone_of("Fica de P1").0, Zone::Library);
    assert_eq!(zone_of("Fica de P2").0, Zone::Library);
    assert_eq!(run.libraries, [1, 1, 1]);
}

// ---------------------------------------------------------------------------
// Aminatou, the Fateshifter
// ---------------------------------------------------------------------------

const AMINATOU: &str = "+1: Draw a card, then put a card from your hand on top of your library.\n\
\u{2212}1: Exile another target permanent you own, then return it to the battlefield under your control.\n\
\u{2212}6: Choose left or right. Each player gains control of all nonland permanents other than \
Aminatou controlled by the next player in the chosen direction.\n\
Aminatou, the Fateshifter can be your commander.";

/// Three players. P0 controls Aminatou (loyalty 6), a creature and a land; P1
/// and P2 each control a creature, an artifact and a land. P0 activates the −6
/// and chooses `direction`. Returns who controls each permanent, by name.
fn aminatou_ultimate(direction: &str) -> Vec<(&'static str, PlayerId)> {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let aminatou = sc
        .add_planeswalker_from_oracle(P0, "Aminatou, the Fateshifter", "Aminatou", 6, AMINATOU)
        .id();
    let mut named: Vec<(&'static str, ObjectId)> = vec![("Aminatou", aminatou)];
    named.push(("Urso de P0", sc.add_creature(P0, "Urso de P0", 2, 2).id()));
    named.push(("Forest de P0", sc.add_land(P0, "Forest").id()));
    named.push(("Urso de P1", sc.add_creature(P1, "Urso de P1", 2, 2).id()));
    named.push((
        "Anel de P1",
        sc.add_artifact_from_oracle(P1, "Anel de P1", "").id(),
    ));
    named.push(("Island de P1", sc.add_land(P1, "Island").id()));
    named.push(("Urso de P2", sc.add_creature(P2, "Urso de P2", 2, 2).id()));
    named.push((
        "Anel de P2",
        sc.add_artifact_from_oracle(P2, "Anel de P2", "").id(),
    ));
    named.push(("Swamp de P2", sc.add_land(P2, "Swamp").id()));
    let mut runner = sc.build();
    runner
        .activate(aminatou, 2)
        .choose_option(direction)
        .resolve();
    named
        .iter()
        .map(|(name, id)| (*name, runner.state().objects[id].controller))
        .collect()
}

/// CR 613.1b + CR 608.2e: choosing left, each player takes the nonland
/// permanents of the player to their left (the next player in turn order, CR
/// 101.4): P0 takes P1's, P1 takes P2's, P2 takes P0's. Aminatou and every land
/// stay where they were, and nothing is handed on a second time.
#[test]
fn aminatou_left_each_player_takes_from_the_player_to_their_left() {
    assert_eq!(
        aminatou_ultimate("Left"),
        vec![
            ("Aminatou", P0),
            ("Urso de P0", P2),
            ("Forest de P0", P0),
            ("Urso de P1", P0),
            ("Anel de P1", P0),
            ("Island de P1", P1),
            ("Urso de P2", P1),
            ("Anel de P2", P1),
            ("Swamp de P2", P2),
        ]
    );
}

/// Control case: choosing right turns the rotation the other way.
#[test]
fn aminatou_right_each_player_takes_from_the_player_to_their_right() {
    assert_eq!(
        aminatou_ultimate("Right"),
        vec![
            ("Aminatou", P0),
            ("Urso de P0", P1),
            ("Forest de P0", P0),
            ("Urso de P1", P2),
            ("Anel de P1", P2),
            ("Island de P1", P1),
            ("Urso de P2", P0),
            ("Anel de P2", P0),
            ("Swamp de P2", P2),
        ]
    );
}

const TRAP_THE_TRESPASSERS: &str =
    "Secret council — Each player secretly votes for a creature you \
don't control, then those votes are revealed. For each creature with one or more votes, put that \
many stun counters on it, then tap it. (If a permanent with a stun counter would become untapped, \
remove one from it instead.)";

/// After Trap the Trespassers: each creature's stun counters and whether it
/// is tapped, in [Guard (P0), Wolf (P1), Crow (P2), Bull (P2)].
#[derive(Debug, PartialEq)]
struct Trap {
    offered: Vec<Vec<String>>,
    stun: [u32; 4],
    tapped: [bool; 4],
}

/// Three players; P0 casts Trap the Trespassers and the votes go `ballots`
/// in turn order from P0.
fn cast_trap(ballots: [&str; 3]) -> Trap {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Trap the Trespassers", false, TRAP_THE_TRESPASSERS)
        .id();
    let creatures = [
        sc.add_creature(P0, "Guard", 2, 2).id(),
        sc.add_creature(P1, "Wolf", 3, 3).id(),
        sc.add_creature(P2, "Crow", 1, 1).id(),
        sc.add_creature(P2, "Bull", 4, 4).id(),
    ];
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
    let mut ballots = ballots.iter();
    let mut offered = Vec::new();
    for _ in 0..64 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::VoteChoice { options, .. } => {
                let ballot = ballots.next().expect("a ballot per player");
                let candidate_index = options
                    .iter()
                    .position(|option| option == ballot)
                    .expect("the ballot names an offered creature");
                let mut sorted = options.clone();
                sorted.sort();
                offered.push(sorted);
                GameAction::SubmitVoteCandidate {
                    candidate_index: candidate_index as u32,
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        act(&mut runner, action);
    }
    assert!(ballots.next().is_none(), "every player voted");
    let state = runner.state();
    Trap {
        offered,
        stun: creatures.map(|id| {
            state.objects[&id]
                .counters
                .get(&CounterType::Stun)
                .copied()
                .unwrap_or(0)
        }),
        tapped: creatures.map(|id| state.objects[&id].tapped),
    }
}

#[test]
fn trap_the_trespassers_stuns_each_voted_creature_by_its_votes() {
    // P0 → Wolf, P1 → Wolf (its own creature: P0 doesn't control it), P2 →
    // Crow: Wolf got two votes, Crow one, Bull none.
    let trap = cast_trap(["wolf", "wolf", "crow"]);
    let eligible = vec!["bull".to_string(), "crow".to_string(), "wolf".to_string()];
    assert_eq!(
        trap,
        Trap {
            offered: vec![eligible.clone(), eligible.clone(), eligible],
            stun: [0, 2, 1, 0],
            tapped: [false, true, true, false],
        },
        "each player votes among the creatures P0 doesn't control; a voted \
         creature gets one stun counter per vote and is tapped"
    );
}

#[test]
fn trap_the_trespassers_with_every_vote_on_one_creature_spares_the_rest() {
    let trap = cast_trap(["bull", "bull", "bull"]);
    assert_eq!(
        (trap.stun, trap.tapped),
        ([0, 0, 0, 3], [false, false, false, true]),
        "three votes put three stun counters on Bull alone"
    );
}
