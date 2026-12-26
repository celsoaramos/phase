//! Faixa C cobertura (mec43): cards played through the production reducer
//! with their printed Oracle text, each beside a control case.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::counter::CounterType;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Coverage gaps of the face assembled from the Oracle text.
fn gaps_with_subtypes(
    name: &str,
    keywords: &[&str],
    types: &[&str],
    subtypes: &[&str],
    oracle: &str,
) -> Vec<String> {
    let keywords: Vec<String> = keywords.iter().map(|k| k.to_string()).collect();
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let subtypes: Vec<String> = subtypes.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &keywords, &types, &subtypes);
    let mut face_keywords: Vec<Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<Keyword>().ok())
        .filter(|k| !matches!(k, Keyword::Unknown(_)))
        .collect();
    face_keywords.extend(parsed.extracted_keywords.iter().cloned());
    let mut face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords: face_keywords,
        abilities: parsed.abilities,
        triggers: parsed.triggers,
        static_abilities: parsed.statics,
        replacements: parsed.replacements,
        modal: parsed.modal,
        parse_warnings: parsed.parse_warnings,
        additional_cost: parsed.additional_cost,
        casting_restrictions: parsed.casting_restrictions,
        casting_options: parsed.casting_options,
        solve_condition: parsed.solve_condition,
        ..Default::default()
    };
    // CR 719.3a: the card database adds every Case's intrinsic end-step solve
    // trigger, which is what realizes the "To solve" line.
    face.card_type.subtypes = subtypes;
    engine::database::synthesis::synthesize_case_solve(&mut face);
    engine::game::coverage::card_face_gaps(&face)
}

fn plus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

// --- Dr. McCoy, Surly Surgeon --------------------------------------------------

const DR_MCCOY: &str = "When Dr. McCoy enters, put a +1/+1 counter on another target creature you control.\nIf another creature you control with a +1/+1 counter on it would be destroyed, instead remove all +1/+1 counters from it and all damage already dealt to it is healed.";

const DOOM_BLADE: &str = "Destroy target creature.";

struct McCoyBoard {
    runner: GameRunner,
    doom: ObjectId,
    mccoy: ObjectId,
    /// P0's 2/2 with two +1/+1 counters and one damage marked.
    patient: ObjectId,
    /// P0's 2/2 without counters.
    plain: ObjectId,
    /// P1's 2/2 with a +1/+1 counter.
    rival: ObjectId,
}

/// P0 controls Dr. McCoy (with a +1/+1 counter of its own when
/// `mccoy_countered`), a countered patient and a plain creature, and holds a
/// "Destroy target creature." instant with mana; P1 controls a countered
/// creature.
fn mccoy_board(mccoy_countered: bool) -> McCoyBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Black);
    let mccoy = sc
        .add_creature_from_oracle(P0, "Dr. McCoy, Surly Surgeon", 2, 2, DR_MCCOY)
        .id();
    let patient = sc
        .add_creature(P0, "Patient", 2, 2)
        .with_damage_marked(1)
        .id();
    let plain = sc.add_creature(P0, "Plain Bear", 2, 2).id();
    let rival = sc.add_creature(P1, "Rival Bear", 2, 2).id();
    sc.with_counter(patient, CounterType::Plus1Plus1, 2);
    sc.with_counter(rival, CounterType::Plus1Plus1, 1);
    if mccoy_countered {
        sc.with_counter(mccoy, CounterType::Plus1Plus1, 1);
    }
    let doom = sc
        .add_spell_to_hand_from_oracle(P0, "Doom Blade", true, DOOM_BLADE)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    engine::game::layers::flush_layers(runner.state_mut());
    McCoyBoard {
        runner,
        doom,
        mccoy,
        patient,
        plain,
        rival,
    }
}

fn doom(board: &mut McCoyBoard, target: ObjectId) {
    board
        .runner
        .cast(board.doom)
        .target_objects(&[target])
        .resolve();
    engine::game::layers::flush_layers(board.runner.state_mut());
}

/// CR 614.1a + CR 701.8a + CR 120.6: destroying P0's countered creature is
/// replaced — it stays on the battlefield, loses every +1/+1 counter and its
/// marked damage.
#[test]
fn dr_mccoy_replaces_destruction_of_a_countered_creature() {
    let mut board = mccoy_board(false);
    let patient = board.patient;
    doom(&mut board, patient);
    let obj = &board.runner.state().objects[&patient];
    assert_eq!(obj.zone, Zone::Battlefield, "destruction was replaced");
    assert_eq!(plus_counters(&board.runner, patient), 0);
    assert_eq!(obj.damage_marked, 0, "all damage already dealt is healed");
    assert_eq!(obj.power, Some(2));
}

/// Controls: a creature without a +1/+1 counter, an opponent's countered
/// creature, and Dr. McCoy itself ("another") are all destroyed.
#[test]
fn dr_mccoy_does_not_save_uncountered_opposing_or_itself() {
    let mut board = mccoy_board(false);
    let plain = board.plain;
    doom(&mut board, plain);
    assert_eq!(board.runner.state().objects[&plain].zone, Zone::Graveyard);

    let mut board = mccoy_board(false);
    let rival = board.rival;
    doom(&mut board, rival);
    assert_eq!(board.runner.state().objects[&rival].zone, Zone::Graveyard);

    let mut board = mccoy_board(true);
    let mccoy = board.mccoy;
    doom(&mut board, mccoy);
    assert_eq!(board.runner.state().objects[&mccoy].zone, Zone::Graveyard);
}

/// CR 704.5g + CR 614.1a: lethal damage destroys the creature as a state-based
/// action, and that destruction is replaced too: the 4/4 patient (2/2 with two
/// counters) marked with four damage survives as a 2/2 with no damage.
#[test]
fn dr_mccoy_replaces_destruction_by_lethal_damage() {
    let mut board = mccoy_board(false);
    let patient = board.patient;
    board
        .runner
        .state_mut()
        .objects
        .get_mut(&patient)
        .unwrap()
        .damage_marked = 4;
    engine::game::sba::check_state_based_actions(board.runner.state_mut(), &mut Vec::new());
    engine::game::layers::flush_layers(board.runner.state_mut());
    let obj = &board.runner.state().objects[&patient];
    assert_eq!(obj.zone, Zone::Battlefield);
    assert_eq!(obj.damage_marked, 0);
    assert_eq!(plus_counters(&board.runner, patient), 0);
}

#[test]
fn dr_mccoy_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Dr. McCoy, Surly Surgeon",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Doctor"],
        DR_MCCOY,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Sutured Ghoul ---------------------------------------------------------------

const SUTURED_GHOUL: &str = "Trample\nAs this creature enters, exile any number of creature cards from your graveyard.\nSutured Ghoul's power is equal to the total power of the exiled cards and its toughness is equal to their total toughness.";

struct GhoulBoard {
    runner: GameRunner,
    ghoul: ObjectId,
    bear: ObjectId,
    wall: ObjectId,
    rat: ObjectId,
    rival_giant: ObjectId,
}

/// Sutured Ghoul in hand with {4}{B}{B}{B}; P0's graveyard holds a 3/2, a 0/6
/// and a 1/1 creature card, P1's graveyard a 5/5.
fn ghoul_board() -> GhoulBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..7 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let ghoul = sc
        .add_creature_to_hand_from_oracle(P0, "Sutured Ghoul", 0, 0, SUTURED_GHOUL)
        .with_subtypes(vec!["Zombie"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::Black,
                ManaCostShard::Black,
                ManaCostShard::Black,
            ],
            generic: 4,
        })
        .id();
    let bear = sc.add_creature_to_graveyard(P0, "Grave Bear", 3, 2).id();
    let wall = sc.add_creature_to_graveyard(P0, "Bone Wall", 0, 6).id();
    let rat = sc.add_creature_to_graveyard(P0, "Grave Rat", 1, 1).id();
    let rival_giant = sc.add_creature_to_graveyard(P1, "Rival Giant", 5, 5).id();
    GhoulBoard {
        runner: sc.build(),
        ghoul,
        bear,
        wall,
        rat,
        rival_giant,
    }
}

fn pt(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let obj = &runner.state().objects[&id];
    (obj.power, obj.toughness)
}

/// CR 614.1c + CR 607.2b + CR 604.3: the Ghoul exiles the two chosen creature
/// cards as it enters, and its power and toughness are their totals (3+0 /
/// 2+6); the card left in the graveyard is not counted.
#[test]
fn sutured_ghoul_is_the_total_of_the_cards_it_exiled() {
    let GhoulBoard {
        mut runner,
        ghoul,
        bear,
        wall,
        rat,
        rival_giant,
    } = ghoul_board();
    let outcome = runner.cast(ghoul).effect_zone(&[bear, wall]).resolve();
    assert_eq!(outcome.zone_of(ghoul), Zone::Battlefield);
    assert_eq!(outcome.zone_of(bear), Zone::Exile);
    assert_eq!(outcome.zone_of(wall), Zone::Exile);
    assert_eq!(outcome.zone_of(rat), Zone::Graveyard);
    assert_eq!(outcome.zone_of(rival_giant), Zone::Graveyard);
    assert_eq!(pt(&runner, ghoul), (Some(3), Some(8)));
}

/// Control: exiling a single card makes it that card's size; the cards left
/// in the graveyard are not counted.
#[test]
fn sutured_ghoul_counts_only_what_it_exiled() {
    let GhoulBoard {
        mut runner,
        ghoul,
        bear,
        wall,
        rat,
        ..
    } = ghoul_board();
    let outcome = runner.cast(ghoul).effect_zone(&[bear]).resolve();
    assert_eq!(outcome.zone_of(wall), Zone::Graveyard);
    assert_eq!(outcome.zone_of(rat), Zone::Graveyard);
    assert_eq!(pt(&runner, ghoul), (Some(3), Some(2)));
}

/// Control: with no creature card in its controller's graveyard the Ghoul
/// exiles nothing (an opponent's graveyard is not "your graveyard") and the
/// 0/0 dies (CR 704.5f).
#[test]
fn sutured_ghoul_with_nothing_to_exile_dies() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..7 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let ghoul = sc
        .add_creature_to_hand_from_oracle(P0, "Sutured Ghoul", 0, 0, SUTURED_GHOUL)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![
                ManaCostShard::Black,
                ManaCostShard::Black,
                ManaCostShard::Black,
            ],
            generic: 4,
        })
        .id();
    let rival_giant = sc.add_creature_to_graveyard(P1, "Rival Giant", 5, 5).id();
    let mut runner = sc.build();
    let outcome = runner.cast(ghoul).resolve();
    assert_eq!(outcome.zone_of(rival_giant), Zone::Graveyard);
    assert_eq!(outcome.zone_of(ghoul), Zone::Graveyard);
}

#[test]
fn sutured_ghoul_parses_without_gaps() {
    assert!(gaps_with_subtypes(
        "Sutured Ghoul",
        &["Trample"],
        &["Creature"],
        &["Zombie"],
        SUTURED_GHOUL
    )
    .is_empty());
}

// --- Living Lore -----------------------------------------------------------------

const LIVING_LORE: &str = "As this creature enters, exile an instant or sorcery card from your graveyard.\nLiving Lore's power and toughness are each equal to the exiled card's mana value.\nWhenever this creature deals combat damage, you may sacrifice it. If you do, you may cast the exiled card without paying its mana cost.";

struct LoreBoard {
    runner: GameRunner,
    lore: ObjectId,
    study: ObjectId,
    spark: ObjectId,
}

