//! Relatos da mesa de 12/12/2026 (MagicFinder).

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, WaitingFor};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const NASHI: &str = "Menace, ward {1}\nWhenever Nashi attacks, exile up to one target legendary or Rat card from your graveyard and copy it. You may cast the copy. (You still pay its costs. A copy of a permanent spell becomes a token.)";

/// Nashi, Moon's Legacy (relato fec1f59b): "exile up to one target legendary or Rat
/// card from your graveyard". The type phrase read "legendary or Rat" as a legendary
/// Rat on both legs, so a plain Rat card (Rat Colony) or a nonRat legendary card was
/// never a legal target and the attack trigger did nothing. CR 205.4a: the supertype
/// and the subtype are two alternatives.
#[test]
fn nashi_targets_a_rat_card_or_a_legendary_card_in_your_graveyard() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let nashi = {
        let mut b = scenario.add_creature_from_oracle(P0, "Nashi, Moon's Legacy", 3, 2, NASHI);
        b.with_subtypes(vec!["Rat", "Shaman"]).as_legendary();
        b.id()
    };
    let rat = {
        let mut b = scenario.add_creature_to_graveyard(P0, "Rat Colony", 2, 1);
        b.with_subtypes(vec!["Rat"]);
        b.id()
    };
    let legend = {
        let mut b = scenario.add_creature_to_graveyard(P0, "Legendary Hero", 2, 2);
        b.with_subtypes(vec!["Human"]).as_legendary();
        b.id()
    };
    let bear = {
        let mut b = scenario.add_creature_to_graveyard(P0, "Plain Bear", 2, 2);
        b.with_subtypes(vec!["Bear"]);
        b.id()
    };
    let opp_rat = {
        let mut b = scenario.add_creature_to_graveyard(P1, "Opponent Rat", 1, 1);
        b.with_subtypes(vec!["Rat"]);
        b.id()
    };
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&nashi)
        .unwrap()
        .entered_battlefield_turn = Some(0);
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(nashi, AttackTarget::Player(P1))])
        .expect("Nashi attacks");

    let legal: Vec<TargetRef> = match &runner.state().waiting_for {
        WaitingFor::TriggerTargetSelection { target_slots, .. } => target_slots
            .iter()
            .flat_map(|s| s.legal_targets.clone())
            .collect(),
        other => panic!("Nashi's attack trigger must ask for its target, got {other:?}"),
    };
    assert!(
        legal.contains(&TargetRef::Object(rat)),
        "Rat card must be legal: {legal:?}"
    );
    assert!(
        legal.contains(&TargetRef::Object(legend)),
        "legendary card must be legal: {legal:?}"
    );
    assert!(
        !legal.contains(&TargetRef::Object(bear)),
        "nonRat nonlegendary card is not legal: {legal:?}"
    );
    assert!(
        !legal.contains(&TargetRef::Object(opp_rat)),
        "opponent's graveyard is not yours: {legal:?}"
    );

    runner
        .act(GameAction::SelectTargets {
            targets: vec![TargetRef::Object(rat)],
        })
        .expect("choose Rat Colony");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&rat].zone,
        Zone::Exile,
        "Rat Colony is exiled"
    );
}

const IZZET_GENERATORIUM: &str = "If you would get one or more {E}, you get that many plus one {E} instead.\n{T}: Draw a card. Activate only if you've paid or lost four or more {E} this turn.";

