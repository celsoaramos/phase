//! Cobertura 30/12, faixa A (jogadores e escolhas), bloco 34: cartas da triagem
//! que pediam peça nova no motor. Cada teste joga a carta pelo motor com o
//! texto Oracle verbatim, em mesa de três jogadores.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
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

fn priority_holder(state: &GameState) -> Option<PlayerId> {
    match state.waiting_for {
        WaitingFor::Priority { player } => Some(player),
        _ => None,
    }
}

/// Passes priority until `player` holds it, then casts `spell` for them.
fn cast_as(runner: &mut GameRunner, player: PlayerId, spell: ObjectId) {
    for _ in 0..10 {
        if priority_holder(runner.state()) == Some(player) {
            break;
        }
        act(runner, GameAction::PassPriority);
    }
    assert_eq!(priority_holder(runner.state()), Some(player));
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
}

/// Passes priority (ordering any simultaneous triggers as listed) until the
/// stack is empty again.
fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..60 {
        let waiting = runner.state().waiting_for.clone();
        if runner.state().stack.is_empty() && matches!(waiting, WaitingFor::Priority { .. }) {
            return;
        }
        let action = match &waiting {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

// ---------------------------------------------------------------------------
// Faerie Artisans
// ---------------------------------------------------------------------------

const FAERIE_ARTISANS: &str = "Flying\nWhenever a nontoken creature an opponent controls enters, create a token that's a copy of that creature except it's an artifact in addition to its other types. Then exile all other tokens created with this creature.";

fn tokens_named(state: &GameState, name: &str) -> Vec<ObjectId> {
    state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].is_token && state.objects[id].name == name)
        .collect()
}

