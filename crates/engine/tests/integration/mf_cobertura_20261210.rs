//! Cartas que a varredura dos decks do MagicFinder (10/12/2026) marcava como
//! "o motor não joga por inteiro".
//!
//! - **Corrompido** (Skrelv's Hive e o ciclo de Phyrexia: All Will Be One):
//!   "As long as an opponent has three or more poison counters, …" é lido na
//!   passada de camadas, e o veneno não marcava as camadas como sujas — o efeito
//!   só ligava quando outra coisa mexia nelas.

use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::keywords::Keyword;
use engine::types::phase::Phase;

const CORRUPTED_LIFELINK: &str =
    "As long as an opponent has three or more poison counters, creatures you control have lifelink.";

const POISON_EACH_OPPONENT: &str = "{0}: Each opponent gets three poison counters.";

#[test]
fn corrupted_static_turns_on_as_soon_as_the_opponent_reaches_three_poison() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Skrelv's Hive Stand-in", 0, 1, CORRUPTED_LIFELINK);
    let bear = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let poisoner = scenario
        .add_creature_from_oracle(P0, "Poisoner", 1, 1, POISON_EACH_OPPONENT)
        .id();

    let mut runner = scenario.build();
    assert!(
        !runner.state().objects[&bear].has_keyword(&Keyword::Lifelink),
        "reach guard: no lifelink before the opponent has poison"
    );

    runner.activate(poisoner, 0).resolve();
    assert_eq!(runner.state().players[P1.0 as usize].poison_counters, 3);
    assert!(
        runner.state().objects[&bear].has_keyword(&Keyword::Lifelink),
        "CR 613.1: the corrupted static must apply once the opponent has three poison"
    );
}

const DROWN_IN_THE_LOCH: &str = "Choose one —\n• Counter target spell with mana value less than or equal to the number of cards in its controller's graveyard.\n• Destroy target creature with mana value less than or equal to the number of cards in its controller's graveyard.";

/// CR 404.1 + CR 202.3: Drown in the Loch's destroy mode reaches only a
/// creature whose mana value fits its controller's graveyard count.
#[test]
fn drown_in_the_loch_reads_the_targets_controllers_graveyard() {
    use engine::game::filter::{matches_target_filter, FilterContext};
    use engine::types::ability::Effect;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let drown = scenario
        .add_spell_to_hand_from_oracle(P0, "Drown in the Loch", true, DROWN_IN_THE_LOCH)
        .id();
    let two_drop = scenario
        .add_creature(P1, "Two Drop", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let three_drop = scenario
        .add_creature(P1, "Three Drop", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    scenario.add_spell_to_graveyard(P1, "Gone One", true);
    scenario.add_spell_to_graveyard(P1, "Gone Two", true);

    let runner = scenario.build();
    let state = runner.state();
    let target = state.objects[&drown]
        .abilities
        .iter()
        .find_map(|a| match &*a.effect {
            Effect::Destroy { target, .. } => Some(target.clone()),
            _ => None,
        })
        .expect("destroy mode");
    let ctx = FilterContext::from_source(state, drown);
    assert!(matches_target_filter(state, two_drop, &target, &ctx));
    assert!(
        !matches_target_filter(state, three_drop, &target, &ctx),
        "mana value 3 exceeds the two cards in its controller's graveyard"
    );
}

const HOWLPACK_PIPER: &str = "This spell can't be countered.\n{1}{G}, {T}: You may put a creature card from your hand onto the battlefield. If it's a Wolf or Werewolf, untap this creature. Activate only as a sorcery.\nDaybound";

fn run_howlpack_piper(subtype: &str) -> (bool, bool) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let piper = scenario
        .add_creature_from_oracle(P0, "Howlpack Piper", 2, 2, HOWLPACK_PIPER)
        .id();
    let put = scenario
        .add_creature_to_hand(P0, "Hand Creature", 2, 2)
        .with_subtypes(vec![subtype])
        .id();
    scenario.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::Green, engine::types::ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Green, engine::types::ObjectId(0), false, vec![]),
        ],
    );
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: piper,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate Howlpack Piper");
    for _ in 0..20 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            WaitingFor::OptionalEffectChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => {
                let legal = engine::ai_support::legal_actions(runner.state());
                let pick = legal
                    .iter()
                    .find(|a| format!("{a:?}").contains(&format!("{}", put.0)))
                    .cloned()
                    .unwrap_or_else(|| panic!("no pick for {other:?}: {legal:?}"));
                runner.act(pick).expect("pick the hand creature");
            }
        }
    }
    (
        runner.state().objects[&put].zone == Zone::Battlefield,
        runner.state().objects[&piper].tapped,
    )
}

/// CR 608.2c: Howlpack Piper untaps only when the card it put is a Wolf or Werewolf.
#[test]
fn howlpack_piper_untaps_only_for_a_wolf_or_werewolf() {
    assert_eq!(
        run_howlpack_piper("Wolf"),
        (true, false),
        "Wolf: Piper untaps"
    );
    assert_eq!(
        run_howlpack_piper("Werewolf"),
        (true, false),
        "Werewolf: Piper untaps"
    );
    assert_eq!(
        run_howlpack_piper("Bear"),
        (true, true),
        "Bear: Piper stays tapped"
    );
}

const CURATORS_WARD: &str = "Enchant permanent\nEnchanted permanent has hexproof.\nWhen enchanted permanent leaves the battlefield, if it was historic, draw two cards.";

/// Hand size after the enchanted permanent dies.
fn curators_ward_hand_after_death(legendary_host: bool) -> usize {
    use engine::game::effects::attach;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mut host = scenario.add_creature(P0, "Ward Host", 2, 2);
    if legendary_host {
        host.as_legendary();
    }
    let host = host.id();
    let aura = scenario
        .add_enchantment_from_oracle(P0, "Curator's Ward", CURATORS_WARD)
        .with_subtypes(vec!["Aura"])
        .id();
    for i in 0..4 {
        scenario.add_card_to_library_top(P0, &format!("Library Card {i}"));
    }
    let mut runner = scenario.build();
    attach::attach_to(runner.state_mut(), aura, host);
    runner
        .state_mut()
        .objects
        .get_mut(&host)
        .expect("host")
        .damage_marked = 99;
    runner.pass_both_players();
    runner.advance_until_stack_empty();
    assert_ne!(
        runner.state().objects.get(&host).map(|o| o.zone),
        Some(Zone::Battlefield)
    );
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.owner == P0 && o.zone == Zone::Hand)
        .count()
}

/// CR 700.6 + CR 603.10: Curator's Ward draws two only when the permanent that
/// left was historic.
#[test]
fn curators_ward_draws_only_for_a_historic_permanent() {
    assert_eq!(
        curators_ward_hand_after_death(true),
        2,
        "legendary host: draw two"
    );
    assert_eq!(
        curators_ward_hand_after_death(false),
        0,
        "nonhistoric host: no draw"
    );
}

const SORIN_LORD_OF_INNISTRAD: &str = "[+1]: Create a 1/1 black Vampire creature token with lifelink.\n[−2]: You get an emblem with \"Creatures you control get +1/+0.\"\n[−6]: Destroy up to three target creatures and/or other planeswalkers. Return each card put into a graveyard this way to the battlefield under your control.";

/// CR 608.2c + CR 400.7: Sorin's −6 returns the destroyed cards under your
/// control.
#[test]
fn sorin_ultimate_returns_the_destroyed_cards_under_your_control() {
    use engine::game::ability_utils::build_resolved_from_def_with_targets;
    use engine::game::effects::resolve_ability_chain;
    use engine::types::ability::TargetRef;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sorin = scenario
        .add_creature_from_oracle(
            P0,
            "Sorin, Lord of Innistrad",
            0,
            3,
            SORIN_LORD_OF_INNISTRAD,
        )
        .id();
    let first = scenario.add_creature(P1, "First Victim", 3, 3).id();
    let second = scenario.add_creature(P1, "Second Victim", 2, 2).id();
    let mut runner = scenario.build();

    let def = runner.state().objects[&sorin]
        .abilities
        .iter()
        .find(|a| format!("{:?}", a.cost).contains("-6"))
        .cloned()
        .expect("−6 ability");
    let ability = build_resolved_from_def_with_targets(
        &def,
        sorin,
        P0,
        vec![TargetRef::Object(first), TargetRef::Object(second)],
    );
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &ability, &mut events, 0).expect("resolve −6");

    let back: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name.ends_with("Victim"))
        .map(|o| (o.name.clone(), o.controller))
        .collect();
    assert_eq!(back.len(), 2, "both destroyed creatures return: {back:?}");
    assert!(
        back.iter().all(|(_, c)| *c == P0),
        "under your control: {back:?}"
    );
}

const BREACH_THE_MULTIVERSE: &str = "Each player mills ten cards. For each player, choose a creature or planeswalker card in that player's graveyard. Put those cards onto the battlefield under your control. Then each creature you control becomes a Phyrexian in addition to its other types.";

/// CR 608.2c: Breach the Multiverse takes ONE creature from EACH player's
/// graveyard, both under the caster's control.
#[test]
fn breach_the_multiverse_takes_one_creature_from_each_graveyard() {
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_to_graveyard(P0, "Mine A", 2, 2);
    scenario.add_creature_to_graveyard(P0, "Mine B", 3, 3);
    scenario.add_creature_to_graveyard(P1, "Theirs A", 4, 4);
    scenario.add_creature_to_graveyard(P1, "Theirs B", 5, 5);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Breach the Multiverse", false, BREACH_THE_MULTIVERSE)
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).resolve();
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }

    let back: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield)
        .map(|o| (o.name.clone(), o.owner, o.controller))
        .collect();
    let mine = back.iter().filter(|(_, o, _)| *o == P0).count();
    let theirs = back.iter().filter(|(_, o, _)| *o == P1).count();
    assert_eq!((mine, theirs), (1, 1), "one from each graveyard: {back:?}");
    assert!(
        back.iter().all(|(_, _, c)| *c == P0),
        "under your control: {back:?}"
    );
}

const JHOIRA_WEATHERLIGHT_CORSAIR: &str = "Whenever Jhoira enters or attacks, target opponent reveals cards from the top of their library until they reveal a historic permanent card. You put that card onto the battlefield under your control and lose life equal to that permanent's mana value. That player puts the rest of the revealed cards on the bottom of their library in a random order. (Artifacts, legendaries, and Sagas are historic.)";

/// CR 119.3: Jhoira's controller takes the historic permanent and loses life
/// equal to its mana value; the opponent who revealed it loses nothing.
#[test]
fn jhoira_controller_loses_life_equal_to_the_taken_permanent() {
    use engine::game::ability_utils::build_resolved_from_def_with_targets;
    use engine::game::effects::resolve_ability_chain;
    use engine::types::ability::TargetRef;
    use engine::types::card_type::CoreType;
    use engine::types::mana::ManaCost;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let jhoira = scenario
        .add_creature_from_oracle(
            P0,
            "Jhoira, Weatherlight Corsair",
            3,
            3,
            JHOIRA_WEATHERLIGHT_CORSAIR,
        )
        .id();
    scenario.with_library_top(P1, &["Plain Card"]);
    let relic = scenario.add_card_to_library_top(P1, "Three Relic");
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&relic).unwrap();
        obj.card_types.core_types.push(CoreType::Artifact);
        obj.base_card_types = obj.card_types.clone();
        obj.mana_cost = ManaCost::Cost {
            shards: vec![],
            generic: 3,
        };
    }
    let life = |r: &engine::game::scenario::GameRunner, p: usize| r.state().players[p].life;
    let (mine, theirs) = (life(&runner, 0), life(&runner, 1));

    let trigger = runner.state().objects[&jhoira].trigger_definitions[0]
        .definition
        .execute
        .as_deref()
        .cloned()
        .expect("trigger body");
    let ability =
        build_resolved_from_def_with_targets(&trigger, jhoira, P0, vec![TargetRef::Player(P1)]);
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &ability, &mut events, 0).expect("resolve trigger");

    let relic_obj = &runner.state().objects[&relic];
    assert_eq!(
        (relic_obj.zone, relic_obj.controller),
        (Zone::Battlefield, P0)
    );
    assert_eq!(life(&runner, 0), mine - 3, "Jhoira's controller loses 3");
    assert_eq!(life(&runner, 1), theirs, "the opponent loses nothing");
}