/// Izzet Generatorium (relato a6f7e0f1): "Activate only if you've paid or lost four or
/// more {E} this turn." The restriction did not parse and the draw could be activated
/// any time. CR 602.5b: the ability is activatable only once the tally reaches four.
#[test]
fn izzet_generatorium_draw_needs_four_energy_paid_or_lost_this_turn() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let gen = scenario
        .add_artifact_from_oracle(P0, "Izzet Generatorium", IZZET_GENERATORIUM)
        .id();
    let mut runner = scenario.build();
    let index = runner.state().objects[&gen]
        .abilities
        .iter()
        .position(|a| {
            a.description
                .as_deref()
                .is_some_and(|d| d.contains("Draw a card"))
        })
        .expect("the draw ability");

    for paid in [0u32, 3] {
        runner.state_mut().players[0].energy_paid_or_lost_this_turn = paid;
        let refused = runner.act(GameAction::ActivateAbility {
            source_id: gen,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        });
        assert!(
            refused.is_err(),
            "with {paid} energy paid the draw is refused, got {refused:?}"
        );
    }

    runner.state_mut().players[0].energy_paid_or_lost_this_turn = 4;
    runner
        .act(GameAction::ActivateAbility {
            source_id: gen,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("with four energy paid or lost the draw is allowed");
}

const NICOL_BOLAS_DRAGON_GOD: &str = "Nicol Bolas has all loyalty abilities of all other planeswalkers on the battlefield.\n[+1]: You draw a card. Each opponent exiles a card from their hand or a permanent they control.\n[−3]: Destroy target creature or planeswalker.\n[−8]: Each opponent who doesn't control a legendary creature or planeswalker loses the game.";

/// Nicol Bolas, Dragon-God +1 (relato 326ae28d): "Each opponent exiles a card from
/// their hand or a permanent they control." The tail lost both "their" and "they
/// control", so the choice ranged over ANY hand and the Bolas player could exile
/// their own cards. CR 608.2c: the opponent picks one of their own cards in hand or
/// one of their own permanents.
#[test]
fn dragon_god_plus_one_exiles_from_the_opponents_hand_or_permanents() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let bolas = scenario
        .add_planeswalker_from_oracle(
            P0,
            "Nicol Bolas, Dragon-God",
            "Bolas",
            4,
            NICOL_BOLAS_DRAGON_GOD,
        )
        .id();
    let my_card = scenario.add_creature_to_hand(P0, "My Hand Bear", 2, 2).id();
    let my_bear = scenario.add_creature(P0, "My Board Bear", 2, 2).id();
    let their_card = scenario
        .add_creature_to_hand(P1, "Their Hand Bear", 2, 2)
        .id();
    let their_bear = scenario.add_creature(P1, "Their Board Bear", 2, 2).id();
    scenario.add_land_to_library_top(P0, "Library Land");
    scenario.add_land_to_library_top(P1, "Library Land");
    let mut runner = scenario.build();
    let plus_one = runner.state().objects[&bolas]
        .abilities
        .iter()
        .position(|a| a.description.as_deref().is_some_and(|d| d.contains("+1")))
        .expect("the +1");
    let _ = runner.activate(bolas, plus_one).try_resolve();
    let waiting = format!("{:?}", runner.state().waiting_for);
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::EffectZoneChoice { player, .. } if player == P1),
        "the opponent chooses: {waiting}"
    );
    for (id, name) in [(their_card, "their hand"), (their_bear, "their permanent")] {
        assert!(
            waiting.contains(&format!("ObjectId({})", id.0)),
            "{name} must be offered: {waiting}"
        );
    }
    for (id, name) in [(my_card, "my hand"), (my_bear, "my permanent")] {
        assert!(
            !waiting.contains(&format!("ObjectId({})", id.0)),
            "{name} must not be offered: {waiting}"
        );
    }
    runner
        .act(GameAction::SelectCards {
            cards: vec![their_bear],
        })
        .expect("the opponent exiles their permanent");
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().objects[&their_bear].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&their_card].zone, Zone::Hand);
    assert_eq!(runner.state().objects[&my_card].zone, Zone::Hand);
}

const CASE_OF_THE_LOCKED_HOTHOUSE: &str = "You may play an additional land on each of your turns.\nTo solve — You control seven or more lands. (If unsolved, solve at the beginning of your end step.)\nSolved — You may look at the top card of your library any time, and you may play lands and cast creature and enchantment spells from the top of your library.";