/// CR 607.2c + CR 701.7a: each opponent's creature gives Faerie Artisans' controller
/// an artifact copy of it, and the newest copy sends every earlier copy
/// Faerie Artisans made to exile. A token it did not create stays, as does
/// the copy just made.
#[test]
fn faerie_artisans_keeps_only_its_newest_copy() {
    let mut sc = GameScenario::new_n_player(3, 4101);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Faerie Artisans", 1, 4)
        .from_oracle_text_with_keywords(&["Flying"], FAERIE_ARTISANS);
    let bystander = sc.add_creature(P0, "Ficha Avulsa", 1, 1).id();
    let first = sc
        .add_creature_to_hand_from_oracle(P1, "Urso Rapido", 2, 2, "Flash")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let second = sc
        .add_creature_to_hand_from_oracle(P2, "Lobo Rapido", 3, 3, "Flash")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let own = sc
        .add_creature_to_hand_from_oracle(P0, "Gato Rapido", 1, 1, "Flash")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&bystander)
        .unwrap()
        .is_token = true;

    // Control: a creature of Faerie Artisans' own controller makes no copy.
    cast_as(&mut runner, P0, own);
    resolve_stack(&mut runner);
    assert!(tokens_named(runner.state(), "Gato Rapido").is_empty());

    cast_as(&mut runner, P1, first);
    resolve_stack(&mut runner);
    let bear_copies = tokens_named(runner.state(), "Urso Rapido");
    assert_eq!(
        bear_copies.len(),
        1,
        "the first opponent's creature is copied"
    );
    let bear_copy = bear_copies[0];
    {
        let state = runner.state();
        assert_eq!(state.objects[&bear_copy].controller, P0);
        assert!(state.objects[&bear_copy]
            .card_types
            .core_types
            .contains(&engine::types::card_type::CoreType::Artifact));
    }

    cast_as(&mut runner, P2, second);
    resolve_stack(&mut runner);
    let state = runner.state();
    assert_eq!(
        tokens_named(state, "Lobo Rapido").len(),
        1,
        "the second opponent's creature is copied"
    );
    assert!(
        !state.battlefield.contains(&bear_copy),
        "the earlier copy Faerie Artisans made is exiled"
    );
    assert!(
        state.battlefield.contains(&bystander),
        "a token Faerie Artisans did not create stays"
    );
    assert_eq!(state.objects[&first].zone, Zone::Battlefield);
    assert_eq!(state.objects[&second].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// One with the Multiverse
// ---------------------------------------------------------------------------

const ONE_WITH_THE_MULTIVERSE: &str = "You may look at the top card of your library any time.\nYou may play lands and cast spells from the top of your library.\nOnce during each of your turns, you may cast a spell from your hand or the top of your library without paying its mana cost.";

fn free_casts(state: &GameState) -> Vec<(ObjectId, ObjectId)> {
    engine::ai_support::legal_actions(state)
        .into_iter()
        .filter_map(|action| match action {
            GameAction::CastSpellForFree {
                object_id,
                source_id,
                ..
            } => Some((object_id, source_id)),
            _ => None,
        })
        .collect()
}

/// CR 601.3 + CR 401.2 + CR 118.9: once during each of its controller's turns,
/// the spell on top of their library (as well as one in hand) may be cast
/// without paying its mana cost; the second free cast of the turn is refused,
/// and a card beneath the top is never reached.
#[test]
fn one_with_the_multiverse_casts_the_library_top_free_once_per_turn() {
    let mut sc = GameScenario::new_n_player(3, 4102);
    sc.at_phase(Phase::PreCombatMain);
    let multiverse = sc
        .add_enchantment_from_oracle(P0, "One with the Multiverse", ONE_WITH_THE_MULTIVERSE)
        .id();
    let below = sc
        .add_spell_to_library_top(P0, "Feitico de Baixo", false)
        .with_mana_cost(ManaCost::generic(9))
        .from_oracle_text("You gain 5 life.")
        .id();
    let top = sc
        .add_spell_to_library_top(P0, "Feitico do Topo", false)
        .with_mana_cost(ManaCost::generic(9))
        .from_oracle_text("You gain 3 life.")
        .id();
    let held = sc
        .add_spell_to_hand(P0, "Feitico da Mao", false)
        .with_mana_cost(ManaCost::generic(9))
        .from_oracle_text("You gain 7 life.")
        .id();
    let mut runner = sc.build();
    let life = runner.state().players[0].life;

    let offers = free_casts(runner.state());
    assert!(
        offers.contains(&(top, multiverse)),
        "the library top is offered: {offers:?}"
    );
    assert!(
        offers.contains(&(held, multiverse)),
        "the hand card is offered: {offers:?}"
    );
    assert!(
        !offers.iter().any(|(id, _)| *id == below),
        "a card beneath the top is not offered"
    );

    let card_id = runner.state().objects[&top].card_id;
    act(
        &mut runner,
        GameAction::CastSpellForFree {
            object_id: top,
            card_id,
            source_id: multiverse,
            payment_mode: CastPaymentMode::Auto,
        },
    );
    resolve_stack(&mut runner);
    let state = runner.state();
    assert_eq!(
        state.players[0].life,
        life + 3,
        "the free library spell resolves"
    );
    assert_eq!(state.objects[&top].zone, Zone::Graveyard);

    // Control: the once-per-turn slot is spent, so neither the hand card nor the
    // new library top is free any more.
    assert!(free_casts(state).is_empty(), "{:?}", free_casts(state));
    let card_id = state.objects[&held].card_id;
    assert!(runner
        .act(GameAction::CastSpellForFree {
            object_id: held,
            card_id,
            source_id: multiverse,
            payment_mode: CastPaymentMode::Auto,
        })
        .is_err());
    assert_eq!(
        runner.state().players[1].life,
        runner.state().players[2].life
    );
}

// ---------------------------------------------------------------------------
// Fortune Teller's Talent
// ---------------------------------------------------------------------------

const FORTUNE_TELLERS_TALENT: &str = "(Gain the next level as a sorcery to add its ability.)\nYou may look at the top card of your library any time.\n{3}{U}: Level 2\nAs long as you've cast a spell this turn, you may play cards from the top of your library.\n{2}{U}: Level 3\nSpells you cast from anywhere other than your hand cost {2} less to cast.";

fn seen_name(state: &GameState, viewer: PlayerId, card: ObjectId) -> String {
    engine::game::visibility::filter_state_for_viewer(state, viewer).objects[&card]
        .name
        .clone()
}

/// CR 701.20e + CR 401.2: once Fortune Teller's Talent is on the battlefield,
/// its controller sees the top card of their own library — only the top card,
/// only their library, and only they see it.
#[test]
fn fortune_tellers_talent_shows_its_controller_their_library_top() {
    use engine::game::visibility::HIDDEN_CARD_NAME;

    let mut sc = GameScenario::new_n_player(3, 4103);
    sc.at_phase(Phase::PreCombatMain);
    let talent = {
        let mut card = sc.add_enchantment_to_hand_from_oracle(
            P0,
            "Fortune Teller's Talent",
            FORTUNE_TELLERS_TALENT,
        );
        card.with_mana_cost(ManaCost::generic(0));
        card.id()
    };
    let below = sc.add_card_to_library_top(P0, "Carta de Baixo");
    let top = sc.add_card_to_library_top(P0, "Carta do Topo");
    let opponent_top = sc.add_card_to_library_top(P1, "Topo do Oponente");
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&talent)
        .unwrap()
        .card_types
        .subtypes
        .push("Class".to_string());

    // Control: with the Talent still in hand, the top card is hidden from P0.
    assert_eq!(seen_name(runner.state(), P0, top), HIDDEN_CARD_NAME);

    cast_as(&mut runner, P0, talent);
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&talent].zone, Zone::Battlefield);

    assert_eq!(seen_name(runner.state(), P0, top), "Carta do Topo");
    assert_eq!(seen_name(runner.state(), P0, below), HIDDEN_CARD_NAME);
    assert_eq!(
        seen_name(runner.state(), P0, opponent_top),
        HIDDEN_CARD_NAME
    );
    for opponent in [P1, P2] {
        assert_eq!(seen_name(runner.state(), opponent, top), HIDDEN_CARD_NAME);
    }
}

