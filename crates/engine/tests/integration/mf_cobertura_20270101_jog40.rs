//! Cobertura 01/01, faixa A (jogadores e escolhas), bloco 40: cartas da fila
//! jogadas pelo motor com o texto Oracle verbatim.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::parser::oracle::parse_oracle_text;
use engine::types::ability::{Effect, TargetFilter};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::events::GameEvent;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use engine::types::CoreType;

const P2: PlayerId = PlayerId(2);

fn act(runner: &mut GameRunner, action: GameAction) -> Vec<GameEvent> {
    let waiting = runner.state().waiting_for.clone();
    runner
        .act(action.clone())
        .unwrap_or_else(|err| panic!("{action:?} at {waiting:?} failed: {err:?}"))
        .events
}

/// The cards each player revealed, in the order of the reveal events.
#[derive(Debug, Default)]
struct Revealed(Vec<(PlayerId, Vec<ObjectId>)>);

impl Revealed {
    fn by(&self, player: PlayerId) -> Vec<ObjectId> {
        self.0
            .iter()
            .filter(|(who, _)| *who == player)
            .flat_map(|(_, ids)| ids.iter().copied())
            .collect()
    }
}

/// Casts a spell P0 holds and passes priority until the stack is empty.
/// Returns the cards revealed while it resolved.
fn cast_and_resolve(runner: &mut GameRunner, spell: ObjectId) -> Revealed {
    let mut revealed = Revealed::default();
    let mut record = |events: Vec<GameEvent>| {
        for event in events {
            if let GameEvent::CardsRevealed {
                player, card_ids, ..
            } = event
            {
                revealed.0.push((player, card_ids));
            }
        }
    };
    let card_id = runner.state().objects[&spell].card_id;
    record(act(
        runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    ));
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return revealed,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            // CR 401.4: each owner orders the leftover cards going to the bottom
            // of their own library.
            WaitingFor::EffectZoneChoice {
                player,
                cards,
                mass_library_order: Some(batch),
                ..
            } => {
                assert_eq!(batch.owner, player, "the cards' owner orders them");
                assert!(cards
                    .iter()
                    .all(|id| runner.state().objects[id].owner == player));
                GameAction::SelectCards { cards }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        record(act(runner, action));
    }
    panic!("the spell did not finish resolving");
}

fn owned_on_battlefield(runner: &GameRunner, owner: PlayerId) -> Vec<ObjectId> {
    let state = runner.state();
    let mut ids: Vec<ObjectId> = state
        .battlefield
        .iter()
        .copied()
        .filter(|id| state.objects[id].owner == owner)
        .collect();
    ids.sort();
    ids
}

fn names(runner: &GameRunner, ids: &[ObjectId]) -> Vec<String> {
    let mut names: Vec<String> = ids
        .iter()
        .map(|id| runner.state().objects[id].name.clone())
        .collect();
    names.sort();
    names
}

fn library(runner: &GameRunner, player: PlayerId) -> Vec<ObjectId> {
    runner.state().players[player.0 as usize]
        .library
        .iter()
        .copied()
        .collect()
}

// ── Warp World ──────────────────────────────────────────────────────────────

const WARP_WORLD: &str = "Each player shuffles all permanents they own into their library, then reveals that many cards from the top of their library. Each player puts all artifact, creature, and land cards revealed this way onto the battlefield, then does the same for enchantment cards, then puts all cards revealed this way that weren't put onto the battlefield on the bottom of their library.";

/// CR 701.24a + CR 608.2c + CR 111.8: each player shuffles every permanent they
/// own into their library and reveals that many cards: P0 shuffles three cards
/// and a token, so P0 reveals four cards, the whole library (the three cards and
/// the Plains that was already there); the token counts but is no card. P2
/// shuffles one land into a library of three Plains and reveals one card, so
/// exactly one land comes back. Everything put onto the battlefield is a new
/// object under its owner's control (CR 110.2a + CR 400.7): untapped, no
/// counters.
#[test]
fn warp_world_each_player_reveals_as_many_cards_as_permanents_they_shuffled() {
    let mut sc = GameScenario::new_n_player(3, 40);
    sc.at_phase(Phase::PreCombatMain);
    let bears = sc
        .add_creature(P0, "Grizzly Bears", 2, 2)
        .with_plus_counters(1)
        .id();
    sc.add_land(P0, "Forest");
    sc.add_artifact_from_oracle(P0, "Brass Idol", "");
    let token = sc.add_creature(P0, "Soldier", 1, 1).id();
    sc.add_land_to_library_top(P0, "Plains");
    sc.add_creature(P1, "Hill Giant", 3, 3);
    sc.add_land(P2, "Swamp");
    for _ in 0..3 {
        sc.add_land_to_library_top(P2, "Plains");
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Warp World", false, WARP_WORLD)
        .id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&token).unwrap().is_token = true;
    runner.state_mut().objects.get_mut(&bears).unwrap().tapped = true;

    let revealed = cast_and_resolve(&mut runner, spell);

    assert_eq!(
        [P0, P1, P2].map(|player| revealed.by(player).len()),
        [4, 1, 1],
        "each player reveals as many cards as permanents they shuffled"
    );
    let state = runner.state();
    // P0: the four cards of the library, all permanents, are back.
    let p0 = owned_on_battlefield(&runner, P0);
    assert_eq!(
        names(&runner, &p0),
        ["Brass Idol", "Forest", "Grizzly Bears", "Plains"],
        "P0 reveals four cards: three shuffled cards and the token counted"
    );
    assert!(library(&runner, P0).is_empty());
    assert!(!state.objects.contains_key(&token) || state.objects[&token].zone != Zone::Battlefield);
    for id in &p0 {
        let object = &state.objects[id];
        assert_eq!(object.controller, P0, "{}", object.name);
        assert!(!object.tapped, "{} enters untapped", object.name);
        assert!(object.counters.get(&CounterType::Plus1Plus1).is_none());
    }
    // P1: one creature shuffled, one card revealed, and it is the creature.
    let p1 = owned_on_battlefield(&runner, P1);
    assert_eq!(names(&runner, &p1), ["Hill Giant"]);
    assert_eq!(state.objects[&p1[0]].controller, P1);
    // P2: one land shuffled into four cards, one card revealed.
    let p2 = owned_on_battlefield(&runner, P2);
    assert_eq!(p2.len(), 1, "P2 reveals one card, not P0's count");
    assert_eq!(state.objects[&p2[0]].controller, P2);
    assert!(state.objects[&p2[0]]
        .card_types
        .core_types
        .contains(&CoreType::Land));
    assert_eq!(library(&runner, P2).len(), 3);
    assert_eq!(state.objects[&spell].zone, Zone::Graveyard);
}