const ELSPETH_CHAPTER_TWO: &str =
    "Noncreature spells your opponents cast cost {2} more to cast until your next turn.";

/// CR 601.2f: Elspeth Conquers Death chapter II raises the cost of the
/// opponents' noncreature spells by {2}; their creature spells and the
/// controller's own spells are untouched.
#[test]
fn elspeth_conquers_death_chapter_two_taxes_opponent_noncreature_spells() {
    use engine::game::ability_utils::build_resolved_from_def_with_targets;
    use engine::game::casting::display_spell_cost;
    use engine::game::effects::resolve_ability_chain;
    use engine::types::mana::ManaCost;

    let one = || ManaCost::Cost {
        shards: vec![],
        generic: 1,
    };
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    // The chapter II line, read as the body of a spell (the Saga shell is
    // the chapter trigger; the clause under test is the same).
    let saga = scenario
        .add_spell_to_hand_from_oracle(P0, "Elspeth Conquers Death", false, ELSPETH_CHAPTER_TWO)
        .id();
    let their_instant = scenario
        .add_spell_to_hand_from_oracle(P1, "Their Instant", true, "Draw a card.")
        .with_mana_cost(one())
        .id();
    let their_creature = scenario
        .add_creature_to_hand_from_oracle(P1, "Their Bear", 2, 2, "")
        .with_mana_cost(one())
        .id();
    let my_instant = scenario
        .add_spell_to_hand_from_oracle(P0, "My Instant", true, "Draw a card.")
        .with_mana_cost(one())
        .id();
    let mut runner = scenario.build();

    let chapter = runner.state().objects[&saga]
        .abilities
        .first()
        .cloned()
        .expect("chapter II");
    let ability = build_resolved_from_def_with_targets(&chapter, saga, P0, vec![]);
    let mut events = Vec::new();
    resolve_ability_chain(runner.state_mut(), &ability, &mut events, 0)
        .expect("resolve chapter II");

    let generic = |r: &engine::game::scenario::GameRunner, p, id| match display_spell_cost(
        r.state(),
        p,
        id,
    ) {
        Some(ManaCost::Cost { generic, .. }) => generic,
        other => panic!("{other:?}"),
    };
    assert_eq!(
        generic(&runner, P1, their_instant),
        3,
        "opponent's instant costs {{2}} more"
    );
    assert_eq!(
        generic(&runner, P1, their_creature),
        1,
        "creature spells are untouched"
    );
    assert_eq!(
        generic(&runner, P0, my_instant),
        1,
        "your own spells are untouched"
    );
}

/// Answer every pending prompt with the first legal action until priority.
fn answer_prompts(runner: &mut engine::game::scenario::GameRunner) {
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let Some(action) = actions.into_iter().next() else {
            break;
        };
        runner.act(action).expect("answer the prompt");
    }
}

const HALL_OF_ECHOES_LINE: &str =
    "The \"legend rule\" doesn't apply to permanents you control this turn.";

/// Two copies of one legend after `line` resolves: how many stay?
fn twin_legends_after(line: &str) -> usize {
    use engine::types::card_type::Supertype;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Hall of Echoes", false, line)
        .id();
    let first = scenario.add_creature(P0, "Twin Legend", 2, 2).id();
    let second = scenario.add_creature(P0, "Twin Legend", 2, 2).id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).resolve();
    for id in [first, second] {
        let object = runner.state_mut().objects.get_mut(&id).unwrap();
        object.card_types.supertypes.push(Supertype::Legendary);
        object.base_card_types = object.card_types.clone();
    }
    // CR 704.3: the state-based actions, as any priority pass runs them.
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
    answer_prompts(&mut runner);
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Twin Legend")
        .count()
}

/// CR 704.5j + CR 611.2a: Hall of Echoes turns the legend rule off for the
/// controller's permanents for the rest of the turn.
#[test]
fn hall_of_echoes_turns_the_legend_rule_off_this_turn() {
    assert_eq!(
        twin_legends_after("You gain 2 life."),
        1,
        "control: the legend rule keeps one"
    );
    assert_eq!(
        twin_legends_after(HALL_OF_ECHOES_LINE),
        2,
        "both copies stay"
    );
}

const NECROMANTIC_SELECTION: &str = "Destroy all creatures, then return a creature card put into a graveyard this way to the battlefield under your control. It's a black Zombie in addition to its other colors and types. Exile Necromantic Selection.";

/// CR 608.2d + CR 400.7: Necromantic Selection returns ONE of the destroyed
/// creatures, under the caster's control.
#[test]
fn necromantic_selection_returns_one_destroyed_creature() {
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "Mine", 2, 2);
    scenario.add_creature(P1, "Theirs A", 4, 4);
    scenario.add_creature(P1, "Theirs B", 3, 3);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Necromantic Selection", false, NECROMANTIC_SELECTION)
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).resolve();
    answer_prompts(&mut runner);

    let back: Vec<_> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield)
        .map(|o| (o.name.clone(), o.controller))
        .collect();
    assert_eq!(back.len(), 1, "exactly one creature returns: {back:?}");
    assert_eq!(back[0].1, P0, "under your control: {back:?}");
}

const DOMRI_PLUS_ONE_LINE: &str = "Creature spells you cast this turn can't be countered.";

/// CR 101.2: after Domri's +1, the controller's creature spell can't be
/// countered this turn.
fn domri_creature_survives_a_counterspell(with_domri: bool) -> bool {
    domri_like_survives(with_domri, DOMRI_PLUS_ONE_LINE)
}

fn domri_like_survives(with_domri: bool, line: &str) -> bool {
    use engine::types::game_state::WaitingFor;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let domri = scenario
        .add_spell_to_hand_from_oracle(P0, "Domri Line", false, line)
        .id();
    let bear = scenario
        .add_creature_to_hand_from_oracle(P0, "Domri Bear", 2, 2, "")
        .id();
    let counter = scenario
        .add_spell_to_hand_from_oracle(P1, "Counter Spell", true, "Counter target spell.")
        .id();
    let mut runner = scenario.build();
    if with_domri {
        let _ = runner.cast(domri).resolve();
    }
    runner.cast(bear).commit();
    {
        let state = runner.state_mut();
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.cast(counter).target_objects(&[bear]).commit();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().objects[&bear].zone == Zone::Battlefield
}

#[test]
fn domri_plus_one_makes_creature_spells_uncounterable_this_turn() {
    assert!(
        !domri_creature_survives_a_counterspell(false),
        "control: without Domri the counterspell works"
    );
    assert!(
        domri_creature_survives_a_counterspell(true),
        "after Domri's +1 the creature spell can't be countered"
    );
}

/// CR 101.2 + CR 611.2c: Veil of Summer's "Spells you control can't be
/// countered this turn" covers a spell cast after it resolved.
#[test]
fn veil_of_summer_spells_cant_be_countered_this_turn() {
    assert!(domri_like_survives(
        true,
        "Spells you control can't be countered this turn."
    ));
}

/// The Domri effect is for CREATURE spells: an instant is still countered.
#[test]
fn domri_plus_one_leaves_noncreature_spells_counterable() {
    use engine::types::game_state::WaitingFor;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let domri = scenario
        .add_spell_to_hand_from_oracle(P0, "Domri Line", false, DOMRI_PLUS_ONE_LINE)
        .id();
    let instant = scenario
        .add_spell_to_hand_from_oracle(P0, "My Instant", true, "You gain 1 life.")
        .id();
    let counter = scenario
        .add_spell_to_hand_from_oracle(P1, "Counter Spell", true, "Counter target spell.")
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(domri).resolve();
    runner.cast(instant).commit();
    {
        let state = runner.state_mut();
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.cast(counter).target_objects(&[instant]).commit();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&instant].zone,
        Zone::Graveyard,
        "the instant was countered"
    );
    assert_eq!(
        runner.state().players[P0.0 as usize].life,
        20,
        "no life gained"
    );
}

const FORGE_ANEW_TIMING: &str =
    "During your turn, you may activate equip abilities any time you could cast an instant.";

/// Can P0 equip during combat (not a main phase) on `active`'s turn?
fn equip_offered_in_combat(with_forge: bool, active: engine::types::player::PlayerId) -> bool {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::BeginCombat);
    if with_forge {
        scenario.add_enchantment_from_oracle(P0, "Forge Anew", FORGE_ANEW_TIMING);
    }
    let blade = scenario
        .add_artifact_from_oracle(P0, "Test Blade", "Equip {0}")
        .with_subtypes(vec!["Equipment"])
        .id();
    scenario.add_creature(P0, "Bear", 2, 2);
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = active;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == blade))
}

/// CR 702.6a + CR 505.1: Forge Anew lets its controller equip at instant speed
/// during their own turn only.
#[test]
fn forge_anew_equips_at_instant_speed_on_your_turn() {
    assert!(
        !equip_offered_in_combat(false, P0),
        "control: equip is sorcery-speed"
    );
    assert!(
        equip_offered_in_combat(true, P0),
        "your turn: equip in combat"
    );
    assert!(
        !equip_offered_in_combat(true, P1),
        "not during an opponent's turn"
    );
}

const WINDING_CONSTRICTOR_PLAYER: &str = "If you would get one or more counters, you get that many plus one of each of those kinds of counters instead.";

/// CR 122.1 + CR 614.1a: Winding Constrictor's second ability adds one more of
/// each kind of counter YOU get; counters on your creatures and the
/// opponent's counters are untouched by it.
#[test]
fn winding_constrictor_gives_you_one_more_counter() {
    use engine::types::counter::CounterType;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Winding Constrictor", WINDING_CONSTRICTOR_PLAYER);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let energy = scenario
        .add_spell_to_hand_from_oracle(P0, "Energy", true, "You get {E}{E}.")
        .id();
    let poison = scenario
        .add_spell_to_hand_from_oracle(P0, "Poison", true, "Each opponent gets a poison counter.")
        .id();
    let grow = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Grow",
            true,
            "Put a +1/+1 counter on target creature you control.",
        )
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(energy).resolve();
    let _ = runner.cast(poison).resolve();
    runner.cast(grow).target_objects(&[bear]).commit();
    runner.advance_until_stack_empty();

    assert_eq!(
        runner.state().players[P0.0 as usize].energy,
        3,
        "two plus one"
    );
    assert_eq!(
        runner.state().players[P1.0 as usize].poison_counters,
        1,
        "the opponent's counters are not yours"
    );
    assert_eq!(
        runner.state().objects[&bear]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        1,
        "counters on a permanent are the first ability's, not this one's"
    );
}

const SEASON_DESTROY_MODE: &str =
    "Choose artifact or enchantment. Destroy all permanents of the chosen type.";

