//! Cobertura 29/12, faixa A (jogadores e escolhas), bloco 30. Cada teste joga a
//! carta pelo motor com o texto Oracle verbatim, em mesa de três jogadores.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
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

// ---------------------------------------------------------------------------
// Getaway Barrel
// ---------------------------------------------------------------------------

const GETAWAY_BARREL: &str = "When this artifact is put into a graveyard from the battlefield, \
reveal the top thirteen cards of your library. Put a random creature card from among them onto \
the battlefield. Put the rest on the bottom of your library in a random order.";

/// After Getaway Barrel's trigger: where each creature card of the top
/// thirteen went, and P0's library from top to bottom.
struct Barrel {
    creatures: Vec<(ObjectId, Zone)>,
    library: Vec<ObjectId>,
    below: Vec<ObjectId>,
    revealed: Vec<ObjectId>,
}

/// Three players. P0's library, top first: the thirteen cards the barrel
/// reveals (`creatures` of them creature cards, the rest instants), then
/// three cards below them. P0 destroys its own Getaway Barrel.
fn getaway_barrel(creatures: usize) -> Barrel {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let barrel = sc
        .add_artifact_from_oracle(P0, "Getaway Barrel", GETAWAY_BARREL)
        .id();
    // Added bottom first: the last one added is the top card.
    let below: Vec<ObjectId> = (0..3)
        .map(|i| {
            sc.add_spell_to_library_top(P0, &format!("Fundo {i}"), true)
                .id()
        })
        .collect();
    let mut revealed = Vec::new();
    let mut creature_ids = Vec::new();
    for i in 0..13 {
        if i < creatures {
            let id = sc
                .add_creature_to_library_top(P0, &format!("Criatura {i}"), 2, 2)
                .id();
            creature_ids.push(id);
            revealed.push(id);
        } else {
            revealed.push(
                sc.add_spell_to_library_top(P0, &format!("Feitiço {i}"), true)
                    .id(),
            );
        }
    }
    sc.add_creature(P1, "Urso de P1", 2, 2);
    let shatter = sc
        .add_spell_to_hand_from_oracle(P0, "Shatter", true, "Destroy target artifact.")
        .with_mana_cost(engine::types::mana::ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(shatter).target_object(barrel).resolve();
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
    assert_eq!(state.objects[&barrel].zone, Zone::Graveyard);
    assert!(
        state.stack.is_empty(),
        "the trigger resolved without a prompt"
    );
    Barrel {
        creatures: creature_ids
            .iter()
            .map(|id| (*id, state.objects[id].zone))
            .collect(),
        library: state.players[0].library.iter().copied().collect(),
        below,
        revealed,
    }
}

/// CR 608.2d + CR 701.20e: the game puts one random creature card of the
/// thirteen onto the battlefield, with no choice offered; the other twelve
/// go to the bottom, under the three cards that were never revealed.
#[test]
fn getaway_barrel_puts_one_random_creature_and_the_rest_on_the_bottom() {
    let run = getaway_barrel(3);
    let entered: Vec<ObjectId> = run
        .creatures
        .iter()
        .filter(|(_, zone)| *zone == Zone::Battlefield)
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(entered.len(), 1, "exactly one creature card enters");
    assert_eq!(run.library.len(), 15);
    let mut below = run.below.clone();
    below.reverse();
    assert_eq!(
        run.library[..3],
        below[..],
        "unrevealed cards are now on top"
    );
    let mut rest: Vec<ObjectId> = run.library[3..].to_vec();
    rest.sort();
    let mut expected: Vec<ObjectId> = run
        .revealed
        .iter()
        .copied()
        .filter(|id| *id != entered[0])
        .collect();
    expected.sort();
    assert_eq!(rest, expected, "the other twelve are on the bottom");
}

/// Control case: with no creature card among the thirteen, nothing enters
/// and all thirteen go to the bottom.
#[test]
fn getaway_barrel_without_a_creature_card_puts_all_thirteen_on_the_bottom() {
    let run = getaway_barrel(0);
    assert_eq!(run.library.len(), 16);
    let mut below = run.below.clone();
    below.reverse();
    assert_eq!(run.library[..3], below[..]);
    let mut rest: Vec<ObjectId> = run.library[3..].to_vec();
    rest.sort();
    let mut expected = run.revealed.clone();
    expected.sort();
    assert_eq!(rest, expected);
}

// ---------------------------------------------------------------------------
// Transmutation Font
// ---------------------------------------------------------------------------

const TRANSMUTATION_FONT: &str = "{T}: Create your choice of a Blood token, a Clue token, or a \
Food token.\n{3}, {T}, Sacrifice three artifact tokens with different names: Search your library \
for an artifact card, put it onto the battlefield, then shuffle. Activate only as a sorcery.";

/// Three players, P0's main phase with {3} floating. P0 controls
/// Transmutation Font and one artifact token per name in `tokens`; its library
/// holds an artifact card and an instant. Returns the runner, the font, the
/// tokens (in `tokens` order) and the library artifact.
fn transmutation_font(tokens: &[&str]) -> (GameRunner, ObjectId, Vec<ObjectId>, ObjectId) {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    let font = sc
        .add_artifact_from_oracle(P0, "Transmutation Font", TRANSMUTATION_FONT)
        .id();
    let token_ids: Vec<ObjectId> = tokens
        .iter()
        .map(|name| sc.add_artifact_from_oracle(P0, name, "").id())
        .collect();
    sc.add_spell_to_library_top(P0, "Raio", true);
    let relic = {
        let mut b = sc.add_spell_to_library_top(P0, "Relíquia", false);
        b.as_artifact();
        b.id()
    };
    sc.add_creature(P1, "Urso de P1", 2, 2);
    sc.with_mana_pool(
        P0,
        (0..3)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    for id in &token_ids {
        runner.state_mut().objects.get_mut(id).unwrap().is_token = true;
    }
    (runner, font, token_ids, relic)
}

/// Activates the font's second ability; returns the prompt's sacrifice
/// choices.
fn activate_font(runner: &mut GameRunner, font: ObjectId) -> Vec<ObjectId> {
    act(
        runner,
        GameAction::ActivateAbility {
            source_id: font,
            ability_index: 1,
            payment_mode: Default::default(),
        },
    );
    match &runner.state().waiting_for {
        WaitingFor::PayCost { choices, count, .. } => {
            assert_eq!(*count, 3, "three tokens are sacrificed");
            choices.clone()
        }
        other => panic!("expected the sacrifice prompt, got {other:?}"),
    }
}

/// Pays the sacrifice with `pick`, then resolves the ability, finding `relic`.
fn finish_font(runner: &mut GameRunner, pick: Vec<ObjectId>, relic: ObjectId) {
    act(runner, GameAction::SelectCards { cards: pick });
    for _ in 0..12 {
        let st = runner.state();
        match &st.waiting_for {
            WaitingFor::SearchChoice { cards, .. } => {
                assert!(cards.contains(&relic), "the artifact card can be found");
                act(runner, GameAction::SelectCards { cards: vec![relic] });
            }
            WaitingFor::Priority { .. } if !st.stack.is_empty() => {
                act(runner, GameAction::PassPriority);
            }
            _ => break,
        }
    }
}

/// CR 601.2h + CR 602.2b: three artifact tokens with three different names
/// pay the cost, and the search puts the artifact card onto the battlefield.
/// A set with two tokens of the same name is refused.
#[test]
fn transmutation_font_sacrifices_three_differently_named_tokens() {
    let (mut runner, font, tokens, relic) = transmutation_font(&["Clue", "Clue", "Food", "Blood"]);
    let choices = activate_font(&mut runner, font);
    assert_eq!(choices.len(), 4, "every artifact token is offered");
    let same_name = vec![tokens[0], tokens[1], tokens[2]];
    let refused = runner.act(GameAction::SelectCards { cards: same_name });
    assert!(refused.is_err(), "two Clues do not have different names");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::PayCost { .. }
    ));
    finish_font(&mut runner, vec![tokens[1], tokens[2], tokens[3]], relic);
    let state = runner.state();
    assert_eq!(state.objects[&relic].zone, Zone::Battlefield);
    assert_eq!(state.objects[&relic].controller, P0);
    assert!(state.objects[&font].tapped);
    for gone in [tokens[1], tokens[2], tokens[3]] {
        assert!(
            state
                .objects
                .get(&gone)
                .is_none_or(|obj| obj.zone != Zone::Battlefield),
            "the three sacrificed tokens are gone"
        );
    }
    assert_eq!(state.objects[&tokens[0]].zone, Zone::Battlefield);
}