/// Living Lore in hand with {3}{U}; P0's graveyard holds "Deep Study" (a
/// {2}{U} sorcery: draw two cards) and "Spark" (a {R} instant), and P0's
/// library has three cards.
fn lore_board() -> LoreBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B", "Filler C"]);
    sc.with_library_top(P1, &["Filler D", "Filler E"]);
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::Blue);
    }
    let lore = sc
        .add_creature_to_hand_from_oracle(P0, "Living Lore", 0, 0, LIVING_LORE)
        .with_subtypes(vec!["Avatar"])
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 3,
        })
        .id();
    let study = sc
        .add_spell_to_graveyard(P0, "Deep Study", false)
        .from_oracle_text("Draw two cards.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let spark = sc
        .add_spell_to_graveyard(P0, "Spark", true)
        .from_oracle_text("Spark deals 1 damage to any target.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 0,
        })
        .id();
    LoreBoard {
        runner: sc.build(),
        lore,
        study,
        spark,
    }
}

/// CR 614.1c + CR 607.2b + CR 604.3: Living Lore exiles the chosen sorcery as
/// it enters and is a 3/3 — the exiled card's mana value; the instant left in
/// the graveyard does not count.
#[test]
fn living_lore_is_the_mana_value_of_the_card_it_exiled() {
    let LoreBoard {
        mut runner,
        lore,
        study,
        spark,
    } = lore_board();
    let outcome = runner.cast(lore).effect_zone(&[study]).resolve();
    assert_eq!(outcome.zone_of(lore), Zone::Battlefield);
    assert_eq!(outcome.zone_of(study), Zone::Exile);
    assert_eq!(outcome.zone_of(spark), Zone::Graveyard);
    assert_eq!(pt(&runner, lore), (Some(3), Some(3)));
}

/// Control: exiling the one-mana instant instead makes it a 1/1.
#[test]
fn living_lore_exiling_the_instant_is_a_one_one() {
    let LoreBoard {
        mut runner,
        lore,
        study,
        spark,
    } = lore_board();
    let outcome = runner.cast(lore).effect_zone(&[spark]).resolve();
    assert_eq!(outcome.zone_of(spark), Zone::Exile);
    assert_eq!(outcome.zone_of(study), Zone::Graveyard);
    assert_eq!(pt(&runner, lore), (Some(1), Some(1)));
}

/// Casts Living Lore exiling Deep Study, lets it attack P1 unblocked and
/// answers the sacrifice prompt with `sacrifice` (and accepts the free cast).
/// Returns the cards drawn, Living Lore's zone and Deep Study's zone.
fn living_lore_connects(sacrifice: bool) -> (usize, Zone, Zone) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let LoreBoard {
        mut runner,
        lore,
        study,
        ..
    } = lore_board();
    runner.cast(lore).effect_zone(&[study]).resolve();
    runner
        .state_mut()
        .objects
        .get_mut(&lore)
        .unwrap()
        .summoning_sick = false;
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(lore, AttackTarget::Player(P1))])
        .expect("declara o ataque");
    let mut prompts = 0;
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain && st.stack.is_empty() {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                prompts += 1;
                GameAction::DecideOptionalEffect {
                    accept: prompts > 1 || sacrifice,
                }
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    let st = runner.state();
    assert_eq!(st.phase, Phase::PostCombatMain);
    assert_eq!(st.players[1].life, 17);
    let zone = |id: ObjectId| st.objects[&id].zone;
    (
        st.players[0].hand.len() - hand_before,
        zone(lore),
        zone(study),
    )
}

/// CR 510.2 + CR 701.21a + CR 607.2b: after it deals combat damage, Living
/// Lore is sacrificed and the card exiled with it is cast for free — Deep
/// Study resolves (two cards drawn) and goes to the graveyard.
#[test]
fn living_lore_sacrificed_casts_the_exiled_card() {
    assert_eq!(
        living_lore_connects(true),
        (2, Zone::Graveyard, Zone::Graveyard)
    );
}

/// Control: declining the sacrifice keeps Living Lore and casts nothing.
#[test]
fn living_lore_kept_casts_nothing() {
    assert_eq!(
        living_lore_connects(false),
        (0, Zone::Battlefield, Zone::Exile)
    );
}

#[test]
fn living_lore_parses_without_gaps() {
    assert!(
        gaps_with_subtypes("Living Lore", &[], &["Creature"], &["Avatar"], LIVING_LORE).is_empty()
    );
}

// --- Lich's Mirror ---------------------------------------------------------------

const LICHS_MIRROR: &str = "If you would lose the game, instead shuffle your hand, your graveyard, and all permanents you own into your library, then draw seven cards and your life total becomes 20.";

struct MirrorBoard {
    runner: GameRunner,
    mirror: ObjectId,
    bear: ObjectId,
    in_hand: ObjectId,
    in_graveyard: ObjectId,
    rival_bear: ObjectId,
}

/// Three players. P0 controls Lich's Mirror and a creature, holds a card, has
/// a card in the graveyard and nine cards in the library; P2 controls a
/// creature.
fn mirror_board() -> MirrorBoard {
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(
        P0,
        &[
            "Filler 1", "Filler 2", "Filler 3", "Filler 4", "Filler 5", "Filler 6", "Filler 7",
            "Filler 8", "Filler 9",
        ],
    );
    sc.with_library_top(P1, &["Filler A", "Filler B"]);
    sc.with_library_top(p2, &["Filler C", "Filler D"]);
    let mirror = sc
        .add_artifact_from_oracle(P0, "Lich's Mirror", LICHS_MIRROR)
        .id();
    let bear = sc.add_creature(P0, "Mirror Bear", 2, 2).id();
    let in_hand = sc.add_card_to_hand(P0, "Held Card");
    let in_graveyard = sc.add_creature_to_graveyard(P0, "Buried Card", 1, 1).id();
    let rival_bear = sc.add_creature(p2, "Rival Bear", 2, 2).id();
    MirrorBoard {
        runner: sc.build(),
        mirror,
        bear,
        in_hand,
        in_graveyard,
        rival_bear,
    }
}

fn run_sba(runner: &mut GameRunner) {
    let mut events = Vec::new();
    engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
}

/// CR 104.3b + CR 614.1a + CR 614.6 + CR 701.24a: at 0 life P0 would lose;
/// instead its hand, graveyard and every permanent it owns (the Mirror
/// included) are shuffled into its library, it draws seven and its life total
/// becomes 20. Another player's permanent stays.
#[test]
fn lichs_mirror_replaces_the_loss_with_a_fresh_start() {
    let MirrorBoard {
        mut runner,
        mirror,
        bear,
        in_hand,
        in_graveyard,
        rival_bear,
    } = mirror_board();
    runner.state_mut().players[0].life = 0;
    run_sba(&mut runner);
    let st = runner.state();
    assert!(!st.players[0].is_eliminated, "the loss is replaced");
    assert_eq!(st.players[0].life, 20);
    assert_eq!(st.players[0].hand.len(), 7);
    assert!(st.players[0].graveyard.is_empty());
    // 9 library + Mirror + Bear + held card + buried card - 7 drawn.
    assert_eq!(st.players[0].library.len(), 6);
    for id in [mirror, bear, in_hand, in_graveyard] {
        assert!(
            matches!(st.objects[&id].zone, Zone::Library | Zone::Hand),
            "{id:?} went back to the library (it may have been drawn)"
        );
    }
    assert!(!st.battlefield.contains(&mirror));
    assert!(!st.battlefield.contains(&bear));
    assert_eq!(st.objects[&rival_bear].zone, Zone::Battlefield);
}

/// Control ("If YOU would lose the game"): P1 at 0 life loses; P0's Mirror
/// and board are untouched.
#[test]
fn lichs_mirror_does_not_save_another_player() {
    let MirrorBoard {
        mut runner,
        mirror,
        bear,
        ..
    } = mirror_board();
    runner.state_mut().players[1].life = 0;
    run_sba(&mut runner);
    let st = runner.state();
    assert!(st.players[1].is_eliminated, "P1 still loses");
    assert!(!st.players[0].is_eliminated);
    assert_eq!(st.objects[&mirror].zone, Zone::Battlefield);
    assert_eq!(st.objects[&bear].zone, Zone::Battlefield);
    assert_eq!(st.players[0].hand.len(), 1);
}

#[test]
fn lichs_mirror_parses_without_gaps() {
    assert!(gaps_with_subtypes("Lich's Mirror", &[], &["Artifact"], &[], LICHS_MIRROR).is_empty());
}

// --- Jean-Luc, Mon Capitaine -------------------------------------------------

const JEAN_LUC: &str = "Flying\nFederation — Faeries you control enter with an additional +1/+1 counter on them for each creature type among non-Borg creatures you already control.";

/// Three players. P0 controls Jean-Luc (Human Officer), an Elf Warrior and a
/// Borg Drone, and holds a {U} Faerie and a {U} Bear with an Island; P2
/// controls a Merfolk Wizard. Returns the runner, the Faerie and the Bear.
fn jean_luc_board() -> (GameRunner, ObjectId, ObjectId) {
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Blue);
    sc.add_creature_from_oracle(P0, "Jean-Luc, Mon Capitaine", 5, 3, JEAN_LUC)
        .with_subtypes(vec!["Human", "Officer"]);
    sc.add_creature(P0, "Elf Scout", 1, 1)
        .with_subtypes(vec!["Elf", "Warrior"]);
    sc.add_creature(P0, "Borg Drone", 2, 2)
        .with_subtypes(vec!["Borg", "Drone"]);
    sc.add_creature(p2, "Rival Merfolk", 1, 1)
        .with_subtypes(vec!["Merfolk", "Wizard"]);
    let blue = || ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 0,
    };
    let faerie = sc
        .add_creature_to_hand(P0, "Sprite", 1, 1)
        .with_subtypes(vec!["Faerie"])
        .with_mana_cost(blue())
        .id();
    let bear = sc
        .add_creature_to_hand(P0, "Bear Cub", 2, 2)
        .with_subtypes(vec!["Bear"])
        .with_mana_cost(blue())
        .id();
    let mut runner = sc.build();
    // CR 205.3m: the creature-type list the card database supplies in a real
    // game (the scenario starts with none).
    runner.state_mut().all_creature_types = [
        "Bear", "Borg", "Drone", "Elf", "Faerie", "Human", "Merfolk", "Officer", "Warrior",
        "Wizard",
    ]
    .map(String::from)
    .to_vec();
    (runner, faerie, bear)
}

/// CR 614.1c + CR 205.3m: the Faerie enters with one +1/+1 counter per
/// creature type among P0's non-Borg creatures already on the battlefield —
/// Human, Officer, Elf, Warrior: four. The Borg Drone, the opponent's Merfolk
/// Wizard and the entering Faerie itself add nothing.
#[test]
fn jean_luc_counts_the_creature_types_already_under_your_control() {
    let (mut runner, faerie, _) = jean_luc_board();
    runner.cast(faerie).resolve();
    assert_eq!(runner.state().objects[&faerie].zone, Zone::Battlefield);
    assert_eq!(plus_counters(&runner, faerie), 4);
}

/// Control: a non-Faerie creature enters without counters.
#[test]
fn jean_luc_ignores_a_creature_that_is_not_a_faerie() {
    let (mut runner, _, bear) = jean_luc_board();
    runner.cast(bear).resolve();
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    assert_eq!(plus_counters(&runner, bear), 0);
}

#[test]
fn jean_luc_parses_without_gaps() {
    assert!(gaps_with_subtypes(
        "Jean-Luc, Mon Capitaine",
        &["Flying"],
        &["Creature"],
        &["Human", "Officer"],
        JEAN_LUC
    )
    .is_empty());
}

// --- Forcefield ----------------------------------------------------------------

const FORCEFIELD: &str = "{1}: The next time an unblocked creature of your choice would deal combat damage to you this turn, prevent all but 1 of that damage.";

struct ForcefieldBoard {
    runner: GameRunner,
    forcefield: ObjectId,
    big: ObjectId,
    small: ObjectId,
}