/// CR 205.2a + CR 608.2c: Season of Gathering's {P}{P} mode destroys the
/// permanents of the CHOSEN card type only.
#[test]
fn season_of_gathering_destroys_only_the_chosen_card_type() {
    use engine::types::card_type::CoreType;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Season of Gathering", false, SEASON_DESTROY_MODE)
        .id();
    let relic = scenario
        .add_artifact_from_oracle(P1, "Relic", "{T}: You gain 1 life.")
        .id();
    let aura = scenario
        .add_enchantment_from_oracle(P1, "Glorious Anthem", "Creatures you control get +1/+1.")
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).resolve();
    for _ in 0..8 {
        if format!("{:?}", runner.state().waiting_for).starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| format!("{a:?}").contains("Artifact"))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer the prompt");
    }
    assert!(runner.state().objects[&relic]
        .card_types
        .core_types
        .contains(&CoreType::Artifact));
    assert_eq!(
        runner.state().objects[&relic].zone,
        Zone::Graveyard,
        "the chosen type (artifact) is destroyed"
    );
    assert_eq!(
        runner.state().objects[&aura].zone,
        Zone::Battlefield,
        "the other type survives"
    );
}

const PROFT_COMBAT_LINE: &str = "At the beginning of combat on your turn, if you've drawn more than one card this turn, put X +1/+1 counters on target creature you control, where X is the number of cards you've drawn this turn minus one.";

/// Counters on the creature after drawing `draws` cards, then combat.
fn proft_counters_after(draws: usize) -> u32 {
    use engine::types::counter::CounterType;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Proft's Eidetic Memory", PROFT_COMBAT_LINE);
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    scenario.with_library_top(P0, &["A", "B", "C", "D"]);
    scenario.with_library_top(P1, &["E", "F"]);
    let draw_text = match draws {
        1 => "Draw a card.",
        2 => "Draw two cards.",
        _ => "Draw three cards.",
    };
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Insight", true, draw_text)
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).resolve();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().players[P0.0 as usize].cards_drawn_this_turn as usize,
        draws,
        "reach guard: the draws happened"
    );
    runner.advance_to_phase(Phase::BeginCombat);
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.state().objects[&bear]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 603.4 + CR 121.1: Proft's Eidetic Memory triggers only after two or
/// more draws, and puts one counter fewer than the cards drawn.
#[test]
fn proft_eidetic_memory_counts_draws_minus_one() {
    assert_eq!(
        proft_counters_after(1),
        0,
        "one draw: the condition is false"
    );
    assert_eq!(proft_counters_after(2), 1, "two draws: one counter");
    assert_eq!(proft_counters_after(3), 2, "three draws: two counters");
}

const ELDER_DRAGON_WAR: &str = "Read ahead (Choose a chapter and start with that many lore counters. Add one after your draw step. Skipped chapters don't trigger. Sacrifice after III.)\nI — This Saga deals 2 damage to each creature and each opponent.\nII — Discard any number of cards, then draw that many cards.\nIII — Create a 4/4 red Dragon creature token with flying.";

/// CR 714.3a + CR 702.155a: a read-ahead Saga enters with the chosen number of
/// lore counters and only that chapter triggers.
#[test]
fn read_ahead_saga_starts_at_the_chosen_chapter() {
    use engine::types::counter::CounterType;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let saga = scenario
        .add_spell_to_hand(P0, "The Elder Dragon War", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text_with_keywords(&["Read ahead"], ELDER_DRAGON_WAR)
        .id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let mut runner = scenario.build();
    let _ = runner.cast(saga).resolve();
    for _ in 0..8 {
        if format!("{:?}", runner.state().waiting_for).starts_with("Priority") {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| format!("{a:?}").contains('3'))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer the prompt");
    }
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    let lore = runner.state().objects[&saga]
        .counters
        .get(&CounterType::Lore)
        .copied()
        .unwrap_or(0);
    let dragons = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Dragon")
        .count();
    assert!(
        lore >= 3 || runner.state().objects[&saga].zone != Zone::Battlefield,
        "lore {lore}"
    );
    assert_eq!(dragons, 1, "chapter III makes the Dragon");
    assert_eq!(
        runner.state().objects[&bear].zone,
        Zone::Battlefield,
        "chapter I was skipped: the Bear takes no damage"
    );
}

/// The face of `oracle` as the parser builds it, for the coverage checks.
fn parsed_face(
    name: &str,
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> engine::types::card::CardFace {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let keywords = vec!["Read ahead".to_string()];
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        ..Default::default()
    }
}

/// CR 714.3a: a read-ahead Saga persists its own chapter choice, so its
/// `ChosenNumber` read is no coverage gap; a `ChosenNumber` with no persisted
/// choice on the card still is.
#[test]
fn read_ahead_chosen_number_is_not_a_coverage_gap() {
    use engine::game::coverage::card_face_gaps;
    let saga = parsed_face(
        "The Elder Dragon War",
        &["Enchantment"],
        &["Saga"],
        ELDER_DRAGON_WAR,
    );
    let gaps = card_face_gaps(&saga);
    assert!(
        !gaps.iter().any(|g| g.contains("ChosenNumber")),
        "read ahead persists its number: {gaps:?}"
    );
    let unbound = parsed_face(
        "Liquid Fire",
        &["Instant"],
        &[],
        "As an additional cost to cast this spell, choose a number between 0 and 5.\nLiquid Fire deals X damage to target creature and 5 minus X damage to that creature's controller, where X is the chosen number.",
    );
    let unbound_dbg = format!("{:?}", unbound.abilities);
    if unbound_dbg.contains("ChosenNumber") && !unbound_dbg.contains("persist: true") {
        assert!(
            card_face_gaps(&unbound)
                .iter()
                .any(|g| g.contains("ChosenNumber")),
            "control: an unpersisted ChosenNumber stays a gap"
        );
    }
}

/// The Season pawprint header and Proft's "more than one card" condition no
/// longer read as coverage gaps.
#[test]
fn season_and_proft_have_no_coverage_gaps() {
    use engine::game::coverage::card_face_gaps;
    let season = "Choose up to five {P} worth of modes. You may choose the same mode more than once.\n{P} — Put a +1/+1 counter on a creature you control. It gains vigilance and trample until end of turn.\n{P}{P} — Choose artifact or enchantment. Destroy all permanents of the chosen type.\n{P}{P}{P} — Draw cards equal to the greatest power among creatures you control.";
    let proft = "When Proft's Eidetic Memory enters, draw a card.\nYou have no maximum hand size.\nAt the beginning of combat on your turn, if you've drawn more than one card this turn, put X +1/+1 counters on target creature you control, where X is the number of cards you've drawn this turn minus one.";
    for (n, t, o) in [
        ("Season of Gathering", "Sorcery", season),
        ("Proft's Eidetic Memory", "Enchantment", proft),
    ] {
        let face = parsed_face(n, &[t], &[], o);
        assert_eq!(card_face_gaps(&face), Vec::<String>::new(), "{n}");
    }
}

const TEFERIS_TIME_TWIST: &str = "Exile target permanent you control. Return that card to the battlefield under its owner's control at the beginning of the next end step. If it enters as a creature, it enters with an additional +1/+1 counter on it.";

/// +1/+1 counters on `target` after Teferi's Time Twist returns it.
fn time_twist_counters(creature: bool) -> u32 {
    use engine::types::counter::CounterType;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let target = if creature {
        scenario.add_creature(P0, "Bear", 2, 2).id()
    } else {
        scenario
            .add_artifact_from_oracle(P0, "Relic", "{T}: You gain 1 life.")
            .id()
    };
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Teferi's Time Twist", true, TEFERIS_TIME_TWIST)
        .id();
    let mut runner = scenario.build();
    runner.cast(spell).target_objects(&[target]).commit();
    runner.advance_until_stack_empty();
    runner.advance_to_end_step();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    let back = runner
        .state()
        .objects
        .values()
        .find(|o| o.zone == Zone::Battlefield && (o.name == "Bear" || o.name == "Relic"))
        .expect("the card came back");
    back.counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

/// CR 603.7 + CR 614.1c: the returned permanent enters with the counter only
/// when it is a creature.
#[test]
fn teferis_time_twist_returns_a_creature_with_a_counter() {
    assert_eq!(
        time_twist_counters(true),
        1,
        "a creature comes back with +1/+1"
    );
    assert_eq!(time_twist_counters(false), 0, "a noncreature gets nothing");
}

const KOZILEKS_UNSEALING: &str = "Whenever you cast a creature spell with mana value 4, 5, or 6, create two 0/1 colorless Eldrazi Spawn creature tokens with \"Sacrifice this token: Add {C}.\"";

/// `count` unrestricted colorless mana for the pool.
fn colorless_mana(count: u32) -> Vec<engine::types::mana::ManaUnit> {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaPipId, ManaType, ManaUnit};
    (0..count)
        .map(|i| ManaUnit {
            color: ManaType::Colorless,
            source_id: ObjectId(9_000 + u64::from(i)),
            pip_id: ManaPipId(0),
            supertype: None,
            source_could_produce_two_or_more_colors: false,
            restrictions: vec![],
            grants: vec![],
            expiry: None,
        })
        .collect()
}

fn spawns_after_casting(mana_value: u32) -> usize {
    use engine::types::mana::ManaCost;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Kozilek's Unsealing", KOZILEKS_UNSEALING);
    let creature = scenario
        .add_creature_to_hand_from_oracle(P0, "Big One", 4, 4, "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: mana_value,
        })
        .id();
    scenario.with_mana_pool(P0, colorless_mana(mana_value));
    let mut runner = scenario.build();
    let _ = runner.cast(creature).resolve();
    runner.advance_until_stack_empty();
    assert!(
        runner.state().objects[&creature].zone == Zone::Battlefield,
        "reach guard: the creature resolved"
    );
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Eldrazi Spawn")
        .count()
}

/// CR 202.3 + CR 603.2: Kozilek's Unsealing triggers for mana value 4, 5 and 6,
/// not for 3 or 7.
#[test]
fn kozilek_unsealing_triggers_on_each_listed_mana_value() {
    assert_eq!(spawns_after_casting(3), 0, "mana value 3: no trigger");
    assert_eq!(spawns_after_casting(4), 2, "mana value 4");
    assert_eq!(spawns_after_casting(5), 2, "mana value 5 (was missed)");
    assert_eq!(spawns_after_casting(6), 2, "mana value 6 (was missed)");
    assert_eq!(spawns_after_casting(7), 0, "mana value 7: no trigger");
}

/// Can a {1} creature be paid with one mana that only casts devoid spells?
fn devoid_mana_casts(devoid: bool) -> bool {
    use engine::types::identifiers::ObjectId;
    use engine::types::keywords::KeywordKind;
    use engine::types::mana::{ManaCost, ManaPipId, ManaRestriction, ManaType, ManaUnit};
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = {
        let mut builder = scenario.add_creature_to_hand_from_oracle(P0, "Scion", 1, 1, "");
        builder.with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 1,
        });
        if devoid {
            builder.with_keyword(Keyword::Devoid);
        }
        builder.id()
    };
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit {
            color: ManaType::Red,
            source_id: ObjectId(9_999),
            pip_id: ManaPipId(0),
            supertype: None,
            source_could_produce_two_or_more_colors: true,
            restrictions: vec![ManaRestriction::OnlyForSpellWithKeywordKind(
                KeywordKind::Devoid,
            )],
            grants: vec![],
            expiry: None,
        }],
    );
    let mut runner = scenario.build();
    let _ = runner.cast(creature).try_resolve();
    runner.state().objects[&creature].zone == Zone::Battlefield
}

/// CR 106.6 + CR 702.114a: Corrupted Crossroads' colored mana pays for a spell
/// with devoid and for nothing else.
#[test]
fn corrupted_crossroads_mana_casts_only_devoid_spells() {
    assert!(devoid_mana_casts(true), "a devoid spell can use the mana");
    assert!(!devoid_mana_casts(false), "a spell without devoid can't");
}

const GYOME_END_STEP: &str = "At the beginning of your end step, create a number of Food tokens equal to the number of nontoken creatures you had enter the battlefield under your control this turn.";