/// Control case: four artifact tokens with only two names can't pay the cost,
/// so the ability can't be activated.
#[test]
fn transmutation_font_cannot_activate_without_three_different_names() {
    let (mut runner, font, _, relic) = transmutation_font(&["Clue", "Clue", "Food", "Food"]);
    let attempt = runner.act(GameAction::ActivateAbility {
        source_id: font,
        ability_index: 1,
        payment_mode: Default::default(),
    });
    assert!(attempt.is_err(), "the cost can't be paid");
    let state = runner.state();
    assert!(!state.objects[&font].tapped);
    assert_eq!(state.objects[&relic].zone, Zone::Library);
}

// ---------------------------------------------------------------------------
// Chef's Kiss
// ---------------------------------------------------------------------------

const CHEFS_KISS: &str = "Gain control of target spell that targets only a single permanent or \
player. Copy it, then reselect the targets at random for the spell and the copy. The new targets \
can't be you or a permanent you control.";

/// Three players, P0's main phase. P0 casts `spell_text` (free) at its own
/// 5/5, then Chef's Kiss (free) at that spell; P1 controls a 5/5 when
/// `opponent_creature`. Stops once Chef's Kiss has resolved. Returns the
/// runner, the spell, P0's creature and P1's creature.
fn chefs_kiss(
    spell_text: &str,
    opponent_creature: bool,
) -> (GameRunner, ObjectId, ObjectId, Option<ObjectId>) {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    let mine = sc.add_creature(P0, "Fera de P0", 5, 5).id();
    let theirs = opponent_creature.then(|| sc.add_creature(P1, "Fera de P1", 5, 5).id());
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Feitiço", true, spell_text)
        .with_mana_cost(ManaCost::zero())
        .id();
    let kiss = sc
        .add_spell_to_hand_from_oracle(P0, "Chef's Kiss", true, CHEFS_KISS)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_objects(&[mine]).commit();
    runner.cast(kiss).target_objects(&[spell]).commit();
    for _ in 0..6 {
        let kiss_on_stack = runner.state().stack.iter().any(|entry| entry.id == kiss);
        if !kiss_on_stack {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    (runner, spell, mine, theirs)
}

/// The single target of the stack entry `id`.
fn stack_target(runner: &GameRunner, id: ObjectId) -> TargetRef {
    let entry = runner
        .state()
        .stack
        .iter()
        .find(|entry| entry.id == id)
        .expect("the entry is on the stack");
    let targets = &entry.ability().expect("a spell ability").targets;
    assert_eq!(targets.len(), 1, "one target: {targets:?}");
    targets[0].clone()
}

fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..12 {
        if runner.state().stack.is_empty() {
            return;
        }
        act(runner, GameAction::PassPriority);
    }
}

/// CR 115.7 + CR 707.10c: P0 takes the spell, copies it, and both the spell
/// and the copy get a random new target that is neither P0 nor P0's creature.
#[test]
fn chefs_kiss_reselects_both_targets_away_from_you() {
    let (mut runner, spell, mine, theirs) =
        chefs_kiss("Feitiço deals 2 damage to any target.", true);
    let theirs = theirs.unwrap();
    let state = runner.state();
    assert_eq!(state.stack.len(), 2, "the spell and its copy");
    let copy = state
        .stack
        .iter()
        .map(|entry| entry.id)
        .find(|id| *id != spell)
        .unwrap();
    assert!(state.stack.iter().all(|entry| entry.controller == P0));
    let allowed = [
        TargetRef::Player(P1),
        TargetRef::Player(P2),
        TargetRef::Object(theirs),
    ];
    for id in [spell, copy] {
        let target = stack_target(&runner, id);
        assert!(allowed.contains(&target), "{target:?} is not you or yours");
    }
    resolve_stack(&mut runner);
    let state = runner.state();
    assert_eq!(state.objects[&mine].damage_marked, 0);
    assert_eq!(state.players[0].life, 20);
    let dealt = (20 - state.players[1].life)
        + (20 - state.players[2].life)
        + state.objects[&theirs].damage_marked as i32;
    assert_eq!(dealt, 4, "two damage from the spell and two from the copy");
}

/// Control case: with no legal target other than P0's own creature, the
/// targets stay unchanged, so the spell and the copy both destroy it.
#[test]
fn chefs_kiss_keeps_the_target_when_nothing_else_is_legal() {
    let (mut runner, spell, mine, _) = chefs_kiss("Destroy target creature.", false);
    assert_eq!(runner.state().stack.len(), 2);
    for entry in runner.state().stack.clone() {
        assert_eq!(stack_target(&runner, entry.id), TargetRef::Object(mine));
    }
    let _ = spell;
    resolve_stack(&mut runner);
    assert_eq!(runner.state().objects[&mine].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Throne of the Grim Captain
// ---------------------------------------------------------------------------

const THRONE_OF_THE_GRIM_CAPTAIN: &str = "{T}: Mill two cards.\nCraft with a Dinosaur, a \
Merfolk, a Pirate, and a Vampire {4} ({4}, Exile this artifact, Exile the four from among \
permanents you control and/or cards in your graveyard: Return this card transformed under its \
owner's control. Craft only as a sorcery.)";

/// Three players, P0's main phase with {4} floating. P0 controls the Throne,
/// a Dinosaur, two Merfolk and a Vampire; a Pirate card sits in P0's
/// graveyard when `pirate`. Returns the runner, the Throne and the materials
/// `[dinosaur, merfolk, merfolk2, vampire, pirate?]`.
fn grim_throne(pirate: bool) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 37);
    sc.at_phase(Phase::PreCombatMain);
    let throne = sc
        .add_artifact_from_oracle(P0, "Throne of the Grim Captain", THRONE_OF_THE_GRIM_CAPTAIN)
        .id();
    let mut materials: Vec<ObjectId> = [
        ("Dino", "Dinosaur"),
        ("Tritão", "Merfolk"),
        ("Tritão 2", "Merfolk"),
        ("Vampira", "Vampire"),
    ]
    .into_iter()
    .map(|(name, subtype)| {
        sc.add_creature(P0, name, 2, 2)
            .with_subtypes(vec![subtype])
            .id()
    })
    .collect();
    if pirate {
        let mut b = sc.add_creature_to_graveyard(P0, "Pirata", 2, 2);
        b.with_subtypes(vec!["Pirate"]);
        materials.push(b.id());
    }
    sc.add_creature(P1, "Pirata de P1", 2, 2)
        .with_subtypes(vec!["Pirate"]);
    sc.with_mana_pool(
        P0,
        (0..4)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    // CR 702.167a: craft returns the card transformed, so the test object
    // carries the Throne's back face.
    runner
        .state_mut()
        .objects
        .get_mut(&throne)
        .unwrap()
        .back_face = Some(grim_captain_face());
    (runner, throne, materials)
}

fn grim_captain_face() -> engine::game::game_object::BackFaceData {
    use engine::types::card_type::{CardType, CoreType};
    engine::game::game_object::BackFaceData {
        is_swap_snapshot: false,
        trigger_printed_origins: Vec::new(),
        name: "The Grim Captain".to_string(),
        power: Some(7),
        toughness: Some(7),
        loyalty: None,
        printed_loyalty: None,
        defense: None,
        card_types: CardType {
            supertypes: vec![],
            core_types: vec![CoreType::Artifact, CoreType::Creature],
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

fn craft_ability_index(runner: &GameRunner, throne: ObjectId) -> usize {
    runner.state().objects[&throne]
        .abilities
        .iter()
        .position(|ability| {
            ability
                .cost
                .as_ref()
                .is_some_and(|cost| format!("{cost:?}").contains("ExileMaterials"))
        })
        .expect("the craft ability")
}

/// CR 702.167a/b + CR 601.2h: crafting exiles exactly one Dinosaur, one
/// Merfolk, one Pirate and one Vampire, from the battlefield and the
/// graveyard; a set with two Merfolk and no Pirate is refused.
#[test]
fn throne_of_the_grim_captain_crafts_with_one_of_each() {
    let (mut runner, throne, m) = grim_throne(true);
    let index = craft_ability_index(&runner, throne);
    act(
        &mut runner,
        GameAction::ActivateAbility {
            source_id: throne,
            ability_index: index,
            payment_mode: Default::default(),
        },
    );
    match &runner.state().waiting_for {
        WaitingFor::PayCost {
            choices,
            count,
            min_count,
            ..
        } => {
            assert_eq!((*count, *min_count), (4, 4));
            for id in &m {
                assert!(choices.contains(id), "every material is offered");
            }
        }
        other => panic!("expected the materials prompt, got {other:?}"),
    }
    let two_merfolk = vec![m[0], m[1], m[2], m[3]];
    assert!(
        runner
            .act(GameAction::SelectCards { cards: two_merfolk })
            .is_err(),
        "two Merfolk and no Pirate is not one of each"
    );
    act(
        &mut runner,
        GameAction::SelectCards {
            cards: vec![m[0], m[1], m[3], m[4]],
        },
    );
    runner.advance_until_stack_empty();
    let state = runner.state();
    for id in [m[0], m[1], m[3], m[4]] {
        assert_eq!(
            state.objects[&id].zone,
            Zone::Exile,
            "the material is exiled"
        );
    }
    assert_eq!(state.objects[&m[2]].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&throne].zone,
        Zone::Battlefield,
        "the Throne returns"
    );
    assert_eq!(
        state.objects[&throne].name, "The Grim Captain",
        "transformed"
    );
}

/// Control case: with no Pirate of P0's anywhere (P1's Pirate doesn't count),
/// the craft can't be paid.
#[test]
fn throne_of_the_grim_captain_cannot_craft_without_a_pirate() {
    let (mut runner, throne, _) = grim_throne(false);
    let index = craft_ability_index(&runner, throne);
    let attempt = runner.act(GameAction::ActivateAbility {
        source_id: throne,
        ability_index: index,
        payment_mode: Default::default(),
    });
    assert!(attempt.is_err(), "the materials can't be paid");
    assert_eq!(runner.state().objects[&throne].zone, Zone::Battlefield);
}

// ---------------------------------------------------------------------------
// Mana Clash
// ---------------------------------------------------------------------------

const MANA_CLASH: &str = "You and target opponent each flip a coin. Mana Clash deals 1 damage \
to each player whose coin comes up tails. Repeat this process until both players' coins come up \
heads on the same flip.";

/// Casts Mana Clash (free) from P0 at `opponent` on a three-player table with
/// the given seed; returns the flips in order and the final life totals.
fn mana_clash(seed: u64, opponent: PlayerId) -> (Vec<(PlayerId, bool)>, [i32; 3]) {
    use engine::types::events::GameEvent;
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, seed);
    sc.at_phase(Phase::PreCombatMain);
    let clash = sc
        .add_spell_to_hand_from_oracle(P0, "Mana Clash", false, MANA_CLASH)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    let outcome = runner.cast(clash).target_player(opponent).resolve();
    let flips: Vec<(PlayerId, bool)> = outcome
        .events()
        .iter()
        .filter_map(|event| match event {
            GameEvent::CoinFlipped { player_id, won } => Some((*player_id, *won)),
            _ => None,
        })
        .collect();
    let state = runner.state();
    let life = [0, 1, 2].map(|i| state.players[i].life);
    (flips, life)
}

/// CR 705.2 + CR 608.2c: each round you and the target opponent flip; each of
/// you takes 1 damage per tails, and rounds repeat until both coins come up
/// heads together. The third player never flips and takes nothing.
#[test]
fn mana_clash_repeats_until_both_coins_come_up_heads() {
    let mut saw_a_second_round = false;
    for seed in 1..=12 {
        let (flips, life) = mana_clash(seed, P1);
        assert!(
            !flips.is_empty() && flips.len() % 2 == 0,
            "rounds of two flips"
        );
        assert!(flips
            .iter()
            .all(|(player, _)| *player == P0 || *player == P1));
        let rounds: Vec<&[(PlayerId, bool)]> = flips.chunks(2).collect();
        let (last, earlier) = rounds.split_last().unwrap();
        assert!(
            last.iter().all(|(_, won)| *won),
            "the last round is two heads"
        );
        assert!(
            earlier
                .iter()
                .all(|round| round.iter().any(|(_, won)| !won)),
            "every earlier round had a tails"
        );
        saw_a_second_round |= !earlier.is_empty();
        let tails = |p: PlayerId| flips.iter().filter(|(q, won)| *q == p && !won).count() as i32;
        assert_eq!(life[0], 20 - tails(P0), "seed {seed}: one damage per tails");
        assert_eq!(life[1], 20 - tails(P1), "seed {seed}: one damage per tails");
        assert_eq!(life[2], 20, "the other opponent is untouched");
    }
    assert!(saw_a_second_round, "some seed needs more than one round");
}

/// Control case: targeting the other opponent moves the clash to P2; P1 never
/// flips and takes nothing.
#[test]
fn mana_clash_only_involves_you_and_the_target_opponent() {
    let (flips, life) = mana_clash(5, P2);
    assert!(flips
        .iter()
        .all(|(player, _)| *player == P0 || *player == P2));
    assert_eq!(life[1], 20);
}

// ---------------------------------------------------------------------------
// Pick the Brain
// ---------------------------------------------------------------------------

const PICK_THE_BRAIN: &str = "Target opponent reveals their hand. You choose a nonland card from \
it and exile that card.\nDelirium — If there are four or more card types among cards in your \
graveyard, search that player's graveyard, hand, and library for any number of cards with the \
same name as the exiled card, exile those cards, then that player shuffles.";

/// Three players. P1 holds two "Choque" and an "Outra", with more Choques in
/// P1's library and graveyard and one in P2's hand. P0 casts Pick the Brain
/// at P1, choosing a Choque, and finds every card the search offers. With
/// `delirium` P0's graveyard holds a creature, a land, an artifact and an
/// instant. Returns the runner and `[hand, hand2, library, graveyard, other,
/// p2_hand]`.
fn pick_the_brain(delirium: bool) -> (GameRunner, [ObjectId; 6]) {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 23);
    sc.at_phase(Phase::PreCombatMain);
    let hand = sc.add_card_to_hand(P1, "Choque");
    let hand2 = sc.add_card_to_hand(P1, "Choque");
    let other = sc.add_card_to_hand(P1, "Outra");
    sc.with_library_top(P1, &["B1", "B2"]);
    let library = sc.add_card_to_library_top(P1, "Choque");
    let graveyard = sc.add_creature_to_graveyard(P1, "Choque", 1, 1).id();
    let p2_hand = sc.add_card_to_hand(P2, "Choque");
    if delirium {
        sc.add_creature_to_graveyard(P0, "Morto", 1, 1);
        sc.add_land_to_graveyard(P0, "Terra");
        sc.add_artifact_to_graveyard(P0, "Sucata");
        sc.add_spell_to_graveyard(P0, "Raio", true);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Pick the Brain", false, PICK_THE_BRAIN)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_player(P1).commit();
    let wanted = format!("{hand:?}");
    for _ in 0..60 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            WaitingFor::SearchChoice { cards, .. } => {
                act(&mut runner, GameAction::SelectCards { cards })
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let action = actions
                    .iter()
                    .find(|a| format!("{a:?}").contains(&wanted))
                    .or(actions.first())
                    .cloned()
                    .expect("a legal action");
                act(&mut runner, action);
            }
        }
    }
    (runner, [hand, hand2, library, graveyard, other, p2_hand])
}

/// CR 207.2c + CR 701.23a + CR 201.2a: with delirium, every card named like
/// the exiled one in P1's graveyard, hand and library is exiled too; P1's
/// other card and P2's Choque stay.
#[test]
fn pick_the_brain_with_delirium_exiles_every_copy() {
    let (runner, [hand, hand2, library, graveyard, other, p2_hand]) = pick_the_brain(true);
    let state = runner.state();
    for id in [hand, hand2, library, graveyard] {
        assert_eq!(state.objects[&id].zone, Zone::Exile, "{id:?}");
    }
    assert_eq!(state.objects[&other].zone, Zone::Hand);
    assert_eq!(
        state.objects[&p2_hand].zone,
        Zone::Hand,
        "only that player's cards"
    );
}

/// Control case: without delirium only the chosen card is exiled.
#[test]
fn pick_the_brain_without_delirium_exiles_only_the_chosen_card() {
    let (runner, [hand, hand2, library, graveyard, other, _]) = pick_the_brain(false);
    let state = runner.state();
    assert_eq!(state.objects[&hand].zone, Zone::Exile);
    assert_eq!(state.objects[&hand2].zone, Zone::Hand);
    assert_eq!(state.objects[&library].zone, Zone::Library);
    assert_eq!(state.objects[&graveyard].zone, Zone::Graveyard);
    assert_eq!(state.objects[&other].zone, Zone::Hand);
}

// ---------------------------------------------------------------------------
// Undercellar Sweep
// ---------------------------------------------------------------------------

const UNDERCELLAR_SWEEP: &str = "When this enchantment enters, you take the initiative.\n\
Whenever you attack, if you or a player you're attacking has the initiative, you create two 1/1 \
white Soldier creature tokens that are tapped and attacking.";

/// Three players, P0's turn with Undercellar Sweep already in play and
/// `holder` holding the initiative. P0's 2/2 attacks P1; returns how many
/// Soldier tokens P0 controls after the attack trigger has resolved.
fn undercellar_sweep(holder: PlayerId) -> usize {
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Undercellar Sweep", UNDERCELLAR_SWEEP);
    let bear = sc.add_creature(P0, "Urso", 2, 2).id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.initiative = Some(holder);
        state.objects.get_mut(&bear).unwrap().summoning_sick = false;
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(bear, AttackTarget::Player(P1))])
        .expect("the 2/2 attacks P1");
    for _ in 0..40 {
        let state = runner.state();
        if state.stack.is_empty() && matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            _ => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .expect("a legal action"),
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[*id];
            obj.is_token && obj.controller == P0 && obj.name.contains("Soldier")
        })
        .count()
}