/// Three players. P0 attacks P1 with a 4/4 and a 3/3 and P2 with a 2/2;
/// nobody blocks. P1 controls Forcefield and a land, and the game waits in the
/// declare-blockers step with P1 holding priority.
fn forcefield_board() -> ForcefieldBoard {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P1, ManaColor::White);
    let forcefield = sc
        .add_artifact_from_oracle(P1, "Forcefield", FORCEFIELD)
        .id();
    let big = sc.add_creature(P0, "Big Brute", 4, 4).id();
    let small = sc.add_creature(P0, "Small Brute", 3, 3).id();
    let third = sc.add_creature(P0, "Third Brute", 2, 2).id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (big, AttackTarget::Player(P1)),
            (small, AttackTarget::Player(P1)),
            (third, AttackTarget::Player(p2)),
        ])
        .expect("attackers declared");
    for _ in 0..12 {
        let state = runner.state();
        match &state.waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            WaitingFor::Priority { player }
                if state.phase == Phase::DeclareBlockers && *player == P1 =>
            {
                break;
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1)
            && runner.state().phase == Phase::DeclareBlockers,
        "P1 holds priority after blockers"
    );
    ForcefieldBoard {
        runner,
        forcefield,
        big,
        small,
    }
}

/// P1 activates Forcefield and, as it resolves, chooses `chosen` among the
/// unblocked creatures; returns the options it was offered.
fn activate_forcefield(board: &mut ForcefieldBoard, chosen: ObjectId) -> Vec<ObjectId> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    board
        .runner
        .act(GameAction::ActivateAbility {
            source_id: board.forcefield,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("Forcefield activated");
    let mut offered = Vec::new();
    for _ in 0..12 {
        let state = board.runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => return offered,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DamageSourceChoice { options, .. } => {
                offered = options.clone();
                GameAction::ChooseDamageSource { source: chosen }
            }
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        board.runner.act(action).expect("legal action");
    }
    panic!("Forcefield never resolved");
}

fn life_of(runner: &GameRunner, seat: usize) -> i32 {
    runner.state().players[seat].life
}

/// CR 615.1a + CR 609.7b + CR 510.2: P1 chooses the unblocked 4/4; of its
/// combat damage only 1 is dealt, the 3/3 deals its 3 in full and P2's
/// attacker is not affected.
#[test]
fn forcefield_lets_only_one_damage_of_the_chosen_creature_through() {
    let mut board = forcefield_board();
    let (big, small) = (board.big, board.small);
    let offered = activate_forcefield(&mut board, big);
    assert!(offered.contains(&big) && offered.contains(&small));
    board.runner.combat_damage();
    assert_eq!(life_of(&board.runner, 1), 20 - 1 - 3);
    assert_eq!(life_of(&board.runner, 2), 20 - 2);
}

/// Control: without the activation P1 takes all 7.
#[test]
fn forcefield_unused_prevents_nothing() {
    let mut board = forcefield_board();
    board.runner.combat_damage();
    assert_eq!(life_of(&board.runner, 1), 20 - 7);
}

#[test]
fn forcefield_parses_without_gaps() {
    assert!(gaps_with_subtypes("Forcefield", &[], &["Artifact"], &[], FORCEFIELD).is_empty());
}

// --- Case of the Gateway Express -----------------------------------------------

const CASE_OF_THE_GATEWAY_EXPRESS: &str = "When this Case enters, choose target creature you don't control. Each creature you control deals 1 damage to that creature.\nTo solve — Three or more creatures attacked this turn. (If unsolved, solve at the beginning of your end step.)\nSolved — Creatures you control get +1/+0.";

struct GatewayBoard {
    runner: GameRunner,
    case: ObjectId,
    /// P0's three creatures, the damage sources.
    mine: [ObjectId; 3],
    /// P1's 5/5.
    giant: ObjectId,
    /// The third player's 2/2.
    wolf: ObjectId,
}

/// Three players. P0 holds the Case and controls three creatures; P1 controls
/// a 5/5 and the third player a 2/2.
fn gateway_board() -> GatewayBoard {
    let mut sc = GameScenario::new_n_player(3, 43);
    sc.at_phase(Phase::PreCombatMain);
    let case = sc
        .add_enchantment_to_hand_from_oracle(
            P0,
            "Case of the Gateway Express",
            CASE_OF_THE_GATEWAY_EXPRESS,
        )
        .with_subtypes(vec!["Case"])
        .id();
    let mine = [
        sc.add_creature(P0, "Bear", 2, 2).id(),
        sc.add_creature(P0, "Squire", 1, 2).id(),
        sc.add_creature(P0, "Ox", 2, 4).id(),
    ];
    let giant = sc.add_creature(P1, "Giant", 5, 5).id();
    let wolf = sc
        .add_creature(engine::types::player::PlayerId(2), "Wolf", 2, 2)
        .id();
    GatewayBoard {
        runner: sc.build(),
        case,
        mine,
        giant,
        wolf,
    }
}

/// Casts the Case and answers its enters trigger with `target`, then passes
/// priority until the stack is empty.
fn enter_gateway(board: &mut GatewayBoard, target: ObjectId) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    board
        .runner
        .cast(board.case)
        .free_cast()
        .target_object(target)
        .resolve();
    let mut wants = std::iter::once(TargetRef::Object(target));
    for _ in 0..60 {
        let action = match board.runner.state().waiting_for.clone() {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                GameAction::ChooseTarget {
                    target: wants.next(),
                }
            }
            WaitingFor::Priority { .. } if board.runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        board.runner.act(action).expect("accepted");
    }
    panic!("the chain did not settle");
}

/// CR 603.3d + CR 120.1 + CR 608.2c: the Case's enters trigger targets P1's
/// 5/5; each of P0's three creatures is the source of 1 damage to that
/// creature — "that creature" is the chosen target, not the Case. Nothing else
/// is dealt damage.
#[test]
fn case_of_the_gateway_express_has_each_creature_hit_the_chosen_target() {
    let mut board = gateway_board();
    let giant = board.giant;
    enter_gateway(&mut board, giant);
    let state = board.runner.state();
    assert_eq!(state.objects[&board.case].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&giant].damage_marked, 3,
        "one from each creature"
    );
    assert_eq!(state.objects[&board.wolf].damage_marked, 0);
    for id in board.mine {
        assert_eq!(state.objects[&id].damage_marked, 0);
    }
}

/// Control: aimed at the third player's 2/2, the same three damage kill it and
/// P1's 5/5 is untouched.
#[test]
fn case_of_the_gateway_express_follows_the_target_chosen() {
    let mut board = gateway_board();
    let wolf = board.wolf;
    enter_gateway(&mut board, wolf);
    let state = board.runner.state();
    assert_eq!(state.objects[&wolf].zone, Zone::Graveyard);
    assert_eq!(state.objects[&board.giant].damage_marked, 0);
}

#[test]
fn case_of_the_gateway_express_parses_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Case of the Gateway Express",
            &[],
            &["Enchantment"],
            &["Case"],
            CASE_OF_THE_GATEWAY_EXPRESS
        ),
        Vec::<String>::new()
    );
}

const ROBBER_OF_THE_RICH: &str = "Reach, haste\nWhenever this creature attacks, if defending player has more cards in hand than you, exile the top card of their library. During any turn you attacked with a Rogue, you may cast that card and you may spend mana as though it were mana of any color to cast that spell.";

struct RobberBoard {
    runner: GameRunner,
    robber: ObjectId,
    bear: ObjectId,
    /// The green sorcery on top of P1's (the defending player's) library.
    loot: ObjectId,
    /// The top card of P2's library — never the defending player here.
    bystander: ObjectId,
}

/// Three players. P0 controls Robber of the Rich (a Rogue), a non-Rogue bear and
/// two Mountains; P1 holds `p1_hand` cards with a {1}{G} sorcery on top of their
/// library. It is P0's precombat main phase.
fn robber_board(p1_hand: usize) -> RobberBoard {
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 11);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Red);
    sc.add_basic_land(P0, ManaColor::Red);
    let robber = sc
        .add_creature(P0, "Robber of the Rich", 2, 2)
        .with_subtypes(vec!["Human", "Archer", "Rogue"])
        .from_oracle_text_with_keywords(&["Reach", "Haste"], ROBBER_OF_THE_RICH)
        .id();
    let bear = sc.add_creature(P0, "Plain Bear", 2, 2).id();
    for seat in [P0, P1, p2] {
        for i in 0..6 {
            sc.add_creature_to_library_top(seat, &format!("Library Card {i}"), 1, 1);
        }
    }
    let loot = sc
        .add_spell_to_library_top(P1, "Verdant Gift", false)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .from_oracle_text("You gain 3 life.")
        .id();
    let bystander = sc
        .add_creature_to_library_top(p2, "Bystander Card", 1, 1)
        .id();
    for i in 0..p1_hand {
        sc.add_card_to_hand(P1, &format!("Hand Card {i}"));
    }
    let mut runner = sc.build();
    for id in [robber, bear] {
        let turn = runner.state().turn_number;
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.summoning_sick = false;
        obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    RobberBoard {
        runner,
        robber,
        bear,
        loot,
        bystander,
    }
}

/// `attacker` attacks P1; combat runs to P0's postcombat main phase.
fn robber_attack(runner: &mut GameRunner, attacker: ObjectId) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("attack declared");
    for _ in 0..40 {
        let state = runner.state();
        if state.phase == Phase::PostCombatMain && state.stack.is_empty() {
            return;
        }
        let action = match &state.waiting_for {
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt in combat: {other:?}"),
        };
        runner.act(action).expect("answer");
    }
    panic!("combat never reached the postcombat main phase");
}

/// Pass the table around to P0's next precombat main phase.
fn robber_next_turn(runner: &mut GameRunner) {
    let start = runner.state().turn_number;
    for _ in 0..20 {
        let state = runner.state();
        if state.active_player == P0
            && state.turn_number > start
            && state.phase == Phase::PreCombatMain
        {
            return;
        }
        if state.phase == Phase::PreCombatMain {
            runner.advance_to_phase(Phase::End);
        }
        runner.advance_to_phase(Phase::PreCombatMain);
    }
    panic!("P0's next turn never came");
}

/// CR 611.2a + CR 508.6: Robber exiles the defending player's top card, and the
/// permission to cast it has no stated duration, so it outlasts the turn; it is
/// usable only during a turn in which P0 attacked with a Rogue, paying {G} with
/// red mana.
#[test]
fn robber_of_the_rich_casts_the_card_during_a_later_rogue_attack_turn() {
    let mut board = robber_board(4);
    let p2_library = board.runner.state().players[2].library.clone();
    robber_attack(&mut board.runner, board.robber);
    assert_eq!(board.runner.state().objects[&board.loot].zone, Zone::Exile);
    assert_eq!(
        board.runner.state().objects[&board.bystander].zone,
        Zone::Library
    );
    assert_eq!(board.runner.state().players[2].library, p2_library);

    // Next turn, before any attack and after a non-Rogue attack: no cast.
    robber_next_turn(&mut board.runner);
    assert!(
        board.runner.cast(board.loot).try_resolve().is_err(),
        "no Rogue has attacked this turn yet"
    );
    robber_attack(&mut board.runner, board.bear);
    assert!(
        board.runner.cast(board.loot).try_resolve().is_err(),
        "only a non-Rogue attacked this turn"
    );
    assert_eq!(board.runner.state().objects[&board.loot].zone, Zone::Exile);

    // The turn after, Robber attacks again and the window is open.
    robber_next_turn(&mut board.runner);
    robber_attack(&mut board.runner, board.robber);
    let life = board.runner.life(P0);
    board.runner.cast(board.loot).resolve();
    assert_eq!(board.runner.life(P0), life + 3);
    assert_eq!(
        board.runner.state().objects[&board.loot].zone,
        Zone::Graveyard
    );
    assert_eq!(board.runner.state().objects[&board.loot].owner, P1);
}