fn gyome_food_after(nontoken_creatures: usize, tokens: bool) -> usize {
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Gyome, Master Chef", 5, 3, GYOME_END_STEP);
    let creatures: Vec<_> = (0..nontoken_creatures)
        .map(|i| {
            scenario
                .add_creature_to_hand_from_oracle(P0, &format!("Bear {i}"), 2, 2, "")
                .id()
        })
        .collect();
    let token_spell = tokens.then(|| {
        scenario
            .add_spell_to_hand_from_oracle(
                P0,
                "Raise the Alarm",
                true,
                "Create two 1/1 white Soldier creature tokens.",
            )
            .id()
    });
    let mut runner = scenario.build();
    for creature in creatures {
        let _ = runner.cast(creature).free_cast().resolve();
        runner.advance_until_stack_empty();
    }
    if let Some(spell) = token_spell {
        let _ = runner.cast(spell).free_cast().resolve();
        runner.advance_until_stack_empty();
    }
    runner.advance_to_end_step();
    if format!("{:?}", runner.state().waiting_for).starts_with("DeclareAttackers") {
        runner.declare_attackers(&[]).expect("no attack");
        runner.advance_to_end_step();
    }
    assert_eq!(
        runner.state().phase,
        Phase::End,
        "reach guard: the end step"
    );
    runner.advance_until_stack_empty();
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Food")
        .count()
}

/// CR 608.2i + CR 111.1: Gyome makes one Food per NONTOKEN creature that
/// entered under your control this turn.
#[test]
fn gyome_makes_food_for_each_nontoken_creature_that_entered() {
    assert_eq!(gyome_food_after(0, false), 0, "nothing entered");
    assert_eq!(gyome_food_after(2, false), 2, "two creatures entered");
    assert_eq!(
        gyome_food_after(1, true),
        1,
        "the two Soldier tokens don't count"
    );
}

const TYPHOID_MARY: &str = "Whenever Typhoid Mary attacks, choose one at random. If you discarded a card this turn, you choose one instead.\n• Mary — Create a Treasure token.\n• Typhoid Mary — Draw a card.\n• Bloody Mary — Each opponent loses 2 life and you gain 2 life.";

/// After Typhoid Mary attacks, is the controller asked which mode?
fn typhoid_mary_asks_for_the_mode(discarded: bool) -> bool {
    use engine::game::combat::AttackTarget;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mary = scenario
        .add_creature_from_oracle(P0, "Typhoid Mary, Fractured", 4, 3, TYPHOID_MARY)
        .id();
    let rummage = discarded.then(|| {
        scenario.add_card_to_hand(P0, "Spare Card");
        scenario
            .add_spell_to_hand_from_oracle(P0, "Rummage", false, "Discard a card.")
            .id()
    });
    let mut runner = scenario.build();
    if let Some(spell) = rummage {
        let _ = runner.cast(spell).free_cast().resolve();
        answer_prompts(&mut runner);
        runner.advance_until_stack_empty();
        assert_eq!(
            runner
                .state()
                .cards_discarded_this_turn_by_player
                .get(&P0)
                .copied()
                .unwrap_or(0),
            1,
            "reach guard: the card was discarded"
        );
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(mary, AttackTarget::Player(P1))])
        .expect("declare the attacker");
    format!("{:?}", runner.state().waiting_for).starts_with("AbilityModeChoice")
}

/// CR 700.2: without a discard the game picks Typhoid Mary's mode at random;
/// after a discard her controller chooses it.
#[test]
fn typhoid_mary_lets_you_choose_after_a_discard() {
    assert!(
        !typhoid_mary_asks_for_the_mode(false),
        "no discard: the mode is random"
    );
    assert!(
        typhoid_mary_asks_for_the_mode(true),
        "after a discard you choose the mode"
    );
}

/// The coverage gaps the deck screen would show for `oracle`, parse warnings
/// included (the swallow detectors report through them).
fn lote8_gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &[], &types, &[]);
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    };
    engine::game::coverage::card_face_gaps(&face)
}

/// Three lote-8 cards no longer carry a coverage gap; Gyome keeps v0.145's.
#[test]
fn lote8_cards_have_no_coverage_gaps() {
    let crossroads = "{T}: Add {C}.\n{T}, Pay 1 life: Add one mana of any color. Spend this mana only to cast a spell with devoid.";
    for (name, types, oracle) in [
        (
            "Kozilek's Unsealing",
            &["Enchantment"][..],
            KOZILEKS_UNSEALING,
        ),
        ("Corrupted Crossroads", &["Land"][..], crossroads),
        ("Typhoid Mary, Fractured", &["Creature"][..], TYPHOID_MARY),
    ] {
        assert_eq!(
            lote8_gaps(name, types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
    // Fork: v0.145 withholds coverage for an entry-ledger count that reads token
    // identity (CR 611.3c: a final instruction may record pre-layer types), so
    // Gyome is flagged again even though the count below plays right.
    assert_eq!(
        lote8_gaps("Gyome, Master Chef", &["Creature"], GYOME_END_STEP),
        vec!["ResolverFeature:quantity_ref:BattlefieldEntriesThisTurn".to_string()]
    );
}

// ---------------------------------------------------------------------------
// Lotes 9 e 10 (11/12/2026)
// ---------------------------------------------------------------------------

const STARFALL_INVOCATION: &str = "Gift a card (You may promise an opponent a gift as you cast this spell. If you do, they draw a card before its other effects.)\nDestroy all creatures. If the gift was promised, return a creature card put into your graveyard this way to the battlefield under your control.";

/// Creatures on the battlefield after Starfall Invocation, with or without the gift.
fn starfall_battlefield(promise: bool) -> Vec<(String, engine::types::player::PlayerId)> {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "Mine", 2, 2);
    scenario.add_creature(P1, "Theirs", 4, 4);
    scenario.with_library_top(P1, &["Gift Card"]);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Starfall Invocation", false, STARFALL_INVOCATION)
        .id();
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Starfall Invocation");
    for _ in 0..100 {
        match &runner.state().waiting_for {
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay");
            }
            WaitingFor::OptionalCostChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalCost {
                        index: usize::from(!promise),
                    })
                    .expect("gift decision");
            }
            WaitingFor::ChooseGiftRecipient { candidates, .. } => {
                let opponent = candidates[0];
                runner
                    .act(GameAction::ChooseGiftRecipient { opponent })
                    .expect("gift recipient");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("resolve");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .find(|a| {
                        !matches!(
                            a,
                            GameAction::ChooseTarget {
                                target: Some(TargetRef::Player(_))
                            }
                        )
                    })
                    .expect("a legal answer");
                runner.act(action).expect("answer the prompt");
            }
        }
    }
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield)
        .map(|o| (o.name.clone(), o.controller))
        .collect()
}

/// CR 702.174 + CR 608.2c: with the gift promised, Starfall Invocation returns
/// one of YOUR destroyed creatures; without it, nothing comes back.
#[test]
fn starfall_invocation_returns_your_creature_when_the_gift_was_promised() {
    assert!(
        starfall_battlefield(false).is_empty(),
        "control: without the gift every creature stays destroyed"
    );
    assert_eq!(
        starfall_battlefield(true),
        vec![("Mine".to_string(), P0)],
        "only your own creature card can come back"
    );
}

const GRIMOIRE_OF_THE_DEAD: &str = "{T}: Put all creature cards from all graveyards onto the battlefield under your control. They're black Zombies in addition to their other colors and types.";

/// CR 205.1b + CR 105.3: the creatures Grimoire of the Dead puts onto the
/// battlefield are black Zombies; a creature already on the battlefield isn't.
#[test]
fn grimoire_of_the_dead_makes_the_returned_creatures_black_zombies() {
    use engine::types::mana::ManaColor;
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let grimoire = scenario
        .add_artifact_from_oracle(P0, "Grimoire of the Dead", GRIMOIRE_OF_THE_DEAD)
        .id();
    let bystander = scenario.add_creature(P0, "Bystander", 2, 2).id();
    let mine = scenario.add_creature_to_graveyard(P0, "Mine", 2, 2).id();
    let theirs = scenario.add_creature_to_graveyard(P1, "Theirs", 3, 3).id();
    let mut runner = scenario.build();
    runner.activate(grimoire, 0).resolve();

    let state = runner.state();
    for id in [mine, theirs] {
        let obj = &state.objects[&id];
        assert_eq!(obj.zone, Zone::Battlefield, "{} returns", obj.name);
        assert_eq!(obj.controller, P0, "{} under your control", obj.name);
        assert!(
            obj.card_types.subtypes.iter().any(|s| s == "Zombie"),
            "{} is a Zombie: {:?}",
            obj.name,
            obj.card_types
        );
        assert!(
            obj.color.contains(&ManaColor::Black),
            "{} is black",
            obj.name
        );
    }
    assert!(
        !state.objects[&bystander]
            .card_types
            .subtypes
            .iter()
            .any(|s| s == "Zombie"),
        "control: a creature that didn't return is unchanged"
    );
}

const SOULLESS_JAILER_CAST_LINE: &str =
    "Players can't cast noncreature spells from graveyards or exile.";

/// Can P0 cast the flashback card in their graveyard?
fn flashback_castable(jailer: bool, creature: bool) -> bool {
    use engine::types::actions::GameAction;
    use engine::types::keywords::FlashbackCost;
    use engine::types::mana::ManaCost;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    if jailer {
        scenario.add_artifact_from_oracle(P1, "Soulless Jailer", SOULLESS_JAILER_CAST_LINE);
    }
    let card = if creature {
        let mut b = scenario.add_creature_to_graveyard(P0, "Flashback Beast", 2, 2);
        b.with_keyword(Keyword::Flashback(FlashbackCost::Mana(ManaCost::zero())));
        b.id()
    } else {
        let mut b = scenario.add_spell_to_graveyard(P0, "Flashback Insight", true);
        b.from_oracle_text("You gain 1 life.");
        b.with_keyword(Keyword::Flashback(FlashbackCost::Mana(ManaCost::zero())));
        b.id()
    };
    let runner = scenario.build();
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == card))
}

/// CR 601.3 + CR 101.2: Soulless Jailer stops a noncreature spell from a
/// graveyard and leaves a creature spell alone.
#[test]
fn soulless_jailer_stops_only_noncreature_spells_from_graveyards() {
    assert!(
        flashback_castable(false, false),
        "control: without the Jailer the flashback instant is castable"
    );
    assert!(
        !flashback_castable(true, false),
        "the Jailer stops the noncreature spell"
    );
    assert!(
        flashback_castable(true, true),
        "the Jailer leaves a creature spell castable"
    );
}

const VENDILION_CLIQUE: &str = "When Vendilion Clique enters, look at target player's hand. You may choose a nonland card from it. If you do, that player reveals the chosen card, puts it on the bottom of their library, then draws a card.";

/// P1's hand and library bottom after the Clique, choosing or not.
fn clique_after(choose: bool) -> (Vec<String>, Option<String>) {
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let clique = scenario
        .add_creature_to_hand_from_oracle(P0, "Vendilion Clique", 3, 1, VENDILION_CLIQUE)
        .id();
    scenario.add_spell_to_hand(P1, "Answer", true);
    scenario.with_library_top(P1, &["Fresh Card", "Old Bottom"]);
    let mut runner = scenario.build();
    let _ = runner
        .cast(clique)
        .free_cast()
        .target_player(P1)
        .try_resolve();
    if let engine::types::game_state::WaitingFor::RevealChoice { cards, .. } =
        &runner.state().waiting_for
    {
        let cards = if choose { cards.clone() } else { vec![] };
        runner
            .act(engine::types::actions::GameAction::SelectCards { cards })
            .expect("choose from the revealed hand");
    } else {
        panic!("reach guard: the Clique shows the hand");
    }
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    let state = runner.state();
    let hand = state.players[P1.0 as usize]
        .hand
        .iter()
        .map(|id| state.objects[id].name.clone())
        .collect();
    let bottom = state.players[P1.0 as usize]
        .library
        .last()
        .map(|id| state.objects[id].name.clone());
    let _ = Zone::Library;
    (hand, bottom)
}