/// CR 506.2 + CR 726.1 + CR 603.4: the trigger fires when you have the
/// initiative or when the player you're attacking has it.
#[test]
fn undercellar_sweep_fires_for_you_or_the_attacked_player() {
    assert_eq!(undercellar_sweep(P0), 2, "you have the initiative");
    assert_eq!(
        undercellar_sweep(P1),
        2,
        "the player you're attacking has it"
    );
}

/// Control case: the initiative held by a player you're not attacking.
#[test]
fn undercellar_sweep_ignores_a_player_you_are_not_attacking() {
    assert_eq!(undercellar_sweep(P2), 0);
}

// ---------------------------------------------------------------------------
// Ballroom Brawlers
// ---------------------------------------------------------------------------

const BALLROOM_BRAWLERS: &str = "Whenever this creature attacks, this creature and up to one \
other target creature you control both gain your choice of first strike or lifelink until end \
of turn.";

/// P0 attacks P1 with Ballroom Brawlers alone; the trigger targets `target`
/// (or nobody) and P0 picks the branch whose label names `keyword`. Returns
/// the runner, the Brawlers, the targeted ally and a third creature nobody
/// targeted, plus how many branch prompts were shown.
fn ballroom_brawlers(
    target: bool,
    keyword: &str,
) -> (GameRunner, ObjectId, ObjectId, ObjectId, usize) {
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    let brawlers = sc
        .add_creature_from_oracle(P0, "Ballroom Brawlers", 3, 3, BALLROOM_BRAWLERS)
        .id();
    let ally = sc.add_creature(P0, "Aliado", 2, 2).id();
    let bystander = sc.add_creature(P0, "Espectador", 1, 1).id();
    let mut runner = sc.build();
    for id in [brawlers, ally, bystander] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(brawlers, AttackTarget::Player(P1))])
        .expect("the Brawlers attack P1");
    let mut prompts = 0;
    for _ in 0..40 {
        let state = runner.state();
        if state.stack.is_empty() && matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                target: target.then_some(TargetRef::Object(ally)),
            },
            WaitingFor::ChooseOneOfBranch {
                branch_descriptions,
                ..
            } => {
                prompts += 1;
                let index = branch_descriptions
                    .iter()
                    .position(|label| label.to_lowercase().contains(keyword))
                    .unwrap_or_else(|| panic!("no {keyword} branch in {branch_descriptions:?}"));
                GameAction::ChooseBranch { index }
            }
            other => panic!("ballroom: {other:?}"),
        };
        act(&mut runner, action);
    }
    (runner, brawlers, ally, bystander, prompts)
}