// ---------------------------------------------------------------------------
// Hofri Ghostforge and Timothar, Baron of Bats
// ---------------------------------------------------------------------------

const HOFRI_GHOSTFORGE: &str = "Spirits you control get +1/+1 and have trample and haste.\nWhenever another nontoken creature you control dies, exile it. If you do, create a token that's a copy of that creature, except it's a Spirit in addition to its other types and it has \"When this token leaves the battlefield, return the exiled card to its owner's graveyard.\"";
const TIMOTHAR: &str = "Ward\u{2014}Discard a card.\nWhenever another nontoken Vampire you control dies, you may pay {1} and exile it. If you do, create a 1/1 black Bat creature token with flying. It gains \"When this token deals combat damage to a player, sacrifice it and return the exiled card to the battlefield tapped.\"";
const DESTROY_TARGET_CREATURE: &str = "Destroy target creature.";

/// Drives priority, accepting optional effects and costs, until the stack is
/// empty again.
fn settle(runner: &mut GameRunner) {
    for _ in 0..80 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost { index: 0 },
            other => panic!("unexpected prompt {other:?}"),
        };
        act(runner, action);
    }
    panic!("the stack never emptied");
}

fn destroy(runner: &mut GameRunner, caster: PlayerId, spell: ObjectId, victim: ObjectId) {
    for _ in 0..10 {
        if priority_holder(runner.state()) == Some(caster) {
            break;
        }
        act(runner, GameAction::PassPriority);
    }
    runner.cast(spell).target_object(victim).resolve();
    settle(runner);
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// CR 607.1d + CR 607.2a + CR 707.9a: each creature of Hofri's controller that
/// dies is exiled and comes back as a Spirit copy; when a copy leaves, the
/// card exiled for THAT copy goes to its owner's graveyard and the other stays
/// in exile. Another player's creature makes no copy.
#[test]
fn hofri_ghostforge_copy_returns_only_its_own_exiled_card() {
    let mut sc = GameScenario::new_n_player(3, 4105);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Hofri Ghostforge", 4, 5)
        .from_oracle_text(HOFRI_GHOSTFORGE)
        .with_subtypes(vec!["Dwarf", "Cleric"]);
    let bear = sc.add_creature(P0, "Urso Pardo", 2, 2).id();
    let wolf = sc.add_creature(P0, "Lobo Cinzento", 3, 3).id();
    let rival = sc.add_creature(P1, "Gato Rival", 1, 1).id();
    let mut spells = Vec::new();
    for _ in 0..4 {
        spells.push(
            sc.add_spell_to_hand_from_oracle(P0, "Destruir", true, DESTROY_TARGET_CREATURE)
                .with_mana_cost(ManaCost::generic(0))
                .id(),
        );
    }
    let mut runner = sc.build();

    // Control: an opponent's creature dying is not Hofri's trigger.
    destroy(&mut runner, P0, spells[0], rival);
    assert_eq!(zone(&runner, rival), Zone::Graveyard);
    assert!(tokens_named(runner.state(), "Gato Rival").is_empty());

    destroy(&mut runner, P0, spells[1], bear);
    destroy(&mut runner, P0, spells[2], wolf);
    assert_eq!(zone(&runner, bear), Zone::Exile);
    assert_eq!(zone(&runner, wolf), Zone::Exile);
    let [bear_copy] = tokens_named(runner.state(), "Urso Pardo")[..] else {
        panic!("one Spirit copy of the bear");
    };
    let copy = &runner.state().objects[&bear_copy];
    assert!(copy.card_types.subtypes.iter().any(|s| s == "Spirit"));
    assert_eq!(copy.power, Some(3), "Hofri's static pumps the Spirit");
    assert_eq!(tokens_named(runner.state(), "Lobo Cinzento").len(), 1);

    destroy(&mut runner, P0, spells[3], bear_copy);
    assert_eq!(
        zone(&runner, bear),
        Zone::Graveyard,
        "the copy's exiled card"
    );
    assert_eq!(
        zone(&runner, wolf),
        Zone::Exile,
        "another copy's card stays"
    );
}

/// CR 607.1d + CR 607.2a: Timothar's Bat, created for the Vampire it exiled,
/// returns that Vampire to the battlefield tapped when it deals combat damage
/// to a player, and is sacrificed.
#[test]
fn timothar_bat_returns_the_vampire_it_was_made_for() {
    use engine::game::combat::AttackTarget;
    use engine::types::mana::{ManaType, ManaUnit};

    let mut sc = GameScenario::new_n_player(3, 4107);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Timothar, Baron of Bats", 4, 4)
        .from_oracle_text(TIMOTHAR)
        .with_subtypes(vec!["Vampire", "Noble"]);
    let vampire = sc
        .add_creature(P0, "Vampiro Jovem", 2, 1)
        .with_subtypes(vec!["Vampire"])
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Destruir", true, DESTROY_TARGET_CREATURE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![])],
    );
    let mut runner = sc.build();

    runner
        .cast(spell)
        .target_object(vampire)
        .accept_optional()
        .resolve();
    settle(&mut runner);
    assert_eq!(zone(&runner, vampire), Zone::Exile);
    let [bat] = tokens_named(runner.state(), "Bat")[..] else {
        panic!("Timothar made one Bat");
    };
    {
        let turn = runner.state().turn_number;
        let object = runner.state_mut().objects.get_mut(&bat).unwrap();
        object.summoning_sick = false;
        object.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bat, AttackTarget::Player(P1))])
        .expect("declare");
    let _ = runner.combat_damage();
    settle(&mut runner);

    assert!(
        !runner.state().battlefield.contains(&bat),
        "the Bat is sacrificed"
    );
    assert_eq!(zone(&runner, vampire), Zone::Battlefield);
    assert!(runner.state().objects[&vampire].tapped);
}