/// CR 701.20a + CR 608.2c: Vendilion Clique's chosen card goes to the bottom
/// of its owner's library and that player draws a replacement.
#[test]
fn vendilion_clique_bottoms_the_chosen_card_and_its_owner_draws() {
    let (hand, _) = clique_after(false);
    assert_eq!(
        hand,
        vec!["Answer".to_string()],
        "control: declining changes nothing"
    );
    let (hand, bottom) = clique_after(true);
    assert_eq!(
        hand,
        vec!["Fresh Card".to_string()],
        "the owner draws a card"
    );
    assert_eq!(
        bottom.as_deref(),
        Some("Answer"),
        "the chosen card is on the bottom"
    );
}

const GOBLIN_WELDER: &str = "{T}: Choose target artifact a player controls and target artifact card in that player's graveyard. If both targets are still legal as this ability resolves, that player simultaneously sacrifices the artifact and returns the artifact card to the battlefield.";

/// Zones of the battlefield artifact and the graveyard artifact after the
/// Welder resolves; `break_target` exiles the graveyard target in response.
fn welder_after(break_target: bool) -> (engine::types::zones::Zone, engine::types::zones::Zone) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let welder = scenario
        .add_creature_from_oracle(P0, "Goblin Welder", 1, 1, GOBLIN_WELDER)
        .id();
    let rusty = scenario
        .add_artifact_from_oracle(P1, "Rusty Relic", "")
        .id();
    let old = scenario.add_artifact_to_graveyard(P1, "Old Relic").id();
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: welder,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activate the Welder");
    let mut picks = vec![rusty, old].into_iter();
    for _ in 0..10 {
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                let pick = picks.next().expect("one pick per slot");
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(pick)),
                    })
                    .expect("choose the target");
            }
            _ => break,
        }
    }
    assert_eq!(
        runner.state().stack.len(),
        1,
        "reach guard: the ability is on the stack"
    );
    if break_target {
        engine::game::zones::move_to_zone(runner.state_mut(), old, Zone::Exile, &mut Vec::new());
    }
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    let state = runner.state();
    (state.objects[&rusty].zone, state.objects[&old].zone)
}

/// CR 101.1 + CR 608.2b: Goblin Welder swaps the two artifacts — and does
/// nothing at all when one of its targets became illegal.
#[test]
fn goblin_welder_swaps_only_when_both_targets_are_legal() {
    use engine::types::zones::Zone;
    assert_eq!(
        welder_after(false),
        (Zone::Graveyard, Zone::Battlefield),
        "the artifacts trade places"
    );
    assert_eq!(
        welder_after(true),
        (Zone::Battlefield, Zone::Exile),
        "one illegal target: the battlefield artifact is not sacrificed"
    );
}

const CREATIVE_TECHNIQUE: &str = "Shuffle your library, then reveal cards from the top of it until you reveal a nonland card. Exile that card and put the rest on the bottom of your library in a random order. You may cast the exiled card without paying its mana cost.";

/// CR 701.20a: Creative Technique reveals until a nonland card and exiles it
/// (here declining the free cast); the lands go to the bottom.
#[test]
fn creative_technique_exiles_the_first_nonland_card() {
    use engine::types::zones::Zone;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Creative Technique", false, CREATIVE_TECHNIQUE)
        .id();
    let lands: Vec<_> = (0..3)
        .map(|i| {
            scenario
                .add_land_to_library_top(P0, &format!("Land {i}"))
                .id()
        })
        .collect();
    let bolt = scenario
        .add_spell_to_library_top(P0, "Lone Spell", true)
        .id();
    let mut runner = scenario.build();
    let _ = runner
        .cast(spell)
        .free_cast()
        .decline_optional()
        .try_resolve();
    answer_prompts(&mut runner);
    let state = runner.state();
    assert_eq!(
        state.objects[&bolt].zone,
        Zone::Exile,
        "the nonland card is exiled"
    );
    for land in lands {
        assert_eq!(
            state.objects[&land].zone,
            Zone::Library,
            "lands stay in the library"
        );
    }
}

/// `lote8_gaps` with the card's printed keywords (Gift a card).
fn gaps_with_keywords(name: &str, keywords: &[&str], types: &[&str], oracle: &str) -> Vec<String> {
    engine::game::coverage::card_face_gaps(&face_with_keywords(name, keywords, types, oracle))
}

/// A card face built the way the card database builds it, for the coverage
/// checks above.
fn face_with_keywords(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    oracle: &str,
) -> engine::types::card::CardFace {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &[]);
    // As the card database does: printed keywords plus the ones the parser
    // pulled out of the text (a keyword line is then accounted for).
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        ..Default::default()
    }
}

/// The lotes 9-10 cards no longer carry a coverage gap.
#[test]
fn lote9_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Starfall Invocation",
            &["Gift"],
            &["Sorcery"],
            STARFALL_INVOCATION
        ),
        Vec::<String>::new(),
        "Starfall Invocation"
    );
    for (name, types, oracle) in [
        (
            "Grimoire of the Dead",
            &["Artifact"][..],
            GRIMOIRE_OF_THE_DEAD,
        ),
        (
            "Soulless Jailer",
            &["Artifact"][..],
            SOULLESS_JAILER_CAST_LINE,
        ),
        ("Vendilion Clique", &["Creature"][..], VENDILION_CLIQUE),
        ("Goblin Welder", &["Creature"][..], GOBLIN_WELDER),
        ("Creative Technique", &["Sorcery"][..], CREATIVE_TECHNIQUE),
    ] {
        assert_eq!(
            lote8_gaps(name, types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

// ---------------------------------------------------------------------------
// Lotes 11 a 13 (11/12/2026)
// ---------------------------------------------------------------------------

/// Pass priority and answer prompts (accepting every "you may") until the
/// end step or until a player is out of the game.
fn drive_accepting(runner: &mut engine::game::scenario::GameRunner) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..120 {
        let state = runner.state();
        if state.players.iter().any(|p| p.is_eliminated) || state.phase == Phase::End {
            break;
        }
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => match engine::ai_support::legal_actions(state).into_iter().next() {
                Some(action) => action,
                None => break,
            },
        };
        if runner.act(action).is_err() {
            break;
        }
    }
}

const ATEMSIS_TRIGGER: &str = "Whenever Atemsis deals damage to an opponent, you may reveal \
your hand. If cards with at least six different mana values are revealed this way, that player \
loses the game.";

/// Does the opponent lose after Atemsis connects with `values` in hand?
fn atemsis_opponent_loses(values: &[u32]) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let atemsis = scenario
        .add_creature_from_oracle(P0, "Atemsis", 4, 4, ATEMSIS_TRIGGER)
        .id();
    for (k, mv) in values.iter().enumerate() {
        scenario
            .add_spell_to_hand(P0, &format!("Card {k}"), false)
            .with_mana_cost(ManaCost::generic(*mv));
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(atemsis, AttackTarget::Player(P1))])
        .expect("declare the attacker");
    drive_accepting(&mut runner);
    runner.state().players[P1.0 as usize].is_eliminated
}

/// CR 202.3: Atemsis takes the game only when the revealed hand shows six
/// different mana values (it used to end the game on any reveal).
#[test]
fn atemsis_needs_six_different_mana_values() {
    assert!(
        !atemsis_opponent_loses(&[0, 1, 2, 3, 4, 4]),
        "control: five different mana values do not end the game"
    );
    assert!(
        atemsis_opponent_loses(&[0, 1, 2, 3, 4, 5]),
        "six different mana values end the game"
    );
}

const AETHER_REVOLT_LINE: &str = "Revolt — As long as a permanent left the battlefield under \
your control this turn, if a source you control would deal noncombat damage to an opponent or a \
permanent an opponent controls, it deals that much damage plus 2 instead.";

/// P1's life after a 2-damage Shock, with or without a permanent having left
/// P0's battlefield first.
fn aether_revolt_shock(revolt: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    // The real name: a stand-in named "Revolt …" would read the ability word
    // "Revolt —" as a reference to the card's own name.
    scenario.add_creature_from_oracle(P0, "Aether Revolt", 0, 1, AETHER_REVOLT_LINE);
    let fodder = scenario
        .add_creature_from_oracle(
            P0,
            "Fodder",
            1,
            1,
            "Sacrifice this creature: You gain 1 life.",
        )
        .id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    let mut runner = scenario.build();
    if revolt {
        let _ = runner.activate(fodder, 0).resolve();
    }
    let _ = runner.cast(shock).free_cast().target_player(P1).resolve();
    runner.state().players[P1.0 as usize].life
}

/// CR 614.1a + CR 700.4: the +2 applies only with revolt on.
#[test]
fn aether_revolt_adds_two_only_with_revolt() {
    assert_eq!(
        aether_revolt_shock(false),
        18,
        "control: no revolt, 2 damage"
    );
    assert_eq!(aether_revolt_shock(true), 16, "revolt: 2 plus 2");
}

const TRISKAIDEKAPHOBIA_MODE: &str =
    "Each player with exactly 13 life loses the game, then each player gains 1 life.";

/// (P1 eliminated, P0 life) after the mode resolves with P1 at `p1_life`.
fn triskaidekaphobia_with(p1_life: i32) -> (bool, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_life(P1, p1_life);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Phobia", false, TRISKAIDEKAPHOBIA_MODE)
        .id();
    let mut runner = scenario.build();
    let _ = runner.cast(spell).free_cast().resolve();
    let state = runner.state();
    (
        state.players[P1.0 as usize].is_eliminated,
        state.players[P0.0 as usize].life,
    )
}

/// CR 119.1: only a player at exactly 13 life loses.
#[test]
fn triskaidekaphobia_takes_only_the_player_at_thirteen() {
    assert_eq!(
        triskaidekaphobia_with(14),
        (false, 21),
        "control: 14 life is safe and everyone gains 1"
    );
    assert!(triskaidekaphobia_with(13).0, "13 life loses the game");
}

const KOTHOPHED_TRIGGER: &str = "Whenever a permanent owned by another player is put into a \
graveyard from the battlefield, you draw a card and you lose 1 life.";

/// (P0 hand size change, P0 life) after `owner`'s creature is destroyed.
fn kothophed_after_destroying(owner: engine::types::player::PlayerId) -> (usize, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Kothophed", 7, 7, KOTHOPHED_TRIGGER);
    let victim = scenario.add_creature(owner, "Victim", 2, 2).id();
    let doom = scenario
        .add_spell_to_hand_from_oracle(P0, "Doom", true, "Destroy target creature.")
        .id();
    scenario.with_library_top(P0, &["Drawn"]);
    let mut runner = scenario.build();
    let before = runner.state().players[P0.0 as usize].hand.len();
    let _ = runner
        .cast(doom)
        .free_cast()
        .target_object(victim)
        .resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        state.players[P0.0 as usize].hand.len() + 1 - before,
        state.players[P0.0 as usize].life,
    )
}

/// CR 108.3: Kothophed draws for a permanent another player owns, not for
/// its controller's own.
#[test]
fn kothophed_draws_only_for_permanents_owned_by_another_player() {
    assert_eq!(
        kothophed_after_destroying(P0),
        (0, 20),
        "control: your own creature dying does nothing"
    );
    assert_eq!(
        kothophed_after_destroying(P1),
        (1, 19),
        "the opponent's creature: draw a card and lose 1 life"
    );
}