fn has(runner: &GameRunner, id: ObjectId, keyword: &engine::types::keywords::Keyword) -> bool {
    engine::game::keywords::has_keyword(&runner.state().objects[&id], keyword)
}

/// CR 608.2d: the choice is made once and both creatures gain the chosen
/// keyword; the other keyword and the untargeted creature are untouched.
#[test]
fn ballroom_brawlers_one_choice_for_both_creatures() {
    use engine::types::keywords::Keyword;
    let (runner, brawlers, ally, bystander, prompts) = ballroom_brawlers(true, "first strike");
    assert_eq!(prompts, 1, "one choice for both creatures");
    assert!(has(&runner, brawlers, &Keyword::FirstStrike));
    assert!(has(&runner, ally, &Keyword::FirstStrike));
    assert!(!has(&runner, brawlers, &Keyword::Lifelink));
    assert!(!has(&runner, ally, &Keyword::Lifelink));
    assert!(!has(&runner, bystander, &Keyword::FirstStrike));

    let (runner, brawlers, ally, _, _) = ballroom_brawlers(true, "lifelink");
    assert!(has(&runner, brawlers, &Keyword::Lifelink));
    assert!(has(&runner, ally, &Keyword::Lifelink));
    assert!(!has(&runner, ally, &Keyword::FirstStrike));
}