/// Control: the defending player has no more cards in hand than P0, so the
/// intervening "if" fails and nothing is exiled.
#[test]
fn robber_of_the_rich_exiles_nothing_from_a_short_hand() {
    let mut board = robber_board(0);
    robber_attack(&mut board.runner, board.robber);
    assert_eq!(
        board.runner.state().objects[&board.loot].zone,
        Zone::Library
    );
    assert_eq!(
        board.runner.state().objects[&board.bystander].zone,
        Zone::Library
    );
}

#[test]
fn robber_of_the_rich_parses_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Robber of the Rich",
            &["Reach", "Haste"],
            &["Creature"],
            &["Human", "Archer", "Rogue"],
            ROBBER_OF_THE_RICH
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------
// Legion Angel — "When this creature enters, you may reveal a card you own
// named Legion Angel from outside the game and put it into your hand."
// ---------------------------------------------------------------------------

const LEGION_ANGEL: &str = "Flying\nWhen this creature enters, you may reveal a card you own named Legion Angel from outside the game and put it into your hand.";

fn outside_game_face(
    name: &str,
    core_type: engine::types::card_type::CoreType,
) -> engine::game::deck_loading::DeckEntry {
    engine::game::deck_loading::DeckEntry {
        card: engine::types::card::CardFace {
            name: name.to_string(),
            card_type: engine::types::card_type::CardType {
                core_types: vec![core_type],
                ..Default::default()
            },
            ..Default::default()
        },
        count: 1,
    }
}