/// CR 608.2c + CR 603.6a: the enchantment cards are put onto the battlefield
/// after the artifact, creature, and land cards, so an enchantment that
/// triggers on a creature entering does not see the creatures put onto the
/// battlefield before it. Each player's enchantments wait for every player's
/// creatures.
#[test]
fn warp_world_puts_enchantments_onto_the_battlefield_after_the_creatures() {
    let mut sc = GameScenario::new_n_player(3, 40);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(
        P1,
        "Soul Warden's Hymn",
        "Whenever a creature enters, you gain 1 life.",
    );
    sc.add_creature(P1, "Hill Giant", 3, 3);
    sc.add_creature(P2, "Grizzly Bears", 2, 2);
    sc.add_creature(P0, "Gray Ogre", 2, 2);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Warp World", false, WARP_WORLD)
        .id();
    let mut runner = sc.build();

    cast_and_resolve(&mut runner, spell);

    assert_eq!(
        names(&runner, &owned_on_battlefield(&runner, P1)),
        ["Hill Giant", "Soul Warden's Hymn"]
    );
    assert_eq!(
        names(&runner, &owned_on_battlefield(&runner, P2)),
        ["Grizzly Bears"]
    );
    assert_eq!(
        names(&runner, &owned_on_battlefield(&runner, P0)),
        ["Gray Ogre"]
    );
    assert_eq!(
        runner.life(P1),
        20,
        "the enchantment entered after the creatures"
    );
}