/// Control case: with no other target chosen ("up to one"), only the Brawlers
/// gain the keyword.
#[test]
fn ballroom_brawlers_without_a_target_grants_only_itself() {
    use engine::types::keywords::Keyword;
    let (runner, brawlers, ally, _, prompts) = ballroom_brawlers(false, "lifelink");
    assert_eq!(prompts, 1);
    assert!(has(&runner, brawlers, &Keyword::Lifelink));
    assert!(!has(&runner, ally, &Keyword::Lifelink));
}

// ---------------------------------------------------------------------------
// Darigaaz, the Igniter
// ---------------------------------------------------------------------------

const DARIGAAZ_THE_IGNITER: &str = "Flying\nWhenever Darigaaz deals combat damage to a player, \
you may pay {2}{R}. If you do, choose a color, then that player reveals their hand and Darigaaz \
deals damage to the player equal to the number of cards of that color revealed this way.";

/// Three players; Darigaaz (6/6) hits P1, whose hand holds two red cards and a
/// blue one. P0 pays {2}{R} and names `color`. Returns P1's and P2's life.
fn darigaaz(color: &str) -> (i32, i32) {
    use engine::types::mana::{ManaColor, ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 43);
    sc.at_phase(Phase::PreCombatMain);
    let darigaaz = sc
        .add_creature_from_oracle(P0, "Darigaaz, the Igniter", 6, 6, DARIGAAZ_THE_IGNITER)
        .as_legendary()
        .id();
    for name in ["Vermelha 1", "Vermelha 2"] {
        sc.add_spell_to_hand(P1, name, true)
            .with_color(vec![ManaColor::Red]);
    }
    sc.add_spell_to_hand(P1, "Azul", true)
        .with_color(vec![ManaColor::Blue]);
    sc.add_spell_to_hand(P2, "Vermelha de P2", true)
        .with_color(vec![ManaColor::Red]);
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&darigaaz)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(darigaaz, AttackTarget::Player(P1))])
        .expect("Darigaaz attacks P1");
    let mut paid_mana = false;
    for _ in 0..80 {
        // CR 500.5: mana empties between steps, so P0's {2}{R} floats in the
        // combat damage step while the trigger waits on the stack.
        if !paid_mana
            && runner.state().phase == Phase::CombatDamage
            && !runner.state().stack.is_empty()
        {
            paid_mana = true;
            let pool = &mut runner.state_mut().players[0].mana_pool;
            for mana in [ManaType::Red, ManaType::Colorless, ManaType::Colorless] {
                pool.add(ManaUnit::new(mana, ObjectId(0), false, vec![]));
            }
        }
        let state = runner.state();
        if state.phase == Phase::PostCombatMain
            && state.stack.is_empty()
            && matches!(state.waiting_for, WaitingFor::Priority { .. })
        {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
                continue;
            }
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: color.to_string(),
            },
            other => {
                let actions = engine::ai_support::legal_actions(state);
                actions
                    .iter()
                    .find(|a| {
                        let text = format!("{a:?}");
                        text.contains("true") || text.contains("Accept") || text.contains("Pay")
                    })
                    .or(actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("darigaaz: {other:?}"))
            }
        };
        act(&mut runner, action);
    }
    let state = runner.state();
    (state.players[1].life, state.players[2].life)
}