/// Casts Legion Angel with the given sideboards (P0, P1), accepts the "you
/// may", and returns the names offered by the outside-the-game choice plus
/// P0's hand after choosing the first offer (if any).
fn legion_angel_enters(
    p0_sideboard: Vec<engine::game::deck_loading::DeckEntry>,
    p1_sideboard: Vec<engine::game::deck_loading::DeckEntry>,
) -> (Vec<String>, Vec<String>) {
    use engine::types::actions::{GameAction, OutsideGameSelection};
    use engine::types::game_state::{OutsideGameChoiceSource, PlayerDeckPool, WaitingFor};
    use std::sync::Arc;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let angel = sc
        .add_creature_to_hand(P0, "Legion Angel", 3, 3)
        .with_subtypes(vec!["Angel", "Warrior"])
        .with_mana_cost(ManaCost::zero())
        .from_oracle_text_with_keywords(&["Flying"], LEGION_ANGEL)
        .id();
    let mut runner = sc.build();
    runner.state_mut().deck_pools = vec![
        PlayerDeckPool {
            player: P0,
            current_sideboard: Arc::new(p0_sideboard),
            ..Default::default()
        },
        PlayerDeckPool {
            player: P1,
            current_sideboard: Arc::new(p1_sideboard),
            ..Default::default()
        },
    ];
    // The driver accepts the "you may" and stops at the outside-game choice.
    runner.cast(angel).accept_optional().resolve();
    let mut offered = Vec::new();
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::OutsideGameChoice { choices, .. } => {
                offered = choices.iter().map(|c| c.name.clone()).collect();
                let OutsideGameChoiceSource::Sideboard {
                    sideboard_index, ..
                } = choices[0].source
                else {
                    panic!("only sideboard cards are outside the game: {choices:?}");
                };
                GameAction::ChooseOutsideGameCards {
                    selections: vec![OutsideGameSelection::Sideboard { sideboard_index }],
                }
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                GameAction::PassPriority
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    let st = runner.state();
    assert_eq!(st.objects[&angel].zone, Zone::Battlefield);
    let hand = st.players[0]
        .hand
        .iter()
        .map(|id| st.objects[id].name.clone())
        .collect();
    (offered, hand)
}

/// CR 400.11a + CR 201.2 + CR 603.2: the trigger offers only the cards P0
/// owns outside the game that are named Legion Angel — not another card in
/// P0's sideboard, not the opponent's Legion Angel — and puts the chosen one
/// into P0's hand.
#[test]
fn legion_angel_fetches_its_namesake_from_outside_the_game() {
    use engine::types::card_type::CoreType;
    let (offered, hand) = legion_angel_enters(
        vec![
            outside_game_face("Grizzly Bears", CoreType::Creature),
            outside_game_face("Legion Angel", CoreType::Creature),
        ],
        vec![outside_game_face("Legion Angel", CoreType::Creature)],
    );
    assert_eq!(offered, vec!["Legion Angel".to_string()]);
    assert_eq!(hand, vec!["Legion Angel".to_string()]);
}

/// Control: with no Legion Angel of P0's outside the game, nothing is offered
/// and the hand stays empty, though the opponent has one.
#[test]
fn legion_angel_finds_nothing_without_a_namesake_you_own() {
    use engine::types::card_type::CoreType;
    let (offered, hand) = legion_angel_enters(
        vec![outside_game_face("Grizzly Bears", CoreType::Creature)],
        vec![outside_game_face("Legion Angel", CoreType::Creature)],
    );
    assert!(offered.is_empty(), "offered {offered:?}");
    assert!(hand.is_empty(), "hand {hand:?}");
}

#[test]
fn legion_angel_parses_without_gaps() {
    let parsed = engine::parser::oracle::parse_oracle_text(
        LEGION_ANGEL,
        "Legion Angel",
        &["Flying".to_string()],
        &["Creature".to_string()],
        &["Angel".to_string(), "Warrior".to_string()],
    );
    let s = format!("{parsed:?}");
    assert!(!s.contains("Unimplemented"), "{s}"); // allow-noncombinator: Debug-string assertion
    assert!(s.contains("SearchOutsideGame"), "{s}"); // allow-noncombinator: Debug-string assertion
}

// ---------------------------------------------------------------------------
// "Can't be the target of <color> spells / abilities from <color> sources":
// Suq'Ata Firewalker, Mercenary Informer, Rebel Informer, Karplusan Strider,
// Spellbane Centaur, Dense Foliage, Spectral Shield.
// ---------------------------------------------------------------------------

const SUQATA_FIREWALKER: &str = "This creature can't be the target of red spells or abilities from red sources.\n{T}: This creature deals 1 damage to any target.";
const MERCENARY_INFORMER: &str = "This creature can't be the target of black spells or abilities from black sources.\n{2}{W}: Put target nontoken Mercenary on the bottom of its owner's library.";
const REBEL_INFORMER: &str = "This creature can't be the target of white spells or abilities from white sources.\n{3}: Put target nontoken Rebel on the bottom of its owner's library.";
const KARPLUSAN_STRIDER: &str = "This creature can't be the target of blue or black spells.";
const SPELLBANE_CENTAUR: &str =
    "Creatures you control can't be the targets of blue spells or abilities from blue sources.";
const DENSE_FOLIAGE: &str = "Creatures can't be the targets of spells.";
const SPECTRAL_SHIELD: &str =
    "Enchant creature\nEnchanted creature gets +0/+2 and can't be the target of spells.";

/// How a targeting probe reaches its target slot.
#[derive(Clone, Copy)]
enum Probe {
    /// A zero-cost instant of this color: "deals 1 damage to any target".
    Spell(ManaColor),
    /// A creature of this color: "{T}: deals 1 damage to any target".
    Ability(ManaColor),
}

/// The creatures a probe of P0's may target, on a board the caller seeds.
/// `seed` returns the creatures to report on; the probe is added last.
fn targetable(
    seed: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
    probe: Probe,
) -> Vec<ObjectId> {
    targetable_after(seed, |_| {}, probe)
}

/// `targetable`, with `after_build` run on the built game before the probe.
fn targetable_after(
    seed: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
    after_build: impl FnOnce(&mut GameRunner),
    probe: Probe,
) -> Vec<ObjectId> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let watched = seed(&mut sc);
    let ping = "This deals 1 damage to any target.";
    let probe_id = match probe {
        Probe::Spell(color) => sc
            .add_spell_to_hand_from_oracle(P0, "Probe Bolt", true, ping)
            .with_mana_cost(ManaCost::zero())
            .with_color(vec![color])
            .id(),
        Probe::Ability(color) => sc
            .add_creature(P0, "Probe Pinger", 1, 1)
            .from_oracle_text("{T}: This creature deals 1 damage to any target.")
            .with_color(vec![color])
            .id(),
    };
    let mut runner = sc.build();
    after_build(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let action = match probe {
        Probe::Spell(_) => GameAction::CastSpell {
            object_id: probe_id,
            card_id: runner.state().objects[&probe_id].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
        Probe::Ability(_) => {
            let turn = runner.state().turn_number;
            let obj = runner.state_mut().objects.get_mut(&probe_id).unwrap();
            obj.summoning_sick = false;
            obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
            GameAction::ActivateAbility {
                source_id: probe_id,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            }
        }
    };
    runner.act(action).expect("the probe announces");
    let WaitingFor::TargetSelection { target_slots, .. } = &runner.state().waiting_for else {
        panic!(
            "expected a target slot, got {:?}",
            runner.state().waiting_for
        );
    };
    let legal: Vec<ObjectId> = target_slots
        .iter()
        .flat_map(|slot| slot.legal_targets.iter())
        .filter_map(|t| match t {
            engine::types::ability::TargetRef::Object(o) => Some(*o),
            _ => None,
        })
        .collect();
    watched
        .into_iter()
        .filter(|id| legal.contains(id))
        .collect()
}

/// Seeds a creature with the given colors and Oracle text for P0, plus a
/// vanilla bear for P1; returns `[creature, bear]`.
fn shielded_and_bear(
    name: &'static str,
    colors: Vec<ManaColor>,
    oracle: &'static str,
) -> impl FnOnce(&mut GameScenario) -> Vec<ObjectId> {
    move |sc| {
        let creature = sc
            .add_creature(P0, name, 2, 2)
            .from_oracle_text(oracle)
            .with_color(colors)
            .id();
        let bear = sc.add_creature(P1, "Plain Bear", 2, 2).id();
        vec![creature, bear]
    }
}

/// CR 115.4 + CR 702.16a-style quality: red spells and abilities from red
/// sources can't target Suq'Ata Firewalker; the bear stays targetable and a
/// blue spell still targets the Firewalker.
#[test]
fn suqata_firewalker_turns_away_red_spells_and_red_abilities() {
    use ManaColor::{Blue, Red};
    let seed = || shielded_and_bear("Suq'Ata Firewalker", vec![Blue], SUQATA_FIREWALKER);
    let [walker, bear] = <[ObjectId; 2]>::try_from(targetable(seed(), Probe::Spell(Blue)))
        .expect("control: a blue spell targets both");
    assert_eq!(targetable(seed(), Probe::Spell(Red)), vec![bear]);
    assert_eq!(targetable(seed(), Probe::Ability(Red)), vec![bear]);
    assert_eq!(targetable(seed(), Probe::Ability(Blue)), vec![walker, bear]);
}

/// Mercenary Informer turns away black spells and abilities from black
/// sources only; Rebel Informer turns away white ones only.
#[test]
fn the_informers_turn_away_one_color_each() {
    use ManaColor::{Black, Red, White};
    let merc = || shielded_and_bear("Mercenary Informer", vec![White], MERCENARY_INFORMER);
    let [informer, bear] = <[ObjectId; 2]>::try_from(targetable(merc(), Probe::Spell(Red)))
        .expect("control: a red spell targets both");
    assert_eq!(targetable(merc(), Probe::Spell(Black)), vec![bear]);
    assert_eq!(targetable(merc(), Probe::Ability(Black)), vec![bear]);
    assert_eq!(
        targetable(merc(), Probe::Spell(White)),
        vec![informer, bear]
    );

    let rebel = || shielded_and_bear("Rebel Informer", vec![Black], REBEL_INFORMER);
    let [informer, bear] = <[ObjectId; 2]>::try_from(targetable(rebel(), Probe::Spell(Black)))
        .expect("control: a black spell targets both");
    assert_eq!(targetable(rebel(), Probe::Spell(White)), vec![bear]);
    assert_eq!(targetable(rebel(), Probe::Ability(White)), vec![bear]);
    assert_eq!(
        targetable(rebel(), Probe::Ability(Red)),
        vec![informer, bear]
    );
}

/// Karplusan Strider: blue or black spells can't target it, but an ability
/// from a blue source can (the text names spells only).
#[test]
fn karplusan_strider_turns_away_blue_and_black_spells_only() {
    use ManaColor::{Black, Blue, Green};
    let seed = || shielded_and_bear("Karplusan Strider", vec![Green], KARPLUSAN_STRIDER);
    let [strider, bear] = <[ObjectId; 2]>::try_from(targetable(seed(), Probe::Spell(Green)))
        .expect("control: a green spell targets both");
    assert_eq!(targetable(seed(), Probe::Spell(Blue)), vec![bear]);
    assert_eq!(targetable(seed(), Probe::Spell(Black)), vec![bear]);
    assert_eq!(
        targetable(seed(), Probe::Ability(Blue)),
        vec![strider, bear]
    );
}

/// Spellbane Centaur: P0's creatures (the Centaur and an ally) can't be the
/// targets of blue spells or abilities from blue sources; the opponent's
/// bear can, and a red spell targets everyone.
#[test]
fn spellbane_centaur_shields_only_your_creatures_from_blue() {
    use ManaColor::{Blue, Green, Red};
    let seed = || {
        |sc: &mut GameScenario| {
            let centaur = sc
                .add_creature(P0, "Spellbane Centaur", 3, 3)
                .from_oracle_text(SPELLBANE_CENTAUR)
                .with_color(vec![Green])
                .id();
            let ally = sc.add_creature(P0, "Friendly Bear", 2, 2).id();
            let bear = sc.add_creature(P1, "Plain Bear", 2, 2).id();
            vec![centaur, ally, bear]
        }
    };
    let all = targetable(seed(), Probe::Spell(Red));
    assert_eq!(all.len(), 3, "control: a red spell targets all three");
    let bear = all[2];
    assert_eq!(targetable(seed(), Probe::Spell(Blue)), vec![bear]);
    assert_eq!(targetable(seed(), Probe::Ability(Blue)), vec![bear]);
}

/// Dense Foliage: no spell can target any creature (either side), while an
/// ability still can.
#[test]
fn dense_foliage_turns_spells_away_from_every_creature() {
    use ManaColor::Red;
    let seed = || {
        |sc: &mut GameScenario| {
            sc.add_enchantment_from_oracle(P1, "Dense Foliage", DENSE_FOLIAGE);
            let mine = sc.add_creature(P0, "Friendly Bear", 2, 2).id();
            let theirs = sc.add_creature(P1, "Plain Bear", 2, 2).id();
            vec![mine, theirs]
        }
    };
    assert!(targetable(seed(), Probe::Spell(Red)).is_empty());
    assert_eq!(targetable(seed(), Probe::Ability(Red)).len(), 2);
}

/// Spectral Shield: the enchanted creature is 2/4 and can't be the target of
/// spells; abilities still target it, and the unenchanted bear stays a
/// legal spell target.
#[test]
fn spectral_shield_gives_toughness_and_turns_spells_away() {
    use ManaColor::Red;
    // Seeds [host, bear, shield]; the shield is attached once the game is
    // built and is not itself reported on.
    let seed = || {
        |sc: &mut GameScenario| {
            let host = sc.add_creature(P0, "Shielded Bear", 2, 2).id();
            let bear = sc.add_creature(P1, "Plain Bear", 2, 2).id();
            let shield = sc
                .add_enchantment_from_oracle(P0, "Spectral Shield", SPECTRAL_SHIELD)
                .with_subtypes(vec!["Aura"])
                .id();
            vec![host, bear, shield]
        }
    };
    let attach = |runner: &mut GameRunner| {
        let ids: Vec<ObjectId> = runner.state().battlefield.iter().copied().collect();
        let named = |name: &str| {
            *ids.iter()
                .find(|id| runner.state().objects[id].name == name)
                .unwrap()
        };
        let (shield, host) = (named("Spectral Shield"), named("Shielded Bear"));
        engine::game::effects::attach::attach_to(runner.state_mut(), shield, host);
        engine::game::layers::evaluate_layers(runner.state_mut());
        assert_eq!(runner.state().objects[&host].toughness, Some(4));
    };
    let [host, bear] =
        <[ObjectId; 2]>::try_from(targetable_after(seed(), attach, Probe::Ability(Red)))
            .expect("abilities target host and bear");
    assert_eq!(
        targetable_after(seed(), attach, Probe::Spell(Red)),
        vec![bear],
        "spells can't target the enchanted {host:?}"
    );
}

const ANTI_MAGIC_AURA: &str = "Enchant creature\nEnchanted creature can't be the target of spells and can't be enchanted by other Auras.";

/// Anti-Magic Aura: spells can't target the enchanted creature (abilities
/// can); it stays attached through state-based actions — "other Auras" does
/// not include itself (CR 704.5m) — and another Aura can't be attached to
/// the creature (CR 303.4c).
#[test]
fn anti_magic_aura_turns_spells_and_other_auras_away() {
    use ManaColor::Red;
    let seed = || {
        |sc: &mut GameScenario| {
            let host = sc.add_creature(P0, "Warded Bear", 2, 2).id();
            let bear = sc.add_creature(P1, "Plain Bear", 2, 2).id();
            sc.add_enchantment_from_oracle(P0, "Anti-Magic Aura", ANTI_MAGIC_AURA)
                .with_subtypes(vec!["Aura"]);
            sc.add_enchantment_from_oracle(P1, "Second Aura", "Enchant creature")
                .with_subtypes(vec!["Aura"]);
            sc.add_creature(P1, "Third Bear", 2, 2);
            vec![host, bear]
        }
    };
    let attach = |runner: &mut GameRunner| {
        let named = |runner: &GameRunner, name: &str| {
            *runner
                .state()
                .battlefield
                .iter()
                .find(|id| runner.state().objects[id].name == name)
                .unwrap()
        };
        let (aura, host, second, bear) = (
            named(runner, "Anti-Magic Aura"),
            named(runner, "Warded Bear"),
            named(runner, "Second Aura"),
            named(runner, "Plain Bear"),
        );
        engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
        engine::game::effects::attach::attach_to(runner.state_mut(), second, bear);
        engine::game::layers::evaluate_layers(runner.state_mut());
        let mut events = Vec::new();
        engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
        assert_eq!(runner.state().objects[&aura].zone, Zone::Battlefield);
        assert_eq!(runner.state().objects[&second].zone, Zone::Battlefield);
        // Moving the other Aura onto the warded creature is refused; it stays
        // on the bear.
        engine::game::effects::attach::attach_to(runner.state_mut(), second, host);
        engine::game::sba::check_state_based_actions(runner.state_mut(), &mut events);
        let st = runner.state();
        assert_eq!(
            st.objects[&second].attached_to,
            Some(engine::game::game_object::AttachTarget::Object(bear)),
            "another Aura can't enchant the warded creature"
        );
        assert_eq!(st.objects[&aura].zone, Zone::Battlefield);
        // Control: the same move onto an unwarded creature goes through.
        let third = named(runner, "Third Bear");
        engine::game::effects::attach::attach_to(runner.state_mut(), second, third);
        assert_eq!(
            runner.state().objects[&second].attached_to,
            Some(engine::game::game_object::AttachTarget::Object(third))
        );
    };
    let [host, bear] =
        <[ObjectId; 2]>::try_from(targetable_after(seed(), attach, Probe::Ability(Red)))
            .expect("abilities target host and bear");
    assert_eq!(
        targetable_after(seed(), attach, Probe::Spell(Red)),
        vec![bear],
        "spells can't target the enchanted {host:?}"
    );
}

#[test]
fn targeting_shields_parse_without_gaps() {
    for (name, types, oracle) in [
        ("Suq'Ata Firewalker", "Creature", SUQATA_FIREWALKER),
        ("Mercenary Informer", "Creature", MERCENARY_INFORMER),
        ("Rebel Informer", "Creature", REBEL_INFORMER),
        ("Karplusan Strider", "Creature", KARPLUSAN_STRIDER),
        ("Spellbane Centaur", "Creature", SPELLBANE_CENTAUR),
        ("Dense Foliage", "Enchantment", DENSE_FOLIAGE),
    ] {
        let gaps = gaps_with_subtypes(name, &[], &[types], &[], oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
    for (name, oracle) in [
        ("Spectral Shield", SPECTRAL_SHIELD),
        ("Anti-Magic Aura", ANTI_MAGIC_AURA),
    ] {
        let gaps = gaps_with_subtypes(name, &["Enchant"], &["Enchantment"], &["Aura"], oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}

const DELIGHTFUL_DISCOVERY: &str = "This spell costs {1} less to cast for each spell your opponents have cast this turn.\nScry 2, then draw two cards. (To scry 2, look at the top two cards of your library, then put any number of them on the bottom and the rest on top in any order.)";

/// Delightful Discovery on P0's turn in a three-player game after P0 cast one
/// spell of its own and the opponents cast `opponent_casts` spells between
/// them. Returns the runner and the Discovery's id.
fn delightful_discovery_after(
    opponent_casts: &[engine::types::player::PlayerId],
) -> (GameRunner, ObjectId) {
    use engine::types::game_state::CastingVariant;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 43);
    sc.at_phase(Phase::PreCombatMain);
    let discovery = sc
        .add_spell_to_hand_from_oracle(P0, "Delightful Discovery", true, DELIGHTFUL_DISCOVERY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 4,
        })
        .id();
    let own = sc
        .add_spell_to_hand_from_oracle(P0, "Own Spell", true, "You gain 1 life.")
        .id();
    let opposing: Vec<_> = opponent_casts
        .iter()
        .enumerate()
        .map(|(i, &p)| {
            sc.add_spell_to_hand_from_oracle(
                p,
                &format!("Opposing Spell {i}"),
                true,
                "You gain 1 life.",
            )
            .id()
        })
        .collect();
    for i in 0..5 {
        sc.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    sc.with_mana_pool(
        P0,
        [ManaType::Blue, ManaType::Colorless]
            .into_iter()
            .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    for (&p, id) in opponent_casts.iter().zip(opposing) {
        let object = runner.state().objects[&id].clone();
        engine::game::restrictions::record_spell_cast_from_zone(
            runner.state_mut(),
            p,
            &object,
            Zone::Hand,
            CastingVariant::Normal,
        )
        .expect("an opponent's cast enters the journal");
    }
    runner.cast(own).resolve();
    (runner, discovery)
}

#[test]
fn delightful_discovery_costs_one_less_per_opponent_spell_only() {
    let p2 = engine::types::player::PlayerId(2);
    let (mut runner, discovery) = delightful_discovery_after(&[P1, p2, p2]);
    // Three opposing spells take {3} off; P0's own spell takes off nothing.
    assert_eq!(
        engine::game::casting::effective_spell_cost(runner.state(), P0, discovery).unwrap(),
        ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 1,
        }
    );
    let hand_before = runner.state().players[0].hand.len();
    runner.cast(discovery).resolve();
    let st = runner.state();
    assert_eq!(st.objects[&discovery].zone, Zone::Graveyard);
    assert_eq!(st.players[0].hand.len(), hand_before - 1 + 2, "draws two");
}

#[test]
fn delightful_discovery_ignores_your_own_spells() {
    // Control: only P0 cast a spell this turn — full {4}{U}.
    let (runner, discovery) = delightful_discovery_after(&[]);
    assert_eq!(
        engine::game::casting::effective_spell_cost(runner.state(), P0, discovery).unwrap(),
        ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 4,
        }
    );
}

const HEART_OF_BOGARDAN: &str = "Cumulative upkeep {2} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhen a player doesn't pay this enchantment's cumulative upkeep, this enchantment deals X damage to target player or planeswalker and each creature that player or that planeswalker's controller controls, where X is twice the number of age counters on this enchantment minus 2.";

/// Heart of Bogardan under P0 with `age` age counters, at P0's upkeep in a
/// three-player game; P0 declines the cumulative upkeep and the unpaid
/// trigger targets P1. Returns the runner and the creatures of P0, P1, P2.
fn heart_of_bogardan_unpaid(age: u32) -> (GameRunner, [ObjectId; 3]) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 44);
    sc.at_phase(Phase::Untap);
    let heart = sc
        .add_enchantment_from_oracle(P0, "Heart of Bogardan", HEART_OF_BOGARDAN)
        .id();
    sc.with_counter(heart, CounterType::Age, age);
    let mine = sc.add_creature(P0, "Own Giant", 1, 10).id();
    let theirs = sc.add_creature(P1, "Target Giant", 1, 10).id();
    let other = sc.add_creature(p2, "Bystander Giant", 1, 10).id();
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::UnlessPayment { player, .. } if player == P0),
        "reach: P0 is asked to pay; got {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("declining is legal");
    for _ in 0..6 {
        match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(P1)],
                    })
                    .expect("P1 is a legal target");
            }
            _ if runner.state().stack.is_empty() => break,
            _ => runner.resolve_top(),
        }
    }
    assert_eq!(runner.state().objects[&heart].zone, Zone::Graveyard);
    (runner, [mine, theirs, other])
}