const ROBE_OF_THE_ARCHMAGI: &str = "Equip Shaman, Warlock, or Wizard {1}";

/// CR 702.6a: the typed equip costs {1}; the type list is not cost text.
#[test]
fn robe_of_the_archmagi_typed_equip_costs_one() {
    use engine::types::ability::AbilityCost;
    let face = face_with_keywords(
        "Robe of the Archmagi",
        &[],
        &["Artifact"],
        ROBE_OF_THE_ARCHMAGI,
    );
    let equip = face
        .abilities
        .iter()
        .find(|ability| ability.description.as_deref() == Some(ROBE_OF_THE_ARCHMAGI))
        .expect("the typed equip ability");
    assert!(
        matches!(
            &equip.cost,
            Some(AbilityCost::Mana { cost }) if cost.mana_value() == 1
        ),
        "{:?}",
        equip.cost
    );
}

const CRAWLING_INFESTATION_TRIGGER: &str = "Whenever one or more creature cards are put into \
your graveyard from anywhere during your turn, create a 1/1 green Insect creature token. This \
ability triggers only once each turn.";

/// Insects P0 has after sacrificing a creature on its own turn or on P1's.
fn crawling_infestation_insects(own_turn: bool) -> usize {
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Infestation", 0, 1, CRAWLING_INFESTATION_TRIGGER);
    let fodder = scenario
        .add_creature_from_oracle(
            P0,
            "Fodder",
            1,
            1,
            "Sacrifice this creature: You gain 1 life.",
        )
        .id();
    let mut runner = scenario.build();
    if !own_turn {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P0;
        state.waiting_for = WaitingFor::Priority { player: P0 };
    }
    let _ = runner.activate(fodder, 0).resolve();
    runner.advance_until_stack_empty();
    runner
        .battlefield_names()
        .iter()
        .filter(|name| name.contains("Insect"))
        .count()
}

/// CR 603.2 + CR 603.4: the Insect comes only during its controller's turn.
#[test]
fn crawling_infestation_triggers_only_during_your_turn() {
    assert_eq!(
        crawling_infestation_insects(false),
        0,
        "control: on the opponent's turn nothing happens"
    );
    assert_eq!(
        crawling_infestation_insects(true),
        1,
        "on your turn: an Insect"
    );
}

/// The lotes 11-13 cards no longer carry a coverage gap.
#[test]
fn lote11_cards_have_no_coverage_gaps() {
    for (name, types, oracle) in [
        ("Atemsis, All-Seeing", &["Creature"][..], ATEMSIS_TRIGGER),
        ("Aether Revolt", &["Enchantment"][..], AETHER_REVOLT_LINE),
        (
            "Kothophed, Soul Hoarder",
            &["Creature"][..],
            KOTHOPHED_TRIGGER,
        ),
        (
            "Robe of the Archmagi",
            &["Artifact"][..],
            ROBE_OF_THE_ARCHMAGI,
        ),
        (
            "Crawling Infestation",
            &["Enchantment"][..],
            CRAWLING_INFESTATION_TRIGGER,
        ),
    ] {
        assert_eq!(
            gaps_with_keywords(name, &[], types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

// ---- Grupo de 5 a 9 decks (11/12/2026) ----

/// (P1 life, P1 graveyard size) after `line` resolves targeting P1.
fn drain_and_mill(line: &str) -> (i32, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Drain Test", false, line)
        .id();
    scenario.with_library_top(P1, &["Top A", "Top B"]);
    let mut runner = scenario.build();
    let _ = runner.cast(spell).free_cast().target_player(P1).resolve();
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        state.players[P1.0 as usize].life,
        state.players[P1.0 as usize].graveyard.len(),
    )
}

/// CR 701.17a + CR 608.2c: Krydle of Baldur's Gate — "that player loses 1
/// life and mills a card" is two instructions; the mill used to be dropped.
#[test]
fn krydle_player_loses_life_and_mills_a_card() {
    assert_eq!(
        drain_and_mill("Target player loses 1 life."),
        (19, 0),
        "control: life loss alone mills nothing"
    );
    assert_eq!(
        drain_and_mill("Target player loses 1 life and mills a card."),
        (19, 1),
        "the mill conjunct resolves too"
    );
}

const REQUIEM_GRANTED_TRIGGER: &str =
    "Whenever this creature is dealt damage, you draw that many cards and lose that much life.";

/// (P0 cards drawn, P0 life) after a 2-damage spell hits the Requiem creature
/// (`at_creature`) or the opponent.
fn requiem_after_shock(at_creature: bool) -> (usize, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario
        .add_creature_from_oracle(P0, "Requiem Host", 2, 5, REQUIEM_GRANTED_TRIGGER)
        .id();
    let shock = scenario
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "Shock deals 2 damage to any target.")
        .id();
    scenario.with_library_top(P0, &["Draw A", "Draw B", "Draw C"]);
    let mut runner = scenario.build();
    let before = runner.state().players[P0.0 as usize].hand.len();
    let cast = runner.cast(shock).free_cast();
    let _ = if at_creature {
        cast.target_object(host).resolve()
    } else {
        cast.target_player(P1).resolve()
    };
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        state.players[P0.0 as usize].hand.len() + 1 - before,
        state.players[P0.0 as usize].life,
    )
}

/// CR 119.3 + CR 120.3: Requiem Monolith's granted trigger draws that many
/// cards AND loses that much life — the life loss used to be swallowed.
#[test]
fn requiem_monolith_draws_and_loses_that_much() {
    assert_eq!(
        requiem_after_shock(false),
        (0, 20),
        "control: damage elsewhere does nothing"
    );
    assert_eq!(
        requiem_after_shock(true),
        (2, 18),
        "2 damage: draw two, lose two"
    );
}

/// (P1 rad, P1 poison) after `line` resolves targeting P1, starting at 3 rad
/// and 2 poison.
fn rad_after(line: &str) -> (u32, u32) {
    use engine::types::player::PlayerCounterKind;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "RadAway", false, line)
        .id();
    let mut runner = scenario.build();
    {
        let player = &mut runner.state_mut().players[P1.0 as usize];
        player.add_player_counters(&PlayerCounterKind::Rad, 3);
        player.add_player_counters(&PlayerCounterKind::Poison, 2);
    }
    let _ = runner.cast(spell).free_cast().target_player(P1).resolve();
    runner.advance_until_stack_empty();
    let player = &runner.state().players[P1.0 as usize];
    (
        player.player_counter(&PlayerCounterKind::Rad),
        player.player_counter(&PlayerCounterKind::Poison),
    )
}

/// CR 122.1: Survivor's Med Kit — "Target player loses all rad counters"
/// removes every rad counter and only rad counters.
#[test]
fn survivors_med_kit_removes_only_rad_counters() {
    assert_eq!(
        rad_after("Target player gains 1 life."),
        (3, 2),
        "control: counters stay"
    );
    assert_eq!(
        rad_after("Target player loses all rad counters."),
        (0, 2),
        "every rad counter leaves, poison stays"
    );
}

const KRYDLE_TRIGGER: &str = "Whenever Krydle deals combat damage to a player, that player \
loses 1 life and mills a card, then you gain 1 life and scry 1.";
const REQUIEM_MONOLITH: &str = "{T}: Until end of turn, target creature gains \"Whenever this \
creature is dealt damage, you draw that many cards and lose that much life.\" That creature's \
controller may have this artifact deal 1 damage to it. Activate only as a sorcery.";
const MED_KIT_RADAWAY: &str = "Target player loses all rad counters.";

#[test]
fn grupo_5_9_cards_have_no_coverage_gaps() {
    for (name, types, oracle) in [
        ("Krydle of Baldur's Gate", &["Creature"][..], KRYDLE_TRIGGER),
        ("Requiem Monolith", &["Artifact"][..], REQUIEM_MONOLITH),
        ("Survivor's Med Kit", &["Sorcery"][..], MED_KIT_RADAWAY),
    ] {
        assert_eq!(
            gaps_with_keywords(name, &[], types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

// ---- Grupo de 2 a 4 decks (11/12/2026) ----

/// Cards drawn by "Draw a card if you control an enchanted creature." with a
/// creature you control that does (`enchanted`) or doesn't carry an Aura.
fn concord_draws(enchanted: bool) -> usize {
    use engine::game::game_object::AttachTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P0, "Host", 2, 2).id();
    let aura = scenario
        .add_creature(P0, "Pacifism Stand-in", 0, 0)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["enchant"], "Enchant creature")
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Concord Mode",
            false,
            "Draw a card if you control an enchanted creature.",
        )
        .id();
    scenario.with_library_top(P0, &["Drawn"]);
    let mut runner = scenario.build();
    if enchanted {
        runner
            .state_mut()
            .objects
            .get_mut(&aura)
            .unwrap()
            .attached_to = Some(AttachTarget::Object(host));
        runner
            .state_mut()
            .objects
            .get_mut(&host)
            .unwrap()
            .attachments
            .push(aura);
        runner.state_mut().layers_dirty.mark_full();
    }
    let before = runner.state().players[P0.0 as usize].hand.len();
    let _ = runner.cast(spell).free_cast().resolve();
    runner.advance_until_stack_empty();
    runner.state().players[P0.0 as usize].hand.len() + 1 - before
}

/// CR 303.4: Concord with the Kami / Lord Skitter's Blessing — "if you control
/// an enchanted creature" checks for a creature with an Aura attached.
#[test]
fn concord_with_the_kami_draws_only_with_an_enchanted_creature() {
    assert_eq!(
        concord_draws(false),
        0,
        "control: no Aura attached, no draw"
    );
    assert_eq!(concord_draws(true), 1, "an enchanted creature: draw");
}

const CONCORD_WITH_THE_KAMI: &str = "At the beginning of your end step, choose one or more \u{2014}
\u{2022} Put a +1/+1 counter on target creature with a counter on it.
\u{2022} Draw a card if you control an enchanted creature.
\u{2022} Create a 1/1 colorless Spirit creature token if you control an equipped creature.";
const LORD_SKITTERS_BLESSING_UPKEEP: &str = "At the beginning of your draw step, if you control \
an enchanted creature, you lose 1 life and you draw an additional card.";

#[test]
fn grupo_2_4_cards_have_no_coverage_gaps() {
    for (name, types, oracle) in [
        (
            "Concord with the Kami",
            &["Enchantment"][..],
            CONCORD_WITH_THE_KAMI,
        ),
        (
            "Lord Skitter's Blessing",
            &["Enchantment"][..],
            LORD_SKITTERS_BLESSING_UPKEEP,
        ),
    ] {
        assert_eq!(
            gaps_with_keywords(name, &[], types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

// ---- Grupo de 1 deck (11/12/2026) ----

/// (P1 life, P1 hand size) after `line` resolves targeting P1, who holds one card.
fn drain_and_discard(line: &str) -> (i32, usize) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Descent Test", false, line)
        .id();
    scenario.add_spell_to_hand_from_oracle(P1, "Held Card", false, "Draw a card.");
    let mut runner = scenario.build();
    let _ = runner.cast(spell).free_cast().target_player(P1).resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let state = runner.state();
    (
        state.players[P1.0 as usize].life,
        state.players[P1.0 as usize].hand.len(),
    )
}

/// CR 701.9a + CR 608.2c: Gibbering Descent — "that player loses 1 life and
/// discards a card" is two instructions; the discard used to be dropped.
#[test]
fn gibbering_descent_player_loses_life_and_discards() {
    assert_eq!(
        drain_and_discard("Target player loses 1 life."),
        (19, 1),
        "control: life loss alone keeps the card"
    );
    assert_eq!(
        drain_and_discard("Target player loses 1 life and discards a card."),
        (19, 0),
        "the discard conjunct resolves too"
    );
}

// ---- Cartas em 10+ decks, segunda passada (11/12/2026) ----

/// Cards P1 drew after countering P0's creature spell of `mana_value` with
/// "Counter target spell. If that spell's mana value was 3 or less, draw a card."
fn reject_imperfection_draws(mana_value: u32) -> usize {
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bear = scenario
        .add_creature_to_hand_from_oracle(P0, "Costed Bear", 2, 2, "")
        .with_mana_cost(ManaCost::generic(mana_value))
        .id();
    scenario.with_mana_pool(P0, colorless_mana(mana_value));
    let counter = scenario
        .add_spell_to_hand_from_oracle(
            P1,
            "Reject Stand-in",
            true,
            "Counter target spell. If that spell's mana value was 3 or less, draw a card.",
        )
        .id();
    scenario.with_library_top(P1, &["Drawn"]);
    let mut runner = scenario.build();
    runner.cast(bear).commit();
    {
        let state = runner.state_mut();
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let before = runner.state().players[P1.0 as usize].hand.len();
    runner
        .cast(counter)
        .free_cast()
        .target_objects(&[bear])
        .commit();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    runner.state().players[P1.0 as usize].hand.len() + 1 - before
}

/// CR 608.2c + CR 400.7: Reject Imperfection — the rider reads the countered
/// spell's mana value; it used to fire every time.
#[test]
fn reject_imperfection_rider_needs_mana_value_three_or_less() {
    assert_eq!(
        reject_imperfection_draws(5),
        0,
        "control: mana value 5, no rider"
    );
    assert_eq!(
        reject_imperfection_draws(2),
        1,
        "mana value 2: the rider fires"
    );
}

/// Cards P0 drew after destroying P1's creature of `mana_value` with
/// "Destroy target creature. If that permanent's mana value was 3 or less, draw a card."
fn carnivorous_canopy_draws(mana_value: u32) -> usize {
    use engine::types::mana::ManaCost;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario
        .add_creature(P1, "Costed Victim", 2, 2)
        .with_mana_cost(ManaCost::generic(mana_value))
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Canopy Stand-in",
            true,
            "Destroy target creature. If that permanent's mana value was 3 or less, draw a card.",
        )
        .id();
    scenario.with_library_top(P0, &["Drawn"]);
    let mut runner = scenario.build();
    let before = runner.state().players[P0.0 as usize].hand.len();
    let _ = runner
        .cast(spell)
        .free_cast()
        .target_object(victim)
        .resolve();
    runner.advance_until_stack_empty();
    runner.state().players[P0.0 as usize].hand.len() + 1 - before
}

/// CR 608.2c + CR 400.7: Carnivorous Canopy — the rider reads the destroyed
/// permanent's last known mana value.
#[test]
fn carnivorous_canopy_rider_needs_mana_value_three_or_less() {
    assert_eq!(
        carnivorous_canopy_draws(5),
        0,
        "control: mana value 5, no rider"
    );
    assert_eq!(
        carnivorous_canopy_draws(3),
        1,
        "mana value 3: the rider fires"
    );
}

/// Borg tokens created when a nontoken artifact enters with `quest_counters`
/// already on Conquest Mission.
fn conquest_tokens(quest_counters: u32) -> usize {
    conquest_tokens_with(quest_counters, CONQUEST_MISSION)
}

fn conquest_tokens_with(quest_counters: u32, text: &str) -> usize {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mission = scenario
        .add_enchantment_from_oracle(P0, "Conquest Mission", text)
        .id();
    let relic = scenario
        .add_spell_to_hand_from_oracle(P0, "Relic", false, "")
        .as_artifact()
        .id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&mission)
        .unwrap()
        .counters
        .insert(CounterType::Generic("quest".into()), quest_counters);
    let _ = runner.cast(relic).free_cast().resolve();
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&mission].counters[&CounterType::Generic("quest".into())],
        quest_counters + 1,
        "reach guard: the quest counter is still put on, every time"
    );
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.is_token && o.name.contains("Borg"))
        .count()
}