/// CR 105.4 + CR 608.2c: the extra damage counts only the revealed cards of the
/// chosen color.
#[test]
fn darigaaz_counts_revealed_cards_of_the_chosen_color() {
    assert_eq!(darigaaz("Red"), (20 - 6 - 2, 20), "two red cards");
    // Control: naming blue counts the one blue card only.
    assert_eq!(darigaaz("Blue"), (20 - 6 - 1, 20), "one blue card");
}

// ---------------------------------------------------------------------------
// Spiteful Repossession
// ---------------------------------------------------------------------------

const SPITEFUL_REPOSSESSION: &str = "Spiteful Repossession deals damage to each opponent who \
controls more lands than you equal to the difference. Then create a number of Treasure tokens \
equal to the damage dealt this way.";

/// CR 120.3 + CR 608.2c: three players. P0 controls two lands, P1 five and P2
/// one. Only P1 controls more lands than P0, so only P1 is dealt damage, equal
/// to the difference (3), and P0 creates that many Treasures.
#[test]
fn spiteful_repossession_damages_by_the_land_difference() {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..2 {
        sc.add_land(P0, "Montanha");
    }
    for _ in 0..5 {
        sc.add_land(P1, "Ilha");
    }
    sc.add_land(P2, "Pântano");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Spiteful Repossession", false, SPITEFUL_REPOSSESSION)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).resolve();
    let state = runner.state();
    assert_eq!(state.players[1].life, 17, "five lands against two");
    // Control: P2 controls fewer lands than P0 and is not dealt damage.
    assert_eq!(state.players[2].life, 20);
    let treasures = state
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &state.objects[*id];
            obj.controller == P0 && obj.is_token && obj.name.contains("Treasure")
        })
        .count();
    assert_eq!(treasures, 3, "one Treasure per damage dealt");
}