/// Case of the Locked Hothouse (relato 33589f22): the "Solved —" line kept only "you
/// may look at the top card" (the play/cast permission was dropped) and that static
/// worked from the moment the Case entered. CR 719.3c: the Solved abilities function
/// only while the Case is solved; once solved, a creature on top can be cast.
#[test]
fn locked_hothouse_solved_lets_you_cast_creatures_from_the_top_only_when_solved() {
    use engine::game::casting::spell_objects_available_to_cast;
    use engine::game::game_object::CaseState;
    use engine::types::ability::{SolveCondition, StaticCondition};
    use engine::types::card_type::CoreType;
    use engine::types::identifiers::CardId;
    use engine::types::statics::StaticMode;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let case = {
        let mut b = scenario.add_enchantment_from_oracle(
            P0,
            "Case of the Locked Hothouse",
            CASE_OF_THE_LOCKED_HOTHOUSE,
        );
        b.with_subtypes(vec!["Case"]);
        b.id()
    };
    let mut runner = scenario.build();

    let statics: Vec<_> = runner.state().objects[&case]
        .static_definitions
        .as_slice()
        .to_vec();
    let permission = statics
        .iter()
        .find(|s| matches!(s.mode, StaticMode::TopOfLibraryCastPermission { .. }))
        .unwrap_or_else(|| panic!("the play/cast-from-top permission must parse: {statics:?}"));
    assert_eq!(
        permission.condition,
        Some(StaticCondition::SourceCaseSolved)
    );
    let additional_land = statics
        .iter()
        .find(|s| matches!(s.mode, StaticMode::MayPlayAdditionalLand))
        .expect("additional land static");
    assert_eq!(
        additional_land.condition, None,
        "the unsolved ability is not gated"
    );

    let state = runner.state_mut();
    let top = engine::game::zones::create_object(
        state,
        CardId(9001),
        P0,
        "Top Creature".to_string(),
        Zone::Library,
    );
    state.objects.get_mut(&top).unwrap().card_types.core_types = vec![CoreType::Creature];
    let player = state.players.iter_mut().find(|p| p.id == P0).unwrap();
    player.library.retain(|id| *id != top);
    player.library.push_front(top);

    state.objects.get_mut(&case).unwrap().case_state = Some(CaseState {
        is_solved: false,
        solve_condition: SolveCondition::Condition {
            condition: StaticCondition::None,
        },
    });
    assert!(
        !spell_objects_available_to_cast(runner.state(), P0).contains(&top),
        "unsolved: the top creature is not castable"
    );
    runner
        .state_mut()
        .objects
        .get_mut(&case)
        .unwrap()
        .case_state
        .as_mut()
        .unwrap()
        .is_solved = true;
    assert!(
        spell_objects_available_to_cast(runner.state(), P0).contains(&top),
        "solved: the top creature is castable"
    );
}

const RAZORFIELD_RIPPER: &str = "Whenever this creature or equipped creature attacks, you get {E} (an energy counter), then it gets +X/+X until end of turn, where X is the amount of {E} you have.\nReconfigure—Pay {2} or {E}{E}{E}. (Pay {2} or {E}{E}{E}: Attach to target creature you control; or unattach from a creature. Reconfigure only as a sorcery. While attached, this isn't a creature.)";

/// Razorfield Ripper (relato eb004a91): "Reconfigure—Pay {2} or {E}{E}{E}." The line
/// was unimplemented, so the Equipment never attached. CR 702.151a: either cost pays
/// for the reconfigure abilities; here three energy attaches it.
#[test]
fn razorfield_ripper_reconfigures_paying_three_energy() {
    use engine::types::ability::{AbilityCost, Effect};
    use engine::types::keywords::Keyword;

    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let ripper = {
        let mut b =
            scenario.add_creature_from_oracle(P0, "Razorfield Ripper", 1, 1, RAZORFIELD_RIPPER);
        b.as_artifact_creature()
            .with_subtypes(vec!["Equipment", "Rhino"]);
        b.id()
    };
    let host = scenario.add_creature(P0, "Host Bear", 2, 2).id();
    let mut runner = scenario.build();
    let obj = &runner.state().objects[&ripper];
    assert!(
        obj.keywords
            .iter()
            .any(|k| matches!(k, Keyword::Reconfigure(_))),
        "the mana reconfigure keyword: {:?}",
        obj.keywords
    );
    let energy_attach = obj
        .abilities
        .iter()
        .position(|a| {
            matches!(a.effect.as_ref(), Effect::Attach { .. })
                && matches!(a.cost, Some(AbilityCost::PayEnergy { .. }))
        })
        .expect("the energy-cost reconfigure attach");

    runner.state_mut().players[0].energy = 3;
    let _ = runner.activate(ripper, energy_attach).try_resolve();
    assert_eq!(runner.state().players[0].energy, 0, "three energy paid");
    assert!(
        format!("{:?}", runner.state().objects[&ripper].attached_to)
            .contains(&format!("ObjectId({})", host.0)),
        "attached to the host: {:?}",
        runner.state().objects[&ripper].attached_to
    );
}