#[test]
fn heart_of_bogardan_deals_twice_its_age_minus_two() {
    // Third age counter: X = 2×3 − 2 = 4 to P1 and P1's creature only.
    let (runner, [mine, theirs, other]) = heart_of_bogardan_unpaid(2);
    let st = runner.state();
    assert_eq!(st.players[1].life, 16);
    assert_eq!(st.objects[&theirs].damage_marked, 4);
    assert_eq!(st.objects[&mine].damage_marked, 0);
    assert_eq!(st.objects[&other].damage_marked, 0);
    assert_eq!((st.players[0].life, st.players[2].life), (20, 20));
}

#[test]
fn heart_of_bogardan_deals_nothing_at_its_first_age_counter() {
    // Control: first age counter, X = 2×1 − 2 = 0.
    let (runner, [_, theirs, _]) = heart_of_bogardan_unpaid(0);
    let st = runner.state();
    assert_eq!(st.players[1].life, 20);
    assert_eq!(st.objects[&theirs].damage_marked, 0);
}

const MARSHLAND_BLOODCASTER: &str = "Flying\n{1}{B}, {T}: Rather than pay the mana cost of the next spell you cast this turn, you may pay life equal to that spell's mana value.";

/// Marshland Bloodcaster (ready to tap) and two {4}{B} sorceries in P0's hand,
/// with {1}{B} floating for the activation. `activate` uses the ability.
fn bloodcaster_board(activate: bool) -> (GameRunner, ObjectId, ObjectId) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(2, 45);
    sc.at_phase(Phase::PreCombatMain);
    let caster = {
        let mut b = sc.add_creature(P0, "Marshland Bloodcaster", 1, 3);
        b.from_oracle_text_with_keywords(&["Flying"], MARSHLAND_BLOODCASTER);
        b.id()
    };
    let spell = |sc: &mut GameScenario, name: &str| {
        sc.add_spell_to_hand_from_oracle(P0, name, false, "Draw a card.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Black],
                generic: 4,
            })
            .id()
    };
    let first = spell(&mut sc, "First Sorcery");
    let second = spell(&mut sc, "Second Sorcery");
    for i in 0..4 {
        sc.add_card_to_library_top(P0, &format!("Card {i}"));
    }
    sc.with_mana_pool(
        P0,
        [ManaType::Black, ManaType::Colorless]
            .into_iter()
            .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let turn = runner.state().turn_number;
    let obj = runner.state_mut().objects.get_mut(&caster).unwrap();
    obj.summoning_sick = false;
    obj.entered_battlefield_turn = Some(turn.saturating_sub(1));
    if activate {
        runner
            .act(GameAction::ActivateAbility {
                source_id: caster,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("the ability activates");
        runner.resolve_top();
        assert_eq!(runner.state().players[0].mana_pool.total(), 0);
    }
    (runner, first, second)
}

fn cast_spell(runner: &mut GameRunner, spell: ObjectId) -> Result<(), String> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

fn offered_life_alternative(runner: &GameRunner) -> bool {
    matches!(
        &runner.state().waiting_for,
        engine::types::game_state::WaitingFor::OptionalCostChoice {
            cost: engine::types::ability::AdditionalCost::Choice(costs),
            ..
        } if matches!(costs.first(), Some(engine::types::ability::AbilityCost::PayLife { .. }))
    )
}

#[test]
fn marshland_bloodcaster_lets_the_next_spell_be_paid_with_life() {
    use engine::types::actions::GameAction;
    let (mut runner, first, second) = bloodcaster_board(true);
    cast_spell(&mut runner, first).expect("the cast starts with no mana");
    assert!(
        offered_life_alternative(&runner),
        "life is offered in place of {{4}}{{B}}; got {:?}",
        runner.state().waiting_for
    );
    runner
        .act(GameAction::DecideOptionalCost { index: 0 })
        .expect("pay life");
    assert_eq!(runner.state().objects[&first].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].life, 15, "mana value 5");
    runner.resolve_top();
    assert_eq!(runner.state().objects[&first].zone, Zone::Graveyard);
    // The grant was for one spell only: the second needs its mana.
    let _ = cast_spell(&mut runner, second);
    assert!(!offered_life_alternative(&runner));
    assert_ne!(runner.state().objects[&second].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].life, 15);
}

#[test]
fn marshland_bloodcaster_grant_is_used_up_even_when_declined() {
    use engine::types::actions::GameAction;
    use engine::types::mana::{ManaType, ManaUnit};
    let (mut runner, first, second) = bloodcaster_board(true);
    let pool: Vec<_> = [ManaType::Black]
        .into_iter()
        .chain(std::iter::repeat_n(ManaType::Colorless, 4))
        .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
        .collect();
    for unit in pool {
        runner.state_mut().players[0].mana_pool.add(unit);
    }
    cast_spell(&mut runner, first).expect("the cast starts");
    assert!(offered_life_alternative(&runner));
    runner
        .act(GameAction::DecideOptionalCost { index: 1 })
        .expect("decline; pay the mana");
    assert_eq!(runner.state().objects[&first].zone, Zone::Stack);
    assert_eq!(runner.state().players[0].life, 20);
    runner.resolve_top();
    let _ = cast_spell(&mut runner, second);
    assert!(!offered_life_alternative(&runner), "the grant is spent");
}

#[test]
fn without_bloodcaster_activation_no_life_is_offered() {
    // Control: the ability was not used.
    let (mut runner, first, _) = bloodcaster_board(false);
    let _ = cast_spell(&mut runner, first);
    assert!(!offered_life_alternative(&runner));
    assert_ne!(runner.state().objects[&first].zone, Zone::Stack);
}

const SWINDLERS_SCHEME: &str = "Whenever an opponent casts a spell from their hand, you may reveal the top card of your library. If it shares a card type with that spell, counter that spell and that opponent may cast the revealed card without paying its mana cost.";

struct SchemeRun {
    runner: GameRunner,
    opp_spell: ObjectId,
    revealed: ObjectId,
    /// Who answered each optional prompt, in order.
    deciders: Vec<engine::types::player::PlayerId>,
}

/// Three players. P0 controls Swindler's Scheme; P1 (the active player) casts
/// a {1} sorcery from hand. P0's library top is a sorcery when `top_shares`,
/// else a creature card. Every "you may" is accepted.
fn swindlers_scheme_run(top_shares: bool) -> SchemeRun {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 46);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Swindler's Scheme", SWINDLERS_SCHEME);
    for i in 0..3 {
        sc.add_card_to_library_top(P0, &format!("Filler {i}"));
        sc.add_card_to_library_top(P1, &format!("P1 Card {i}"));
    }
    let revealed = if top_shares {
        sc.add_spell_to_library_top(P0, "Revealed Sorcery", false)
            .from_oracle_text("You gain 3 life.")
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 5,
            })
            .id()
    } else {
        sc.add_creature_to_library_top(P0, "Revealed Beast", 3, 3)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 2,
            })
            .id()
    };
    let opp_spell = sc
        .add_spell_to_hand_from_oracle(P1, "Opponent Sorcery", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 1,
        })
        .id();
    sc.with_mana_pool(
        P1,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    let card_id = runner.state().objects[&opp_spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: opp_spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P1 casts");
    let mut deciders = Vec::new();
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                deciders.push(*player);
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::Priority { .. }
                if runner
                    .state()
                    .stack
                    .iter()
                    .any(|e| e.source_id != opp_spell && e.id != opp_spell) =>
            {
                GameAction::PassPriority
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("answer");
    }
    SchemeRun {
        runner,
        opp_spell,
        revealed,
        deciders,
    }
}

#[test]
fn swindlers_scheme_counters_a_shared_type_and_the_caster_casts_the_revealed_card() {
    use engine::types::player::PlayerId;
    let run = swindlers_scheme_run(true);
    let st = run.runner.state();
    assert_eq!(
        st.objects[&run.opp_spell].zone,
        Zone::Graveyard,
        "countered"
    );
    assert_eq!(
        run.deciders,
        vec![P0, P1],
        "P0 chooses to reveal; the caster chooses to cast the revealed card"
    );
    // The revealed sorcery was cast (by the caster, for free) and resolved:
    // its controller gained the life, and it went to its owner's graveyard.
    assert_eq!(st.objects[&run.revealed].zone, Zone::Graveyard);
    assert_eq!(st.players[1].life, 23, "the caster controlled it");
    assert_eq!(st.players[0].life, 20);
    assert_eq!(st.players[PlayerId(2).0 as usize].life, 20);
}

#[test]
fn swindlers_scheme_leaves_the_spell_when_no_type_is_shared() {
    let run = swindlers_scheme_run(false);
    let st = run.runner.state();
    assert_eq!(run.deciders, vec![P0], "only the reveal is offered");
    assert_eq!(st.objects[&run.revealed].zone, Zone::Library);
    assert_ne!(
        st.objects[&run.opp_spell].zone,
        Zone::Graveyard,
        "the sorcery was not countered (still on the stack or resolving)"
    );
}

const MANA_BREACH: &str =
    "Whenever a player casts a spell, that player returns a land they control to its owner's hand.";

/// Mana Breach under P0; the active player `caster` casts a {1} sorcery. Each
/// of the three players controls one land. Returns the runner and the lands.
fn mana_breach_cast(caster: engine::types::player::PlayerId) -> (GameRunner, Vec<ObjectId>) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Mana Breach", MANA_BREACH);
    let lands: Vec<ObjectId> = (0..3)
        .map(|p| sc.add_basic_land(PlayerId(p), ManaColor::Green))
        .collect();
    for p in 0..3 {
        sc.add_card_to_library_top(PlayerId(p), &format!("Card {p}"));
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(caster, "Cheap Sorcery", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 1,
        })
        .id();
    sc.with_mana_pool(
        caster,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.active_player = caster;
        st.priority_player = caster;
        st.waiting_for = WaitingFor::Priority { player: caster };
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.iter().any(|e| e.id != spell) => {
                GameAction::PassPriority
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("answer");
    }
    (runner, lands)
}

#[test]
fn mana_breach_returns_a_land_of_the_opponent_who_cast() {
    let (runner, lands) = mana_breach_cast(P1);
    let zones: Vec<Zone> = lands
        .iter()
        .map(|l| runner.state().objects[l].zone)
        .collect();
    assert_eq!(
        zones,
        vec![Zone::Battlefield, Zone::Hand, Zone::Battlefield],
        "only the caster's (P1's) land is returned"
    );
}

#[test]
fn mana_breach_returns_its_controllers_land_when_they_cast() {
    // Control: P0 casts, so P0 returns its own land.
    let (runner, lands) = mana_breach_cast(P0);
    let zones: Vec<Zone> = lands
        .iter()
        .map(|l| runner.state().objects[l].zone)
        .collect();
    assert_eq!(
        zones,
        vec![Zone::Hand, Zone::Battlefield, Zone::Battlefield]
    );
}

const EYE_OF_SINGULARITY: &str = "When this enchantment enters, destroy each permanent with the same name as another permanent, except for basic lands. They can't be regenerated.\nWhenever a permanent other than a basic land enters, destroy all other permanents with that name. They can't be regenerated.";

fn colorless_pool(n: usize) -> Vec<engine::types::mana::ManaUnit> {
    use engine::types::mana::{ManaType, ManaUnit};
    (0..n)
        .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
        .collect()
}

/// Resolve the stack (casts and triggers) until P0 holds priority on an
/// empty stack.
fn settle(runner: &mut GameRunner) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..30 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => return,
            WaitingFor::OrderTriggers { triggers, .. } => {
                let order = (0..triggers.len()).collect();
                runner
                    .act(GameAction::OrderTriggers { order })
                    .expect("order triggers");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("the stack did not settle");
}

fn cast_from_hand(runner: &mut GameRunner, card: ObjectId) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    let card_id = runner.state().objects[&card].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: card,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast");
    settle(runner);
}