/// CR 608.2c + CR 401.4: a revealed card that is not put onto the battlefield
/// goes on the bottom of its owner's library. Each opponent owns one creature
/// and has three instants in their library, so each reveals one card of four:
/// a revealed instant ends at the bottom, a revealed creature is on the
/// battlefield.
#[test]
fn warp_world_puts_the_other_revealed_cards_on_the_bottom() {
    let mut sc = GameScenario::new_n_player(3, 40);
    sc.at_phase(Phase::PreCombatMain);
    for player in [P1, P2] {
        sc.add_creature(player, "Hill Giant", 3, 3);
        for _ in 0..3 {
            sc.add_spell_to_library_top(player, "Shock", true);
        }
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Warp World", false, WARP_WORLD)
        .id();
    let mut runner = sc.build();

    let revealed = cast_and_resolve(&mut runner, spell);

    let mut bottomed = 0;
    for player in [P1, P2] {
        let shown = revealed.by(player);
        assert_eq!(shown.len(), 1, "{player:?}");
        let battlefield = owned_on_battlefield(&runner, player);
        let library = library(&runner, player);
        assert_eq!(battlefield.len() + library.len(), 4, "{player:?}");
        let card = &runner.state().objects[&shown[0]];
        if card.name == "Shock" {
            assert_eq!(
                library.last(),
                Some(&shown[0]),
                "{player:?}: the revealed instant is the bottom card"
            );
            assert!(battlefield.is_empty());
            bottomed += 1;
        } else {
            assert_eq!(names(&runner, &battlefield), ["Hill Giant"]);
            assert!(library
                .iter()
                .all(|id| runner.state().objects[id].name == "Shock"));
        }
    }
    assert!(bottomed > 0, "this seed reveals an instant for some player");
}

/// CR 608.2c + CR 401.4: every clause is read, and the leftover cards go to
/// the bottom as one move of the cards revealed this way.
#[test]
fn warp_world_parses_every_clause_and_the_bottom_remainder() {
    let parsed = parse_oracle_text(WARP_WORLD, "Warp World", &[], &["Sorcery".to_string()], &[]);
    let mut nodes = Vec::new();
    let mut current = parsed.abilities.first();
    while let Some(node) = current {
        nodes.push(node);
        current = node.sub_ability.as_deref();
    }
    assert!(nodes
        .iter()
        .any(|node| matches!(node.effect.as_ref(), Effect::Shuffle { .. })));
    assert!(
        matches!(
            nodes.last().map(|node| node.effect.as_ref()),
            Some(Effect::ChangeZoneAll {
                destination: Zone::Library,
                target: TargetFilter::TrackedSet { .. },
                random_order: false,
                ..
            })
        ),
        "the remainder goes to the library bottom: {:?}",
        nodes.last()
    );
    assert!(
        nodes
            .iter()
            .all(|node| !matches!(node.effect.as_ref(), Effect::Unimplemented { .. })),
        "{nodes:?}"
    );
}

// ── Clear the Land ──────────────────────────────────────────────────────────

const CLEAR_THE_LAND: &str = "Each player reveals the top five cards of their library, puts all land cards revealed this way onto the battlefield tapped, and exiles the rest.";

/// CR 608.2c + CR 110.2a: each player reveals their own top five, puts the
/// lands among them onto the battlefield tapped under their control, and
/// exiles the rest of the cards THEY revealed; a card below the top five and
/// every other player's cards stay where they are.
#[test]
fn clear_the_land_each_player_keeps_their_own_lands_and_exiles_their_other_revealed_cards() {
    let mut sc = GameScenario::new_n_player(3, 41);
    sc.at_phase(Phase::PreCombatMain);
    // Bottom first: the sixth card stays in the library.
    sc.add_land_to_library_top(P0, "Deep Plains");
    for name in ["Forest", "Shock", "Island", "Shock", "Mountain"] {
        if name == "Shock" {
            sc.add_spell_to_library_top(P0, name, true);
        } else {
            sc.add_land_to_library_top(P0, name);
        }
    }
    for _ in 0..5 {
        sc.add_spell_to_library_top(P1, "Shock", true);
    }
    for _ in 0..2 {
        sc.add_land_to_library_top(P2, "Swamp");
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Clear the Land", false, CLEAR_THE_LAND)
        .id();
    let mut runner = sc.build();

    let revealed = cast_and_resolve(&mut runner, spell);

    assert_eq!(revealed.by(P0).len(), 5);
    assert_eq!(revealed.by(P1).len(), 5);
    assert_eq!(revealed.by(P2).len(), 2);
    let state = runner.state();
    assert_eq!(
        names(&runner, &owned_on_battlefield(&runner, P0)),
        ["Forest", "Island", "Mountain"]
    );
    for id in owned_on_battlefield(&runner, P0) {
        assert!(state.objects[&id].tapped, "lands enter tapped");
        assert_eq!(state.objects[&id].controller, P0);
    }
    assert_eq!(names(&runner, &library(&runner, P0)), ["Deep Plains"]);
    assert!(owned_on_battlefield(&runner, P1).is_empty());
    assert!(library(&runner, P1).is_empty());
    let exiled = |owner: PlayerId| {
        state
            .exile
            .iter()
            .filter(|id| state.objects[id].owner == owner)
            .count()
    };
    assert_eq!(exiled(P0), 2, "P0's two revealed instants");
    assert_eq!(exiled(P1), 5, "P1 revealed no land");
    assert_eq!(exiled(P2), 0, "P2 revealed only lands");
    for id in owned_on_battlefield(&runner, P2) {
        assert_eq!(state.objects[&id].controller, P2);
        assert!(state.objects[&id].tapped);
    }
    assert_eq!(owned_on_battlefield(&runner, P2).len(), 2);
}

const TEFERI: &str = "Whenever you draw a card, put a loyalty counter on Teferi.
[0]: Draw a card.
[−2]: Create a 2/2 blue Spirit creature token with vigilance and \"Whenever you draw a card, put a +1/+1 counter on this token.\"
[−12]: Target opponent chooses a permanent they control and returns it to its owner's hand. Then they shuffle each nonland permanent they control into its owner's library.";

struct TeferiBoard {
    runner: GameRunner,
    creature: ObjectId,
    enchantment: ObjectId,
    land: ObjectId,
    borrowed: ObjectId,
    bystander: ObjectId,
    mine: ObjectId,
}

/// P0 controls Teferi with 12 loyalty. P1 controls a creature, an enchantment,
/// a land, and an artifact P2 owns. P2 controls a creature of its own.
fn teferi_board() -> TeferiBoard {
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    let teferi = sc
        .add_planeswalker_from_oracle(P0, "Teferi, Temporal Pilgrim", "Teferi", 12, TEFERI)
        .id();
    let creature = sc.add_creature(P1, "P1 Bear", 2, 2).id();
    let enchantment = sc.add_enchantment_from_oracle(P1, "P1 Totem", "").id();
    let land = sc.add_land(P1, "P1 Plains").id();
    let borrowed = sc.add_artifact_from_oracle(P2, "P2 Relic", "").id();
    let bystander = sc.add_creature(P2, "P2 Bear", 2, 2).id();
    let mine = sc.add_creature(P0, "P0 Bear", 2, 2).id();
    let mut runner = sc.build();
    {
        // P1 controls the artifact P2 owns (CR 108.4 + CR 110.2).
        let relic = runner.state_mut().objects.get_mut(&borrowed).unwrap();
        relic.controller = P1;
        relic.base_controller = Some(P1);
    }
    runner
        .activate(teferi, 2)
        .target_players(&[P1])
        .try_resolve()
        .expect("activates the −12");
    TeferiBoard {
        runner,
        creature,
        enchantment,
        land,
        borrowed,
        bystander,
        mine,
    }
}

/// Answers the target opponent's choice with `pick` and resolves the rest.
fn teferi_resolve_with(board: &mut TeferiBoard, pick: ObjectId) {
    let WaitingFor::ChooseFromZoneChoice { player, cards, .. } =
        board.runner.state().waiting_for.clone()
    else {
        panic!(
            "the target opponent chooses: {:?}",
            board.runner.state().waiting_for
        );
    };
    assert_eq!(player, P1, "the target opponent makes the choice");
    let mut offered = cards.clone();
    offered.sort();
    let mut theirs = vec![
        board.creature,
        board.enchantment,
        board.land,
        board.borrowed,
    ];
    theirs.sort();
    assert_eq!(
        offered, theirs,
        "only the permanents P1 controls are offered"
    );
    act(
        &mut board.runner,
        GameAction::SelectCards { cards: vec![pick] },
    );
    board.runner.advance_until_stack_empty();
}

/// CR 608.2d + CR 701.24c + CR 400.3: the target opponent chooses their
/// creature and returns it; then each other nonland permanent they control goes
/// to its owner's library (the artifact to P2's), while their land stays and no
/// other player's permanent moves.
#[test]
fn teferi_ultimate_returns_the_opponents_choice_and_shuffles_their_other_nonland_permanents() {
    let mut board = teferi_board();
    let pick = board.creature;
    teferi_resolve_with(&mut board, pick);
    let st = board.runner.state();
    assert_eq!(st.objects[&board.creature].zone, Zone::Hand);
    assert_eq!(st.objects[&board.creature].owner, P1);
    assert_eq!(st.objects[&board.enchantment].zone, Zone::Library);
    assert!(st.players[1].library.contains(&board.enchantment));
    assert_eq!(st.objects[&board.borrowed].zone, Zone::Library);
    assert!(
        st.players[2].library.contains(&board.borrowed),
        "a card goes to its owner's library"
    );
    assert_eq!(st.objects[&board.land].zone, Zone::Battlefield);
    assert_eq!(st.objects[&board.bystander].zone, Zone::Battlefield);
    assert_eq!(st.objects[&board.mine].zone, Zone::Battlefield);
}

/// Control: when the opponent picks their land, the land returns and every
/// nonland permanent they control is shuffled away.
#[test]
fn teferi_ultimate_lets_the_opponent_return_a_land_instead() {
    let mut board = teferi_board();
    let pick = board.land;
    teferi_resolve_with(&mut board, pick);
    let st = board.runner.state();
    assert_eq!(st.objects[&board.land].zone, Zone::Hand);
    for id in [board.creature, board.enchantment, board.borrowed] {
        assert_eq!(st.objects[&id].zone, Zone::Library);
    }
    assert_eq!(st.objects[&board.bystander].zone, Zone::Battlefield);
    assert_eq!(st.objects[&board.mine].zone, Zone::Battlefield);
}

// ── Thran Portal ────────────────────────────────────────────────────────────

const THRAN_PORTAL: &str = "This land enters tapped unless you control two or fewer other lands.
As this land enters, choose a basic land type.
This land is the chosen type in addition to its other types.
Mana abilities of this land cost an additional 1 life to activate.";

/// P0 plays Thran Portal from hand (at most one other land, so it enters
/// untapped) and chooses Island for it. P1 controls an ordinary Island.
struct PortalBoard {
    runner: GameRunner,
    portal: ObjectId,
    p0_island: Option<ObjectId>,
    p1_island: ObjectId,
}

fn portal_board(extra_p0_island: bool) -> PortalBoard {
    let mut sc = GameScenario::new_n_player(3, 46);
    sc.at_phase(Phase::PreCombatMain);
    let portal = sc
        .add_land_to_hand(P0, "Thran Portal")
        .with_subtypes(vec!["Gate"])
        .from_oracle_text(THRAN_PORTAL)
        .id();
    let p0_island = extra_p0_island.then(|| sc.add_basic_land(P0, ManaColor::Blue));
    let p1_island = sc.add_basic_land(P1, ManaColor::Blue);
    let mut runner = sc.build();
    let card_id = runner.state().objects[&portal].card_id;
    act(
        &mut runner,
        GameAction::PlayLand {
            object_id: portal,
            card_id,
        },
    );
    let WaitingFor::NamedChoice { options, .. } = runner.state().waiting_for.clone() else {
        panic!("choose a basic land type: {:?}", runner.state().waiting_for);
    };
    assert!(options.contains(&"Island".to_string()));
    act(
        &mut runner,
        GameAction::ChooseOption {
            choice: "Island".to_string(),
        },
    );
    let object = &runner.state().objects[&portal];
    assert_eq!(object.zone, Zone::Battlefield);
    assert!(
        !object.tapped,
        "two or fewer other lands: it enters untapped"
    );
    assert!(object.card_types.subtypes.iter().any(|t| t == "Island"));
    PortalBoard {
        runner,
        portal,
        p0_island,
        p1_island,
    }
}

/// The index of the mana ability `source` has.
fn mana_ability_index(runner: &GameRunner, source: ObjectId) -> usize {
    runner.state().objects[&source]
        .abilities
        .iter()
        .position(|ability| matches!(*ability.effect, Effect::Mana { .. }))
        .expect("the land has a mana ability")
}

fn life(runner: &GameRunner, player: PlayerId) -> i32 {
    runner.state().players[player.0 as usize].life
}

fn blue_in_pool(runner: &GameRunner, player: PlayerId) -> usize {
    runner.state().players[player.0 as usize]
        .mana_pool
        .count_color(ManaType::Blue)
}

/// CR 305.6 + CR 118.8 + CR 602.2b + CR 119.4: the chosen type gives Thran
/// Portal the intrinsic "{T}: Add {U}", and activating it costs the tap and 1
/// life: P0 goes to 19 and has {U}. The tax is Thran Portal's own: P0's
/// ordinary Island still taps for free, and no other player pays anything.
#[test]
fn thran_portal_mana_ability_costs_an_additional_life() {
    let mut board = portal_board(true);
    let activate = |board: &mut PortalBoard, source: ObjectId| {
        let index = mana_ability_index(&board.runner, source);
        act(
            &mut board.runner,
            GameAction::ActivateAbility {
                source_id: source,
                ability_index: index,
                payment_mode: Default::default(),
            },
        );
    };
    let portal = board.portal;
    activate(&mut board, portal);
    assert_eq!(life(&board.runner, P0), 19, "the mana ability cost 1 life");
    assert_eq!(blue_in_pool(&board.runner, P0), 1);
    assert!(board.runner.state().objects[&board.portal].tapped);

    let island = board.p0_island.expect("P0 has an Island");
    activate(&mut board, island);
    assert_eq!(life(&board.runner, P0), 19, "the Island is not taxed");
    assert_eq!(blue_in_pool(&board.runner, P0), 2);
    assert_eq!(life(&board.runner, P1), 20);
    assert_eq!(life(&board.runner, P2), 20);
    assert!(!board.runner.state().objects[&board.p1_island].tapped);
}

/// CR 601.2g + CR 118.8: paying a spell's {U} with Thran Portal pays its
/// additional cost too.
#[test]
fn thran_portal_pays_its_life_when_it_pays_for_a_spell() {
    let mut board = portal_board(false);
    let spell = add_blue_spell(&mut board.runner);
    let revealed = cast_and_resolve(&mut board.runner, spell);
    assert!(revealed.0.is_empty());
    assert_eq!(life(&board.runner, P0), 19);
    assert!(board.runner.state().objects[&board.portal].tapped);
    assert_eq!(board.runner.state().objects[&spell].zone, Zone::Graveyard);
}

/// CR 118.8 + CR 605.3b: automatic payment prefers the Island that costs
/// nothing more than its tap over Thran Portal's life.
#[test]
fn automatic_payment_prefers_an_untaxed_land_over_thran_portal() {
    let mut board = portal_board(true);
    let spell = add_blue_spell(&mut board.runner);
    cast_and_resolve(&mut board.runner, spell);
    assert_eq!(life(&board.runner, P0), 20, "the untaxed Island paid");
    assert!(!board.runner.state().objects[&board.portal].tapped);
}

/// A sorcery costing {U} in P0's hand.
fn add_blue_spell(runner: &mut GameRunner) -> ObjectId {
    let state = runner.state_mut();
    let card_id = engine::types::identifiers::CardId(state.next_object_id);
    let id = engine::game::zones::create_object(
        state,
        card_id,
        P0,
        "Blue Thought".to_string(),
        Zone::Hand,
    );
    let object = state.objects.get_mut(&id).unwrap();
    object.card_types.core_types = vec![CoreType::Sorcery];
    object.base_card_types = object.card_types.clone();
    object.mana_cost = ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 0,
    };
    id
}

// ── Plague of Vermin ────────────────────────────────────────────────────────

const PLAGUE_OF_VERMIN: &str = "Starting with you, each player may pay any amount of life. Repeat this process until no one pays life. Each player creates a 1/1 black Rat creature token for each 1 life they paid this way.";

/// Casts Plague of Vermin from P0 on a three-player table and answers every
/// life prompt from `rounds`: `rounds[r][p]` is what player `p` pays on round
/// `r` (0 declines). Returns the players in the order they were asked.
fn resolve_plague(rounds: &[[u32; 3]]) -> (GameRunner, Vec<PlayerId>) {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Plague of Vermin", false, PLAGUE_OF_VERMIN)
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    let mut asked = Vec::new();
    let mut answered = [0usize; 3];
    for _ in 0..80 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => {
                assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
                return (runner, asked);
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { player, .. } => {
                let planned = rounds
                    .get(answered[player.0 as usize])
                    .map_or(0, |round| round[player.0 as usize]);
                asked.push(player);
                if planned == 0 {
                    answered[player.0 as usize] += 1;
                }
                GameAction::DecideOptionalEffect {
                    accept: planned > 0,
                }
            }
            WaitingFor::PayAmountChoice { player, max, .. } => {
                let round = answered[player.0 as usize];
                let planned = rounds.get(round).map_or(0, |r| r[player.0 as usize]);
                assert!(planned <= max, "{player:?} can pay up to their life");
                answered[player.0 as usize] += 1;
                GameAction::SubmitPayAmount { amount: planned }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        act(&mut runner, action);
    }
    panic!("Plague of Vermin did not finish resolving");
}

fn rats(runner: &GameRunner, controller: PlayerId) -> usize {
    let state = runner.state();
    state
        .battlefield
        .iter()
        .map(|id| &state.objects[id])
        .filter(|object| object.controller == controller && object.name == "Rat")
        .inspect(|rat| {
            assert!(rat.is_token);
            assert_eq!((rat.power, rat.toughness), (Some(1), Some(1)));
            assert_eq!(rat.color, vec![ManaColor::Black]);
        })
        .count()
}

/// CR 119.4 + CR 608.2c + CR 101.4: starting with the caster, each player may
/// pay any amount of life; the round repeats until a whole round passes with
/// no one paying. A player who declined may pay on a later round (P1), and
/// each player gets one Rat for each 1 life they paid over every round: P0
/// paid 2 then 1, P1 paid 1 on the second round only, P2 paid 3 once.
#[test]
fn plague_of_vermin_repeats_until_no_one_pays_and_each_player_gets_a_rat_per_life_paid() {
    let (runner, asked) = resolve_plague(&[[2, 0, 3], [1, 1, 0], [0, 0, 0]]);

    assert_eq!(
        asked,
        [P0, P1, P2, P0, P1, P2, P0, P1, P2],
        "three rounds, each starting with the caster; the third pays nothing"
    );
    assert_eq!([P0, P1, P2].map(|p| life(&runner, p)), [17, 19, 17]);
    assert_eq!([P0, P1, P2].map(|p| rats(&runner, p)), [3, 1, 3]);
}

/// CR 608.2c + CR 119.4b: when no one pays on the first round the process
/// ends at once: no life changes and no Rats.
#[test]
fn plague_of_vermin_ends_after_a_round_with_no_payment() {
    let (runner, asked) = resolve_plague(&[[0, 0, 0]]);

    assert_eq!(asked, [P0, P1, P2]);
    assert_eq!([P0, P1, P2].map(|p| life(&runner, p)), [20, 20, 20]);
    assert_eq!([P0, P1, P2].map(|p| rats(&runner, p)), [0, 0, 0]);
}

/// CR 608.2c: a round in which only one player pays is a round in which
/// someone paid, so the process goes on; the tokens wait for its end and
/// count only what each player paid.
#[test]
fn plague_of_vermin_one_payer_keeps_the_process_going() {
    let (runner, asked) = resolve_plague(&[[0, 0, 4], [0, 0, 0]]);

    assert_eq!(asked, [P0, P1, P2, P0, P1, P2]);
    assert_eq!([P0, P1, P2].map(|p| life(&runner, p)), [20, 20, 16]);
    assert_eq!([P0, P1, P2].map(|p| rats(&runner, p)), [0, 0, 4]);
}

#[test]
fn plague_of_vermin_parses_the_loop_and_the_per_player_count() {
    use engine::types::ability::PlayerScope;
    use engine::types::ability::{QuantityExpr, QuantityRef, RepeatContinuation};
    let parsed = parse_oracle_text(
        PLAGUE_OF_VERMIN,
        "Plague of Vermin",
        &[],
        &["Sorcery".to_string()],
        &[],
    );
    let root = parsed.abilities.first().expect("spell ability");
    assert!(
        matches!(
            root.repeat_until,
            Some(RepeatContinuation::WhileCondition { .. })
        ),
        "{root:?}"
    );
    let mut nodes = Vec::new();
    let mut current = Some(root);
    while let Some(node) = current {
        nodes.push(node);
        current = node.sub_ability.as_deref();
    }
    assert!(
        nodes
            .iter()
            .all(|node| !matches!(node.effect.as_ref(), Effect::Unimplemented { .. })),
        "{nodes:?}"
    );
    assert!(
        matches!(
            nodes.last().map(|node| node.effect.as_ref()),
            Some(Effect::Token {
                count: QuantityExpr::Ref {
                    qty: QuantityRef::LifePaidThisWay {
                        player: PlayerScope::ScopedPlayer
                    }
                },
                ..
            })
        ),
        "{:?}",
        nodes.last()
    );
}

const AVERNA: &str = "As you cascade, you may put a land card from among the exiled cards onto the battlefield tapped. (Do this after the last card is exiled but before deciding whether to cast a nonland card.)";

/// The cards of one cascade by P0 in a three-player game: P0 casts a {2}{R}
/// sorcery with cascade while `averna_controller` controls Averna. P0's library
/// holds, from the top, a Forest, a Mountain, then (with `with_hit`) a
/// two-mana-value instant — the hit — and a card under it.
struct AvernaCascade {
    runner: GameRunner,
    forest: ObjectId,
    mountain: ObjectId,
    hit: Option<ObjectId>,
    under: ObjectId,
}

fn cascade_with_averna(averna_controller: PlayerId, with_hit: bool) -> AvernaCascade {
    use engine::types::mana::ManaUnit;
    let mut sc = GameScenario::new_n_player(3, 53);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(averna_controller, "Averna, the Chaos Bloom", 4, 2, AVERNA);
    sc.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]))
            .collect(),
    );
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Cascade Sorcery", false, "Cascade")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let under = sc.add_land_to_library_top(P0, "Plains").id();
    let hit = with_hit.then(|| {
        sc.add_spell_to_library_top(P0, "Cheap Hit", true)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red],
                generic: 1,
            })
            .id()
    });
    let mountain = sc.add_land_to_library_top(P0, "Mountain").id();
    let forest = sc.add_land_to_library_top(P0, "Forest").id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spell].card_id;
    act(
        &mut runner,
        GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
    );
    // Everyone passes: the cascade trigger resolves above the spell.
    for _ in 0..3 {
        if !matches!(runner.state().waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    AvernaCascade {
        runner,
        forest,
        mountain,
        hit,
        under,
    }
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// CR 702.85b: after the last card is exiled and before the cast choice, P0
/// may put one of the exiled land cards onto the battlefield tapped; the land
/// put there is no longer one of the cards bottomed with the misses.
#[test]
fn averna_puts_an_exiled_land_onto_the_battlefield_tapped_before_the_cast_choice() {
    use engine::types::actions::CastChoice;
    use engine::types::game_state::CastOfferKind;
    let AvernaCascade {
        mut runner,
        forest,
        mountain,
        hit,
        under,
    } = cascade_with_averna(P0, true);
    let hit = hit.unwrap();

    let WaitingFor::ChooseFromZoneChoice {
        player,
        cards,
        count,
        up_to,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the Averna choice, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(player, P0);
    assert_eq!((count, up_to), (1, true), "you may put one land card");
    let mut offered = cards.clone();
    offered.sort();
    let mut lands = vec![forest, mountain];
    lands.sort();
    assert_eq!(
        offered, lands,
        "only the exiled land cards; not the nonland hit"
    );
    assert_eq!(
        zone_of(&runner, hit),
        Zone::Exile,
        "the last card is already exiled"
    );
    assert_eq!(
        zone_of(&runner, under),
        Zone::Library,
        "exiling stopped at the hit"
    );

    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![mountain],
        },
    );
    let mountain_now = &runner.state().objects[&mountain];
    assert_eq!(mountain_now.zone, Zone::Battlefield);
    assert!(mountain_now.tapped, "the land enters tapped");
    assert_eq!(mountain_now.controller, P0);

    let WaitingFor::CastOffer {
        player,
        kind:
            CastOfferKind::Cascade {
                hit_card,
                exiled_misses,
                ..
            },
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the cascade cast offer, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!((player, hit_card), (P0, hit));
    assert_eq!(exiled_misses, vec![forest], "the Mountain left exile");

    act(
        &mut runner,
        GameAction::CascadeChoice {
            choice: CastChoice::Decline,
        },
    );
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && !runner.state().stack.is_empty()
    {
        act(&mut runner, GameAction::PassPriority);
    }
    assert_eq!(zone_of(&runner, forest), Zone::Library);
    assert_eq!(zone_of(&runner, hit), Zone::Library);
    assert_eq!(zone_of(&runner, mountain), Zone::Battlefield);
    let library = runner.state().library_of(P0).clone();
    assert_eq!(
        library.front().copied(),
        Some(under),
        "the rest went to the bottom"
    );
}

/// CR 702.85b + CR 608.2d: the action is optional; declining it leaves both
/// lands with the misses.
#[test]
fn averna_action_may_be_declined() {
    use engine::types::game_state::CastOfferKind;
    let AvernaCascade {
        mut runner,
        forest,
        mountain,
        ..
    } = cascade_with_averna(P0, true);
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::ChooseFromZoneChoice { .. }
    ));
    act(&mut runner, GameAction::SelectCards { cards: vec![] });
    let WaitingFor::CastOffer {
        kind: CastOfferKind::Cascade { exiled_misses, .. },
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the cascade cast offer, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(exiled_misses, vec![forest, mountain]);
    assert!(runner
        .state()
        .battlefield
        .iter()
        .all(|id| *id != forest && *id != mountain));
}

/// CR 702.85b: with no hit, the action still comes after the last card is
/// exiled, before the exiled cards go to the bottom of the library.
#[test]
fn averna_acts_when_the_cascade_finds_no_hit() {
    let AvernaCascade {
        mut runner,
        forest,
        mountain,
        under,
        ..
    } = cascade_with_averna(P0, false);
    let WaitingFor::ChooseFromZoneChoice { cards, .. } = runner.state().waiting_for.clone() else {
        panic!(
            "expected the Averna choice, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(cards.len(), 3, "the whole library was exiled: three lands");
    assert_eq!(zone_of(&runner, under), Zone::Exile);
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![forest],
        },
    );
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && !runner.state().stack.is_empty()
    {
        act(&mut runner, GameAction::PassPriority);
    }
    assert_eq!(zone_of(&runner, forest), Zone::Battlefield);
    assert!(runner.state().objects[&forest].tapped);
    assert_eq!(zone_of(&runner, mountain), Zone::Library);
    assert_eq!(zone_of(&runner, under), Zone::Library);
}

/// CR 702.85b: "as you cascade" is about Averna's controller; an opponent's
/// Averna gives P0's cascade nothing, and the cast offer comes at once.
#[test]
fn an_opponents_averna_does_not_apply_to_your_cascade() {
    use engine::types::game_state::CastOfferKind;
    let AvernaCascade {
        runner,
        forest,
        mountain,
        ..
    } = cascade_with_averna(P1, true);
    let WaitingFor::CastOffer {
        player,
        kind: CastOfferKind::Cascade { exiled_misses, .. },
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected the cascade cast offer, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(player, P0);
    assert_eq!(exiled_misses, vec![forest, mountain]);
}

#[test]
fn averna_parses_as_a_cascade_static() {
    use engine::types::statics::StaticMode;
    use engine::types::zones::EtbTapState;
    let parsed = parse_oracle_text(
        AVERNA,
        "Averna, the Chaos Bloom",
        &[],
        &["Creature".to_string()],
        &["Elemental".to_string(), "Shaman".to_string()],
    );
    assert_eq!(parsed.statics.len(), 1, "{parsed:?}");
    let StaticMode::AsYouCascadePutOntoBattlefield {
        filter,
        enter_tapped,
    } = &parsed.statics[0].mode
    else {
        panic!("{:?}", parsed.statics[0].mode);
    };
    assert_eq!(*enter_tapped, EtbTapState::Tapped);
    assert!(matches!(filter, TargetFilter::Typed(_)), "{filter:?}");
}

const MIND_FUNERAL: &str = "Target opponent reveals cards from the top of their library until four land cards are revealed. That player puts all cards revealed this way into their graveyard.";

/// P0 casts Mind Funeral at P1 in a three-player game. `library_top_down`
/// names P1's library from the top (`true` = a land card); returns the runner
/// once the spell is waiting on P1, and P1's library cards top-down.
fn cast_mind_funeral(library_top_down: &[bool]) -> (GameRunner, Vec<ObjectId>) {
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Mind Funeral", false, MIND_FUNERAL)
        .id();
    let mut cards: Vec<ObjectId> = library_top_down
        .iter()
        .enumerate()
        .rev()
        .map(|(index, is_land)| {
            if *is_land {
                sc.add_land_to_library_top(P1, &format!("P1 Land {index}"))
                    .id()
            } else {
                sc.add_creature_to_library_top(P1, &format!("P1 Bear {index}"), 2, 2)
                    .id()
            }
        })
        .collect();
    cards.reverse();
    let mut runner = sc.build();
    runner.cast(spell).target_players(&[P1]).commit();
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && !runner.state().stack.is_empty()
    {
        act(&mut runner, GameAction::PassPriority);
    }
    (runner, cards)
}

/// CR 701.20a + CR 404.3: P1 reveals until the fourth land card, then puts
/// every revealed card — lands and nonlands — into their graveyard, in the
/// order P1 chooses; the card under the fourth land stays in the library.
#[test]
fn mind_funeral_mills_through_the_fourth_land_in_the_order_the_opponent_chooses() {
    let (mut runner, cards) = cast_mind_funeral(&[true, false, true, true, false, true, true]);
    let revealed = cards[..6].to_vec();
    let WaitingFor::RevealUntilBottomOrder {
        player,
        cards: offered,
        destination,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!(
            "expected P1's graveyard order, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(player, P1, "the owner arranges their graveyard");
    assert_eq!(destination, Zone::Graveyard);
    let mut offered_sorted = offered.clone();
    offered_sorted.sort();
    let mut revealed_sorted = revealed.clone();
    revealed_sorted.sort();
    assert_eq!(offered_sorted, revealed_sorted, "all six revealed cards");

    // P1 wants the second Bear on top of the graveyard.
    let mut order = vec![revealed[4]];
    order.extend(revealed.iter().copied().filter(|id| *id != revealed[4]));
    act(&mut runner, GameAction::SelectCards { cards: order });
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && !runner.state().stack.is_empty()
    {
        act(&mut runner, GameAction::PassPriority);
    }
    let state = runner.state();
    assert!(revealed
        .iter()
        .all(|id| state.objects[id].zone == Zone::Graveyard));
    assert_eq!(
        state.objects[&cards[6]].zone,
        Zone::Library,
        "the seventh card is not revealed"
    );
    let graveyard = &state.players[1].graveyard;
    assert_eq!(graveyard.len(), 6);
    assert_eq!(
        graveyard.back().copied(),
        Some(revealed[4]),
        "position 1 is on top"
    );
    assert!(state.players[0]
        .graveyard
        .iter()
        .all(|id| !revealed.contains(id)));
    assert!(state.players[2].graveyard.is_empty());
}

/// Ruling 2009-05-01: with fewer than four land cards in the library, the
/// whole library is revealed and put into the graveyard.
#[test]
fn mind_funeral_with_fewer_than_four_lands_mills_the_whole_library() {
    let (mut runner, cards) = cast_mind_funeral(&[false, true, true]);
    let WaitingFor::RevealUntilBottomOrder { cards: offered, .. } =
        runner.state().waiting_for.clone()
    else {
        panic!(
            "expected P1's graveyard order, got {:?}",
            runner.state().waiting_for
        );
    };
    assert_eq!(offered.len(), 3);
    act(&mut runner, GameAction::SelectCards { cards: offered });
    while matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
        && !runner.state().stack.is_empty()
    {
        act(&mut runner, GameAction::PassPriority);
    }
    assert!(runner.state().library_of(P1).is_empty());
    assert!(cards
        .iter()
        .all(|id| runner.state().objects[id].zone == Zone::Graveyard));
}

#[test]
fn mind_funeral_parses_as_one_whole_pile_reveal_to_the_graveyard() {
    use engine::types::ability::DigRestOrder;
    let parsed = parse_oracle_text(
        MIND_FUNERAL,
        "Mind Funeral",
        &[],
        &["Sorcery".to_string()],
        &[],
    );
    let root = parsed.abilities.first().expect("spell ability");
    let Effect::RevealUntil {
        kept_destination,
        rest_destination,
        rest_order,
        ..
    } = &*root.effect
    else {
        panic!("{:?}", root.effect);
    };
    assert_eq!(
        (*kept_destination, *rest_destination),
        (Zone::Graveyard, Zone::Graveyard)
    );
    assert_eq!(*rest_order, DigRestOrder::PlayerChoice);
    assert!(root.sub_ability.is_none(), "{:?}", root.sub_ability);
}