// ---------------------------------------------------------------------------
// Dimir Strandcatcher
// ---------------------------------------------------------------------------

const DIMIR_STRANDCATCHER: &str = "Flying\nWhenever you attack, surveil X, where X is the number \
of opponents being attacked.\nAt the beginning of each end step, if three or more cards were put \
into your graveyard from anywhere other than the battlefield this turn, draw a card.";

/// Three players. P0's two 2/2s attack the players in `defenders`; returns how
/// many cards the surveil looks at.
fn strandcatcher_surveil(defenders: [PlayerId; 2]) -> usize {
    let mut sc = GameScenario::new_n_player(3, 53);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Dimir Strandcatcher", 1, 3, DIMIR_STRANDCATCHER);
    let attackers = [
        sc.add_creature(P0, "Urso A", 2, 2).id(),
        sc.add_creature(P0, "Urso B", 2, 2).id(),
    ];
    for i in 0..5 {
        sc.add_card_to_library_top(P0, &format!("Carta {i}"));
    }
    let mut runner = sc.build();
    for id in attackers {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (attackers[0], AttackTarget::Player(defenders[0])),
            (attackers[1], AttackTarget::Player(defenders[1])),
        ])
        .expect("attack");
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::SurveilChoice { cards, .. } => return cards.len(),
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("strandcatcher: {other:?}"),
        }
    }
    panic!("no surveil prompt");
}

/// CR 701.25a + CR 508.6: surveil X counts the opponents being attacked.
#[test]
fn strandcatcher_surveils_once_per_opponent_attacked() {
    assert_eq!(strandcatcher_surveil([P1, P2]), 2, "two opponents attacked");
    // Control: both creatures attack the same opponent.
    assert_eq!(strandcatcher_surveil([P1, P1]), 1, "one opponent attacked");
}

/// Three players. P0 controls `creatures` 2/2s and resolves `spell_text` (no
/// targets) in the main phase; returns how many cards P0 drew at the end step.
fn strandcatcher_end_step(spell_text: &str, creatures: usize) -> usize {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 59);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Dimir Strandcatcher", 1, 3, DIMIR_STRANDCATCHER);
    for i in 0..creatures {
        sc.add_creature(P0, &format!("Urso {i}"), 2, 2);
    }
    for i in 0..8 {
        sc.add_card_to_library_top(P0, &format!("Carta {i}"));
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Feitiço", false, spell_text)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).resolve();
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner.declare_attackers(&[]).expect("no attack");
    runner.advance_to_end_step();
    for _ in 0..10 {
        if runner.state().stack.is_empty() {
            break;
        }
        act(&mut runner, GameAction::PassPriority);
    }
    runner.state().players[0].hand.len() - hand_before
}

/// CR 603.4: the end-step draw needs three cards put into your graveyard from
/// anywhere other than the battlefield this turn.
#[test]
fn strandcatcher_draws_after_three_cards_milled() {
    // The spell itself and two milled cards: three cards from the stack and
    // the library.
    assert_eq!(strandcatcher_end_step("You mill two cards.", 0), 1);
    // Control: only the spell and one milled card.
    assert_eq!(strandcatcher_end_step("You mill a card.", 0), 0);
    // Control: three creatures dying come from the battlefield and do not
    // count; only the spell does.
    assert_eq!(
        strandcatcher_end_step("Destroy all creatures with power 2 or greater.", 3),
        0
    );
}

// ---------------------------------------------------------------------------
// Retraced Image
// ---------------------------------------------------------------------------

const RETRACED_IMAGE: &str = "Reveal a card in your hand, then put that card onto the battlefield \
if it has the same name as a permanent.";

/// Three players. P2 controls a creature named "Urso". P0's hand holds a
/// creature card named `revealed_name` (and another card); P0 casts Retraced
/// Image and reveals it. Returns whether it ended on the battlefield.
fn retraced_image(revealed_name: &str) -> bool {
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P2, "Urso", 2, 2);
    let card = sc.add_creature_to_hand(P0, revealed_name, 2, 2).id();
    sc.add_spell_to_hand(P0, "Outra", true);
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Retraced Image", false, RETRACED_IMAGE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner.cast(spell).commit();
    for _ in 0..10 {
        match runner.state().waiting_for.clone() {
            WaitingFor::RevealChoice { cards, .. } => {
                assert!(cards.contains(&card), "the creature card can be revealed");
                act(&mut runner, GameAction::SelectCards { cards: vec![card] });
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => act(&mut runner, GameAction::PassPriority),
            other => panic!("retraced image: {other:?}"),
        }
    }
    let state = runner.state();
    state.battlefield.contains(&card) && state.objects[&card].controller == P0
}

/// CR 201.2a + CR 608.2c: the revealed card enters only if a permanent has
/// its name.
#[test]
fn retraced_image_puts_a_card_named_like_a_permanent() {
    assert!(
        retraced_image("Urso"),
        "another player's Urso shares the name"
    );
    // Control: no permanent is named like the revealed card.
    assert!(!retraced_image("Lobo"), "no permanent named Lobo");
}

// ---------------------------------------------------------------------------
// Selective Adaptation
// ---------------------------------------------------------------------------

const SELECTIVE_ADAPTATION: &str = "Reveal the top seven cards of your library. Choose from \
among them a card with flying, a card with first strike, and so on for double strike, \
deathtouch, haste, hexproof, indestructible, lifelink, menace, reach, trample, and vigilance. \
Put one of the chosen cards onto the battlefield, the other chosen cards into your hand, and the \
rest into your graveyard.";

/// The revealed cards, top first, and the card under them.
struct Adaptation {
    runner: GameRunner,
    flier: ObjectId,
    flier2: ObjectId,
    striker: ObjectId,
    reacher: ObjectId,
    plain: ObjectId,
    plain2: ObjectId,
    land: ObjectId,
    below: ObjectId,
}