const CONQUEST_MISSION: &str = "Whenever a nontoken artifact you control enters, put a quest \
counter on this enchantment. Create a 1/1 colorless Borg artifact creature token. If this \
enchantment has six or more quest counters on it, create two of those tokens instead.";

/// CR 614.6 + CR 111.1: Conquest Mission — "create two of those tokens instead"
/// copies the token the instruction replaces.
#[test]
fn conquest_mission_creates_two_borgs_at_six_quest_counters() {
    assert_eq!(
        conquest_tokens(0),
        1,
        "control: one quest counter, one Borg"
    );
    assert_eq!(
        conquest_tokens(5),
        2,
        "the sixth quest counter: two Borgs instead"
    );
}

const HOARDERS_GREED: &str = "You lose 2 life and draw two cards, then clash with an opponent. \
If you win, repeat this process.";
const URSINE_MONSTROSITY: &str = "At the beginning of combat on your turn, mill a card and \
choose an opponent at random. This creature attacks that player this combat if able.";

/// CR 608.2c: Ursine Monstrosity's "mill a card and choose an opponent at
/// random" is two instructions (its pump line is a separate gap).
#[test]
fn ursine_monstrosity_mills_then_chooses_at_random() {
    assert_eq!(
        gaps_with_keywords("Ursine Monstrosity", &[], &["Creature"], URSINE_MONSTROSITY),
        Vec::<String>::new()
    );
}
const REJECT_IMPERFECTION: &str =
    "Counter target spell. If that spell's mana value was 3 or less, proliferate.";
const CARNIVOROUS_CANOPY: &str = "Destroy target artifact, enchantment, or creature with \
flying. If that permanent's mana value was 3 or less, proliferate.";

#[test]
fn dez_mais_segunda_passada_cards_have_no_coverage_gaps() {
    for (name, types, oracle) in [
        ("Hoarder's Greed", &["Sorcery"][..], HOARDERS_GREED),
        ("Conquest Mission", &["Enchantment"][..], CONQUEST_MISSION),
        ("Reject Imperfection", &["Instant"][..], REJECT_IMPERFECTION),
        ("Carnivorous Canopy", &["Instant"][..], CARNIVOROUS_CANOPY),
    ] {
        assert_eq!(
            gaps_with_keywords(name, &[], types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

/// Draws Chain Assassination's controller makes after killing a fresh bear,
/// with `earlier_deaths` creatures already dead this turn.
fn chain_assassination_draws(earlier_deaths: usize) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let victim = scenario.add_creature(P1, "Chain Victim", 2, 2).id();
    let early: Vec<_> = (0..earlier_deaths)
        .map(|i| {
            scenario
                .add_creature(P1, &format!("Early Victim {i}"), 1, 1)
                .id()
        })
        .collect();
    let murders: Vec<_> = early
        .iter()
        .enumerate()
        .map(|(i, _)| {
            scenario
                .add_spell_to_hand_from_oracle(
                    P0,
                    &format!("Plain Murder {i}"),
                    true,
                    "Destroy target creature.",
                )
                .id()
        })
        .collect();
    let chain = scenario
        .add_spell_to_hand_from_oracle(P0, "Chain Assassination", true, CHAIN_ASSASSINATION)
        .id();
    scenario.with_library_top(P0, &["Drawn A", "Drawn B"]);
    let mut runner = scenario.build();
    for (murder, target) in murders.iter().zip(&early) {
        runner
            .cast(*murder)
            .free_cast()
            .target_objects(&[*target])
            .commit();
        runner.advance_until_stack_empty();
    }
    let before = runner.state().players[P0.0 as usize].hand.len();
    runner
        .cast(chain)
        .free_cast()
        .target_objects(&[victim])
        .commit();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&victim].zone,
        engine::types::zones::Zone::Graveyard,
        "reach guard: the target dies"
    );
    runner.state().players[P0.0 as usize].hand.len() + 1 - before
}

const CHAIN_ASSASSINATION: &str =
    "Destroy target creature. If another creature died this turn, draw a card.";

/// CR 700.4 + CR 608.2c: Chain Assassination — "another" excludes the target it
/// just destroyed. It used to draw every time.
#[test]
fn chain_assassination_draws_only_if_another_creature_died() {
    assert_eq!(
        chain_assassination_draws(0),
        0,
        "control: only the target died"
    );
    assert_eq!(
        chain_assassination_draws(1),
        1,
        "another creature died earlier"
    );
}

/// Toughness of an opponent's 3/3 and whether their 2/2 survives Phyresis
/// Outbreak, with `poison` counters on that opponent before it resolves.
fn phyresis_outbreak_after(poison: u32) -> (i32, bool, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let big = scenario.add_creature(P1, "Opponent Three", 3, 3).id();
    let small = scenario.add_creature(P1, "Opponent Two", 2, 2).id();
    let mine = scenario.add_creature(P0, "My Three", 3, 3).id();
    let outbreak = scenario
        .add_spell_to_hand_from_oracle(P0, "Phyresis Outbreak", false, PHYRESIS_OUTBREAK)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().players[P1.0 as usize].poison_counters = poison;
    runner.cast(outbreak).free_cast().commit();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let state = runner.state();
    assert_eq!(state.players[P1.0 as usize].poison_counters, poison + 1);
    (
        state.objects[&big].toughness.unwrap_or(0),
        state.objects[&small].zone == engine::types::zones::Zone::Battlefield,
        state.objects[&mine].toughness.unwrap_or(0),
    )
}

const PHYRESIS_OUTBREAK: &str = "Each opponent gets a poison counter. Then each creature your \
opponents control gets -1/-1 until end of turn for each poison counter its controller has.";

/// CR 608.2h + CR 122.1: Phyresis Outbreak shrinks each opponent creature by
/// its controller's poison count (after the new counter). It used to be -1/-1.
#[test]
fn phyresis_outbreak_scales_with_the_controllers_poison() {
    assert_eq!(
        phyresis_outbreak_after(0),
        (2, true, 3),
        "control: 1 poison → -1/-1"
    );
    assert_eq!(
        phyresis_outbreak_after(1),
        (1, false, 3),
        "2 poison → -2/-2"
    );
}

const PERCH_PROTECTION: &str = "Gift an extra turn (You may promise an opponent a gift as you \
cast this spell. If you do, they take an extra turn after this one.)\nCreate four 2/2 blue Bird \
creature tokens with flying. If the gift was promised, all permanents you control phase out, and until your next turn, your life \
total can't change and you gain protection from everything.";

/// Answers every prompt until the stack is empty, promising the gift or not.
fn resolve_with_gift(runner: &mut engine::game::scenario::GameRunner, promise: bool) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..100 {
        match &runner.state().waiting_for {
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay");
            }
            WaitingFor::OptionalCostChoice { .. } => {
                runner
                    .act(GameAction::DecideOptionalCost {
                        index: usize::from(!promise),
                    })
                    .expect("gift decision");
            }
            WaitingFor::ChooseGiftRecipient { candidates, .. } => {
                let opponent = candidates[0];
                runner
                    .act(GameAction::ChooseGiftRecipient { opponent })
                    .expect("gift recipient");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("resolve");
            }
            _ => {
                let action = engine::ai_support::legal_actions(runner.state())
                    .into_iter()
                    .next()
                    .expect("a legal answer");
                runner.act(action).expect("answer the prompt");
            }
        }
    }
}