#[test]
fn eye_of_singularity_enters_and_destroys_every_shared_name_but_basic_lands() {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 48);
    sc.at_phase(Phase::PreCombatMain);
    let bears: Vec<ObjectId> = [P0, P0, PlayerId(2)]
        .into_iter()
        .map(|p| sc.add_creature(p, "Grizzly Bears", 2, 2).id())
        .collect();
    let wolf = sc.add_creature(P1, "Lone Wolf", 2, 2).id();
    let forests: Vec<ObjectId> = [P0, P1]
        .into_iter()
        .map(|p| sc.add_basic_land(p, ManaColor::Green))
        .collect();
    let eye = sc
        .add_enchantment_to_hand_from_oracle(P0, "Eye of Singularity", EYE_OF_SINGULARITY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 4,
        })
        .id();
    sc.with_mana_pool(P0, colorless_pool(4));
    let mut runner = sc.build();
    cast_from_hand(&mut runner, eye);
    let st = runner.state();
    for bear in &bears {
        assert_eq!(
            st.objects[bear].zone,
            Zone::Graveyard,
            "every Bears shares a name"
        );
    }
    assert_eq!(
        st.objects[&wolf].zone,
        Zone::Battlefield,
        "a unique name stays"
    );
    for forest in &forests {
        assert_eq!(
            st.objects[forest].zone,
            Zone::Battlefield,
            "basic lands are excepted"
        );
    }
    assert_eq!(st.objects[&eye].zone, Zone::Battlefield);
}

/// Eye of Singularity already on the battlefield; P1 controls a Grizzly Bears
/// and a Forest. P0 casts `entrant` (a creature) or plays a basic Forest.
fn eye_watch(entrant_name: &str, basic_land: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::types::actions::GameAction;
    let mut sc = GameScenario::new_n_player(3, 49);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Eye of Singularity", EYE_OF_SINGULARITY);
    let p1_bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let p1_forest = sc.add_basic_land(P1, ManaColor::Green);
    let entrant = if basic_land {
        sc.add_land_to_hand(P0, "Forest").id()
    } else {
        sc.add_creature_to_hand(P0, entrant_name, 2, 2)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![],
                generic: 2,
            })
            .id()
    };
    sc.with_mana_pool(P0, colorless_pool(2));
    let mut runner = sc.build();
    if basic_land {
        {
            let obj = runner.state_mut().objects.get_mut(&entrant).unwrap();
            obj.card_types
                .supertypes
                .push(engine::types::card_type::Supertype::Basic);
            obj.card_types.subtypes.push("Forest".to_string());
            obj.base_card_types = obj.card_types.clone();
        }
        let card_id = runner.state().objects[&entrant].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: entrant,
                card_id,
            })
            .expect("play the Forest");
        settle(&mut runner);
    } else {
        cast_from_hand(&mut runner, entrant);
    }
    (runner, entrant, p1_bears, p1_forest)
}

#[test]
fn eye_of_singularity_destroys_the_other_permanents_named_like_the_entrant() {
    let (runner, entrant, p1_bears, p1_forest) = eye_watch("Grizzly Bears", false);
    let st = runner.state();
    assert_eq!(
        st.objects[&entrant].zone,
        Zone::Battlefield,
        "the entrant stays"
    );
    assert_eq!(
        st.objects[&p1_bears].zone,
        Zone::Graveyard,
        "the older Bears goes"
    );
    assert_eq!(st.objects[&p1_forest].zone, Zone::Battlefield);
}

#[test]
fn eye_of_singularity_spares_unique_names_and_basic_land_entries() {
    // Control: a creature with a new name destroys nothing.
    let (runner, entrant, p1_bears, p1_forest) = eye_watch("Lone Wolf", false);
    let st = runner.state();
    assert_eq!(st.objects[&entrant].zone, Zone::Battlefield);
    assert_eq!(st.objects[&p1_bears].zone, Zone::Battlefield);
    assert_eq!(st.objects[&p1_forest].zone, Zone::Battlefield);
    // Control: a basic land entering does not trigger, so the other Forest stays.
    let (runner, entrant, _, p1_forest) = eye_watch("Forest", true);
    let st = runner.state();
    assert_eq!(st.objects[&entrant].zone, Zone::Battlefield);
    assert_eq!(st.objects[&p1_forest].zone, Zone::Battlefield);
}

const CHAMELEON_SPIRIT: &str = "As this creature enters, choose a color.\nChameleon Spirit's power and toughness are each equal to the number of permanents of the chosen color your opponents control.";

/// P0 casts Chameleon Spirit and names `color`. P1 controls two green
/// creatures, P2 one green and one red creature, P0 a green creature of its
/// own. Returns the Spirit's (power, toughness) and zone.
fn chameleon_spirit_naming(color: &str) -> ((i32, i32), Zone) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 50);
    sc.at_phase(Phase::PreCombatMain);
    for (player, name, colors) in [
        (P1, "Elf A", ManaColor::Green),
        (P1, "Elf B", ManaColor::Green),
        (PlayerId(2), "Elf C", ManaColor::Green),
        (PlayerId(2), "Goblin", ManaColor::Red),
        (P0, "Own Elf", ManaColor::Green),
    ] {
        sc.add_creature(player, name, 1, 1).with_color(vec![colors]);
    }
    let spirit = sc
        .add_creature_to_hand(P0, "Chameleon Spirit", 0, 0)
        .from_oracle_text(CHAMELEON_SPIRIT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 3,
        })
        .id();
    sc.with_mana_pool(P0, colorless_pool(3));
    let mut runner = sc.build();
    let card_id = runner.state().objects[&spirit].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spirit,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("cast");
    let mut named = false;
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { options, .. } => {
                assert!(options.iter().any(|o| o == color), "{options:?}");
                runner
                    .act(GameAction::ChooseOption {
                        choice: color.to_string(),
                    })
                    .expect("choose a color");
                named = true;
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert!(named, "the color is chosen as the Spirit enters");
    let obj = &runner.state().objects[&spirit];
    (
        (obj.power.unwrap_or(0), obj.toughness.unwrap_or(0)),
        obj.zone,
    )
}

#[test]
fn chameleon_spirit_counts_the_chosen_color_among_all_opponents() {
    // Three green permanents across both opponents; P0's own Elf doesn't count.
    assert_eq!(
        chameleon_spirit_naming("Green"),
        ((3, 3), Zone::Battlefield)
    );
}

#[test]
fn chameleon_spirit_counts_only_the_chosen_color() {
    // Control: red counts only P2's Goblin.
    assert_eq!(chameleon_spirit_naming("Red"), ((1, 1), Zone::Battlefield));
}

const GURZIGOST: &str = "At the beginning of your upkeep, sacrifice this creature unless you put two cards from your graveyard on the bottom of your library.\n{G}{G}, Discard a card: You may have this creature assign its combat damage this turn as though it weren't blocked.";

/// P0 controls Gurzigost with `in_graveyard` cards in its graveyard and
/// reaches its upkeep. `pay` answers the "unless" prompt when one is offered.
/// Returns (Gurzigost's zone, graveyard cards now on the library bottom,
/// whether a payment prompt was offered).
fn gurzigost_upkeep(in_graveyard: usize, pay: bool) -> (Zone, usize, bool) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let gurzigost = sc
        .add_creature(P0, "Gurzigost", 6, 8)
        .from_oracle_text(GURZIGOST)
        .id();
    let graveyard: Vec<ObjectId> = (0..in_graveyard)
        .map(|i| {
            sc.add_creature_to_graveyard(P0, &format!("Memory {i}"), 1, 1)
                .id()
        })
        .collect();
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    let mut offered = false;
    for _ in 0..20 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayCost {
                player, choices, ..
            } => {
                assert_eq!(player, P0);
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![choices[0]],
                    })
                    .expect("choose a graveyard card");
            }
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(player, P0);
                offered = true;
                runner
                    .act(GameAction::PayUnlessCost { pay })
                    .expect("answer the unless");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let st = runner.state();
    let library = &st.players[0].library;
    let at_bottom = graveyard
        .iter()
        .filter(|id| {
            st.objects[id].zone == Zone::Library
                && library.iter().rev().take(2).any(|bottom| bottom == *id)
        })
        .count();
    (st.objects[&gurzigost].zone, at_bottom, offered)
}

#[test]
fn gurzigost_stays_when_two_graveyard_cards_go_to_the_library_bottom() {
    assert_eq!(gurzigost_upkeep(3, true), (Zone::Battlefield, 2, true));
}

#[test]
fn gurzigost_is_sacrificed_when_its_controller_declines() {
    assert_eq!(gurzigost_upkeep(3, false), (Zone::Graveyard, 0, true));
}

#[test]
fn gurzigost_is_sacrificed_without_two_graveyard_cards() {
    // CR 118.3: a cost that can't be paid isn't paid; one card is not two.
    let (zone, at_bottom, _) = gurzigost_upkeep(1, true);
    assert_eq!((zone, at_bottom), (Zone::Graveyard, 0));
}

const FLAMESCROLL_CELEBRANT: &str = "Whenever an opponent activates an ability that isn't a mana ability, this creature deals 1 damage to that player.\n{1}{R}: This creature gets +2/+0 until end of turn.";
const PUMPER: &str = "{1}: This creature gets +1/+0 until end of turn.";
const MANA_ELF: &str = "{T}: Add {G}.";