/// Three players. P0's library holds, top first: two fliers, a first striker,
/// a creature with reach, two creatures without keywords and a land; an
/// eighth card lies under them. Without `keywords`, only the creature with
/// reach has a keyword. P0 casts Selective Adaptation.
fn selective_adaptation(keywords: bool) -> Adaptation {
    let mut sc = GameScenario::new_n_player(3, 71);
    sc.at_phase(Phase::PreCombatMain);
    let below = sc.add_card_to_library_top(P0, "Fundo");
    let land = sc.add_land_to_library_top(P0, "Terra").id();
    let plain2 = sc.add_creature_to_library_top(P0, "Mago", 1, 1).id();
    let plain = sc.add_creature_to_library_top(P0, "Urso", 2, 2).id();
    let reacher = sc
        .add_creature_to_library_top(P0, "Aranha", 1, 3)
        .with_keyword(Keyword::Reach)
        .id();
    let keyworded = |sc: &mut GameScenario, name: &str, keyword: Keyword| {
        let mut card = sc.add_creature_to_library_top(P0, name, 1, 1);
        if keywords {
            card.with_keyword(keyword);
        }
        card.id()
    };
    let striker = keyworded(&mut sc, "Cavaleiro", Keyword::FirstStrike);
    let flier2 = keyworded(&mut sc, "Ave 2", Keyword::Flying);
    let flier = keyworded(&mut sc, "Ave", Keyword::Flying);
    sc.add_card_to_hand(P1, "Mão de P1");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Selective Adaptation", false, SELECTIVE_ADAPTATION)
        .with_mana_cost(ManaCost::zero())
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
    Adaptation {
        runner,
        flier,
        flier2,
        striker,
        reacher,
        plain,
        plain2,
        land,
        below,
    }
}

/// Resolves the spell, answering the first choice with `chosen` and the
/// choice among them with `onto_battlefield`. Returns how many cards the
/// second choice offered (0 when it was not asked).
fn resolve_adaptation(
    runner: &mut GameRunner,
    chosen: &[ObjectId],
    onto_battlefield: ObjectId,
) -> usize {
    let mut choices = 0;
    let mut offered = 0;
    for _ in 0..30 {
        let state = runner.state();
        if state.stack.is_empty() && matches!(state.waiting_for, WaitingFor::Priority { .. }) {
            break;
        }
        let action = match state.waiting_for.clone() {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::ChooseFromZoneChoice { cards, .. } => {
                choices += 1;
                if choices == 1 {
                    GameAction::SelectCards {
                        cards: chosen.to_vec(),
                    }
                } else {
                    offered = cards.len();
                    GameAction::SelectCards {
                        cards: vec![onto_battlefield],
                    }
                }
            }
            other => panic!("selective adaptation: {other:?}"),
        };
        act(runner, action);
    }
    offered
}

fn zone(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

/// CR 608.2c + CR 608.2d: one chosen card enters the battlefield, the other
/// chosen cards go to the hand, and the unchosen revealed cards go to the
/// graveyard; the card under the seven stays in the library.
#[test]
fn selective_adaptation_splits_the_chosen_cards_three_ways() {
    let mut a = selective_adaptation(true);
    let offered = resolve_adaptation(&mut a.runner, &[a.flier, a.striker, a.reacher], a.striker);
    assert_eq!(
        offered, 3,
        "the second choice is among the three chosen cards"
    );
    let r = &a.runner;
    assert_eq!(zone(r, a.striker), Zone::Battlefield);
    assert_eq!(r.state().objects[&a.striker].controller, P0);
    assert_eq!(zone(r, a.flier), Zone::Hand);
    assert_eq!(zone(r, a.reacher), Zone::Hand);
    for id in [a.flier2, a.plain, a.plain2, a.land] {
        assert_eq!(zone(r, id), Zone::Graveyard, "{id:?} was not chosen");
    }
    assert_eq!(
        zone(r, a.below),
        Zone::Library,
        "only seven cards are revealed"
    );
    assert_eq!(r.state().players[1].hand.len(), 1);
    assert!(r.state().players[2].graveyard.is_empty());
}

/// Control: each chosen card stands for a different keyword, so two fliers or
/// a card without a listed keyword cannot be chosen.
#[test]
fn selective_adaptation_refuses_a_second_card_for_one_keyword() {
    let mut a = selective_adaptation(true);
    for _ in 0..10 {
        if matches!(
            a.runner.state().waiting_for,
            WaitingFor::ChooseFromZoneChoice { .. }
        ) {
            break;
        }
        act(&mut a.runner, GameAction::PassPriority);
    }
    assert!(
        a.runner
            .act(GameAction::SelectCards {
                cards: vec![a.flier, a.flier2],
            })
            .is_err(),
        "two cards for flying"
    );
    assert!(
        a.runner
            .act(GameAction::SelectCards {
                cards: vec![a.flier, a.plain],
            })
            .is_err(),
        "a card with no listed keyword"
    );
    assert!(
        a.runner
            .act(GameAction::SelectCards {
                cards: vec![a.flier, a.striker],
            })
            .is_err(),
        "the reach card is left out though it can be chosen"
    );
}

/// Control: when only one revealed card has a listed keyword, that card is
/// the only one chosen; it enters the battlefield and every other revealed
/// card goes to the graveyard.
#[test]
fn selective_adaptation_with_one_chosen_card_puts_it_onto_the_battlefield() {
    let mut a = selective_adaptation(false);
    resolve_adaptation(&mut a.runner, &[a.reacher], a.reacher);
    let r = &a.runner;
    assert_eq!(zone(r, a.reacher), Zone::Battlefield);
    for id in [a.flier, a.flier2, a.striker, a.plain, a.plain2, a.land] {
        assert_eq!(zone(r, id), Zone::Graveyard, "{id:?}");
    }
    assert_eq!(zone(r, a.below), Zone::Library);
}