/// P1 casts "Each opponent loses 3 life." now; returns P0's life change.
fn opponent_drain(
    runner: &mut engine::game::scenario::GameRunner,
    drain: engine::types::identifiers::ObjectId,
) -> i32 {
    use engine::types::game_state::WaitingFor;
    {
        let state = runner.state_mut();
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let before = runner.state().players[P0.0 as usize].life;
    runner.cast(drain).free_cast().commit();
    runner.advance_until_stack_empty();
    runner.state().players[P0.0 as usize].life - before
}

/// (P0's creature phased out right after Perch Protection, P0 life change from
/// an opponent's drain while protected, the same drain on P0's next turn).
fn perch_protection_after(promise: bool) -> (bool, i32, i32) {
    use engine::types::actions::GameAction;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let perch = scenario
        .add_spell_to_hand_from_oracle(P0, "Perch Protection", false, PERCH_PROTECTION)
        .with_mana_cost(engine::types::mana::ManaCost::generic(0))
        .id();
    let drain_now = scenario
        .add_spell_to_hand_from_oracle(P1, "Drain Now", true, "Each opponent loses 3 life.")
        .id();
    let drain_later = scenario
        .add_spell_to_hand_from_oracle(P1, "Drain Later", true, "Each opponent loses 3 life.")
        .id();
    let filler = [
        "Filler A", "Filler B", "Filler C", "Filler D", "Filler E", "Filler F",
    ];
    scenario.with_library_top(P0, &filler);
    scenario.with_library_top(P1, &filler);
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&perch].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: perch,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("cast Perch Protection");
    resolve_with_gift(&mut runner, promise);
    let phased = runner.state().objects[&mine].is_phased_out();
    let protected = opponent_drain(&mut runner, drain_now);
    // Walk to P0's next turn (the gift's extra turn for P1 comes first).
    let start = runner.state().turn_number;
    for _ in 0..400 {
        let state = runner.state();
        if state.active_player == P0
            && state.turn_number > start
            && state.phase == Phase::PreCombatMain
        {
            break;
        }
        if !runner.state().stack.is_empty()
            || !matches!(
                runner.state().waiting_for,
                engine::types::game_state::WaitingFor::Priority { .. }
            )
        {
            let action = engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("no answer for {:?}", runner.state().waiting_for));
            runner.act(action).expect("answer");
            continue;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(
        runner.state().active_player,
        P0,
        "reach guard: P0's next turn"
    );
    let later = opponent_drain(&mut runner, drain_later);
    (phased, protected, later)
}

/// CR 702.26 + CR 611.2a + CR 702.174: Perch Protection with the gift phases
/// your permanents out and locks your life total until YOUR next turn. The
/// phase-out and the duration used to be lost.
#[test]
fn perch_protection_with_the_gift_lasts_until_your_next_turn() {
    assert_eq!(
        perch_protection_after(false),
        (false, -3, -3),
        "control: no gift, nothing changes"
    );
    assert_eq!(
        perch_protection_after(true),
        (true, 0, -3),
        "gift: phased out, life locked, then back on your next turn"
    );
}

const THUNDERMANE_DRAGON: &str = "Flying\nYou may look at the top card of your library any \
time.\nYou may cast creature spells with power 4 or greater from the top of your library. If you \
cast a creature spell this way, it gains haste until end of turn.";

/// Whether a 5/5 has haste after resolving, cast from the library top (with
/// Thundermane Dragon out) or from the hand.
fn thundermane_haste(from_library: bool) -> bool {
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Thundermane Dragon", 4, 4, THUNDERMANE_DRAGON);
    let big = scenario
        .add_creature_to_hand_from_oracle(P0, "Big Five", 5, 5, "")
        .with_mana_cost(engine::types::mana::ManaCost::generic(5))
        .id();
    scenario.with_mana_pool(P0, colorless_mana(5));
    let mut runner = scenario.build();
    if from_library {
        let state = runner.state_mut();
        let player = &mut state.players[P0.0 as usize];
        player.hand.retain(|&id| id != big);
        player.library.insert(0, big);
        state.objects.get_mut(&big).unwrap().zone = Zone::Library;
    }
    runner.cast(big).commit();
    runner.advance_until_stack_empty();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let object = &runner.state().objects[&big];
    assert_eq!(
        object.zone,
        Zone::Battlefield,
        "reach guard: the 5/5 resolved"
    );
    object.keywords.contains(&Keyword::Haste)
}

/// CR 601.2 + CR 702.10: Thundermane Dragon — a creature cast from the top of
/// the library with its permission gains haste; one cast from hand does not.
/// The haste rider used to be lost.
#[test]
fn thundermane_dragon_gives_haste_to_what_it_casts() {
    assert!(
        !thundermane_haste(false),
        "control: cast from hand, no haste"
    );
    assert!(
        thundermane_haste(true),
        "cast from the top of the library: haste"
    );
}

const CHAIN_ASSASSINATION_FULL: &str = "Freerunning {1}{B} (You may cast this spell for its \
freerunning cost if you dealt combat damage to a player this turn with an Assassin or \
commander.)\nDestroy target creature. If another creature died this turn, draw a card.";

/// The four cards whose rider used to be dropped with no runtime effect now
/// parse with no coverage gap (each has its own runtime test above).
#[test]
fn erros_calados_cards_have_no_coverage_gaps() {
    for (name, keywords, types, oracle) in [
        (
            "Chain Assassination",
            &["Freerunning"][..],
            &["Instant"][..],
            CHAIN_ASSASSINATION_FULL,
        ),
        (
            "Phyresis Outbreak",
            &[][..],
            &["Sorcery"][..],
            PHYRESIS_OUTBREAK,
        ),
        (
            "Perch Protection",
            &["Gift"][..],
            &["Instant"][..],
            PERCH_PROTECTION,
        ),
        (
            "Thundermane Dragon",
            &["Flying"][..],
            &["Creature"][..],
            THUNDERMANE_DRAGON,
        ),
    ] {
        assert_eq!(
            gaps_with_keywords(name, keywords, types, oracle),
            Vec::<String>::new(),
            "{name}"
        );
    }
}

const LILIANA_OF_THE_VEIL: &str = "[+1]: Each player discards a card.\n[\u{2212}2]: Target player \
sacrifices a creature.\n[\u{2212}6]: Separate all permanents target player controls into two piles. \
That player sacrifices all permanents in the pile of their choice.";

/// CR 700.3 + CR 115.1: Liliana of the Veil's −6 — YOU separate the target
/// player's permanents, THAT player chooses, and the chosen pile is sacrificed.
/// The ability used to do nothing.
#[test]
fn liliana_of_the_veil_ultimate_separates_the_targets_permanents() {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{PileSide, WaitingFor};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let liliana = scenario
        .add_planeswalker_from_oracle(P0, "Liliana of the Veil", "Liliana", 7, LILIANA_OF_THE_VEIL)
        .id();
    let kept = scenario.add_creature(P1, "Kept Bear", 2, 2).id();
    let lost_a = scenario.add_creature(P1, "Lost Wolf", 3, 3).id();
    let lost_b = scenario.add_creature(P1, "Lost Elk", 3, 3).id();
    let mine = scenario.add_creature(P0, "My Bear", 2, 2).id();
    let mut runner = scenario.build();
    let outcome = runner.activate(liliana, 2).target_players(&[P1]).resolve();
    match outcome.final_waiting_for() {
        WaitingFor::SeparatePilesPartition {
            player, eligible, ..
        } => {
            assert_eq!(*player, P0, "the controller separates");
            assert_eq!(eligible.len(), 3, "only the target player's permanents");
            assert!(
                !eligible.contains(&mine),
                "control: your own permanents stay out"
            );
        }
        other => panic!("expected SeparatePilesPartition, got {other:?}"),
    }
    runner
        .act(GameAction::SubmitPilePartition { pile_a: vec![kept] })
        .expect("partition accepted");
    match &runner.state().waiting_for {
        WaitingFor::SeparatePilesChoice { player, .. } => {
            assert_eq!(*player, P1, "the target player chooses");
        }
        other => panic!("expected SeparatePilesChoice, got {other:?}"),
    }
    runner
        .act(GameAction::ChoosePile { pile: PileSide::B })
        .expect("pile choice accepted");
    let battlefield = &runner.state().battlefield;
    assert!(battlefield.contains(&kept), "the other pile stays");
    assert!(
        !battlefield.contains(&lost_a) && !battlefield.contains(&lost_b),
        "the chosen pile is sacrificed"
    );
    assert!(
        battlefield.contains(&mine),
        "control: your bear is untouched"
    );
}

/// Florian, Voldaren Scion: "the total amount of life your opponents lost this
/// turn" (no "have") is the look-at count.
#[test]
fn florian_reads_life_your_opponents_lost_this_turn() {
    assert_eq!(
        gaps_with_keywords(
            "Florian, Voldaren Scion",
            &["First strike"],
            &["Creature"],
            "First strike\nAt the beginning of each of your postcombat main phases, look at the top X \
cards of your library, where X is the total amount of life your opponents lost this turn. Exile one \
of those cards and put the rest on the bottom of your library in a random order. You may play the \
exiled card this turn."
        ),
        Vec::<String>::new()
    );
}

const SQUEE_DUBIOUS_MONARCH: &str = "Haste\nWhenever Squee attacks, create a 1/1 red Goblin \
creature token that's tapped and attacking.\nYou may cast this card from your graveyard by paying \
{3}{R} and exiling four other cards from your graveyard rather than paying its mana cost.";

/// (castable from the graveyard, on the battlefield after casting, other
/// graveyard cards left) with `others` other cards in the graveyard.
fn squee_from_graveyard(others: usize) -> (bool, bool, usize) {
    use engine::types::actions::GameAction;
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let squee = {
        let mut b = scenario.add_creature_to_graveyard(P0, "Squee, Dubious Monarch", 2, 2);
        b.from_oracle_text_with_keywords(&["Haste"], SQUEE_DUBIOUS_MONARCH);
        b.id()
    };
    for n in 0..others {
        scenario.add_creature_to_graveyard(P0, &format!("Fodder {n}"), 1, 1);
    }
    let mut pool = vec![ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![])];
    for _ in 0..3 {
        pool.push(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    }
    scenario.with_mana_pool(P0, pool);
    let mut runner = scenario.build();
    let Some(cast) = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == squee))
    else {
        return (false, false, others);
    };
    runner.act(cast).expect("cast Squee from the graveyard");
    for _ in 0..40 {
        if runner.state().battlefield.contains(&squee) {
            break;
        }
        let action = if runner.state().stack.is_empty()
            && matches!(
                runner.state().waiting_for,
                engine::types::game_state::WaitingFor::Priority { .. }
            ) {
            break;
        } else if matches!(
            runner.state().waiting_for,
            engine::types::game_state::WaitingFor::Priority { .. }
        ) {
            GameAction::PassPriority
        } else {
            engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .next()
                .unwrap_or_else(|| panic!("no answer for {:?}", runner.state().waiting_for))
        };
        runner.act(action).expect("answer");
    }
    let left = runner
        .state()
        .players
        .iter()
        .find(|p| p.id == P0)
        .unwrap()
        .graveyard
        .len();
    (true, runner.state().battlefield.contains(&squee), left)
}

/// CR 702.138a: Squee, Dubious Monarch prints escape's definition without the
/// keyword. It used to be an unread line: the card never left the graveyard.
#[test]
fn squee_dubious_monarch_escapes_from_the_graveyard() {
    assert_eq!(
        squee_from_graveyard(3),
        (false, false, 3),
        "control: three other cards can't pay the exile"
    );
    assert_eq!(
        squee_from_graveyard(5),
        (true, true, 1),
        "four exiled, Squee on the battlefield, one card left"
    );
}

#[test]
fn squee_dubious_monarch_has_no_coverage_gaps() {
    assert_eq!(
        gaps_with_keywords(
            "Squee, Dubious Monarch",
            &["Haste"],
            &["Legendary", "Creature"],
            SQUEE_DUBIOUS_MONARCH
        ),
        Vec::<String>::new()
    );
}