/// P0 controls Flamescroll Celebrant. `actor` activates ability `0` of its
/// own creature (`oracle`), paid from a colorless pool. Returns every
/// player's life after the stack resolves.
fn flamescroll_after(actor: engine::types::player::PlayerId, oracle: &str) -> Vec<i32> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 51);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(P0, "Flamescroll Celebrant", 2, 3)
        .from_oracle_text(FLAMESCROLL_CELEBRANT);
    let creature = sc
        .add_creature(actor, "Activator", 1, 1)
        .from_oracle_text(oracle)
        .id();
    sc.with_mana_pool(actor, colorless_pool(1));
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.priority_player = actor;
        st.waiting_for = WaitingFor::Priority { player: actor };
    }
    runner
        .act(GameAction::ActivateAbility {
            source_id: creature,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate");
    for _ in 0..20 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (0..3).map(|p| runner.life(PlayerId(p))).collect()
}

#[test]
fn flamescroll_celebrant_pings_the_opponent_who_activates() {
    use engine::types::player::PlayerId;
    assert_eq!(flamescroll_after(P1, PUMPER), vec![20, 19, 20]);
    assert_eq!(flamescroll_after(PlayerId(2), PUMPER), vec![20, 20, 19]);
}

#[test]
fn flamescroll_celebrant_ignores_mana_abilities_and_its_controller() {
    // Control: a mana ability and P0's own activation deal no damage.
    assert_eq!(flamescroll_after(P1, MANA_ELF), vec![20, 20, 20]);
    assert_eq!(flamescroll_after(P0, PUMPER), vec![20, 20, 20]);
}

const JORN: &str = "Whenever Jorn attacks, untap each snow permanent you control.";

/// P0's Jorn attacks P1. P0 controls a tapped snow land, a tapped snow
/// creature and a tapped non-snow land; P1 controls a tapped snow land.
/// Returns whether each of those four is tapped after the trigger resolves.
fn jorn_attacks() -> [bool; 4] {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 52);
    sc.at_phase(Phase::PreCombatMain);
    let jorn = sc
        .add_creature(P0, "Jorn, God of Winter", 3, 3)
        .from_oracle_text(JORN)
        .as_snow()
        .id();
    let snow_land = sc.add_land(P0, "Snow-Covered Forest").as_snow().id();
    let snow_creature = sc.add_creature(P0, "Snow Bear", 2, 2).as_snow().id();
    let plain_land = sc.add_land(P0, "Forest").id();
    let their_snow = sc.add_land(P1, "Snow-Covered Island").as_snow().id();
    let watched = [snow_land, snow_creature, plain_land, their_snow];
    let mut runner = sc.build();
    for id in watched {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    runner.advance_to_combat();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(jorn, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("Jorn attacks");
    for _ in 0..20 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    watched.map(|id| runner.state().objects[&id].tapped)
}

#[test]
fn jorn_untaps_only_its_controllers_snow_permanents() {
    // Snow land and snow creature untap; the plain Forest and the opponent's
    // snow land stay tapped.
    assert_eq!(jorn_attacks(), [false, false, true, true]);
}

const FLOTSAM: &str = "Mill three cards. Investigate. (Create a Clue token. It's an artifact with \"{2}, Sacrifice this token: Draw a card.\")";

#[test]
fn flotsam_mills_three_and_investigates() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Top A", "Top B", "Top C", "Fourth"]);
    sc.with_library_top(P1, &["Theirs A", "Theirs B"]);
    let flotsam = sc
        .add_spell_to_hand_from_oracle(P0, "Flotsam", false, FLOTSAM)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 2,
        })
        .id();
    sc.with_mana_pool(P0, colorless_pool(2));
    let mut runner = sc.build();
    let library_before = runner.state().players[0].library.len();
    cast_from_hand(&mut runner, flotsam);
    let st = runner.state();
    assert_eq!(st.players[0].library.len(), library_before - 3);
    // The three milled cards plus Flotsam itself.
    assert_eq!(st.players[0].graveyard.len(), 4);
    assert_eq!(st.players[1].library.len(), 2, "only its controller mills");
    let clues = st
        .battlefield
        .iter()
        .filter(|id| st.objects[*id].name == "Clue" && st.objects[*id].controller == P0)
        .count();
    assert_eq!(clues, 1);
}

const CHAINED_THROATSEEKER: &str = "Infect (This creature deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)\nThis creature can't attack unless defending player is poisoned.";

/// P0's Chained Throatseeker tries to attack `defender`; P1 has a poison
/// counter, P2 has none. Returns whether the declaration is accepted.
fn throatseeker_attacks(defender: engine::types::player::PlayerId) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    let mut sc = GameScenario::new_n_player(3, 53);
    sc.at_phase(Phase::PreCombatMain);
    let seeker = sc
        .add_creature(P0, "Chained Throatseeker", 5, 5)
        .from_oracle_text_with_keywords(&["Infect"], CHAINED_THROATSEEKER)
        .id();
    let mut runner = sc.build();
    runner.state_mut().players[1].poison_counters = 1;
    runner.advance_to_combat();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(seeker, AttackTarget::Player(defender))],
            bands: vec![],
        })
        .is_ok()
        && runner.state().objects[&seeker].tapped
}

#[test]
fn chained_throatseeker_attacks_a_poisoned_defender() {
    assert!(throatseeker_attacks(P1));
}

#[test]
fn chained_throatseeker_cannot_attack_an_unpoisoned_defender() {
    use engine::types::player::PlayerId;
    assert!(!throatseeker_attacks(PlayerId(2)));
}

const VIRIDIAN_BETRAYERS: &str = "This creature has infect as long as an opponent is poisoned. (It deals damage to creatures in the form of -1/-1 counters and to players in the form of poison counters.)";

/// P0's Viridian Betrayers (1/3) attacks P1 unblocked. `p2_poison` poison
/// counters sit on P2 beforehand. Returns P1's (life, poison counters).
fn betrayers_hit_p1(p2_poison: u32) -> (i32, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 54);
    sc.at_phase(Phase::PreCombatMain);
    let betrayers = sc
        .add_creature(P0, "Viridian Betrayers", 1, 3)
        .from_oracle_text(VIRIDIAN_BETRAYERS)
        .id();
    let mut runner = sc.build();
    runner.state_mut().players[2].poison_counters = p2_poison;
    runner.advance_to_combat();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(betrayers, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("attack");
    for _ in 0..40 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            WaitingFor::Priority { .. }
                if matches!(
                    runner.state().phase,
                    Phase::EndCombat | Phase::PostCombatMain
                ) =>
            {
                break
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let p1 = &runner.state().players[PlayerId(1).0 as usize];
    (p1.life, p1.poison_counters)
}

#[test]
fn viridian_betrayers_has_infect_when_any_opponent_is_poisoned() {
    // P2's poison grants infect even though the Betrayers attack P1.
    assert_eq!(betrayers_hit_p1(1), (20, 1));
}

#[test]
fn viridian_betrayers_deals_normal_damage_without_poisoned_opponents() {
    assert_eq!(betrayers_hit_p1(0), (19, 0));
}

const THIEF_OF_BLOOD: &str = "Flying\nAs this creature enters, remove all counters from all permanents. This creature enters with a +1/+1 counter on it for each counter removed this way.";

/// P0 casts Thief of Blood (1/1). P1's creature carries two +1/+1 counters,
/// P2's creature one -1/-1 counter, and P0's artifact three charge counters
/// when `counters_on_board`. Returns the Thief's +1/+1 counters and the
/// counters left on the other permanents.
fn thief_of_blood_enters(counters_on_board: bool) -> (u32, u32) {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 55);
    sc.at_phase(Phase::PreCombatMain);
    let p1_creature = sc.add_creature(P1, "Grown Bear", 2, 2).id();
    let p2_creature = sc.add_creature(PlayerId(2), "Shrunk Bear", 3, 3).id();
    let artifact = sc
        .add_artifact_from_oracle(P0, "Charged Relic", "{T}: You gain 1 life.")
        .id();
    if counters_on_board {
        sc.with_counter(p1_creature, CounterType::Plus1Plus1, 2);
        sc.with_counter(p2_creature, CounterType::Minus1Minus1, 1);
        sc.with_counter(artifact, CounterType::Generic("charge".to_string()), 3);
    }
    let thief = sc
        .add_creature_to_hand(P0, "Thief of Blood", 1, 1)
        .from_oracle_text_with_keywords(&["Flying"], THIEF_OF_BLOOD)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![],
            generic: 6,
        })
        .id();
    sc.with_mana_pool(P0, colorless_pool(6));
    let mut runner = sc.build();
    cast_from_hand(&mut runner, thief);
    let st = runner.state();
    let left: u32 = [p1_creature, p2_creature, artifact]
        .iter()
        .map(|id| st.objects[id].counters.values().sum::<u32>())
        .sum();
    let thief_counters = st.objects[&thief]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (thief_counters, left)
}

#[test]
fn thief_of_blood_steals_every_counter_on_the_battlefield() {
    // 2 + 1 + 3 counters of any kind, from all three players' permanents.
    assert_eq!(thief_of_blood_enters(true), (6, 0));
}

#[test]
fn thief_of_blood_enters_bare_on_an_empty_board() {
    assert_eq!(thief_of_blood_enters(false), (0, 0));
}

/// P0's Gurzigost (6/8) attacks P1 and is blocked by a 2/4 Wall. When
/// `activate`, P0 first pays {G}{G} and discards a card for its ability and
/// says yes to "you may". Returns P1's life after combat, the damage on the
/// Wall, and the assignment modes Gurzigost was offered.
fn gurzigost_blocked(
    activate: bool,
) -> (
    i32,
    u32,
    Vec<engine::types::game_state::CombatDamageAssignmentMode>,
) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CombatDamageAssignmentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let gurzigost = sc
        .add_creature(P0, "Gurzigost", 6, 8)
        .from_oracle_text(GURZIGOST)
        .id();
    let wall = sc.add_creature(P1, "Wall", 2, 4).id();
    sc.add_card_to_hand(P0, "Spare Card");
    sc.with_mana_pool(
        P0,
        (0..2)
            .map(|_| ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    if activate {
        runner
            .act(GameAction::ActivateAbility {
                source_id: gurzigost,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("activate");
        for _ in 0..20 {
            match runner.state().waiting_for.clone() {
                WaitingFor::OptionalEffectChoice { .. } => {
                    runner
                        .act(GameAction::DecideOptionalEffect { accept: true })
                        .expect("yes");
                }
                WaitingFor::PayCost { choices, .. } => {
                    runner
                        .act(GameAction::SelectCards {
                            cards: vec![choices[0]],
                        })
                        .expect("discard");
                }
                WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                    runner.act(GameAction::PassPriority).expect("pass");
                }
                WaitingFor::Priority { .. } => break,
                other => panic!("unexpected prompt: {other:?}"),
            }
        }
        assert!(
            runner.state().players[0].hand.is_empty(),
            "a card was discarded"
        );
    }
    runner.advance_to_combat();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(gurzigost, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("attack");
    let mut offered = Vec::new();
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .declare_blockers(&[(wall, gurzigost)])
                    .expect("block");
            }
            WaitingFor::AssignCombatDamage {
                total_damage,
                blockers,
                assignment_modes,
                ..
            } => {
                offered = assignment_modes.clone();
                let action =
                    if assignment_modes.contains(&CombatDamageAssignmentMode::AsThoughUnblocked) {
                        GameAction::AssignCombatDamage {
                            mode: CombatDamageAssignmentMode::AsThoughUnblocked,
                            assignments: vec![],
                            trample_damage: 0,
                            controller_damage: 0,
                        }
                    } else {
                        GameAction::AssignCombatDamage {
                            mode: CombatDamageAssignmentMode::Normal,
                            assignments: vec![(blockers[0].blocker_id, total_damage)],
                            trample_damage: 0,
                            controller_damage: 0,
                        }
                    };
                runner.act(action).expect("assign");
            }
            WaitingFor::Priority { .. }
                if matches!(
                    runner.state().phase,
                    Phase::EndCombat | Phase::PostCombatMain
                ) =>
            {
                break
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    let st = runner.state();
    (runner.life(P1), st.objects[&wall].damage_marked, offered)
}

#[test]
fn gurzigost_activation_lets_it_assign_damage_as_though_unblocked() {
    use engine::types::game_state::CombatDamageAssignmentMode;
    let (life, wall_damage, offered) = gurzigost_blocked(true);
    assert!(offered.contains(&CombatDamageAssignmentMode::AsThoughUnblocked));
    assert_eq!((life, wall_damage), (14, 0));
}

#[test]
fn gurzigost_without_activation_damages_its_blocker() {
    use engine::types::game_state::CombatDamageAssignmentMode;
    let (life, _, offered) = gurzigost_blocked(false);
    assert!(!offered.contains(&CombatDamageAssignmentMode::AsThoughUnblocked));
    assert_eq!(life, 20);
}
