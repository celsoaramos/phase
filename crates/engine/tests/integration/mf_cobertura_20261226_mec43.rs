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
    let face = engine::types::card::CardFace {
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
        ..Default::default()
    };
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

const IRONCLAW_CURSE: &str = "Enchant creature\nEnchanted creature gets -0/-1.\nEnchanted creature can't block creatures with power equal to or greater than the enchanted creature's toughness.";

struct IronclawBoard {
    runner: GameRunner,
    cursed: ObjectId,
    other: ObjectId,
    big: ObjectId,
    small: ObjectId,
}

/// P0's Ironclaw Curse enchants P1's 2/4 (it becomes 2/3); P0 attacks P1 with
/// a 3/3 and a 2/2. P1 also controls an uncursed 2/4. The game waits for P1's
/// blocks.
fn ironclaw_board() -> IronclawBoard {
    use engine::game::combat::AttackTarget;
    use engine::game::game_object::AttachTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let cursed = sc.add_creature(P1, "Cursed Guard", 2, 4).id();
    let other = sc.add_creature(P1, "Other Guard", 2, 4).id();
    let big = sc.add_creature(P0, "Big Raider", 3, 3).id();
    let small = sc.add_creature(P0, "Small Raider", 2, 2).id();
    let curse = {
        let mut b = sc.add_enchantment_from_oracle(P0, "Ironclaw Curse", IRONCLAW_CURSE);
        b.with_subtypes(vec!["Aura"]);
        b.id()
    };
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&curse).unwrap().attached_to = Some(AttachTarget::Object(cursed));
        st.objects.get_mut(&cursed).unwrap().attachments.push(curse);
        engine::game::layers::mark_layers_full(st);
        engine::game::layers::flush_layers(st);
    }
    assert_eq!(pt(&runner, cursed), (Some(2), Some(3)), "-0/-1");
    assert_eq!(
        pt(&runner, other),
        (Some(2), Some(4)),
        "only the host shrinks"
    );
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (big, AttackTarget::Player(P1)),
            (small, AttackTarget::Player(P1)),
        ])
        .expect("attackers declared");
    for _ in 0..12 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    IronclawBoard {
        runner,
        cursed,
        other,
        big,
        small,
    }
}

#[test]
fn ironclaw_curse_stops_blocking_power_at_or_above_the_cursed_toughness() {
    let mut board = ironclaw_board();
    // Power 3 is equal to the cursed creature's toughness 3: no block.
    assert!(
        board
            .runner
            .declare_blockers(&[(board.cursed, board.big)])
            .is_err(),
        "the cursed 2/3 can't block the 3/3"
    );
    // The uncursed creature still blocks the 3/3, and the cursed one the 2/2.
    board
        .runner
        .declare_blockers(&[(board.other, board.big), (board.cursed, board.small)])
        .expect("legal blocks");
}

#[test]
fn ironclaw_curse_lets_the_cursed_creature_block_smaller_power() {
    let mut board = ironclaw_board();
    board
        .runner
        .declare_blockers(&[(board.cursed, board.small)])
        .expect("the cursed 2/3 blocks the 2/2");
}

const TOURACHS_CHANT: &str = "At the beginning of your upkeep, sacrifice this enchantment unless you pay {B}.\nWhenever a player puts a Forest onto the battlefield, this enchantment deals 3 damage to that player unless they put a -1/-1 counter on a creature they control.";
const THELONS_CHANT: &str = "At the beginning of your upkeep, sacrifice this enchantment unless you pay {G}.\nWhenever a player puts a Swamp onto the battlefield, this enchantment deals 3 damage to that player unless the player puts a -1/-1 counter on a creature they control.";

struct ChantRun {
    runner: GameRunner,
    /// Who was asked to pay, and the creatures they could choose.
    asked: Option<engine::types::player::PlayerId>,
    offered: Vec<ObjectId>,
    mover_bear: ObjectId,
    other_bears: Vec<ObjectId>,
}

/// Three players; P0 controls the Chant. Every player controls a 2/2. The
/// `mover` (made active) plays `land` from hand and, if asked, pays (`pay`) by
/// choosing its own 2/2.
fn chant_run(
    chant_name: &str,
    chant: &str,
    mover: engine::types::player::PlayerId,
    land: &str,
    pay: bool,
) -> ChantRun {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, chant_name, chant);
    let bears: Vec<ObjectId> = (0..3)
        .map(|p| sc.add_creature(PlayerId(p), "Grizzly Bears", 2, 2).id())
        .collect();
    let land_card = sc
        .add_land_to_hand(mover, land)
        .with_subtypes(vec![land])
        .id();
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.active_player = mover;
        st.priority_player = mover;
        st.waiting_for = WaitingFor::Priority { player: mover };
    }
    let card_id = runner.state().objects[&land_card].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land_card,
            card_id,
        })
        .expect("play the land");
    let mover_bear = bears[mover.0 as usize];
    let mut asked = None;
    let mut offered = Vec::new();
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                asked = Some(*player);
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::PayCost { choices, .. } => {
                offered = choices.clone();
                GameAction::SelectCards {
                    cards: vec![mover_bear],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    let other_bears = bears
        .iter()
        .copied()
        .filter(|id| *id != mover_bear)
        .collect();
    ChantRun {
        runner,
        asked,
        offered,
        mover_bear,
        other_bears,
    }
}

fn minus_counters(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id]
        .counters
        .get(&CounterType::Minus1Minus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn tourachs_chant_the_forest_player_pays_with_a_counter_on_their_creature() {
    let run = chant_run("Tourach's Chant", TOURACHS_CHANT, P1, "Forest", true);
    assert_eq!(run.asked, Some(P1), "the player who put the Forest pays");
    assert_eq!(
        run.offered,
        vec![run.mover_bear],
        "only a creature that player controls is offered"
    );
    assert_eq!(minus_counters(&run.runner, run.mover_bear), 1);
    assert_eq!(pt(&run.runner, run.mover_bear), (Some(1), Some(1)));
    assert!(run
        .other_bears
        .iter()
        .all(|id| minus_counters(&run.runner, *id) == 0));
    for p in 0..3 {
        assert_eq!(life_of(&run.runner, p), 20, "no damage to P{p}");
    }
}

#[test]
fn tourachs_chant_deals_three_to_the_forest_player_who_declines() {
    let run = chant_run("Tourach's Chant", TOURACHS_CHANT, P1, "Forest", false);
    assert_eq!(run.asked, Some(P1));
    assert_eq!(life_of(&run.runner, 1), 17, "3 damage to the Forest player");
    assert_eq!(life_of(&run.runner, 0), 20);
    assert_eq!(life_of(&run.runner, 2), 20);
    assert_eq!(minus_counters(&run.runner, run.mover_bear), 0);
}

#[test]
fn tourachs_chant_ignores_a_land_that_is_not_a_forest() {
    let run = chant_run("Tourach's Chant", TOURACHS_CHANT, P1, "Plains", false);
    assert_eq!(run.asked, None, "no trigger for a Plains");
    for p in 0..3 {
        assert_eq!(life_of(&run.runner, p), 20);
    }
}

#[test]
fn thelons_chant_the_swamp_player_pays_or_takes_three() {
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let paid = chant_run("Thelon's Chant", THELONS_CHANT, p2, "Swamp", true);
    assert_eq!(paid.asked, Some(p2), "\"the player\" is the Swamp's player");
    assert_eq!(paid.offered, vec![paid.mover_bear]);
    assert_eq!(minus_counters(&paid.runner, paid.mover_bear), 1);
    assert_eq!(life_of(&paid.runner, 2), 20);
    let declined = chant_run("Thelon's Chant", THELONS_CHANT, p2, "Swamp", false);
    assert_eq!(life_of(&declined.runner, 2), 17);
    assert_eq!(life_of(&declined.runner, 0), 20);
    assert_eq!(life_of(&declined.runner, 1), 20);
}

const INSTILL_FUROR: &str = "Enchant creature\nEnchanted creature has \"At the beginning of your end step, sacrifice this creature unless it attacked this turn.\"";

/// P0's Instill Furor on `host_owner`'s 2/2 (an unenchanted 2/2 of the same
/// player beside it, and a 1/1 of P0's). On P0's turn the host attacks or not, then the game
/// reaches P0's end step and the stack settles.
fn instill_furor_run(
    host_owner: engine::types::player::PlayerId,
    attack: bool,
) -> (GameRunner, ObjectId, ObjectId) {
    use engine::game::combat::AttackTarget;
    use engine::game::game_object::AttachTarget;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let host = sc.add_creature(host_owner, "Furious Bear", 2, 2).id();
    let calm = sc.add_creature(host_owner, "Calm Bear", 2, 2).id();
    // P0 always has a creature, so the turn stops at its declare-attackers step.
    sc.add_creature(P0, "Bystander", 1, 1);
    let aura = {
        let mut b = sc.add_enchantment_from_oracle(P0, "Instill Furor", INSTILL_FUROR);
        b.with_subtypes(vec!["Aura"]);
        b.id()
    };
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(host));
        st.objects.get_mut(&host).unwrap().attachments.push(aura);
        engine::game::layers::mark_layers_full(st);
        engine::game::layers::flush_layers(st);
    }
    runner.advance_to_combat();
    if matches!(
        runner.state().waiting_for,
        engine::types::game_state::WaitingFor::DeclareAttackers { .. }
    ) {
        let attacks = if attack {
            vec![(host, AttackTarget::Player(P1))]
        } else {
            vec![]
        };
        runner
            .declare_attackers(&attacks)
            .expect("attackers declared");
    }
    pass_to_end_step(&mut runner);
    settle(&mut runner);
    (runner, host, calm)
}

/// CR 603.2 + CR 608.2c + CR 508.1a: the granted end-step trigger sacrifices
/// the enchanted creature when it did not attack this turn; the unenchanted
/// creature beside it is untouched.
#[test]
fn instill_furor_sacrifices_the_creature_that_did_not_attack() {
    let (runner, host, calm) = instill_furor_run(P0, false);
    assert_eq!(runner.state().objects[&host].zone, Zone::Graveyard);
    assert_eq!(runner.state().objects[&calm].zone, Zone::Battlefield);
}

#[test]
fn instill_furor_spares_the_creature_that_attacked() {
    let (runner, host, calm) = instill_furor_run(P0, true);
    assert_eq!(
        runner.state().objects[&host].zone,
        Zone::Battlefield,
        "it attacked this turn"
    );
    assert_eq!(runner.state().objects[&calm].zone, Zone::Battlefield);
}

/// "your end step" is the enchanted creature's controller's: on P0's turn
/// the opponent's enchanted creature, which never attacked, stays.
#[test]
fn instill_furor_waits_for_the_enchanted_creatures_controllers_end_step() {
    let (runner, host, _) = instill_furor_run(P1, false);
    assert_eq!(runner.state().objects[&host].zone, Zone::Battlefield);
}

const INSUBORDINATION: &str = "Enchant creature\nAt the beginning of the end step of enchanted creature's controller, this Aura deals 2 damage to that player unless that creature attacked this turn.";

/// P1's Insubordination on P0's 2/2 (P0 also has an unenchanted 2/2). On
/// P0's turn the creature named by `attacker` attacks (or nobody does), then
/// the game reaches P0's end step and the stack settles.
fn insubordination_run(attacker: Option<bool>) -> GameRunner {
    use engine::game::combat::AttackTarget;
    use engine::game::game_object::AttachTarget;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let host = sc.add_creature(P0, "Reluctant Bear", 2, 2).id();
    let other = sc.add_creature(P0, "Eager Bear", 2, 2).id();
    let aura = {
        let mut b = sc.add_enchantment_from_oracle(P1, "Insubordination", INSUBORDINATION);
        b.with_subtypes(vec!["Aura"]);
        b.id()
    };
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(host));
        st.objects.get_mut(&host).unwrap().attachments.push(aura);
        engine::game::layers::mark_layers_full(st);
        engine::game::layers::flush_layers(st);
    }
    runner.advance_to_combat();
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        // Some(true): the enchanted creature attacks; Some(false): only the
        // other creature attacks; None: no attack.
        let attacks = match attacker {
            Some(true) => vec![(host, AttackTarget::Player(P1))],
            Some(false) => vec![(other, AttackTarget::Player(P1))],
            None => vec![],
        };
        runner
            .declare_attackers(&attacks)
            .expect("attackers declared");
    }
    pass_to_end_step(&mut runner);
    settle(&mut runner);
    runner
}

/// Passes priority (declaring no blockers) until the active player's end step.
fn pass_to_end_step(runner: &mut GameRunner) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..40 {
        if runner.state().phase == Phase::End {
            return;
        }
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner.declare_blockers(&[]).expect("no blocks");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    panic!("the end step was not reached");
}

/// CR 603.2 + CR 608.2c + CR 508.1a: at the end step of the enchanted
/// creature's controller, the Aura deals 2 damage to that player unless the
/// enchanted creature attacked this turn.
#[test]
fn insubordination_hits_the_controller_whose_creature_did_not_attack() {
    let runner = insubordination_run(None);
    assert_eq!(
        life_of(&runner, 0),
        18,
        "2 damage to the enchanted creature's controller"
    );
    assert_eq!(life_of(&runner, 1), 20);
}

#[test]
fn insubordination_spares_the_controller_whose_creature_attacked() {
    let runner = insubordination_run(Some(true));
    assert_eq!(life_of(&runner, 0), 20, "the enchanted creature attacked");
    assert_eq!(life_of(&runner, 1), 18, "the 2/2 attacker hit P1");
}

/// Control: only another creature attacked, so the enchanted one did not.
#[test]
fn insubordination_reads_the_enchanted_creature_not_any_attacker() {
    let runner = insubordination_run(Some(false));
    assert_eq!(
        life_of(&runner, 0),
        18,
        "the enchanted creature stayed home"
    );
    assert_eq!(life_of(&runner, 1), 18);
}

const CURSE_ARTIFACT: &str = "Enchant artifact\nAt the beginning of the upkeep of enchanted artifact's controller, this Aura deals 2 damage to that player unless they sacrifice that artifact.";

struct CurseArtifactRun {
    runner: GameRunner,
    asked: Option<engine::types::player::PlayerId>,
    offered: Vec<ObjectId>,
    cursed: ObjectId,
    spare: ObjectId,
}

/// P1's Curse Artifact on P0's artifact (P0 has a second artifact). The game
/// moves from the untap step into `active`'s upkeep; if asked, the payer pays
/// (`pay`) by choosing the first offered artifact.
fn curse_artifact_run(active: engine::types::player::PlayerId, pay: bool) -> CurseArtifactRun {
    use engine::game::game_object::AttachTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Untap);
    let cursed = sc.add_artifact_from_oracle(P0, "Cursed Idol", "").id();
    let spare = sc.add_artifact_from_oracle(P0, "Spare Idol", "").id();
    let aura = {
        let mut b = sc.add_enchantment_from_oracle(P1, "Curse Artifact", CURSE_ARTIFACT);
        b.with_subtypes(vec!["Aura"]);
        b.id()
    };
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(cursed));
        st.objects.get_mut(&cursed).unwrap().attachments.push(aura);
        st.active_player = active;
        st.priority_player = active;
        engine::game::layers::mark_layers_full(st);
        engine::game::layers::flush_layers(st);
    }
    runner.advance_to_upkeep();
    let mut asked = None;
    let mut offered = Vec::new();
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                asked = Some(*player);
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::WardSacrificeChoice { permanents, .. } => {
                offered = permanents.clone();
                GameAction::SelectCards {
                    cards: vec![permanents[0]],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    assert_eq!(runner.state().phase, Phase::Upkeep);
    CurseArtifactRun {
        runner,
        asked,
        offered,
        cursed,
        spare,
    }
}

/// CR 118.12a + CR 701.21a + CR 303.4b: the enchanted artifact's controller
/// may sacrifice that artifact (and only it) instead of taking 2 damage.
#[test]
fn curse_artifact_controller_sacrifices_the_enchanted_artifact() {
    let run = curse_artifact_run(P0, true);
    assert_eq!(
        run.asked,
        Some(P0),
        "the enchanted artifact's controller pays"
    );
    assert_eq!(run.offered, vec![run.cursed], "only the enchanted artifact");
    assert_eq!(
        run.runner.state().objects[&run.cursed].zone,
        Zone::Graveyard
    );
    assert_eq!(
        run.runner.state().objects[&run.spare].zone,
        Zone::Battlefield
    );
    assert_eq!(life_of(&run.runner, 0), 20);
}

#[test]
fn curse_artifact_deals_two_when_the_controller_keeps_the_artifact() {
    let run = curse_artifact_run(P0, false);
    assert_eq!(run.asked, Some(P0));
    assert_eq!(life_of(&run.runner, 0), 18);
    assert_eq!(life_of(&run.runner, 1), 20);
    assert_eq!(
        run.runner.state().objects[&run.cursed].zone,
        Zone::Battlefield
    );
}

/// Control: the Aura's controller's own upkeep is not the enchanted
/// artifact's controller's.
#[test]
fn curse_artifact_waits_for_the_enchanted_artifacts_controllers_upkeep() {
    let run = curse_artifact_run(P1, false);
    assert_eq!(run.asked, None);
    assert_eq!(life_of(&run.runner, 0), 20);
    assert_eq!(
        run.runner.state().objects[&run.cursed].zone,
        Zone::Battlefield
    );
}

const WAND_OF_ITH: &str = "{3}, {T}: Target player reveals a card at random from their hand. If it's a land card, that player discards it unless they pay 1 life. If it isn't a land card, the player discards it unless they pay life equal to its mana value. Activate only during your turn.";

/// P0 activates Wand of Ith targeting P1, whose only card in hand is a land
/// (`land`) or a {2}{R} creature card. P1 answers the unless payment with
/// `pay`. Returns the runner, the card and what P1 was asked to pay.
fn wand_of_ith_run(land: bool, pay: bool) -> (GameRunner, ObjectId, Option<String>) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaCost, ManaCostShard};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let wand = sc
        .add_artifact_from_oracle(P0, "Wand of Ith", WAND_OF_ITH)
        .id();
    let card = if land {
        sc.add_land_to_hand(P1, "Mountain").id()
    } else {
        sc.add_creature_to_hand(P1, "Hill Giant", 3, 3)
            .with_mana_cost(ManaCost::Cost {
                shards: vec![ManaCostShard::Red],
                generic: 2,
            })
            .id()
    };
    sc.with_mana_pool(P0, colorless_pool(3));
    let mut runner = sc.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: wand,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("Wand activated");
    let mut asked = None;
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(P1)),
            },
            WaitingFor::UnlessPayment { player, cost, .. } => {
                assert_eq!(*player, P1, "the target player decides");
                asked = Some(format!("{cost:?}"));
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    (runner, card, asked)
}

/// CR 118.12a + CR 119.4 + CR 202.3: a revealed nonland card costs life
/// equal to its mana value (3) to keep; declining discards it.
#[test]
fn wand_of_ith_nonland_card_costs_life_equal_to_its_mana_value() {
    let (runner, card, asked) = wand_of_ith_run(false, true);
    assert!(asked.is_some(), "P1 was offered the payment");
    assert_eq!(life_of(&runner, 1), 17, "paid 3 life (mana value 3)");
    assert_eq!(runner.state().objects[&card].zone, Zone::Hand);

    let (runner, card, _) = wand_of_ith_run(false, false);
    assert_eq!(life_of(&runner, 1), 20);
    assert_eq!(runner.state().objects[&card].zone, Zone::Graveyard);
}

/// Control: a revealed land costs 1 life, not its mana value (0).
#[test]
fn wand_of_ith_land_card_costs_one_life() {
    let (runner, card, _) = wand_of_ith_run(true, true);
    assert_eq!(life_of(&runner, 1), 19);
    assert_eq!(runner.state().objects[&card].zone, Zone::Hand);

    let (runner, card, _) = wand_of_ith_run(true, false);
    assert_eq!(life_of(&runner, 1), 20);
    assert_eq!(runner.state().objects[&card].zone, Zone::Graveyard);
}

const MISHRAS_WAR_MACHINE: &str = "Banding (Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.)\nAt the beginning of your upkeep, this creature deals 3 damage to you unless you discard a card. If it deals damage to you this way, tap it.";
const MINION_OF_LESHRAC: &str = "Protection from black\nAt the beginning of your upkeep, this creature deals 5 damage to you unless you sacrifice a creature other than this creature. If this creature deals damage to you this way, tap it.\n{T}: Destroy target creature or land.";

/// P0 controls `name` (an upkeep "deals N damage to you unless …. If it deals
/// damage to you this way, tap it" creature) and, optionally, a card in hand
/// and a second creature. The game moves into P0's upkeep; P0 answers the
/// unless payment with `pay`. Returns the runner and the creature.
fn upkeep_unless_tap_run(
    name: &str,
    keywords: &[&str],
    oracle: &str,
    power: i32,
    toughness: i32,
    with_resources: bool,
    pay: bool,
) -> (GameRunner, ObjectId, Option<ObjectId>) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Untap);
    let source = sc
        .add_creature(P0, name, power, toughness)
        .from_oracle_text_with_keywords(keywords, oracle)
        .id();
    let fodder = with_resources.then(|| {
        sc.add_card_to_hand(P0, "Spare Card");
        sc.add_creature(P0, "Fodder", 1, 1).id()
    });
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    for _ in 0..30 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P0);
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("accepted");
    }
    assert_eq!(runner.state().phase, Phase::Upkeep);
    (runner, source, fodder)
}

/// CR 120.3 + CR 608.2c: declining the discard, Mishra's War Machine deals 3
/// damage to its controller and then taps.
#[test]
fn mishras_war_machine_taps_after_dealing_its_damage() {
    let (runner, machine, _) = upkeep_unless_tap_run(
        "Mishra's War Machine",
        &["Banding"],
        MISHRAS_WAR_MACHINE,
        5,
        5,
        true,
        false,
    );
    assert_eq!(life_of(&runner, 0), 17);
    assert!(runner.state().objects[&machine].tapped);
}

/// Control: paying (discarding a card) means no damage was dealt this way, so
/// the machine stays untapped.
#[test]
fn mishras_war_machine_stays_untapped_when_the_discard_is_paid() {
    let (runner, machine, _) = upkeep_unless_tap_run(
        "Mishra's War Machine",
        &["Banding"],
        MISHRAS_WAR_MACHINE,
        5,
        5,
        true,
        true,
    );
    assert_eq!(life_of(&runner, 0), 20);
    assert!(
        runner.state().players[0].hand.is_empty(),
        "the card was discarded"
    );
    assert!(!runner.state().objects[&machine].tapped);
}

/// CR 118.12a + CR 120.3: with nothing to discard the cost can't be paid; the
/// damage happens and the machine taps.
#[test]
fn mishras_war_machine_with_an_empty_hand_deals_damage_and_taps() {
    let (runner, machine, _) = upkeep_unless_tap_run(
        "Mishra's War Machine",
        &["Banding"],
        MISHRAS_WAR_MACHINE,
        5,
        5,
        false,
        true,
    );
    assert_eq!(life_of(&runner, 0), 17);
    assert!(runner.state().objects[&machine].tapped);
}

/// CR 120.3 + CR 608.2c: Minion of Leshrac — keeping the other creature costs
/// 5 life and taps the Minion; sacrificing it spares both.
#[test]
fn minion_of_leshrac_taps_only_when_it_deals_damage() {
    let (runner, minion, fodder) = upkeep_unless_tap_run(
        "Minion of Leshrac",
        &["Protection"],
        MINION_OF_LESHRAC,
        5,
        5,
        true,
        false,
    );
    assert_eq!(life_of(&runner, 0), 15);
    assert!(runner.state().objects[&minion].tapped);
    assert_eq!(
        runner.state().objects[&fodder.unwrap()].zone,
        Zone::Battlefield
    );

    let (runner, minion, fodder) = upkeep_unless_tap_run(
        "Minion of Leshrac",
        &["Protection"],
        MINION_OF_LESHRAC,
        5,
        5,
        true,
        true,
    );
    assert_eq!(life_of(&runner, 0), 20);
    assert!(!runner.state().objects[&minion].tapped);
    assert_eq!(
        runner.state().objects[&fodder.unwrap()].zone,
        Zone::Graveyard
    );
}

const KATARA_SEEKING_REVENGE: &str = "As an additional cost to cast this spell, you may waterbend {2}. (While paying a waterbend cost, you can tap your artifacts and creatures to help. Each one pays for {1}.)\nWhen Katara enters, draw a card, then discard a card unless her additional cost was paid.\nKatara gets +1/+1 for each Lesson card in your graveyard.";

/// P0 casts Katara (free mana cost, two colorless floating for the optional
/// waterbend {2}) with one other card in hand, paying the additional cost or
/// not, and resolves its enters trigger. Returns (hand size, graveyard size).
fn katara_run(waterbend: bool) -> (usize, usize) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::ManaCost;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let katara = sc
        .add_creature_to_hand(P0, "Katara, Seeking Revenge", 3, 3)
        .from_oracle_text_with_keywords(&["Waterbend"], KATARA_SEEKING_REVENGE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.add_card_to_hand(P0, "Spare Card");
    for index in 0..5 {
        sc.add_card_to_library_top(P0, &format!("Library Card {index}"));
    }
    sc.with_mana_pool(P0, colorless_pool(2));
    let mut runner = sc.build();
    let cast = runner.cast(katara);
    let cast = if waterbend {
        cast.accept_optional()
    } else {
        cast.decline_optional()
    };
    cast.resolve();
    for _ in 0..30 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => engine::ai_support::legal_actions(state)
                .first()
                .cloned()
                .unwrap_or_else(|| panic!("no action for {other:?}")),
        };
        runner.act(action).expect("accepted");
    }
    let state = runner.state();
    assert_eq!(state.objects[&katara].zone, Zone::Battlefield);
    (
        state.players[0].hand.len(),
        state.players[0].graveyard.len(),
    )
}

/// CR 608.2c + CR 601.2b: Katara cast without waterbending draws a card and
/// then discards one.
#[test]
fn katara_discards_when_her_additional_cost_was_not_paid() {
    assert_eq!(katara_run(false), (1, 1));
}

/// Control: with the additional cost paid the discard doesn't happen.
#[test]
fn katara_keeps_the_card_when_her_additional_cost_was_paid() {
    assert_eq!(katara_run(true), (2, 0));
}

// --- Illusionist's Gambit --------------------------------------------------------

const ILLUSIONISTS_GAMBIT: &str = "Cast this spell only during the declare blockers step on an opponent's turn.\nRemove all attacking creatures from combat and untap them. After this phase, there is an additional combat phase. Each of those creatures attacks that combat if able. They can't attack you or planeswalkers you control that combat.";

struct GambitRun {
    runner: GameRunner,
    raiders: [ObjectId; 2],
    gambit: ObjectId,
}

/// Three players, P0's turn. P0's two Raiders attack P1; P1 declares no
/// blockers and, with four Islands, holds Illusionist's Gambit with priority
/// in the declare blockers step (P0 has passed).
fn gambit_board() -> GambitRun {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 41);
    sc.at_phase(Phase::BeginCombat);
    let raiders = [
        sc.add_creature(P0, "First Raider", 3, 3).id(),
        sc.add_creature(P0, "Second Raider", 2, 2).id(),
    ];
    for _ in 0..4 {
        sc.add_basic_land(P1, ManaColor::Blue);
    }
    let gambit = sc
        .add_spell_to_hand_from_oracle(P1, "Illusionist's Gambit", true, ILLUSIONISTS_GAMBIT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let mut runner = sc.build();
    runner
        .declare_attackers(&[
            (raiders[0], AttackTarget::Player(P1)),
            (raiders[1], AttackTarget::Player(P1)),
        ])
        .expect("attack");
    for _ in 0..20 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::Priority { player }
                if *player == P1 && state.phase == Phase::DeclareBlockers =>
            {
                break
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    GambitRun {
        runner,
        raiders,
        gambit,
    }
}

fn attacking_ids(runner: &GameRunner) -> Vec<ObjectId> {
    runner
        .state()
        .combat
        .as_ref()
        .map(|c| c.attackers.iter().map(|a| a.object_id).collect())
        .unwrap_or_default()
}

/// Casts the Gambit and passes until P0 is asked to declare attackers in the
/// added combat.
fn gambit_to_added_combat(run: &mut GambitRun) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    run.runner.cast(run.gambit).resolve();
    assert!(attacking_ids(&run.runner).is_empty(), "removed from combat");
    for id in run.raiders {
        assert!(!run.runner.state().objects[&id].tapped, "untapped");
    }
    for _ in 0..40 {
        let state = run.runner.state();
        match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } => return,
            WaitingFor::Priority { .. } if state.phase == Phase::BeginCombat => {
                if state.stack.is_empty() {
                    return;
                }
            }
            WaitingFor::Priority { .. } => {}
            other => panic!("unexpected {other:?}"),
        }
        assert_ne!(state.phase, Phase::PostCombatMain, "no added combat");
        run.runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("never reached the added combat");
}

/// CR 506.4 + CR 500.8 + CR 508.1d: the Gambit removes both attackers before
/// damage, untaps them and adds a combat in which each must attack — but not
/// the Gambit's caster, so they attack the other opponent.
#[test]
fn illusionists_gambit_redirects_the_attack_to_another_opponent() {
    use engine::game::combat::AttackTarget;
    let mut run = gambit_board();
    gambit_to_added_combat(&mut run);
    let [first, second] = run.raiders;
    let p2 = engine::types::player::PlayerId(2);
    assert_eq!(run.runner.state().players[1].life, 20, "no damage to P1");
    assert!(
        run.runner
            .declare_attackers(&[
                (first, AttackTarget::Player(P1)),
                (second, AttackTarget::Player(p2)),
            ])
            .is_err(),
        "they can't attack the Gambit's caster that combat"
    );
    assert!(
        run.runner
            .declare_attackers(&[(first, AttackTarget::Player(p2))])
            .is_err(),
        "each of those creatures attacks that combat if able"
    );
    run.runner
        .declare_attackers(&[
            (first, AttackTarget::Player(p2)),
            (second, AttackTarget::Player(p2)),
        ])
        .expect("both attack P2");
    pass_to_end_step(&mut run.runner);
    assert_eq!(run.runner.state().players[2].life, 15);
    assert_eq!(run.runner.state().players[1].life, 20);
}

/// Control: the requirement and the prohibition are bound to that combat; they
/// are gone once the turn ends (CR 611.2a).
#[test]
fn illusionists_gambit_effects_end_with_that_turns_combat() {
    use engine::game::combat::AttackTarget;
    let mut run = gambit_board();
    gambit_to_added_combat(&mut run);
    let p2 = engine::types::player::PlayerId(2);
    let [first, second] = run.raiders;
    let bound = |runner: &GameRunner| {
        runner
            .state()
            .transient_continuous_effects
            .iter()
            .filter(|tce| {
                matches!(
                    tce.duration,
                    engine::types::ability::Duration::UntilEndOfAddedPhase { entry: Some(_) }
                )
            })
            .count()
    };
    assert_eq!(
        bound(&run.runner),
        4,
        "attack requirement and prohibition on each of the two raiders"
    );
    run.runner
        .declare_attackers(&[
            (first, AttackTarget::Player(p2)),
            (second, AttackTarget::Player(p2)),
        ])
        .expect("both attack P2");
    pass_to_end_step(&mut run.runner);
    for _ in 0..20 {
        if run.runner.state().active_player != P0 {
            break;
        }
        run.runner
            .act(engine::types::actions::GameAction::PassPriority)
            .expect("pass");
    }
    assert_ne!(run.runner.state().active_player, P0);
    assert_eq!(bound(&run.runner), 0);
}

/// Control: the Gambit can't be cast in the declare attackers step (CR 601.3).
#[test]
fn illusionists_gambit_cant_be_cast_outside_the_declare_blockers_step() {
    let mut sc = GameScenario::new_n_player(3, 43);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        sc.add_basic_land(P1, ManaColor::Blue);
    }
    let gambit = sc
        .add_spell_to_hand_from_oracle(P1, "Illusionist's Gambit", true, ILLUSIONISTS_GAMBIT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    let mut runner = sc.build();
    runner
        .act(engine::types::actions::GameAction::PassPriority)
        .expect("pass");
    let state = runner.state();
    assert!(
        !engine::ai_support::legal_actions(state).iter().any(|a| matches!(
            a,
            engine::types::actions::GameAction::CastSpell { object_id, .. } if *object_id == gambit
        )),
        "not castable in P0's main phase"
    );
}

#[test]
fn illusionists_gambit_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Illusionist's Gambit",
            &[],
            &["Instant"],
            &[],
            ILLUSIONISTS_GAMBIT
        ),
        Vec::<String>::new()
    );
}

/// CR 118.9 + CR 601.2b: the "you may" of the granted alternative cost is the
/// caster's choice at the next cast, so the face reads clean.
#[test]
fn marshland_bloodcaster_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Marshland Bloodcaster",
            &["Flying"],
            &["Creature"],
            &["Vampire", "Warlock"],
            MARSHLAND_BLOODCASTER
        ),
        Vec::<String>::new()
    );
}

// ── Another player makes the combat declaration ─────────────────────────────

const ODRIC_MASTER_TACTICIAN: &str = "First strike (This creature deals combat damage before creatures without first strike.)\nWhenever Odric and at least three other creatures attack, you choose which creatures block this combat and how those creatures block.";

const BRUTAL_HORDECHIEF: &str = "Whenever a creature you control attacks, defending player loses 1 life and you gain 1 life.\n{3}{R/W}{R/W}: Creatures your opponents control block this turn if able, and you choose how those creatures block.";

const MASTER_WARCRAFT: &str = "Cast this spell only before attackers are declared.\nYou choose which creatures attack this turn.\nYou choose which creatures block this turn and how those creatures block.";

/// Passes priority (answering ordering prompts) until a declaration prompt
/// opens, and returns it.
fn pass_to_declaration(runner: &mut GameRunner) -> engine::types::game_state::WaitingFor {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..40 {
        let state = runner.state();
        match &state.waiting_for {
            WaitingFor::DeclareAttackers { .. } | WaitingFor::DeclareBlockers { .. } => {
                return state.waiting_for.clone();
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => {
                let action = engine::ai_support::legal_actions(state)
                    .first()
                    .cloned()
                    .unwrap_or_else(|| panic!("no action for {other:?}"));
                runner.act(action).expect("legal action");
            }
        }
    }
    panic!("no declaration prompt opened");
}

fn blocker_pairs(runner: &GameRunner) -> Vec<(ObjectId, ObjectId)> {
    let mut pairs: Vec<(ObjectId, ObjectId)> = runner
        .state()
        .combat
        .as_ref()
        .map(|c| {
            c.blocker_to_attacker
                .iter()
                .flat_map(|(blocker, attackers)| attackers.iter().map(|a| (*blocker, *a)))
                .collect()
        })
        .unwrap_or_default();
    pairs.sort();
    pairs
}

struct OdricBoard {
    runner: GameRunner,
    odric: ObjectId,
    others: Vec<ObjectId>,
    wall: ObjectId,
    bear: ObjectId,
    p2_guard: ObjectId,
}

/// Three players. P0 has Odric and `others_count` other creatures and attacks
/// P1 with all of them; P1 has a 0/4 wall and a 2/2 bear; P2 has a creature
/// that is never a defender.
fn odric_board(others_count: usize) -> OdricBoard {
    use engine::game::combat::AttackTarget;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 51);
    sc.at_phase(Phase::PreCombatMain);
    let odric = sc
        .add_creature_from_oracle(P0, "Odric, Master Tactician", 3, 4, ODRIC_MASTER_TACTICIAN)
        .with_subtypes(vec!["Human", "Soldier"])
        .id();
    let others: Vec<ObjectId> = (0..others_count)
        .map(|i| sc.add_creature(P0, &format!("Soldier {i}"), 1, 1).id())
        .collect();
    let wall = sc.add_creature(P1, "Stone Wall", 0, 4).id();
    let bear = sc.add_creature(P1, "Grizzly Bear", 2, 2).id();
    let p2_guard = sc.add_creature(p2, "Distant Guard", 2, 2).id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    let mut attacks = vec![(odric, AttackTarget::Player(P1))];
    attacks.extend(others.iter().map(|id| (*id, AttackTarget::Player(P1))));
    runner.declare_attackers(&attacks).expect("attack");
    OdricBoard {
        runner,
        odric,
        others,
        wall,
        bear,
        p2_guard,
    }
}

/// CR 101.1 + CR 509.1a: with Odric and three others attacking, Odric's
/// controller declares the defending player's blockers, from that player's
/// creatures, and the declaration stands as made.
#[test]
fn odric_controller_declares_the_defenders_blocks() {
    use engine::types::game_state::WaitingFor;
    let mut board = odric_board(3);
    let prompt = pass_to_declaration(&mut board.runner);
    let WaitingFor::DeclareBlockers {
        player,
        declaring_for,
        ..
    } = prompt
    else {
        panic!("expected the block declaration, got {prompt:?}");
    };
    assert_eq!(player, P0, "Odric's controller makes the declaration");
    assert_eq!(declaring_for, Some(P1), "for the defending player");
    // The chooser cannot block with its own creatures or with a
    // non-defending player's creature.
    assert!(board
        .runner
        .declare_blockers(&[(board.others[0], board.odric)])
        .is_err());
    assert!(board
        .runner
        .declare_blockers(&[(board.p2_guard, board.odric)])
        .is_err());
    // P0 has the bear block a 1/1 and leaves the wall home.
    board
        .runner
        .declare_blockers(&[(board.bear, board.others[0])])
        .expect("P0 declares P1's block");
    assert_eq!(
        blocker_pairs(&board.runner),
        vec![(board.bear, board.others[0])]
    );
    assert!(!blocker_pairs(&board.runner)
        .iter()
        .any(|(b, _)| *b == board.wall));
}

/// Control: with only two other attackers the trigger does not fire and the
/// defending player declares its own blocks.
#[test]
fn odric_with_two_others_leaves_blocks_to_the_defender() {
    use engine::types::game_state::WaitingFor;
    let mut board = odric_board(2);
    let prompt = pass_to_declaration(&mut board.runner);
    assert!(
        matches!(
            prompt,
            WaitingFor::DeclareBlockers {
                player,
                declaring_for: None,
                ..
            } if player == P1
        ),
        "the defender declares, got {prompt:?}"
    );
}

/// CR 509.1a + CR 611.2a: "this combat" — the next combat's blocks go back
/// to the defending player. The effect lives only until end of combat.
#[test]
fn odric_choice_expires_at_end_of_combat() {
    let mut board = odric_board(3);
    pass_to_declaration(&mut board.runner);
    board.runner.declare_blockers(&[]).expect("no blocks");
    board.runner.combat_damage();
    for _ in 0..12 {
        if board.runner.state().phase == Phase::PostCombatMain {
            break;
        }
        board
            .runner
            .act(engine::types::actions::GameAction::PassPriority)
            .expect("pass");
    }
    assert_eq!(board.runner.state().phase, Phase::PostCombatMain);
    let chooser = engine::game::combat::combat_declaration_seat(
        board.runner.state(),
        engine::types::statics::CombatDeclaration::Blockers,
        P1,
    );
    assert_eq!(chooser, (P1, None), "after combat P1 declares again");
}

#[test]
fn odric_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Odric, Master Tactician",
            &["First strike"],
            &["Creature"],
            &["Human", "Soldier"],
            ODRIC_MASTER_TACTICIAN,
        ),
        Vec::<String>::new()
    );
}

struct HordechiefBoard {
    runner: GameRunner,
    attacker: ObjectId,
    second: ObjectId,
    bear: ObjectId,
    elk: ObjectId,
}

/// Three players. P0 controls Brutal Hordechief, a 3/3 and five Plains,
/// optionally activates the ability, then attacks P1 with the 3/3 and the
/// Hordechief. P1 controls a 2/2 bear and a 2/3 elk.
fn hordechief_board(activate: bool) -> HordechiefBoard {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    let mut sc = GameScenario::new_n_player(3, 52);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let chief = sc
        .add_creature_from_oracle(P0, "Brutal Hordechief", 3, 3, BRUTAL_HORDECHIEF)
        .with_subtypes(vec!["Orc", "Warrior"])
        .id();
    let attacker = sc.add_creature(P0, "Raider", 3, 3).id();
    let bear = sc.add_creature(P1, "Grizzly Bear", 2, 2).id();
    let elk = sc.add_creature(P1, "Elk", 2, 3).id();
    let mut runner = sc.build();
    if activate {
        runner
            .act(GameAction::ActivateAbility {
                source_id: chief,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("Hordechief activated");
        for _ in 0..12 {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.act(GameAction::PassPriority).expect("pass");
        }
        assert!(runner.state().stack.is_empty(), "ability resolved");
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (attacker, AttackTarget::Player(P1)),
            (chief, AttackTarget::Player(P1)),
        ])
        .expect("attack");
    HordechiefBoard {
        runner,
        attacker,
        second: chief,
        bear,
        elk,
    }
}

/// CR 509.1a + CR 509.1c: after the activation P0 declares P1's blocks, and
/// P1's creatures must block: an empty declaration breaks the requirement,
/// one that blocks with both is accepted as P0 makes it.
#[test]
fn hordechief_makes_opponents_block_as_its_controller_chooses() {
    use engine::types::game_state::WaitingFor;
    let mut board = hordechief_board(true);
    let prompt = pass_to_declaration(&mut board.runner);
    assert!(
        matches!(
            prompt,
            WaitingFor::DeclareBlockers {
                player,
                declaring_for: Some(defender),
                ..
            } if player == P0 && defender == P1
        ),
        "P0 declares P1's blocks, got {prompt:?}"
    );
    assert!(
        board.runner.declare_blockers(&[]).is_err(),
        "P1's creatures block if able"
    );
    board
        .runner
        .declare_blockers(&[(board.bear, board.attacker), (board.elk, board.attacker)])
        .expect("both block the Raider");
    let mut expected = vec![(board.bear, board.attacker), (board.elk, board.attacker)];
    expected.sort();
    assert_eq!(blocker_pairs(&board.runner), expected);
    assert!(!blocker_pairs(&board.runner)
        .iter()
        .any(|(_, a)| *a == board.second));
}

/// Control: without the activation P1 declares its own blocks and may
/// decline to block.
#[test]
fn hordechief_without_activation_leaves_blocks_to_the_defender() {
    use engine::types::game_state::WaitingFor;
    let mut board = hordechief_board(false);
    let prompt = pass_to_declaration(&mut board.runner);
    assert!(
        matches!(
            prompt,
            WaitingFor::DeclareBlockers {
                player,
                declaring_for: None,
                ..
            } if player == P1
        ),
        "the defender declares, got {prompt:?}"
    );
    board
        .runner
        .declare_blockers(&[])
        .expect("no block is legal");
}

#[test]
fn hordechief_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Brutal Hordechief",
            &[],
            &["Creature"],
            &["Orc", "Warrior"],
            BRUTAL_HORDECHIEF,
        ),
        Vec::<String>::new()
    );
}

struct WarcraftBoard {
    runner: GameRunner,
    warcraft: ObjectId,
    p1_brute: ObjectId,
    p1_scout: ObjectId,
    p2_bear: ObjectId,
}

/// Three players on P1's turn at the beginning of combat. P0 holds Master
/// Warcraft with four Plains; P1 controls a 4/4 brute and a 1/1 scout; P2
/// controls a 2/2 bear. P0 gets priority (P1 and P2 have passed).
fn warcraft_board() -> WarcraftBoard {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 53);
    sc.at_phase(Phase::BeginCombat);
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let warcraft = sc
        .add_spell_to_hand_from_oracle(P0, "Master Warcraft", true, MASTER_WARCRAFT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::RedWhite, ManaCostShard::RedWhite],
            generic: 2,
        })
        .id();
    let p1_brute = sc.add_creature(P1, "Brute", 4, 4).id();
    let p1_scout = sc.add_creature(P1, "Scout", 1, 1).id();
    let p2_bear = sc.add_creature(p2, "Grizzly Bear", 2, 2).id();
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.act(GameAction::PassPriority).expect("P1 passes");
    runner.act(GameAction::PassPriority).expect("P2 passes");
    assert!(
        matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
        "P0 holds priority"
    );
    WarcraftBoard {
        runner,
        warcraft,
        p1_brute,
        p1_scout,
        p2_bear,
    }
}

/// CR 101.1 + CR 508.1a + CR 509.1a: Master Warcraft's caster declares the
/// active player's attacks (from that player's creatures) and then each
/// defender's blocks.
#[test]
fn master_warcraft_caster_declares_attacks_and_blocks() {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut board = warcraft_board();
    board.runner.cast(board.warcraft).resolve();
    let prompt = pass_to_declaration(&mut board.runner);
    assert!(
        matches!(
            prompt,
            WaitingFor::DeclareAttackers {
                player,
                declaring_for: Some(attacker),
                ..
            } if player == P0 && attacker == P1
        ),
        "P0 declares P1's attacks, got {prompt:?}"
    );
    // P0 sends only the 1/1 scout, at P2, and keeps the brute home.
    board
        .runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(board.p1_scout, AttackTarget::Player(p2))],
            bands: vec![],
        })
        .expect("P0 declares P1's attack");
    let attackers: Vec<ObjectId> = attacking_ids(&board.runner);
    assert_eq!(attackers, vec![board.p1_scout]);
    assert!(!attackers.contains(&board.p1_brute));
    let prompt = pass_to_declaration(&mut board.runner);
    assert!(
        matches!(
            prompt,
            WaitingFor::DeclareBlockers {
                player,
                declaring_for: Some(defender),
                ..
            } if player == P0 && defender == p2
        ),
        "P0 declares P2's blocks, got {prompt:?}"
    );
    board
        .runner
        .declare_blockers(&[(board.p2_bear, board.p1_scout)])
        .expect("P0 declares P2's block");
    assert_eq!(
        blocker_pairs(&board.runner),
        vec![(board.p2_bear, board.p1_scout)]
    );
}

/// Control: the active player still declares its own attacks without the
/// spell.
#[test]
fn master_warcraft_uncast_leaves_attacks_to_the_active_player() {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut board = warcraft_board();
    board
        .runner
        .act(GameAction::PassPriority)
        .expect("P0 passes");
    let prompt = pass_to_declaration(&mut board.runner);
    assert!(
        matches!(
            prompt,
            WaitingFor::DeclareAttackers {
                player,
                declaring_for: None,
                ..
            } if player == P1
        ),
        "P1 declares, got {prompt:?}"
    );
}

#[test]
fn master_warcraft_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes("Master Warcraft", &[], &["Instant"], &[], MASTER_WARCRAFT),
        Vec::<String>::new()
    );
}

const HIEROPHANT_BIO_TITAN: &str = "Frenzied Metabolism — As an additional cost to cast this spell, you may remove any number of +1/+1 counters from among creatures you control. This spell costs {2} less to cast for each counter removed this way.\nReach, vigilance, ward {2}\nTitanic — This creature can't be blocked by creatures with power 2 or less.";

struct BioTitanBoard {
    runner: GameRunner,
    titan: ObjectId,
    elf_a: ObjectId,
    elf_b: ObjectId,
    forests: Vec<ObjectId>,
}

/// P0 holds Hierophant Bio-Titan with `forests` Forests and controls two
/// creatures carrying three and two +1/+1 counters.
fn bio_titan_board(forests: usize) -> BioTitanBoard {
    let mut sc = GameScenario::new_n_player(2, 61);
    sc.at_phase(Phase::PreCombatMain);
    let forests = (0..forests)
        .map(|_| sc.add_basic_land(P0, ManaColor::Green))
        .collect();
    let elf_a = sc.add_creature(P0, "Elf A", 1, 1).id();
    let elf_b = sc.add_creature(P0, "Elf B", 1, 1).id();
    sc.with_counter(elf_a, CounterType::Plus1Plus1, 3);
    sc.with_counter(elf_b, CounterType::Plus1Plus1, 2);
    let titan = sc
        .add_creature_to_hand_from_oracle(P0, "Hierophant Bio-Titan", 12, 12, HIEROPHANT_BIO_TITAN)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 10,
        })
        .id();
    BioTitanBoard {
        runner: sc.build(),
        titan,
        elf_a,
        elf_b,
        forests,
    }
}

/// Casts the Titan, paying the optional cost with `removals` (none declines
/// it), and resolves it. Returns whether the cast was accepted.
fn cast_bio_titan(board: &mut BioTitanBoard, removals: &[(ObjectId, u32)]) -> bool {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CounterCostChoice, WaitingFor};
    let titan = board.titan;
    let runner = &mut board.runner;
    let card_id = runner.state().objects[&titan].card_id;
    if runner
        .act(GameAction::CastSpell {
            object_id: titan,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .is_err()
    {
        return false;
    }
    let total: u32 = removals.iter().map(|(_, n)| n).sum();
    for _ in 0..12 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                index: if removals.is_empty() { 1 } else { 0 },
            },
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: total },
            WaitingFor::PayCost { .. } => GameAction::ChooseRemoveCounterCostDistribution {
                distribution: removals
                    .iter()
                    .map(|&(object_id, count)| CounterCostChoice {
                        object_id,
                        counter_type: CounterType::Plus1Plus1,
                        count,
                    })
                    .collect(),
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            _ => break,
        };
        if runner.act(action).is_err() {
            return false;
        }
    }
    if runner.state().stack.is_empty() {
        return false;
    }
    runner.resolve_top();
    true
}

fn untapped(board: &BioTitanBoard) -> usize {
    board
        .forests
        .iter()
        .filter(|id| !board.runner.state().objects[id].tapped)
        .count()
}

/// CR 601.2b + CR 601.2f + CR 601.2h: removing five +1/+1 counters from among
/// two creatures takes {10} off the Titan, so two Forests cast it.
#[test]
fn bio_titan_costs_two_less_for_each_counter_removed() {
    let mut board = bio_titan_board(2);
    let (a, b) = (board.elf_a, board.elf_b);
    assert!(cast_bio_titan(&mut board, &[(a, 3), (b, 2)]));
    let state = board.runner.state();
    assert_eq!(state.objects[&board.titan].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&a]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(
        state.objects[&b]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        0
    );
    assert_eq!(untapped(&board), 0);
}

/// Removing three counters takes only {6} off: {4}{G}{G} taps six of seven
/// Forests and leaves the two counters on the other creature.
#[test]
fn bio_titan_reduction_follows_the_counters_actually_removed() {
    let mut board = bio_titan_board(7);
    let (a, b) = (board.elf_a, board.elf_b);
    assert!(cast_bio_titan(&mut board, &[(a, 3)]));
    let state = board.runner.state();
    assert_eq!(state.objects[&board.titan].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&b]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(2)
    );
    assert_eq!(untapped(&board), 1);
}

/// Control: declining the optional cost keeps the full {10}{G}{G}; with only
/// two Forests the Titan can't be cast and the counters stay.
#[test]
fn bio_titan_without_removing_counters_costs_full_price() {
    let mut board = bio_titan_board(2);
    let (a, titan) = (board.elf_a, board.titan);
    assert!(!cast_bio_titan(&mut board, &[]));
    let state = board.runner.state();
    assert_ne!(state.objects[&titan].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&a]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(3)
    );
}

#[test]
fn bio_titan_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Hierophant Bio-Titan",
            &[
                "Reach",
                "Vigilance",
                "Ward",
                "Titanic",
                "Frenzied Metabolism"
            ],
            &["Creature"],
            &["Tyranid"],
            HIEROPHANT_BIO_TITAN
        ),
        Vec::<String>::new()
    );
}

// --- Jegantha, the Wellspring --------------------------------------------------

const JEGANTHA: &str = "Companion — No card in your starting deck has more than one of the same mana symbol in its mana cost. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\n{T}: Add {W}{U}{B}{R}{G}. This mana can't be spent to pay generic mana costs.";

/// The same mana ability without the generic-cost restriction.
const UNRESTRICTED_FIVE_COLOR_TAP: &str = "{T}: Add {W}{U}{B}{R}{G}.";

/// P0 has tapped a five-color creature built from `oracle` for its mana
/// (`forests` Forests stay untapped) and holds a "Draw a card." sorcery
/// costing `shards` plus `generic`. Returns the runner and the sorcery.
fn five_color_pool_board(
    oracle: &str,
    forests: usize,
    shards: Vec<ManaCostShard>,
    generic: u32,
) -> (GameRunner, ObjectId) {
    use engine::types::actions::GameAction;
    let mut sc = GameScenario::new_n_player(2, 67);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..forests {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let source = sc
        .add_creature_from_oracle(P0, "Jegantha, the Wellspring", 5, 5, oracle)
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Divination Echo", false, "Draw a card.")
        .with_mana_cost(ManaCost::Cost { shards, generic })
        .id();
    let mut runner = sc.build();
    let index = runner.state().objects[&source]
        .abilities
        .iter()
        .position(engine::game::mana_abilities::is_mana_ability)
        .expect("the five-color mana ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: index,
            payment_mode: Default::default(),
        })
        .expect("tapping for five mana is legal");
    assert_eq!(pool_total(&runner), 5, "{{W}}{{U}}{{B}}{{R}}{{G}} floats");
    (runner, spell)
}

fn pool_total(runner: &GameRunner) -> usize {
    runner.state().players[0].mana_pool.total()
}

/// Casts the sorcery; returns whether it reached the stack.
fn cast_from_pool(runner: &mut GameRunner, spell: ObjectId) -> bool {
    use engine::types::actions::GameAction;
    let card_id = runner.state().objects[&spell].card_id;
    let _ = runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: vec![],
        payment_mode: Default::default(),
    });
    runner.state().objects[&spell].zone == Zone::Stack
}

#[test]
fn jegantha_mana_pays_colored_symbols() {
    let (mut runner, spell) = five_color_pool_board(
        JEGANTHA,
        0,
        vec![ManaCostShard::Red, ManaCostShard::Green],
        0,
    );
    assert!(cast_from_pool(&mut runner, spell), "{{R}}{{G}} is paid");
    assert_eq!(pool_total(&runner), 3, "{{W}}{{U}}{{B}} still float");
}

#[test]
fn jegantha_mana_cannot_pay_a_generic_symbol() {
    let (mut runner, spell) = five_color_pool_board(JEGANTHA, 0, vec![ManaCostShard::Green], 1);
    assert!(
        !cast_from_pool(&mut runner, spell),
        "{{W}}{{U}}{{B}}{{R}} can't pay the {{1}}"
    );
}

#[test]
fn jegantha_mana_pays_the_colored_part_while_other_mana_pays_generic() {
    let (mut runner, spell) = five_color_pool_board(JEGANTHA, 1, vec![ManaCostShard::Green], 1);
    assert!(
        cast_from_pool(&mut runner, spell),
        "the Forest pays {{1}} and Jegantha's {{G}} pays {{G}}"
    );
    assert_eq!(pool_total(&runner), 4, "only Jegantha's {{G}} was spent");
}

#[test]
fn unrestricted_five_color_mana_pays_a_generic_symbol() {
    let (mut runner, spell) = five_color_pool_board(
        UNRESTRICTED_FIVE_COLOR_TAP,
        0,
        vec![ManaCostShard::Green],
        1,
    );
    assert!(
        cast_from_pool(&mut runner, spell),
        "any of the four pays {{1}}"
    );
    assert_eq!(pool_total(&runner), 3);
}

#[test]
fn jegantha_mana_cannot_pay_the_generic_half_of_a_two_hybrid_symbol() {
    let (mut runner, spell) = five_color_pool_board(JEGANTHA, 0, vec![ManaCostShard::TwoWhite], 0);
    assert!(cast_from_pool(&mut runner, spell), "{{W}} pays {{2/W}}");
    assert_eq!(pool_total(&runner), 4);
}

#[test]
fn jegantha_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Jegantha, the Wellspring",
            &["Companion"],
            &["Creature"],
            &["Elemental", "Elk"],
            JEGANTHA
        ),
        Vec::<String>::new()
    );
}

// --- New Blood -----------------------------------------------------------------

const NEW_BLOOD: &str = "As an additional cost to cast this spell, tap an untapped Vampire you control.\nGain control of target creature. Change the text of that creature by replacing all instances of one creature type with Vampire.";

const GOBLIN_LORD: &str = "Other Goblin creatures you control get +1/+1.";

struct NewBloodBoard {
    runner: GameRunner,
    spell: ObjectId,
    /// P0's Vampire tapped for the additional cost.
    tapper: ObjectId,
    /// P0's other Vampire, a 2/2.
    vampire: ObjectId,
    /// P1's Goblin lord, the target.
    lord: ObjectId,
    /// P1's other Goblin, a 1/1.
    goblin: ObjectId,
}

fn new_blood_board() -> NewBloodBoard {
    let mut sc = GameScenario::new_n_player(2, 71);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::Black);
    }
    let tapper = sc
        .add_creature(P0, "Vampire Tapper", 1, 1)
        .with_subtypes(vec!["Vampire"])
        .id();
    let vampire = sc
        .add_creature(P0, "Vampire Ally", 2, 2)
        .with_subtypes(vec!["Vampire"])
        .id();
    let lord = sc
        .add_creature_from_oracle(P1, "Goblin Lord", 2, 2, GOBLIN_LORD)
        .with_subtypes(vec!["Goblin"])
        .id();
    let goblin = sc
        .add_creature(P1, "Goblin Grunt", 1, 1)
        .with_subtypes(vec!["Goblin"])
        .id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "New Blood", false, NEW_BLOOD)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
            generic: 2,
        })
        .id();
    NewBloodBoard {
        runner: sc.build(),
        spell,
        tapper,
        vampire,
        lord,
        goblin,
    }
}

/// Casts New Blood on the lord, tapping the first Vampire, names `named` and
/// resolves it.
fn cast_new_blood(board: &mut NewBloodBoard, named: &str) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let runner = &mut board.runner;
    let card_id = runner.state().objects[&board.spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: board.spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("New Blood can be cast");
    for _ in 0..12 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(board.lord)),
            },
            WaitingFor::PayCost { .. } => GameAction::SelectCards {
                cards: vec![board.tapper],
            },
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: named.to_string(),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.resolve_top();
                continue;
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the prompt answer is legal");
    }
    panic!("New Blood did not finish resolving");
}

fn power(runner: &GameRunner, id: ObjectId) -> Option<i32> {
    runner.state().objects[&id].power
}

#[test]
fn new_blood_takes_the_creature_and_turns_its_creature_type_into_vampire() {
    let mut board = new_blood_board();
    cast_new_blood(&mut board, "Goblin");
    let runner = &board.runner;
    let lord = &runner.state().objects[&board.lord];
    assert_eq!(lord.controller, P0, "control is gained");
    assert!(!lord.tapped);
    assert!(
        lord.card_types.subtypes.iter().any(|s| s == "Vampire")
            && !lord.card_types.subtypes.iter().any(|s| s == "Goblin"),
        "the type line reads Vampire: {:?}",
        lord.card_types.subtypes
    );
    assert!(
        runner.state().objects[&board.tapper].tapped,
        "the cost tapped a Vampire"
    );
    assert_eq!(
        power(runner, board.vampire),
        Some(3),
        "\"Other Vampire creatures you control get +1/+1\""
    );
    assert_eq!(
        power(runner, board.goblin),
        Some(1),
        "the Goblin lost its lord"
    );
}

#[test]
fn new_blood_naming_a_type_the_creature_lacks_changes_no_text() {
    let mut board = new_blood_board();
    cast_new_blood(&mut board, "Elf");
    let runner = &board.runner;
    let lord = &runner.state().objects[&board.lord];
    assert_eq!(lord.controller, P0, "control is still gained");
    assert!(lord.card_types.subtypes.iter().any(|s| s == "Goblin"));
    assert_eq!(
        power(runner, board.vampire),
        Some(2),
        "Vampires get nothing"
    );
    assert_eq!(
        power(runner, board.goblin),
        Some(1),
        "the lord now pumps only Goblins its new controller controls"
    );
}

#[test]
fn new_blood_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes("New Blood", &[], &["Sorcery"], &[], NEW_BLOOD),
        Vec::<String>::new()
    );
}

const ABANDONED_SARCOPHAGUS: &str = "You may cast spells that have a cycling ability from your graveyard.\nIf a card that has a cycling ability would be put into your graveyard from anywhere and it wasn't cycled, exile it instead.";
const HIEROGLYPHIC_ILLUMINATION: &str =
    "Draw two cards.\nCycling {U} ({U}, Discard this card: Draw a card.)";
const SWAMPCYCLING_CREATURE: &str =
    "Swampcycling {2} ({2}, Discard this card: Search your library for a Swamp card, reveal it, put it into your hand, then shuffle.)";

/// Abandoned Sarcophagus on P0's battlefield and five Islands' worth of {U}
/// floating, with a cycling instant ready in `instant_zone`.
fn sarcophagus_board(instant_zone: Zone) -> (GameRunner, ObjectId) {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Abandoned Sarcophagus", ABANDONED_SARCOPHAGUS);
    let instant = match instant_zone {
        Zone::Graveyard => scenario.add_spell_to_graveyard(P0, "Hieroglyphic Illumination", true),
        _ => scenario.add_spell_to_hand_from_oracle(
            P0,
            "Hieroglyphic Illumination",
            true,
            HIEROGLYPHIC_ILLUMINATION,
        ),
    }
    .from_oracle_text(HIEROGLYPHIC_ILLUMINATION)
    .with_mana_cost(ManaCost::Cost {
        shards: vec![ManaCostShard::Blue],
        generic: 3,
    })
    .id();
    scenario.with_mana_pool(
        P0,
        (0..5)
            .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]))
            .collect(),
    );
    scenario.with_library_top(P0, &["Draw A", "Draw B", "Draw C"]);
    (scenario.build(), instant)
}

#[test]
fn abandoned_sarcophagus_lets_a_cycling_spell_be_cast_from_the_graveyard_then_exiles_it() {
    let (mut runner, instant) = sarcophagus_board(Zone::Graveyard);
    assert!(
        cast_from_pool(&mut runner, instant),
        "a spell with a cycling ability is castable from the graveyard"
    );
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().players[0].hand.len(),
        2,
        "Hieroglyphic Illumination resolved and drew two"
    );
    assert_eq!(
        runner.state().objects[&instant].zone,
        Zone::Exile,
        "it would go to the graveyard without having been cycled, so it is exiled"
    );
}

#[test]
fn abandoned_sarcophagus_does_not_let_a_spell_without_cycling_be_cast_from_the_graveyard() {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Abandoned Sarcophagus", ABANDONED_SARCOPHAGUS);
    let plain = scenario
        .add_spell_to_graveyard(P0, "Divination", false)
        .from_oracle_text("Draw two cards.")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 2,
        })
        .id();
    scenario.with_mana_pool(
        P0,
        (0..5)
            .map(|_| ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    assert!(!cast_from_pool(&mut runner, plain));
    assert_eq!(runner.state().objects[&plain].zone, Zone::Graveyard);
}

#[test]
fn abandoned_sarcophagus_leaves_a_cycled_card_in_the_graveyard() {
    let (mut runner, instant) = sarcophagus_board(Zone::Hand);
    let ability_index = runner.state().objects[&instant]
        .abilities
        .iter()
        .position(|ability| {
            ability.ability_tag == Some(engine::types::ability::AbilityTag::Cycling)
        })
        .expect("synthesized cycling ability");
    runner
        .act(engine::types::actions::GameAction::ActivateAbility {
            source_id: instant,
            ability_index,
            payment_mode: Default::default(),
        })
        .expect("cycling is activatable");
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&instant].zone,
        Zone::Graveyard,
        "CR 702.29c: the card was cycled, so the replacement does not apply"
    );
    assert_eq!(
        runner.state().players[0].hand.len(),
        1,
        "cycling drew a card"
    );
}

#[test]
fn abandoned_sarcophagus_exiles_a_discarded_cycling_card_that_was_not_cycled() {
    let (mut runner, instant) = sarcophagus_board(Zone::Hand);
    let mut events = Vec::new();
    let _ = engine::game::effects::discard::discard_as_cost_for_test(
        runner.state_mut(),
        instant,
        P0,
        &mut events,
    );
    assert_eq!(
        runner.state().objects[&instant].zone,
        Zone::Exile,
        "a discard that is not a cycling cost is not cycling"
    );
}

#[test]
fn abandoned_sarcophagus_exiles_a_dying_typecycling_creature_but_not_a_plain_one() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_artifact_from_oracle(P0, "Abandoned Sarcophagus", ABANDONED_SARCOPHAGUS);
    let cycler = scenario
        .add_creature_from_oracle(P0, "Twisted Abomination", 5, 3, SWAMPCYCLING_CREATURE)
        .id();
    let plain = scenario.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let opponents_cycler = scenario
        .add_creature_from_oracle(P1, "Twisted Abomination", 5, 3, SWAMPCYCLING_CREATURE)
        .id();
    let bolt_text = "Destroy all creatures.";
    let wrath = scenario
        .add_spell_to_hand_from_oracle(P0, "Day of Judgment", false, bolt_text)
        .id();
    let mut runner = scenario.build();
    assert!(cast_from_pool(&mut runner, wrath));
    runner.advance_until_stack_empty();
    assert_eq!(
        runner.state().objects[&cycler].zone,
        Zone::Exile,
        "CR 702.29f: a typecycling card has a cycling ability"
    );
    assert_eq!(runner.state().objects[&plain].zone, Zone::Graveyard);
    assert_eq!(
        runner.state().objects[&opponents_cycler].zone,
        Zone::Graveyard,
        "only cards headed to your own graveyard are exiled"
    );
}

#[test]
fn abandoned_sarcophagus_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Abandoned Sarcophagus",
            &[],
            &["Artifact"],
            &[],
            ABANDONED_SARCOPHAGUS
        ),
        Vec::<String>::new()
    );
}

// ── Capricopian ─────────────────────────────────────────────────────────────

const CAPRICOPIAN: &str = "This creature enters with X +1/+1 counters on it.\n{2}: Put a +1/+1 counter on this creature, then you may reselect which player this creature is attacking. Only the player this creature is attacking may activate this ability and only during the declare attackers step. (It can't attack its controller.)";

/// Three players. P0's Capricopian attacks `target`; every player has two
/// Forests. Stops at `holder`'s priority in the declare attackers step.
fn capricopian_attacking(
    target: fn(&mut GameScenario) -> engine::game::combat::AttackTarget,
    holder: engine::types::player::PlayerId,
) -> (GameRunner, ObjectId) {
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let goat = scenario
        .add_creature_from_oracle(P0, "Capricopian", 2, 2, CAPRICOPIAN)
        .id();
    for player in [P0, P1, engine::types::player::PlayerId(2)] {
        scenario.add_basic_land(player, ManaColor::Green);
        scenario.add_basic_land(player, ManaColor::Green);
    }
    let attack = target(&mut scenario);
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(goat, attack)])
        .expect("the attack is legal");
    for _ in 0..6 {
        match runner.state().waiting_for {
            WaitingFor::Priority { player } if player == holder => break,
            WaitingFor::Priority { .. } => {
                runner
                    .act(engine::types::actions::GameAction::PassPriority)
                    .expect("pass");
            }
            ref other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(runner.state().phase, Phase::DeclareAttackers);
    assert_eq!(
        runner.state().waiting_for,
        WaitingFor::Priority { player: holder }
    );
    (runner, goat)
}

fn activate_capricopian(
    runner: &mut GameRunner,
    goat: ObjectId,
) -> Result<engine::types::game_state::ActionResult, engine::game::engine::EngineError> {
    runner.act(engine::types::actions::GameAction::ActivateAbility {
        source_id: goat,
        ability_index: 0,
        payment_mode: engine::types::game_state::CastPaymentMode::Auto,
    })
}

fn goat_attack_target(runner: &GameRunner, goat: ObjectId) -> engine::game::combat::AttackTarget {
    runner
        .state()
        .combat
        .as_ref()
        .expect("combat")
        .attackers
        .iter()
        .find(|info| info.object_id == goat)
        .expect("Capricopian is attacking")
        .attack_target
}

fn attack_p1(_: &mut GameScenario) -> engine::game::combat::AttackTarget {
    engine::game::combat::AttackTarget::Player(P1)
}

/// CR 602.2a + CR 508.7 + CR 508.7c: the attacked player P1 activates it, the
/// goat gets the counter, and P1 sends it at P2. Only players are offered.
#[test]
fn capricopian_attacked_player_reselects_it_onto_another_player() {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{AttackTargetChoicePurpose, WaitingFor};
    let p2 = engine::types::player::PlayerId(2);
    let (mut runner, goat) = capricopian_attacking(
        |scenario| {
            // A planeswalker P1 controls is not a "player" destination.
            scenario
                .add_planeswalker_from_oracle(
                    P1,
                    "Jace Beleren",
                    "Jace",
                    3,
                    "[+2]: Each player draws a card.",
                )
                .as_planeswalker_with_loyalty("Jace", 3);
            AttackTarget::Player(P1)
        },
        P1,
    );
    activate_capricopian(&mut runner, goat).expect("the attacked player may activate it");
    for _ in 0..8 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P1, "the activator decides");
                runner
                    .act(GameAction::DecideOptionalEffect { accept: true })
                    .expect("accept");
            }
            WaitingFor::EntryAttackTargetChoice {
                player,
                valid_targets,
                purpose,
                ..
            } => {
                assert_eq!(player, P1);
                assert_eq!(purpose, AttackTargetChoicePurpose::Reselect);
                let mut offered = valid_targets.clone();
                offered.sort_by_key(|t| format!("{t:?}"));
                assert_eq!(
                    offered,
                    vec![AttackTarget::Player(P1), AttackTarget::Player(p2)],
                    "players only, never the planeswalker"
                );
                runner
                    .act(GameAction::ChooseEntryAttackTarget {
                        target: AttackTarget::Player(p2),
                    })
                    .expect("choose P2");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(goat_attack_target(&runner, goat), AttackTarget::Player(p2));
    assert_eq!(
        runner
            .state()
            .objects
            .get(&goat)
            .unwrap()
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(1)
    );
}

/// CR 602.2a: neither the goat's controller nor a player it is not attacking
/// may activate it.
#[test]
fn capricopian_only_the_attacked_player_may_activate_it() {
    let (mut runner, goat) = capricopian_attacking(attack_p1, P0);
    assert!(
        activate_capricopian(&mut runner, goat).is_err(),
        "controller"
    );
    let (mut runner, goat) = capricopian_attacking(attack_p1, engine::types::player::PlayerId(2));
    assert!(
        activate_capricopian(&mut runner, goat).is_err(),
        "P2 is not attacked"
    );
}

/// Ruling: attacking a planeswalker, nobody may activate it — not even that
/// planeswalker's controller.
#[test]
fn capricopian_attacking_a_planeswalker_cannot_be_activated() {
    let (mut runner, goat) = capricopian_attacking(
        |scenario| {
            let jace = scenario
                .add_planeswalker_from_oracle(
                    P1,
                    "Jace Beleren",
                    "Jace",
                    3,
                    "[+2]: Each player draws a card.",
                )
                .as_planeswalker_with_loyalty("Jace", 3)
                .id();
            engine::game::combat::AttackTarget::Planeswalker(jace)
        },
        P1,
    );
    assert!(activate_capricopian(&mut runner, goat).is_err());
}

#[test]
fn capricopian_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Capricopian",
            &[],
            &["Creature"],
            &["Goat", "Hydra"],
            CAPRICOPIAN
        ),
        Vec::<String>::new()
    );
}

// ── Tahngarth, First Mate ───────────────────────────────────────────────────

const TAHNGARTH: &str = "Tahngarth can't be blocked by more than one creature.\nWhenever an opponent attacks with one or more creatures, if Tahngarth is tapped, you may have that opponent gain control of Tahngarth until end of combat. If you do, choose a player or planeswalker that opponent is attacking. Tahngarth is attacking that player or planeswalker.";

/// Three players. P1 owns a Tahngarth (`tapped` or not); P0 attacks P1 with
/// one Bear and P2 with another. Returns the runner just after the attack.
fn tahngarth_board(tapped: bool) -> (GameRunner, ObjectId) {
    use engine::game::combat::AttackTarget;
    let p2 = engine::types::player::PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let tahngarth = scenario
        .add_creature_from_oracle(P1, "Tahngarth, First Mate", 5, 5, TAHNGARTH)
        .id();
    let bear_a = scenario.add_creature(P0, "Bear A", 2, 2).id();
    let bear_b = scenario.add_creature(P0, "Bear B", 2, 2).id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&tahngarth)
        .unwrap()
        .tapped = tapped;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (bear_a, AttackTarget::Player(P1)),
            (bear_b, AttackTarget::Player(p2)),
        ])
        .expect("the attack is legal");
    (runner, tahngarth)
}

/// Answer prompts until the stack is empty: accept every "you may", pick
/// `choice` when asked for an attack destination (recording the offer).
fn drive_tahngarth(
    runner: &mut GameRunner,
    accept: bool,
    choice: engine::game::combat::AttackTarget,
) -> Option<Vec<engine::game::combat::AttackTarget>> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut offered = None;
    for _ in 0..24 {
        match runner.state().waiting_for.clone() {
            WaitingFor::OptionalEffectChoice { player, .. } => {
                assert_eq!(player, P1, "Tahngarth's controller decides");
                runner
                    .act(GameAction::DecideOptionalEffect { accept })
                    .expect("decide");
            }
            WaitingFor::EntryAttackTargetChoice {
                player,
                valid_targets,
                ..
            } => {
                assert_eq!(player, P1, "Tahngarth's owner chooses");
                let mut sorted = valid_targets.clone();
                sorted.sort_by_key(|t| format!("{t:?}"));
                offered = Some(sorted);
                runner
                    .act(GameAction::ChooseEntryAttackTarget { target: choice })
                    .expect("choose");
            }
            WaitingFor::OrderTriggers { triggers, .. } => {
                let order = (0..triggers.len()).collect();
                runner
                    .act(GameAction::OrderTriggers { order })
                    .expect("order");
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    offered
}

fn tahngarth_attack(
    runner: &GameRunner,
    id: ObjectId,
) -> Option<engine::game::combat::AttackTarget> {
    runner
        .state()
        .combat
        .as_ref()
        .and_then(|combat| combat.attackers.iter().find(|info| info.object_id == id))
        .map(|info| info.attack_target)
}

/// CR 508.4 + CR 508.6: P1 hands Tahngarth to the attacking P0 and sends it at
/// one of the players P0 is attacking; it never "attacked", and control comes
/// back after combat.
#[test]
fn tahngarth_joins_the_opponents_attack_against_a_player_they_attack() {
    use engine::game::combat::AttackTarget;
    let p2 = engine::types::player::PlayerId(2);
    let (mut runner, tahngarth) = tahngarth_board(true);
    let offered = drive_tahngarth(&mut runner, true, AttackTarget::Player(p2));
    assert_eq!(
        offered,
        Some(vec![AttackTarget::Player(P1), AttackTarget::Player(p2)]),
        "the players P0 is attacking"
    );
    assert_eq!(
        runner.state().objects.get(&tahngarth).unwrap().controller,
        P0
    );
    assert_eq!(
        tahngarth_attack(&runner, tahngarth),
        Some(AttackTarget::Player(p2))
    );
    // CR 506.4: through combat; at end of combat control returns to P1.
    for _ in 0..60 {
        if matches!(runner.state().phase, Phase::PostCombatMain) {
            break;
        }
        match runner.state().waiting_for.clone() {
            engine::types::game_state::WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(engine::types::actions::GameAction::DeclareBlockers {
                        assignments: Vec::new(),
                    })
                    .expect("no blocks");
            }
            _ => {
                runner
                    .act(engine::types::actions::GameAction::PassPriority)
                    .expect("pass");
            }
        }
    }
    let life = |player: engine::types::player::PlayerId| {
        runner
            .state()
            .players
            .iter()
            .find(|p| p.id == player)
            .unwrap()
            .life
    };
    assert_eq!(life(p2), 20 - 2 - 5, "a Bear and Tahngarth hit P2");
    assert_eq!(life(P1), 20 - 2);
    assert_eq!(
        runner.state().objects.get(&tahngarth).unwrap().controller,
        P1
    );
}

/// Declining keeps Tahngarth home; an untapped Tahngarth never triggers.
#[test]
fn tahngarth_stays_out_when_declined_or_untapped() {
    use engine::game::combat::AttackTarget;
    let (mut runner, tahngarth) = tahngarth_board(true);
    assert_eq!(
        drive_tahngarth(&mut runner, false, AttackTarget::Player(P1)),
        None
    );
    assert_eq!(
        runner.state().objects.get(&tahngarth).unwrap().controller,
        P1
    );
    assert_eq!(tahngarth_attack(&runner, tahngarth), None);

    let (mut runner, tahngarth) = tahngarth_board(false);
    assert_eq!(
        drive_tahngarth(&mut runner, true, AttackTarget::Player(P1)),
        None
    );
    assert_eq!(
        runner.state().objects.get(&tahngarth).unwrap().controller,
        P1
    );
    assert_eq!(tahngarth_attack(&runner, tahngarth), None);
}

#[test]
fn tahngarth_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Tahngarth, First Mate",
            &[],
            &["Creature"],
            &["Minotaur", "Warrior"],
            TAHNGARTH
        ),
        Vec::<String>::new()
    );
}

/// CR 101.1 + CR 508.1a + CR 509.1a: four players, Master Warcraft cast on
/// P1's turn. Every declaration is answered with an action the AI's legal
/// action enumeration offers to the prompted player, and the game reaches the
/// postcombat main phase without stalling: the caster P0 is prompted for P1's
/// attacks and for each attacked defender's blocks.
#[test]
fn master_warcraft_declarations_are_answerable_from_ai_legal_actions_in_four_players() {
    use engine::ai_support::legal_actions;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let p3 = engine::types::player::PlayerId(3);
    let mut sc = GameScenario::new_n_player(4, 54);
    sc.at_phase(Phase::BeginCombat);
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let warcraft = sc
        .add_spell_to_hand_from_oracle(P0, "Master Warcraft", true, MASTER_WARCRAFT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::RedWhite, ManaCostShard::RedWhite],
            generic: 2,
        })
        .id();
    sc.add_creature(P1, "Brute", 4, 4);
    sc.add_creature(P1, "Scout", 1, 1);
    sc.add_creature(p2, "Grizzly Bear", 2, 2);
    sc.add_creature(p3, "Wall", 0, 4);
    let mut runner = sc.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = WaitingFor::Priority { player: P1 };
    }
    for _ in 0..3 {
        runner.act(GameAction::PassPriority).expect("pass to P0");
    }
    assert!(matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0));
    runner.cast(warcraft).resolve();

    let mut declarations = Vec::new();
    for _ in 0..120 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        let waiting = runner.state().waiting_for.clone();
        let action = match &waiting {
            WaitingFor::DeclareAttackers {
                player,
                declaring_for,
                ..
            }
            | WaitingFor::DeclareBlockers {
                player,
                declaring_for,
                ..
            } => {
                declarations.push((waiting.variant_name(), *player, *declaring_for));
                // The richest offered declaration: the AI's candidates.
                legal_actions(runner.state())
                    .into_iter()
                    .filter(|action| {
                        matches!(
                            action,
                            GameAction::DeclareAttackers { .. }
                                | GameAction::DeclareBlockers { .. }
                        )
                    })
                    .max_by_key(|action| match action {
                        GameAction::DeclareAttackers { attacks, .. } => attacks.len(),
                        GameAction::DeclareBlockers { assignments } => assignments.len(),
                        _ => 0,
                    })
                    .unwrap_or_else(|| panic!("the AI is offered no declaration for {waiting:?}"))
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner
            .act(action.clone())
            .unwrap_or_else(|error| panic!("{action:?} rejected: {error:?}"));
    }
    assert_eq!(
        runner.state().phase,
        Phase::PostCombatMain,
        "{declarations:?}"
    );
    assert_eq!(
        declarations.first(),
        Some(&("DeclareAttackers", P0, Some(P1))),
        "{declarations:?}"
    );
    assert!(
        declarations
            .iter()
            .skip(1)
            .all(|(kind, player, for_whom)| *kind == "DeclareBlockers"
                && *player == P0
                && matches!(for_whom, Some(d) if *d == p2 || *d == p3 || *d == P0)),
        "{declarations:?}"
    );
}

const INFINITE_REFLECTION: &str = "Enchant creature\nWhen this Aura enters attached to a creature, each other nontoken creature you control becomes a copy of that creature.\nNontoken creatures you control enter as a copy of enchanted creature.";
const ESSENCE_OF_THE_WILD: &str = "Creatures you control enter as a copy of Essence of the Wild.";

/// Pass priority until the stack is empty and P0 holds priority again.
fn settle_stack(runner: &mut GameRunner) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..40 {
        match runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            ref other => panic!("unexpected prompt: {other:?}"),
        }
    }
    panic!("stack did not settle");
}

fn name_and_pt(runner: &GameRunner, id: ObjectId) -> (String, Option<i32>, Option<i32>) {
    let obj = &runner.state().objects[&id];
    (obj.name.clone(), obj.power, obj.toughness)
}

/// Gives P1 priority in its own precombat main phase.
fn hand_turn_to_p1(runner: &mut GameRunner) {
    use engine::types::game_state::WaitingFor;
    let state = runner.state_mut();
    state.active_player = P1;
    state.priority_player = P1;
    state.waiting_for = WaitingFor::Priority { player: P1 };
}

/// CR 614.1c + CR 707.2: P0's creature spells enter as copies of Essence of
/// the Wild; P1's do not.
#[test]
fn essence_of_the_wild_makes_your_creatures_enter_as_copies() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Essence of the Wild", 6, 6, ESSENCE_OF_THE_WILD)
        .with_subtypes(vec!["Avatar"]);
    let bear = sc.add_creature_to_hand(P0, "Grizzly Bears", 2, 2).id();
    let p1_bear = sc.add_creature_to_hand(P1, "Runeclaw Bear", 2, 2).id();
    let mut runner = sc.build();
    runner.cast(bear).free_cast().resolve();
    settle_stack(&mut runner);
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    assert_eq!(
        name_and_pt(&runner, bear),
        ("Essence of the Wild".to_string(), Some(6), Some(6))
    );
    hand_turn_to_p1(&mut runner);
    runner.cast(p1_bear).free_cast().resolve();
    assert_eq!(runner.state().objects[&p1_bear].zone, Zone::Battlefield);
    assert_eq!(
        name_and_pt(&runner, p1_bear),
        ("Runeclaw Bear".to_string(), Some(2), Some(2)),
        "an opponent's creature enters as itself"
    );
}

#[test]
fn essence_of_the_wild_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Essence of the Wild",
            &[],
            &["Creature"],
            &["Avatar"],
            ESSENCE_OF_THE_WILD
        ),
        Vec::<String>::new()
    );
}

/// CR 303.4 + CR 707.2 + CR 614.1c: Infinite Reflection enchants P0's 4/4
/// Brute. Its enter trigger turns P0's other nontoken creature into a Brute
/// (P1's creature is untouched), and P0's next creature spell enters as a
/// Brute.
#[test]
fn infinite_reflection_copies_the_enchanted_creature_now_and_on_entry() {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let brute = sc.add_creature(P0, "Brute", 4, 4).id();
    let scout = sc.add_creature(P0, "Scout", 1, 1).id();
    let p1_bear = sc.add_creature(P1, "Runeclaw Bear", 2, 2).id();
    let reflection = sc
        .add_enchantment_to_hand_from_oracle(P0, "Infinite Reflection", INFINITE_REFLECTION)
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["Enchant"], INFINITE_REFLECTION)
        .id();
    let bear = sc.add_creature_to_hand(P0, "Grizzly Bears", 2, 2).id();
    let mut runner = sc.build();
    runner
        .cast(reflection)
        .free_cast()
        .target_object(brute)
        .resolve();
    settle_stack(&mut runner);
    assert_eq!(runner.state().objects[&reflection].zone, Zone::Battlefield);
    assert_eq!(
        name_and_pt(&runner, scout),
        ("Brute".to_string(), Some(4), Some(4)),
        "the other nontoken creature becomes a copy"
    );
    assert_eq!(
        name_and_pt(&runner, brute),
        ("Brute".to_string(), Some(4), Some(4))
    );
    assert_eq!(
        name_and_pt(&runner, p1_bear),
        ("Runeclaw Bear".to_string(), Some(2), Some(2)),
        "an opponent's creature is not copied"
    );
    runner.cast(bear).free_cast().resolve();
    settle_stack(&mut runner);
    assert_eq!(
        name_and_pt(&runner, bear),
        ("Brute".to_string(), Some(4), Some(4)),
        "a nontoken creature enters as a copy of the enchanted creature"
    );
}

#[test]
fn infinite_reflection_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Infinite Reflection",
            &["Enchant"],
            &["Enchantment"],
            &["Aura"],
            INFINITE_REFLECTION
        ),
        Vec::<String>::new()
    );
}

const SIN: &str = "Flying, trample\nAs Sin enters, remove all counters from any number of artifacts, creatures, and enchantments. Sin enters with X +1/+1 counters on it, where X is twice the number of counters removed this way.\nWhen Sin dies, put its counters on target creature you control, then shuffle this card into its owner's library.";

struct SinBoard {
    runner: GameRunner,
    sin: ObjectId,
    elf: ObjectId,
    relic: ObjectId,
    other: ObjectId,
}

/// P0 holds Sin; P0's Elf has two +1/+1 counters, P1's Relic (an artifact)
/// has three charge counters, and P1's Other creature has one +1/+1 counter.
fn sin_board() -> SinBoard {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let sin = sc
        .add_creature_to_hand(P0, "Sin, Unending Cataclysm", 5, 5)
        .with_subtypes(vec!["Leviathan", "Avatar"])
        .from_oracle_text_with_keywords(&["Flying", "Trample"], SIN)
        .id();
    let elf = sc.add_creature(P0, "Elf", 1, 1).id();
    let other = sc.add_creature(P1, "Other", 2, 2).id();
    let relic = sc.add_artifact_from_oracle(P1, "Relic", "").id();
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects
            .get_mut(&elf)
            .unwrap()
            .counters
            .insert(CounterType::Plus1Plus1, 2);
        st.objects
            .get_mut(&other)
            .unwrap()
            .counters
            .insert(CounterType::Plus1Plus1, 1);
        st.objects
            .get_mut(&relic)
            .unwrap()
            .counters
            .insert(CounterType::Generic("charge".to_string()), 3);
    }
    SinBoard {
        runner,
        sin,
        elf,
        relic,
        other,
    }
}

fn counters_on(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].counters.values().sum()
}

/// Cast Sin and answer its as-enters choice with `chosen`.
fn cast_sin(board: &mut SinBoard, chosen: &[ObjectId]) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    board.runner.cast(board.sin).free_cast().resolve();
    for _ in 0..40 {
        let action = match board.runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if board.runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => {
                let offered = engine::ai_support::legal_actions(board.runner.state());
                let pick = offered
                    .iter()
                    .find(|action| match action {
                        GameAction::SelectCards { cards } => {
                            let mut a = cards.clone();
                            a.sort();
                            let mut b = chosen.to_vec();
                            b.sort();
                            a == b
                        }
                        GameAction::SelectTargets { targets } => {
                            let mut a: Vec<ObjectId> = targets
                                .iter()
                                .filter_map(|t| match t {
                                    engine::types::ability::TargetRef::Object(id) => Some(*id),
                                    _ => None,
                                })
                                .collect();
                            a.sort();
                            let mut b = chosen.to_vec();
                            b.sort();
                            a == b
                        }
                        _ => false,
                    })
                    .cloned()
                    .unwrap_or_else(|| {
                        panic!("no answer {chosen:?} for {other:?}; offered {offered:?}")
                    });
                pick
            }
        };
        board
            .runner
            .act(action.clone())
            .unwrap_or_else(|e| panic!("{action:?}: {e:?}"));
    }
    panic!("Sin did not settle");
}

/// CR 614.1c + CR 614.12a + CR 608.2c: Sin removes every counter from the
/// chosen permanents (any controller) and enters with twice that many
/// +1/+1 counters; an unchosen permanent keeps its counters.
#[test]
fn sin_enters_with_twice_the_counters_it_removed() {
    let mut board = sin_board();
    let chosen = [board.elf, board.relic];
    cast_sin(&mut board, &chosen);
    let runner = &board.runner;
    assert_eq!(runner.state().objects[&board.sin].zone, Zone::Battlefield);
    assert_eq!(counters_on(runner, board.elf), 0);
    assert_eq!(counters_on(runner, board.relic), 0);
    assert_eq!(
        counters_on(runner, board.other),
        1,
        "unchosen keeps its counter"
    );
    assert_eq!(
        runner.state().objects[&board.sin]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(10),
        "twice the five removed"
    );
}

/// Control: choosing nothing removes nothing and Sin enters without counters.
#[test]
fn sin_choosing_nothing_enters_without_counters() {
    let mut board = sin_board();
    cast_sin(&mut board, &[]);
    let runner = &board.runner;
    assert_eq!(counters_on(runner, board.elf), 2);
    assert_eq!(counters_on(runner, board.relic), 3);
    assert_eq!(counters_on(runner, board.sin), 0);
}

#[test]
fn sin_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Sin, Unending Cataclysm",
            &["Flying", "Trample"],
            &["Creature"],
            &["Leviathan", "Avatar"],
            SIN
        ),
        Vec::<String>::new()
    );
}

/// CR 603.10a + CR 122.2: when Sin dies, its last-known counters go on the
/// target creature P0 controls, then Sin is shuffled into P0's library. P1's
/// creature is not a legal target and gets nothing.
#[test]
fn sin_dying_moves_its_counters_and_shuffles_itself_away() {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    let sin = sc
        .add_creature(P0, "Sin, Unending Cataclysm", 5, 5)
        .with_subtypes(vec!["Leviathan", "Avatar"])
        .from_oracle_text_with_keywords(&["Flying", "Trample"], SIN)
        .id();
    let elf = sc.add_creature(P0, "Elf", 1, 1).id();
    let other = sc.add_creature(P1, "Other", 2, 2).id();
    let doom = sc
        .add_spell_to_hand_from_oracle(P0, "Doom Blade", true, "Destroy target creature.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&sin)
        .unwrap()
        .counters
        .insert(CounterType::Plus1Plus1, 6);
    runner.cast(doom).target_objects(&[sin]).resolve();
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(engine::types::ability::TargetRef::Object(elf)),
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("act");
    }
    let state = runner.state();
    assert_eq!(
        state.objects[&elf]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied(),
        Some(6),
        "Sin's six counters move to the Elf"
    );
    assert_eq!(counters_on(&runner, other), 0);
    let owner_library = &state.players.iter().find(|p| p.id == P0).unwrap().library;
    assert!(
        owner_library
            .iter()
            .any(|id| state.objects[id].name == "Sin, Unending Cataclysm"),
        "Sin is shuffled into its owner's library"
    );
}

// ---------------------------------------------------------------------------
// Strong, the Brutish Thespian
// ---------------------------------------------------------------------------

const STRONG: &str = "Ward {2}\nEnrage — Whenever Strong is dealt damage, you get three rad counters and put three +1/+1 counters on Strong.\nYou gain life rather than lose life from radiation.";

#[test]
fn strong_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Strong, the Brutish Thespian",
        &["Ward"],
        &["Legendary", "Creature"],
        &["Mutant", "Berserker"],
        STRONG,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0 starts its precombat main with three rad counters and three nonland
/// cards on top of its library, with or without Strong. Returns P0's life
/// change and rad counters once the rad trigger resolves.
fn strong_radiation(with_strong: bool) -> (i32, u32) {
    use engine::types::actions::GameAction;
    use engine::types::player::PlayerCounterKind;
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::Draw);
    if with_strong {
        sc.add_creature_from_oracle(P0, "Strong, the Brutish Thespian", 7, 7, STRONG);
    }
    sc.with_library_top(P0, &["Relic A", "Relic B", "Relic C", "Relic D"]);
    let mut runner = sc.build();
    runner.state_mut().players[0].add_player_counters(&PlayerCounterKind::Rad, 3);
    let before = runner.state().players[0].life;
    let rad =
        |runner: &GameRunner| runner.state().players[0].player_counter(&PlayerCounterKind::Rad);
    for _ in 0..40 {
        let s = runner.state();
        if s.phase == Phase::PreCombatMain && s.stack.is_empty() && rad(&runner) == 0 {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(runner.state().phase, Phase::PreCombatMain);
    (runner.state().players[0].life - before, rad(&runner))
}

/// CR 728.1 + CR 614.1a: the three lives radiation would take are gained.
#[test]
fn strong_turns_radiation_loss_into_gain() {
    assert_eq!(strong_radiation(true), (3, 0));
}

/// Control: without Strong, radiation takes three life.
#[test]
fn radiation_without_strong_loses_life() {
    assert_eq!(strong_radiation(false), (-3, 0));
}

/// Control: a loss that is not from radiation is still a loss with Strong.
#[test]
fn strong_does_not_touch_other_life_loss() {
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Strong, the Brutish Thespian", 7, 7, STRONG);
    let drain = sc
        .add_spell_to_hand_from_oracle(P0, "Probe Drain", false, "Target player loses 2 life.")
        .id();
    let mut runner = sc.build();
    let before = runner.state().players[0].life;
    runner.cast(drain).free_cast().target_player(P0).resolve();
    settle_stack(&mut runner);
    assert_eq!(runner.state().players[0].life - before, -2);
}

// ---------------------------------------------------------------------------
// Phyrexian Vindicator
// ---------------------------------------------------------------------------

const PHYREXIAN_VINDICATOR: &str = "Flying\nIf damage would be dealt to this creature, prevent that damage. When damage is prevented this way, this creature deals that much damage to any other target.";

#[test]
fn phyrexian_vindicator_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Phyrexian Vindicator",
        &["Flying"],
        &["Creature"],
        &["Phyrexian", "Horror"],
        PHYREXIAN_VINDICATOR,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// CR 615.5 + CR 603.12: a Shock at the Vindicator is prevented, and the
/// reflexive trigger sends the 2 damage to the target its controller picks —
/// never the Vindicator itself ("any other target").
#[test]
fn phyrexian_vindicator_sends_prevented_damage_to_another_target() {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    let vindicator = sc
        .add_creature_from_oracle(P0, "Phyrexian Vindicator", 4, 3, PHYREXIAN_VINDICATOR)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, "This deals 2 damage to any target.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    let p2_life = runner.state().players[2].life;
    runner.cast(shock).target_objects(&[vindicator]).commit();
    let mut prompted = false;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TriggerTargetSelection { .. } => {
                prompted = true;
                let offered = engine::ai_support::legal_actions(runner.state());
                assert!(
                    !offered.iter().any(|a| matches!(
                        a,
                        GameAction::ChooseTarget { target: Some(TargetRef::Object(id)) } if *id == vindicator
                    )),
                    "the Vindicator is not \"any other target\": {offered:?}"
                );
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(p2)),
                }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("act");
    }
    assert!(prompted, "the reflexive trigger asks for its target");
    assert_eq!(runner.state().objects[&vindicator].damage_marked, 0);
    assert_eq!(runner.state().players[2].life, p2_life - 2);
}

// Verbatim Oracle text (Scryfall).
const OKK: &str = "This creature can't attack unless a creature with greater power also attacks.\nThis creature can't block unless a creature with greater power also blocks.";
const ORCISH_CONSCRIPTS: &str = "This creature can't attack unless at least two other creatures attack.\nThis creature can't block unless at least two other creatures block.";
const SCARRED_PUMA: &str =
    "This creature can't attack unless a black or green creature also attacks.";

#[test]
fn companion_combat_restrictions_have_no_coverage_gaps() {
    for (name, subtypes, oracle) in [
        ("Okk", ["Goblin"], OKK),
        ("Orcish Conscripts", ["Orc"], ORCISH_CONSCRIPTS),
        ("Scarred Puma", ["Cat"], SCARRED_PUMA),
    ] {
        let gaps = gaps_with_subtypes(name, &[], &["Creature"], &subtypes, oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

/// P0's attack with `restricted` (built from `oracle`) plus the named
/// companions, each `(name, power, colors)`, at P1. Returns whether the
/// declaration was accepted.
fn companion_attack(
    oracle: &str,
    restricted_power: i32,
    companions: &[(&str, i32, Vec<ManaColor>)],
    declare_restricted: bool,
) -> bool {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(2, 11);
    sc.at_phase(Phase::PreCombatMain);
    let restricted = sc
        .add_creature_from_oracle(P0, "Restricted", restricted_power, 4, oracle)
        .id();
    let mut attackers = Vec::new();
    if declare_restricted {
        attackers.push((restricted, AttackTarget::Player(P1)));
    }
    for (name, power, colors) in companions {
        let id = sc
            .add_creature(P0, name, *power, 4)
            .with_color(colors.clone())
            .id();
        attackers.push((id, AttackTarget::Player(P1)));
    }
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner.declare_attackers(&attackers).is_ok()
}

/// CR 508.1c: Okk attacks only beside a creature with greater power than its
/// own — alone, or beside an equal or smaller one, the declaration is illegal.
/// The companions may still attack without it (the restriction is Okk's).
#[test]
fn okk_attacks_only_beside_a_creature_with_greater_power() {
    assert!(!companion_attack(OKK, 4, &[], true), "alone");
    assert!(
        !companion_attack(OKK, 4, &[("Equal", 4, vec![])], true),
        "equal power is not greater"
    );
    assert!(companion_attack(OKK, 4, &[("Giant", 5, vec![])], true));
    assert!(
        companion_attack(OKK, 4, &[("Bear", 2, vec![])], false),
        "control: the companion attacks on its own"
    );
}

/// CR 508.1c: Orcish Conscripts needs at least two OTHER attackers; it does not
/// count itself.
#[test]
fn orcish_conscripts_attacks_only_beside_two_other_creatures() {
    assert!(!companion_attack(
        ORCISH_CONSCRIPTS,
        2,
        &[("One", 2, vec![])],
        true
    ));
    assert!(companion_attack(
        ORCISH_CONSCRIPTS,
        2,
        &[("One", 2, vec![]), ("Two", 1, vec![])],
        true
    ));
}

/// CR 508.1c: Scarred Puma needs a black or green companion; a red one is not
/// enough.
#[test]
fn scarred_puma_attacks_only_beside_a_black_or_green_creature() {
    assert!(!companion_attack(
        SCARRED_PUMA,
        2,
        &[("Red", 2, vec![ManaColor::Red])],
        true
    ));
    assert!(companion_attack(
        SCARRED_PUMA,
        2,
        &[("Black", 2, vec![ManaColor::Black])],
        true
    ));
    assert!(companion_attack(
        SCARRED_PUMA,
        2,
        &[("Green", 1, vec![ManaColor::Green])],
        true
    ));
}

/// CR 509.1b: Orcish Conscripts (P1's) blocks only beside two other blockers;
/// Okk blocks only beside a blocker with greater power.
#[test]
fn companion_block_restrictions_count_the_other_blockers() {
    use engine::game::combat::AttackTarget;
    let blocks_ok = |oracle: &str, power: i32, others: &[i32]| -> bool {
        let mut sc = GameScenario::new_n_player(2, 13);
        sc.at_phase(Phase::PreCombatMain);
        let attacker = sc.add_creature(P0, "Attacker", 3, 3).id();
        let restricted = sc
            .add_creature_from_oracle(P1, "Restricted", power, 4, oracle)
            .id();
        let mut blocks = vec![(restricted, attacker)];
        for (i, p) in others.iter().enumerate() {
            let id = sc.add_creature(P1, &format!("Blocker {i}"), *p, 4).id();
            blocks.push((id, attacker));
        }
        let mut runner = sc.build();
        runner.advance_to_combat();
        runner
            .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
            .expect("attack");
        for _ in 0..8 {
            if matches!(
                runner.state().waiting_for,
                engine::types::game_state::WaitingFor::DeclareBlockers { .. }
            ) {
                return runner.declare_blockers(&blocks).is_ok();
            }
            runner
                .act(engine::types::actions::GameAction::PassPriority)
                .expect("pass");
        }
        panic!("never reached declare blockers");
    };
    assert!(!blocks_ok(ORCISH_CONSCRIPTS, 2, &[1]));
    assert!(blocks_ok(ORCISH_CONSCRIPTS, 2, &[1, 1]));
    assert!(!blocks_ok(OKK, 4, &[3]));
    assert!(blocks_ok(OKK, 4, &[6]));
}

/// CR 508.1d + CR 508.1c: a creature that must attack is declared by the
/// engine's own completion only beside enough companions: Orcish Conscripts
/// with one possible companion stays home, with two it attacks.
#[test]
fn orcish_conscripts_completion_respects_its_companions() {
    use engine::game::combat::AttackTarget;
    let completed = |companions: usize| -> bool {
        let mut sc = GameScenario::new_n_player(2, 17);
        sc.at_phase(Phase::PreCombatMain);
        let conscripts = sc
            .add_creature_from_oracle(
                P0,
                "Orcish Conscripts",
                2,
                2,
                &format!("{ORCISH_CONSCRIPTS}\nThis creature attacks each combat if able."),
            )
            .id();
        let mut others = Vec::new();
        for i in 0..companions {
            others.push(sc.add_creature(P0, &format!("Pal {i}"), 1, 1).id());
        }
        let mut runner = sc.build();
        runner.advance_to_combat();
        // Declaring the Conscripts alongside every companion is legal exactly
        // when there are two of them; declaring no one is legal exactly when
        // the requirement cannot be obeyed (CR 508.1d).
        let mut all = vec![(conscripts, AttackTarget::Player(P1))];
        all.extend(others.iter().map(|id| (*id, AttackTarget::Player(P1))));
        runner.declare_attackers(&all).is_ok()
    };
    assert!(!completed(1));
    assert!(completed(2));
    let empty_ok = {
        let mut sc = GameScenario::new_n_player(2, 19);
        sc.at_phase(Phase::PreCombatMain);
        sc.add_creature_from_oracle(
            P0,
            "Orcish Conscripts",
            2,
            2,
            &format!("{ORCISH_CONSCRIPTS}\nThis creature attacks each combat if able."),
        );
        sc.add_creature(P0, "Pal", 1, 1);
        let mut runner = sc.build();
        runner.advance_to_combat();
        runner.declare_attackers(&[]).is_ok()
    };
    assert!(
        empty_ok,
        "CR 508.1d: with one companion the requirement can't be obeyed, so no attack is legal"
    );
}

// Verbatim Oracle text (Scryfall).
const HIBERNATIONS_END: &str = "Cumulative upkeep {1} (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever you pay this enchantment's cumulative upkeep, you may search your library for a creature card with mana value equal to the number of age counters on this enchantment, put it onto the battlefield, then shuffle.";
const SHAH_OF_NAAR_ISLE: &str = "Trample\nEcho {0} (At the beginning of your upkeep, if this came under your control since the beginning of your last upkeep, sacrifice it unless you pay its echo cost.)\nWhen this creature's echo cost is paid, each opponent may draw up to three cards.";

#[test]
fn upkeep_cost_paid_triggers_have_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Hibernation's End",
        &["Cumulative upkeep"],
        &["Enchantment"],
        &[],
        HIBERNATIONS_END,
    );
    assert!(gaps.is_empty(), "Hibernation's End gaps: {gaps:?}");
    let gaps = gaps_with_subtypes(
        "Shah of Naar Isle",
        &["Trample", "Echo"],
        &["Creature"],
        &["Efreet"],
        SHAH_OF_NAAR_ISLE,
    );
    assert!(gaps.is_empty(), "Shah of Naar Isle gaps: {gaps:?}");
}

/// Hibernation's End with one age counter (two after its upkeep trigger), two
/// Forests to pay {2}, and a library holding a 2-drop and a 3-drop creature.
/// `pay` answers the cumulative upkeep; the paid trigger's search, if offered,
/// takes the first card it lists. Returns the runner, the enchantment, the two
/// library creatures and the cards the search offered.
fn hibernations_end_upkeep(pay: bool) -> (GameRunner, ObjectId, [ObjectId; 2], Vec<ObjectId>) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(2, 23);
    sc.at_phase(Phase::Untap);
    sc.add_basic_land(P0, ManaColor::Green);
    sc.add_basic_land(P0, ManaColor::Green);
    let two = sc
        .add_creature_to_library_top(P0, "Two Drop", 2, 2)
        .with_mana_cost(ManaCost::generic(2))
        .id();
    let three = sc
        .add_creature_to_library_top(P0, "Three Drop", 3, 3)
        .with_mana_cost(ManaCost::generic(3))
        .id();
    let ench = sc
        .add_enchantment_from_oracle(P0, "Hibernation's End", HIBERNATIONS_END)
        .id();
    sc.with_counter(ench, CounterType::Age, 1);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    let mut offered = Vec::new();
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P0);
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::SearchChoice { cards, .. } => {
                offered = cards.clone();
                GameAction::SelectCards {
                    cards: vec![cards[0]],
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    (runner, ench, [two, three], offered)
}

/// CR 702.24a + CR 603.2: paying Hibernation's End's cumulative upkeep (two age
/// counters) triggers it, and the search offers only the creature card with
/// mana value 2, which enters the battlefield.
#[test]
fn hibernations_end_paid_upkeep_fetches_a_creature_by_age_counters() {
    let (runner, ench, [two, three], offered) = hibernations_end_upkeep(true);
    assert_eq!(runner.state().objects[&ench].zone, Zone::Battlefield);
    assert_eq!(offered, vec![two], "only the mana value 2 creature card");
    assert_eq!(runner.state().objects[&two].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&three].zone, Zone::Library);
}

/// Control: declining the cumulative upkeep sacrifices Hibernation's End and
/// its paid trigger never fires — nothing is searched for.
#[test]
fn hibernations_end_unpaid_upkeep_searches_nothing() {
    let (runner, ench, [two, three], offered) = hibernations_end_upkeep(false);
    assert_eq!(runner.state().objects[&ench].zone, Zone::Graveyard);
    assert!(offered.is_empty());
    assert_eq!(runner.state().objects[&two].zone, Zone::Library);
    assert_eq!(runner.state().objects[&three].zone, Zone::Library);
}

/// Shah of Naar Isle, which came under P0's control this turn, at P0's next
/// upkeep in a three-player game. `pay` answers the echo; each opponent who is
/// asked draws the full three. Returns the runner, the Shah, and the hand sizes
/// of P1 and P2 before the upkeep.
fn shah_echo_upkeep(pay: bool) -> (GameRunner, ObjectId, [usize; 2]) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 29);
    sc.at_phase(Phase::Untap);
    for p in [P1, p2] {
        sc.with_library_top(p, &["A", "B", "C", "D", "E"]);
    }
    let shah = sc
        .add_creature_from_oracle(P0, "Shah of Naar Isle", 6, 6, SHAH_OF_NAAR_ISLE)
        .id();
    let mut runner = sc.build();
    runner.state_mut().objects.get_mut(&shah).unwrap().echo_due = true;
    let before = [
        runner.state().players[1].hand.len(),
        runner.state().players[2].hand.len(),
    ];
    runner.advance_to_upkeep();
    let mut asked = 0;
    for _ in 0..60 {
        let action = match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P0);
                GameAction::PayUnlessCost { pay }
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            // CR 608.2d: each opponent announces how many it draws; take all three.
            WaitingFor::ChooseOneOfBranch {
                branch_descriptions,
                ..
            } => {
                asked += 1;
                GameAction::ChooseBranch {
                    index: branch_descriptions
                        .iter()
                        .position(|label| label == "Draw 3 cards")
                        .expect("an up-to-three draw offers three"),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    assert_eq!(asked, if pay { 2 } else { 0 }, "each opponent chooses");
    (runner, shah, before)
}

/// CR 702.30a + CR 603.2: paying the Shah's echo triggers it; each opponent may
/// draw up to three cards, and both opponents of a three-player game do.
#[test]
fn shah_of_naar_isle_paid_echo_lets_each_opponent_draw_three() {
    let (runner, shah, [p1, p2]) = shah_echo_upkeep(true);
    assert_eq!(runner.state().objects[&shah].zone, Zone::Battlefield);
    assert_eq!(runner.state().players[1].hand.len(), p1 + 3);
    assert_eq!(runner.state().players[2].hand.len(), p2 + 3);
}

/// Control: declining the echo sacrifices the Shah and nobody draws.
#[test]
fn shah_of_naar_isle_unpaid_echo_draws_nothing() {
    let (runner, shah, [p1, p2]) = shah_echo_upkeep(false);
    assert_eq!(runner.state().objects[&shah].zone, Zone::Graveyard);
    assert_eq!(runner.state().players[1].hand.len(), p1);
    assert_eq!(runner.state().players[2].hand.len(), p2);
}

// ── Lurker ─────────────────────────────────────────────────────────────────

const LURKER: &str =
    "This creature can't be the target of spells unless it attacked or blocked this turn.";

/// Which combat history the Lurker carries before the probe announces.
#[derive(Clone, Copy)]
enum LurkerHistory {
    None,
    Attacked,
    Blocked,
}

/// Seeds Lurker (P0) beside a vanilla bear (P1) and reports which of the two a
/// probe may target once Lurker carries `history`.
fn lurker_targetable(history: LurkerHistory, probe: Probe) -> (bool, bool) {
    let mut ids = Vec::new();
    let legal = targetable_after(
        |sc| {
            let lurker = sc.add_creature_from_oracle(P0, "Lurker", 2, 3, LURKER).id();
            let bear = sc.add_creature(P1, "Bear", 2, 2).id();
            ids = vec![lurker, bear];
            ids.clone()
        },
        |runner| {
            let lurker = runner
                .state()
                .objects
                .values()
                .find(|o| o.name == "Lurker")
                .map(|o| o.id)
                .expect("Lurker on the battlefield");
            let state = runner.state_mut();
            match history {
                LurkerHistory::None => {}
                LurkerHistory::Attacked => {
                    state.creatures_attacked_this_turn.insert(lurker);
                }
                LurkerHistory::Blocked => {
                    state.creatures_blocked_this_turn.insert(lurker);
                }
            }
        },
        probe,
    );
    (legal.contains(&ids[0]), legal.contains(&ids[1]))
}

/// CR 601.2c + CR 611.3a: Lurker's prohibition holds only while the creature has
/// neither attacked nor blocked this turn; a spell can't choose it until then.
#[test]
fn lurker_is_untargetable_by_spells_until_it_attacks_or_blocks() {
    let (lurker, bear) = lurker_targetable(LurkerHistory::None, Probe::Spell(ManaColor::Red));
    assert!(!lurker, "a spell can't target a Lurker that hasn't fought");
    assert!(bear, "control: the bear stays targetable");
}

/// CR 508.1a + CR 509.1a: once Lurker has attacked — or blocked — this turn, the
/// "unless" rider lifts the prohibition.
#[test]
fn lurker_becomes_targetable_after_attacking_or_blocking() {
    for history in [LurkerHistory::Attacked, LurkerHistory::Blocked] {
        let (lurker, _) = lurker_targetable(history, Probe::Spell(ManaColor::Red));
        assert!(
            lurker,
            "a Lurker that fought this turn can be a spell's target"
        );
    }
}

/// CR 115.1a + CR 115.1c: the prohibition names spells only — an activated ability may
/// target Lurker even before it fights.
#[test]
fn lurker_never_hides_from_abilities() {
    let (lurker, _) = lurker_targetable(LurkerHistory::None, Probe::Ability(ManaColor::Red));
    assert!(lurker, "abilities aren't spells");
}

// ── Deep Water / Pale Moon ──────────────────────────────────────────────────

// Verbatim Oracle text (Scryfall).
const DEEP_WATER: &str = "{U}: Until end of turn, if you tap a land you control for mana, it produces {U} instead of any other type.";
const PALE_MOON: &str = "Until end of turn, if a player taps a nonbasic land for mana, it produces colorless mana instead of any other type.";

#[test]
fn tapped_land_mana_rewrites_have_no_coverage_gaps() {
    for (name, types, oracle) in [
        ("Deep Water", "Enchantment", DEEP_WATER),
        ("Pale Moon", "Instant", PALE_MOON),
    ] {
        let gaps = gaps_with_subtypes(name, &[], &[types], &[], oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

/// Taps `land` for mana through the engine's own offered mana action.
fn tap_for_mana(runner: &mut GameRunner, land: ObjectId) {
    use engine::types::actions::GameAction;
    let (_, _, grouped) = engine::ai_support::legal_actions_full(runner.state());
    let selection = grouped
        .get(&land)
        .into_iter()
        .flatten()
        .find_map(|action| match action {
            GameAction::TapLandForMana { selection } => Some(selection.clone()),
            _ => None,
        })
        .expect("the engine offers the land's mana");
    runner
        .act(GameAction::TapLandForMana { selection })
        .expect("the land is tapped");
}

fn pool_of(
    runner: &GameRunner,
    player: engine::types::player::PlayerId,
    mana: engine::types::mana::ManaType,
) -> usize {
    runner.state().players[player.0 as usize]
        .mana_pool
        .count_color(mana)
}

/// Deep Water (P0) with an Island to pay {U} and a Forest to tap afterwards.
fn deep_water_board(activate: bool) -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let deep_water = sc
        .add_enchantment_from_oracle(P0, "Deep Water", DEEP_WATER)
        .id();
    let island = sc.add_basic_land(P0, ManaColor::Blue);
    let forest = sc.add_basic_land(P0, ManaColor::Green);
    let mut runner = sc.build();
    if activate {
        runner.activate(deep_water, 0).pay_with(&[island]).resolve();
    }
    (runner, forest)
}

/// CR 106.12b + CR 614.1a: after Deep Water's ability resolves, a land its
/// controller taps for mana produces {U} instead of its own mana.
#[test]
fn deep_water_turns_your_forest_blue_until_end_of_turn() {
    use engine::types::mana::ManaType;
    let (mut runner, forest) = deep_water_board(true);
    tap_for_mana(&mut runner, forest);
    assert_eq!(pool_of(&runner, P0, ManaType::Blue), 1);
    assert_eq!(pool_of(&runner, P0, ManaType::Green), 0);
}

/// Control: without the activation the Forest still makes {G}.
#[test]
fn deep_water_changes_nothing_until_activated() {
    use engine::types::mana::ManaType;
    let (mut runner, forest) = deep_water_board(false);
    tap_for_mana(&mut runner, forest);
    assert_eq!(pool_of(&runner, P0, ManaType::Green), 1);
    assert_eq!(pool_of(&runner, P0, ManaType::Blue), 0);
}

/// CR 106.12b + CR 106.1b: after Pale Moon resolves, a nonbasic land tapped for
/// mana produces colorless mana; a basic land is untouched (three players).
#[test]
fn pale_moon_makes_nonbasic_lands_produce_colorless() {
    use engine::types::mana::ManaType;
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let moon = sc
        .add_spell_to_hand_from_oracle(P0, "Pale Moon", true, PALE_MOON)
        .with_mana_cost(ManaCost::zero())
        .id();
    let grove = sc
        .add_land_from_oracle(P0, "Verdant Grove", "{T}: Add {G}.")
        .id();
    let forest = sc.add_basic_land(P0, ManaColor::Green);
    let mut runner = sc.build();
    runner.cast(moon).resolve();
    tap_for_mana(&mut runner, grove);
    assert_eq!(
        pool_of(&runner, P0, ManaType::Colorless),
        1,
        "the nonbasic land makes {{C}}"
    );
    assert_eq!(pool_of(&runner, P0, ManaType::Green), 0);
    tap_for_mana(&mut runner, forest);
    assert_eq!(
        pool_of(&runner, P0, ManaType::Green),
        1,
        "control: the basic Forest makes {{G}}"
    );
}

// ── Mungha Wurm ─────────────────────────────────────────────────────────────

// Verbatim Oracle text (Scryfall).
const MUNGHA_WURM: &str = "You can't untap more than one land during your untap step.";

/// P0 controls Mungha Wurm (or a vanilla Wurm) and three tapped Forests; P1 has
/// three tapped Mountains. Returns (P1's lands untapped in P1's untap step,
/// P0's lands untapped in P0's next untap step).
fn mungha_untaps(wurm_oracle: Option<&str>) -> (usize, usize) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    match wurm_oracle {
        Some(oracle) => {
            s.add_creature_from_oracle(P0, "Mungha Wurm", 6, 5, oracle);
        }
        None => {
            s.add_creature(P0, "Plain Wurm", 6, 5);
        }
    }
    let mine: Vec<_> = (0..3)
        .map(|_| s.add_basic_land(P0, ManaColor::Green))
        .collect();
    let theirs: Vec<_> = (0..3)
        .map(|_| s.add_basic_land(P1, ManaColor::Red))
        .collect();
    s.with_library_top(P0, &["Card A", "Card B", "Card C"]);
    s.with_library_top(P1, &["Card D", "Card E", "Card F"]);
    let mut runner = s.build();
    for id in theirs.iter().chain(mine.iter()) {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    let untapped = |runner: &GameRunner, ids: &[ObjectId]| {
        ids.iter()
            .filter(|id| !runner.state().objects[id].tapped)
            .count()
    };
    let mut theirs_count = None;
    for _ in 0..400 {
        let st = runner.state();
        if theirs_count.is_none() && st.active_player == P1 && st.phase == Phase::Upkeep {
            theirs_count = Some(untapped(&runner, &theirs));
        }
        let st = runner.state();
        if theirs_count.is_some() && st.active_player == P0 && st.phase == Phase::Upkeep {
            break;
        }
        match st.waiting_for.clone() {
            WaitingFor::ChooseUntapSubset { group, max, .. } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: group.into_iter().take(max).collect(),
                    })
                    .expect("the untap subset is chosen");
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => {
                let actions = engine::ai_support::legal_actions(runner.state());
                let Some(a) = actions.into_iter().next() else {
                    break;
                };
                runner.act(a).expect("answer");
            }
        }
    }
    (theirs_count.unwrap_or(99), untapped(&runner, &mine))
}

#[test]
fn mungha_wurm_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Mungha Wurm", &[], &["Creature"], &["Wurm"], MUNGHA_WURM);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// CR 502.3: in its controller's untap step Mungha Wurm lets only one land
/// untap; the opponent's untap step is untouched.
#[test]
fn mungha_wurm_caps_only_its_controllers_land_untap() {
    assert_eq!(mungha_untaps(Some(MUNGHA_WURM)), (3, 1));
}

/// Control: without the restriction every land untaps.
#[test]
fn without_mungha_wurm_every_land_untaps() {
    assert_eq!(mungha_untaps(None), (3, 3));
}

// ── Magma Pummeler ──────────────────────────────────────────────────────────

// Verbatim Oracle text (Scryfall).
const MAGMA_PUMMELER: &str = "This creature enters with X +1/+1 counters on it.\nIf damage would be dealt to this creature while it has a +1/+1 counter on it, prevent that damage and remove that many +1/+1 counters from it. When one or more counters are removed from this creature this way, it deals that much damage to any target.";

#[test]
fn magma_pummeler_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Magma Pummeler",
        &[],
        &["Creature"],
        &["Elemental"],
        MAGMA_PUMMELER,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

/// P0's Magma Pummeler (0/0) with `counters` +1/+1 counters takes a burn spell
/// of `damage` cast by P1 (three players). The reflexive trigger, when it
/// fires, targets P2. Returns (counters left, Pummeler still on the
/// battlefield, P2's life lost, whether the trigger asked for a target).
fn pummeler_takes(counters: u32, damage: u32) -> (u32, bool, i32, bool) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::zones::Zone;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    let pummeler = sc
        .add_creature_from_oracle(P0, "Magma Pummeler", 0, 0, MAGMA_PUMMELER)
        .id();
    let burn_text = format!("This deals {damage} damage to any target.");
    let burn = sc
        .add_spell_to_hand_from_oracle(P0, "Burn", true, &burn_text)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    if counters > 0 {
        runner
            .state_mut()
            .objects
            .get_mut(&pummeler)
            .unwrap()
            .counters
            .insert(CounterType::Plus1Plus1, counters);
    }
    let p2_life = runner.state().players[2].life;
    runner.cast(burn).target_objects(&[pummeler]).commit();
    let mut prompted = false;
    for _ in 0..40 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::TriggerTargetSelection { .. } => {
                prompted = true;
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Player(p2)),
                }
            }
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("act");
    }
    let state = runner.state();
    let left = state.objects[&pummeler]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    let alive = state.objects[&pummeler].zone == Zone::Battlefield;
    (left, alive, p2_life - state.players[2].life, prompted)
}

/// CR 615.5 + CR 603.12: 2 damage at a Pummeler with three counters is
/// prevented, two counters come off, and the reflexive trigger deals 2.
#[test]
fn magma_pummeler_turns_prevented_damage_into_removed_counters_and_damage() {
    assert_eq!(pummeler_takes(3, 2), (1, true, 2, true));
}

/// CR 615.5 + CR 603.12: 5 damage at three counters is all prevented, but only
/// the three counters it has come off; "that much" is what was removed, so the
/// trigger deals 3, and the 0/0 Pummeler then dies (CR 704.5f).
#[test]
fn magma_pummeler_deals_only_as_much_as_it_removed() {
    assert_eq!(pummeler_takes(3, 5), (0, false, 3, true));
}

// ---------------------------------------------------------------------------
// Infernal Darkness — "Cumulative upkeep—Pay {B} and 1 life." (CR 702.24a +
// CR 118.3: a mana-then-life cost paid in full, once per age counter.)
// ---------------------------------------------------------------------------

const INFERNAL_DARKNESS: &str = "Cumulative upkeep\u{2014}Pay {B} and 1 life. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nIf a land is tapped for mana, it produces {B} instead of any other type.";

/// Runs Infernal Darkness's upkeep with one age counter already on it (so the
/// tick makes two) and answers the payment prompt. Returns (zone, age counters,
/// P0 life, untapped Swamps left).
fn infernal_darkness_upkeep(pay: bool) -> (Zone, u32, i32, usize) {
    use engine::types::ability::{AbilityCost, QuantityExpr};
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::Untap);
    let darkness = sc
        .add_enchantment_from_oracle(P0, "Infernal Darkness", INFERNAL_DARKNESS)
        .id();
    let swamps: Vec<ObjectId> = (0..3)
        .map(|_| sc.add_basic_land(P0, ManaColor::Black))
        .collect();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&darkness)
        .expect("Infernal Darkness exists")
        .counters
        .insert(CounterType::Age, 1);
    runner.auto_advance_to_main_phase();
    runner.advance_until_stack_empty();
    match &runner.state().waiting_for {
        WaitingFor::UnlessPayment { cost, .. } => assert_eq!(
            cost,
            &AbilityCost::Composite {
                costs: vec![
                    AbilityCost::Mana {
                        cost: ManaCost::Cost {
                            shards: vec![ManaCostShard::Black, ManaCostShard::Black],
                            generic: 0,
                        },
                    },
                    AbilityCost::PayLife {
                        amount: QuantityExpr::Fixed { value: 2 },
                    },
                ],
            },
            "two age counters ask {{B}}{{B}} and 2 life"
        ),
        other => panic!("expected the cumulative-upkeep payment prompt, got {other:?}"),
    }
    runner
        .act(GameAction::PayUnlessCost { pay })
        .expect("answering the upkeep cost is legal");
    runner.advance_until_stack_empty();
    let state = runner.state();
    let obj = &state.objects[&darkness];
    let untapped = swamps
        .iter()
        .filter(|id| !state.objects[*id].tapped)
        .count();
    (
        obj.zone,
        obj.counters.get(&CounterType::Age).copied().unwrap_or(0),
        state.players[0].life,
        untapped,
    )
}

#[test]
fn infernal_darkness_pays_mana_and_life_per_age_counter() {
    assert_eq!(
        infernal_darkness_upkeep(true),
        (Zone::Battlefield, 2, 18, 1),
        "paying spends {{B}}{{B}} and 2 life and keeps the enchantment"
    );
}

#[test]
fn infernal_darkness_unpaid_is_sacrificed_and_charges_nothing() {
    assert_eq!(
        infernal_darkness_upkeep(false),
        (Zone::Graveyard, 0, 20, 3),
        "declining sacrifices it and spends no mana or life"
    );
}

#[test]
fn infernal_darkness_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Infernal Darkness",
        &["Cumulative upkeep"],
        &["Enchantment"],
        &[],
        INFERNAL_DARKNESS,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Tetsuo Umezawa, Bartel Runeaxe, Species 8472, Artifact Ward — "can't be the
// target of <type> spells / abilities from <type> sources" (CR 115.4 + CR
// 205.2a + CR 205.3: the targeting source's type line).
// ---------------------------------------------------------------------------

const TETSUO_UMEZAWA: &str = "Tetsuo Umezawa can't be the target of Aura spells.\n{U}{B}{B}{R}, {T}: Destroy target tapped or blocking creature.";
const BARTEL_RUNEAXE: &str = "Vigilance\nBartel Runeaxe can't be the target of Aura spells.";
const SPECIES_8472: &str = "Strange new worlds \u{2014} When this creature enters, you gain life equal to the number of differently named lands you control.\nThis creature can't be blocked by artifact creatures.\nThis creature can't be the target of abilities from artifact sources your opponents control.";
const ARTIFACT_WARD: &str = "Enchant creature\nEnchanted creature can't be blocked by artifact creatures.\nPrevent all damage that would be dealt to enchanted creature by artifact sources.\nEnchanted creature can't be the target of abilities from artifact sources.";

/// What P0 targets with: an Aura spell, or the ping ability of an artifact
/// creature or of a plain creature.
#[derive(Clone, Copy)]
enum TypedProbe {
    AuraSpell,
    ArtifactPinger,
    CreaturePinger,
}

/// The creatures P0's probe may target on a three-player board `seed` builds.
fn typed_probe_targets(
    seed: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>,
    after_build: impl FnOnce(&mut GameRunner),
    probe: TypedProbe,
) -> Vec<ObjectId> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let watched = seed(&mut sc);
    let ping = "{T}: This creature deals 1 damage to any target.";
    let probe_id = match probe {
        TypedProbe::AuraSpell => sc
            .add_enchantment_to_hand_from_oracle(P0, "Probe Curse", "")
            .with_subtypes(vec!["Aura"])
            .with_mana_cost(ManaCost::zero())
            .from_oracle_text_with_keywords(
                &["Enchant"],
                "Enchant creature\nEnchanted creature gets -1/-1.",
            )
            .id(),
        TypedProbe::ArtifactPinger => sc
            .add_creature(P0, "Probe Construct", 1, 1)
            .from_oracle_text(ping)
            .as_artifact_creature()
            .id(),
        TypedProbe::CreaturePinger => sc
            .add_creature(P0, "Probe Pinger", 1, 1)
            .from_oracle_text(ping)
            .id(),
    };
    let mut runner = sc.build();
    after_build(&mut runner);
    engine::game::layers::evaluate_layers(runner.state_mut());
    let action = match probe {
        TypedProbe::AuraSpell => GameAction::CastSpell {
            object_id: probe_id,
            card_id: runner.state().objects[&probe_id].card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        },
        TypedProbe::ArtifactPinger | TypedProbe::CreaturePinger => {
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

/// A legendary creature of P1's with `oracle`, beside a plain Bear of P1's.
fn aura_proof_board(name: &str, oracle: &str, probe: TypedProbe) -> (bool, bool) {
    let mut ids = (ObjectId(0), ObjectId(0));
    let legal = typed_probe_targets(
        |sc| {
            let hero = sc.add_creature_from_oracle(P1, name, 3, 3, oracle).id();
            let bear = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
            // A third creature, so an Aura spell's target is chosen, not auto-picked.
            sc.add_creature(engine::types::player::PlayerId(2), "Hill Giant", 3, 3);
            ids = (hero, bear);
            vec![hero, bear]
        },
        |_| {},
        probe,
    );
    (legal.contains(&ids.0), legal.contains(&ids.1))
}

#[test]
fn tetsuo_umezawa_turns_aura_spells_away_only() {
    assert_eq!(
        aura_proof_board("Tetsuo Umezawa", TETSUO_UMEZAWA, TypedProbe::AuraSpell),
        (false, true),
        "an Aura spell can't target Tetsuo, but can target the Bear"
    );
    assert_eq!(
        aura_proof_board("Tetsuo Umezawa", TETSUO_UMEZAWA, TypedProbe::ArtifactPinger),
        (true, true),
        "an ability is no Aura spell"
    );
}

#[test]
fn bartel_runeaxe_turns_aura_spells_away_only() {
    assert_eq!(
        aura_proof_board("Bartel Runeaxe", BARTEL_RUNEAXE, TypedProbe::AuraSpell),
        (false, true)
    );
    assert_eq!(
        aura_proof_board("Bartel Runeaxe", BARTEL_RUNEAXE, TypedProbe::CreaturePinger),
        (true, true)
    );
}

/// Species 8472 controlled by `owner`; P0 probes. Returns whether it is a legal target.
fn species_8472_targetable(owner: engine::types::player::PlayerId, probe: TypedProbe) -> bool {
    let mut species = ObjectId(0);
    let legal = typed_probe_targets(
        |sc| {
            species = sc
                .add_creature_from_oracle(owner, "Species 8472", 4, 4, SPECIES_8472)
                .id();
            // A second creature, so an Aura spell's target is chosen, not auto-picked.
            sc.add_creature(engine::types::player::PlayerId(2), "Grizzly Bears", 2, 2);
            vec![species]
        },
        |_| {},
        probe,
    );
    legal.contains(&species)
}

#[test]
fn species_8472_turns_away_opposing_artifact_abilities() {
    assert!(
        !species_8472_targetable(P1, TypedProbe::ArtifactPinger),
        "an opponent's artifact ability can't target it"
    );
    assert!(
        species_8472_targetable(P1, TypedProbe::CreaturePinger),
        "a nonartifact source can"
    );
    assert!(
        species_8472_targetable(P1, TypedProbe::AuraSpell),
        "a spell is no ability"
    );
    assert!(
        species_8472_targetable(P0, TypedProbe::ArtifactPinger),
        "its controller's own artifact can target it"
    );
}

/// A Bear of P1's wearing Artifact Ward (when `warded`). Returns whether it is a legal target.
fn artifact_ward_targetable(warded: bool, probe: TypedProbe) -> bool {
    let ids = std::cell::Cell::new((ObjectId(0), None::<ObjectId>));
    let legal = typed_probe_targets(
        |sc| {
            let bear = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
            let ward = warded.then(|| {
                sc.add_enchantment_from_oracle(P1, "Artifact Ward", ARTIFACT_WARD)
                    .with_subtypes(vec!["Aura"])
                    .id()
            });
            ids.set((bear, ward));
            vec![bear]
        },
        |runner| {
            let (bear, ward) = ids.get();
            if let Some(ward) = ward {
                engine::game::effects::attach::attach_to(runner.state_mut(), ward, bear);
            }
        },
        probe,
    );
    legal.contains(&ids.get().0)
}

#[test]
fn artifact_ward_turns_away_artifact_abilities() {
    assert!(!artifact_ward_targetable(true, TypedProbe::ArtifactPinger));
    assert!(artifact_ward_targetable(true, TypedProbe::CreaturePinger));
    assert!(
        artifact_ward_targetable(false, TypedProbe::ArtifactPinger),
        "without the Aura an artifact ability can target the Bear"
    );
}

#[test]
fn typed_source_targeting_cards_have_no_coverage_gaps() {
    for (name, keywords, types, subtypes, oracle) in [
        (
            "Tetsuo Umezawa",
            &[][..],
            &["Creature"][..],
            &["Human", "Archer"][..],
            TETSUO_UMEZAWA,
        ),
        (
            "Bartel Runeaxe",
            &["Vigilance"][..],
            &["Creature"][..],
            &["Giant", "Warrior"][..],
            BARTEL_RUNEAXE,
        ),
        (
            "Species 8472",
            &[][..],
            &["Creature"][..],
            &["Insect", "Beast"][..],
            SPECIES_8472,
        ),
        (
            "Artifact Ward",
            &["Enchant"][..],
            &["Enchantment"][..],
            &["Aura"][..],
            ARTIFACT_WARD,
        ),
    ] {
        let gaps = gaps_with_subtypes(name, keywords, types, subtypes, oracle);
        assert!(gaps.is_empty(), "{name}: {gaps:?}");
    }
}

// ---------------------------------------------------------------------------
// Damage redirection whose original recipient is a declared target, or whose
// destination is the effect's own source (CR 611.2a + CR 614.9).
// ---------------------------------------------------------------------------

const SIVVIS_VALOR: &str = "If you control a Plains, you may tap an untapped creature you control rather than pay this spell's mana cost.\nAll damage that would be dealt to target creature this turn is dealt to you instead.";
const ORACLES_ATTENDANTS: &str = "{T}: All damage that would be dealt to target creature this turn by a source of your choice is dealt to this creature instead.";
const SHIMIAN_NIGHT_STALKER: &str = "{B}, {T}: All damage that would be dealt to you this turn by target attacking creature is dealt to this creature instead.";
const DAUGHTER_OF_AUTUMN: &str = "{W}: The next 1 damage that would be dealt to target white creature this turn is dealt to Daughter of Autumn instead.";
const SHOCK: &str = "Shock deals 2 damage to any target.";

fn pass_until_stack_empty(runner: &mut GameRunner) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..30 {
        if matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            && !runner.state().stack.is_empty()
        {
            runner.act(GameAction::PassPriority).expect("pass");
        } else {
            break;
        }
    }
}

/// Sivvi's Valor on P0's Bears, then two Shocks at the Bears and one at a 2/3.
/// Returns (damage on the Bears, P0's life, damage on the 2/3).
fn sivvis_valor_then_shocks() -> (u32, i32, u32) {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let valor = sc
        .add_spell_to_hand_from_oracle(P0, "Sivvi's Valor", true, SIVVIS_VALOR)
        .with_mana_cost(ManaCost::zero())
        .id();
    let shocks: Vec<ObjectId> = (0..3)
        .map(|_| {
            sc.add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
                .with_mana_cost(ManaCost::zero())
                .id()
        })
        .collect();
    let bears = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let other = sc.add_creature(P0, "Runeclaw Bear", 2, 3).id();
    let mut runner = sc.build();
    runner.cast(valor).target_objects(&[bears]).resolve();
    pass_until_stack_empty(&mut runner);
    for (shock, target) in shocks.into_iter().zip([bears, bears, other]) {
        runner.cast(shock).target_objects(&[target]).resolve();
        pass_until_stack_empty(&mut runner);
    }
    let s = runner.state();
    (
        s.objects[&bears].damage_marked,
        s.players[0].life,
        s.objects[&other].damage_marked,
    )
}

/// CR 611.2a + CR 614.9: every damage event to the target this turn moves to
/// its controller; other creatures are untouched.
#[test]
fn sivvis_valor_moves_all_damage_to_its_caster() {
    assert_eq!(sivvis_valor_then_shocks(), (0, 16, 2));
}

/// Oracle's Attendants protects P0's Bears from the chosen source, then the
/// Bears fight P1's Hill Giant. Returns (Bears' zone, damage on the Attendants,
/// damage on the Giant).
fn oracles_attendants_then_fight(pick_giant: bool) -> (Zone, u32, u32) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let attendants = sc
        .add_creature_from_oracle(P0, "Oracle's Attendants", 1, 5, ORACLES_ATTENDANTS)
        .id();
    let fight = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "Prey Upon",
            false,
            "Target creature you control fights target creature you don't control.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let bears = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let ogre = sc.add_creature(P1, "Gray Ogre", 2, 2).id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&attendants)
        .unwrap()
        .summoning_sick = false;
    runner
        .activate(attendants, 0)
        .target_object(bears)
        .resolve();
    let WaitingFor::DamageSourceChoice { options, .. } = &runner.state().waiting_for else {
        panic!(
            "the Attendants ask for a source, got {:?}",
            runner.state().waiting_for
        );
    };
    assert!(
        options.contains(&giant) && options.contains(&ogre),
        "{options:?}"
    );
    let source = if pick_giant { giant } else { ogre };
    runner
        .act(GameAction::ChooseDamageSource { source })
        .expect("choose the source");
    pass_until_stack_empty(&mut runner);
    runner.cast(fight).target_objects(&[bears, giant]).resolve();
    pass_until_stack_empty(&mut runner);
    let s = runner.state();
    (
        s.objects[&bears].zone,
        s.objects[&attendants].damage_marked,
        s.objects[&giant].damage_marked,
    )
}

/// CR 614.9 + CR 609.7a: the chosen source's damage to the target goes to the
/// Attendants themselves, not back onto the protected creature.
#[test]
fn oracles_attendants_take_the_chosen_sources_damage() {
    assert_eq!(
        oracles_attendants_then_fight(true),
        (Zone::Battlefield, 3, 2)
    );
}

#[test]
fn oracles_attendants_leave_other_sources_alone() {
    assert_eq!(
        oracles_attendants_then_fight(false),
        (Zone::Graveyard, 0, 2)
    );
}

/// P1 attacks P0 with a Hill Giant and a Gray Ogre; in the declare-blockers
/// step P0 activates Shimian Night Stalker at one of them. Returns (damage on
/// the Stalker, P0's life).
fn shimian_night_stalker_combat(target_giant: bool) -> (u32, i32) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let stalker = sc
        .add_creature_from_oracle(P0, "Shimian Night Stalker", 1, 4, SHIMIAN_NIGHT_STALKER)
        .id();
    sc.add_basic_land(P0, ManaColor::Black);
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let ogre = sc.add_creature(P1, "Gray Ogre", 2, 2).id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&stalker)
        .unwrap()
        .summoning_sick = false;
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (giant, AttackTarget::Player(P0)),
            (ogre, AttackTarget::Player(P0)),
        ])
        .expect("attack declared");
    let chosen = if target_giant { giant } else { ogre };
    let mut activated = false;
    for _ in 0..80 {
        let state = runner.state();
        if matches!(state.phase, Phase::EndCombat | Phase::PostCombatMain) {
            break;
        }
        match &state.waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            WaitingFor::Priority { player }
                if *player == P0 && !activated && state.phase == Phase::DeclareBlockers =>
            {
                activated = true;
                runner.activate(stalker, 0).target_object(chosen).resolve();
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt in combat: {other:?}"),
        }
    }
    assert!(activated, "P0 got priority in the declare-blockers step");
    let s = runner.state();
    (s.objects[&stalker].damage_marked, s.players[0].life)
}

/// CR 611.2a + CR 614.9: the targeted attacker's damage to P0 is dealt to the
/// Stalker; the other attacker still hits P0.
#[test]
fn shimian_night_stalker_takes_the_targeted_attackers_damage() {
    assert_eq!(shimian_night_stalker_combat(true), (3, 18));
    assert_eq!(shimian_night_stalker_combat(false), (2, 17));
}

/// Daughter of Autumn shields a white creature, then a Shock hits it. Returns
/// (damage on the white creature, damage on Daughter of Autumn).
fn daughter_of_autumn_shock(target_white: bool) -> (u32, u32) {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let daughter = sc
        .add_creature_from_oracle(P0, "Daughter of Autumn", 2, 4, DAUGHTER_OF_AUTUMN)
        .id();
    sc.add_basic_land(P0, ManaColor::White);
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::zero())
        .id();
    let knight = sc
        .add_creature(P0, "White Knight", 2, 3)
        .with_color(vec![ManaColor::White])
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&daughter)
        .unwrap()
        .summoning_sick = false;
    if target_white {
        runner.activate(daughter, 0).target_object(knight).resolve();
        pass_until_stack_empty(&mut runner);
    }
    runner.cast(shock).target_objects(&[knight]).resolve();
    pass_until_stack_empty(&mut runner);
    let s = runner.state();
    (
        s.objects[&knight].damage_marked,
        s.objects[&daughter].damage_marked,
    )
}

/// CR 614.9: "~" is Daughter of Autumn, not the creature the shield sits on;
/// only the next 1 damage moves.
#[test]
fn daughter_of_autumn_takes_the_next_damage_herself() {
    assert_eq!(daughter_of_autumn_shock(true), (1, 1));
    assert_eq!(daughter_of_autumn_shock(false), (2, 0));
}

#[test]
fn target_recipient_redirect_cards_have_no_coverage_gaps() {
    for (name, types, subtypes, oracle) in [
        ("Sivvi's Valor", &["Instant"][..], &[][..], SIVVIS_VALOR),
        (
            "Oracle's Attendants",
            &["Creature"][..],
            &["Human", "Soldier"][..],
            ORACLES_ATTENDANTS,
        ),
        (
            "Shimian Night Stalker",
            &["Creature"][..],
            &["Nightstalker"][..],
            SHIMIAN_NIGHT_STALKER,
        ),
    ] {
        let gaps = gaps_with_subtypes(name, &[], types, subtypes, oracle);
        assert!(gaps.is_empty(), "{name} gaps: {gaps:?}");
    }
}

const KJELDORAN_ROYAL_GUARD: &str = "{T}: All combat damage that would be dealt to you by unblocked creatures this turn is dealt to this creature instead.";

/// P1 attacks P0 with a Hill Giant and a Gray Ogre; P0's Wall of Stone blocks
/// the Ogre, and (when `activate`) P0 taps Kjeldoran Royal Guard in the
/// declare-blockers step. Returns (damage on the Guard, P0's life, damage on
/// the Wall).
fn kjeldoran_royal_guard_combat(activate: bool) -> (u32, i32, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let guard = sc
        .add_creature_from_oracle(P0, "Kjeldoran Royal Guard", 2, 5, KJELDORAN_ROYAL_GUARD)
        .id();
    let wall = sc.add_creature(P0, "Wall of Stone", 0, 8).id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let ogre = sc.add_creature(P1, "Gray Ogre", 2, 2).id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&guard)
        .unwrap()
        .summoning_sick = false;
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (giant, AttackTarget::Player(P0)),
            (ogre, AttackTarget::Player(P0)),
        ])
        .expect("attack declared");
    let mut activated = false;
    for _ in 0..80 {
        let state = runner.state();
        if matches!(state.phase, Phase::EndCombat | Phase::PostCombatMain) {
            break;
        }
        match &state.waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .declare_blockers(&[(wall, ogre)])
                    .expect("the Wall blocks the Ogre");
            }
            WaitingFor::Priority { player }
                if *player == P0
                    && activate
                    && !activated
                    && state.phase == Phase::DeclareBlockers =>
            {
                activated = true;
                runner.activate(guard, 0).resolve();
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt in combat: {other:?}"),
        }
    }
    assert_eq!(activated, activate);
    let s = runner.state();
    (
        s.objects[&guard].damage_marked,
        s.players[0].life,
        s.objects[&wall].damage_marked,
    )
}

/// CR 611.2a + CR 614.9 + CR 509.1h: the unblocked Giant's combat damage to P0
/// is dealt to the Guard; the blocked Ogre's damage stays on the Wall.
#[test]
fn kjeldoran_royal_guard_takes_the_unblocked_creatures_damage() {
    assert_eq!(kjeldoran_royal_guard_combat(true), (3, 20, 2));
    assert_eq!(kjeldoran_royal_guard_combat(false), (0, 17, 2));
}

#[test]
fn kjeldoran_royal_guard_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Kjeldoran Royal Guard",
        &[],
        &["Creature"],
        &["Human", "Soldier"],
        KJELDORAN_ROYAL_GUARD,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const KARONAS_ZEALOT: &str = "Morph {3}{W}{W} (You may cast this card face down as a 2/2 creature for {3}. Turn it face up any time for its morph cost.)\nWhen this creature is turned face up, all damage that would be dealt to it this turn is dealt to target creature instead.";

/// P0 casts Karona's Zealot face down (or, for `flip == false`, face up) and,
/// when flipping, turns it face up and points the trigger at P1's Hill Giant;
/// then P0 Shocks the Zealot. Returns (damage on the Zealot, damage on the
/// Giant).
fn karonas_zealot_shocked(flip: bool) -> (u32, u32) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let zealot = if flip {
        sc.add_creature_to_hand_from_oracle(P0, "Karona's Zealot", 2, 5, KARONAS_ZEALOT)
            .id()
    } else {
        sc.add_creature_from_oracle(P0, "Karona's Zealot", 2, 5, KARONAS_ZEALOT)
            .id()
    };
    let shock = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    if flip {
        for _ in 0..12 {
            let unit = ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]);
            runner.state_mut().players[0].mana_pool.add(unit);
        }
        let card_id = runner.state().objects[&zealot].card_id;
        runner
            .act(GameAction::PlayFaceDown {
                object_id: zealot,
                card_id,
            })
            .expect("cast face down for {3}");
        runner.advance_until_stack_empty();
        assert!(runner.state().objects[&zealot].face_down);
        runner
            .act(GameAction::TurnFaceUp {
                object_id: zealot,
                x: 0,
            })
            .expect("turn face up for its morph cost");
        let mut chose = false;
        while let WaitingFor::TriggerTargetSelection { target_slots, .. } =
            &runner.state().waiting_for
        {
            let want = TargetRef::Object(giant);
            assert!(target_slots[0].legal_targets.contains(&want));
            chose = true;
            runner
                .act(GameAction::ChooseTarget { target: Some(want) })
                .expect("choose the Giant");
        }
        assert!(chose, "the turned-face-up trigger must ask for its target");
        pass_until_stack_empty(&mut runner);
    }
    runner.cast(shock).target_objects(&[zealot]).resolve();
    pass_until_stack_empty(&mut runner);
    let s = runner.state();
    (
        s.objects[&zealot].damage_marked,
        s.objects[&giant].damage_marked,
    )
}

/// CR 611.2a + CR 614.9: after the flip, damage to the Zealot goes to the
/// chosen creature for the rest of the turn; without the flip it stays.
#[test]
fn karonas_zealot_sends_its_damage_to_the_chosen_creature() {
    assert_eq!(karonas_zealot_shocked(true), (0, 2));
    assert_eq!(karonas_zealot_shocked(false), (2, 0));
}

#[test]
fn karonas_zealot_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Karona's Zealot",
        &["Morph"],
        &["Creature"],
        &["Human", "Cleric"],
        KARONAS_ZEALOT,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const STONEWISE_FORTIFIER: &str =
    "{4}{W}: Prevent all damage that would be dealt to this creature by target creature this turn.";

/// P1 attacks P0 with a Hill Giant; P0's Stonewise Fortifier blocks it and,
/// when `activate`, P0 targets the Giant with the Fortifier's ability in the
/// declare-blockers step. When `shock`, P0 then also Shocks the Fortifier.
/// Returns (the Fortifier's zone, damage on the Giant).
fn stonewise_fortifier_blocks(activate: bool, shock: bool) -> (Zone, u32) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let fortifier = sc
        .add_creature_from_oracle(P0, "Stonewise Fortifier", 2, 2, STONEWISE_FORTIFIER)
        .id();
    for _ in 0..5 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let shock_id = sc
        .add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
        .with_mana_cost(ManaCost::zero())
        .id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let mut runner = sc.build();
    runner.state_mut().active_player = P1;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(giant, AttackTarget::Player(P0))])
        .expect("attack declared");
    let (mut activated, mut shocked) = (!activate, !shock);
    for _ in 0..80 {
        let state = runner.state();
        if matches!(state.phase, Phase::EndCombat | Phase::PostCombatMain) {
            break;
        }
        let p0_blockers_window = matches!(
            state.waiting_for,
            WaitingFor::Priority { player } if player == P0
        ) && state.phase == Phase::DeclareBlockers
            && state.stack.is_empty();
        match &state.waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                runner
                    .declare_blockers(&[(fortifier, giant)])
                    .expect("the Fortifier blocks the Giant");
            }
            WaitingFor::Priority { .. } if p0_blockers_window && !activated => {
                activated = true;
                runner.activate(fortifier, 0).target_object(giant).resolve();
            }
            WaitingFor::Priority { .. } if p0_blockers_window && !shocked => {
                shocked = true;
                runner.cast(shock_id).target_objects(&[fortifier]).resolve();
            }
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt in combat: {other:?}"),
        }
    }
    let s = runner.state();
    (s.objects[&fortifier].zone, s.objects[&giant].damage_marked)
}

/// CR 615.1a + CR 609.7a: only damage from the targeted creature is prevented.
#[test]
fn stonewise_fortifier_prevents_only_the_targeted_creatures_damage() {
    assert_eq!(
        stonewise_fortifier_blocks(true, false),
        (Zone::Battlefield, 2)
    );
    assert_eq!(
        stonewise_fortifier_blocks(false, false),
        (Zone::Graveyard, 2)
    );
    assert_eq!(stonewise_fortifier_blocks(true, true).0, Zone::Graveyard);
}

#[test]
fn stonewise_fortifier_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Stonewise Fortifier",
        &[],
        &["Creature"],
        &["Human", "Wizard"],
        STONEWISE_FORTIFIER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const MIRRORWOOD_TREEFOLK: &str = "{2}{R}{W}: The next time damage would be dealt to this creature this turn, that damage is dealt to any target instead.";

/// P0 activates Mirrorwood Treefolk at P1's Hill Giant (when `activate`), then
/// Shocks the Treefolk twice. Returns (the Treefolk's zone, damage on the
/// Treefolk, damage on the Giant).
fn mirrorwood_treefolk_shocked_twice(activate: bool) -> (Zone, u32, u32) {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let treefolk = sc
        .add_creature_from_oracle(P0, "Mirrorwood Treefolk", 2, 4, MIRRORWOOD_TREEFOLK)
        .id();
    sc.add_basic_land(P0, ManaColor::Red);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::White);
    }
    let shocks: Vec<ObjectId> = (0..2)
        .map(|_| {
            sc.add_spell_to_hand_from_oracle(P0, "Shock", true, SHOCK)
                .with_mana_cost(ManaCost::zero())
                .id()
        })
        .collect();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let mut runner = sc.build();
    if activate {
        runner.activate(treefolk, 0).target_object(giant).resolve();
        pass_until_stack_empty(&mut runner);
    }
    for shock in shocks {
        runner.cast(shock).target_objects(&[treefolk]).resolve();
        pass_until_stack_empty(&mut runner);
    }
    let s = runner.state();
    (
        s.objects[&treefolk].zone,
        s.objects[&treefolk].damage_marked,
        s.objects[&giant].damage_marked,
    )
}

/// CR 614.9 + CR 614.5: only the next damage event is redirected; without the
/// shield the 2/4 Treefolk dies to the two Shocks.
#[test]
fn mirrorwood_treefolk_redirects_only_the_next_damage() {
    assert_eq!(
        mirrorwood_treefolk_shocked_twice(true),
        (Zone::Battlefield, 2, 2)
    );
    assert_eq!(mirrorwood_treefolk_shocked_twice(false).0, Zone::Graveyard);
}

#[test]
fn mirrorwood_treefolk_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Mirrorwood Treefolk",
        &[],
        &["Creature"],
        &["Treefolk"],
        MIRRORWOOD_TREEFOLK,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const STAFF_OF_THE_AGES: &str =
    "Creatures with landwalk abilities can be blocked as though they didn't have those abilities.";

/// P0 attacks P1 with a swampwalk-and-islandwalk creature while P1 controls a
/// Swamp and an Island. Returns whether P1's Bears may block it.
fn landwalker_blockable(with_staff: bool) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    if with_staff {
        sc.add_artifact_from_oracle(
            engine::types::player::PlayerId(2),
            "Staff of the Ages",
            STAFF_OF_THE_AGES,
        );
    }
    sc.add_basic_land(P1, ManaColor::Black);
    sc.add_basic_land(P1, ManaColor::Blue);
    let bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let walker = sc
        .add_creature(P0, "Bog Wraith", 3, 3)
        .with_keyword(Keyword::Landwalk("Swamp".to_string()))
        .with_keyword(Keyword::Landwalk("Island".to_string()))
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(walker, AttackTarget::Player(P1))])
        .expect("attack declared");
    // CR 509.1a: with no legal block the step offers no declaration, so
    // leaving the declare-attackers step without the prompt means "unblockable".
    for _ in 0..12 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                return runner.declare_blockers(&[(bears, walker)]).is_ok();
            }
            WaitingFor::Priority { .. } if runner.state().phase == Phase::DeclareAttackers => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => return false,
        }
    }
    panic!("combat never left the declare-attackers step");
}

/// CR 509.1b + CR 609.4 + CR 702.14a: every landwalk stops restricting blocks.
#[test]
fn staff_of_the_ages_lets_landwalkers_be_blocked() {
    assert!(landwalker_blockable(true));
    assert!(!landwalker_blockable(false));
}

#[test]
fn staff_of_the_ages_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Staff of the Ages",
        &[],
        &["Artifact"],
        &[],
        STAFF_OF_THE_AGES,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const ASTRAL_CONFRONTATION: &str =
    "This spell costs {1} less to cast for each opponent you're attacking.\nExile target creature.";

/// P0 controls five Plains and attacks the listed opponents (none keeps P0 in
/// its main phase), then casts Astral Confrontation on P1's Hill Giant.
/// Returns how many Plains stay untapped and whether the Giant was exiled.
fn astral_confrontation_leftover(attacked: &[engine::types::player::PlayerId]) -> (usize, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let plains: Vec<ObjectId> = (0..5)
        .map(|_| sc.add_basic_land(P0, ManaColor::White))
        .collect();
    let attackers: Vec<ObjectId> = attacked
        .iter()
        .map(|_| sc.add_creature(P0, "Grizzly Bears", 2, 2).id())
        .collect();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Astral Confrontation", true, ASTRAL_CONFRONTATION)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White],
            generic: 4,
        })
        .id();
    let mut runner = sc.build();
    if !attacked.is_empty() {
        runner.advance_to_combat();
        let pairs: Vec<(ObjectId, AttackTarget)> = attackers
            .iter()
            .zip(attacked)
            .map(|(&id, &p)| (id, AttackTarget::Player(p)))
            .collect();
        runner.declare_attackers(&pairs).expect("attack declared");
        assert!(matches!(
            runner.state().waiting_for,
            WaitingFor::Priority { player } if player == P0
        ));
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![giant],
            payment_mode: Default::default(),
        })
        .expect("cast Astral Confrontation");
    for _ in 0..6 {
        match &runner.state().waiting_for {
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay");
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(giant)],
                    })
                    .expect("target");
            }
            _ => break,
        }
    }
    runner.resolve_top();
    let s = runner.state();
    (
        plains.iter().filter(|id| !s.objects[*id].tapped).count(),
        s.objects[&giant].zone == Zone::Exile,
    )
}

/// CR 601.2f + CR 508.6: the reduction counts the opponents P0 is attacking
/// right now — two opponents make it {2}{W}, one {3}{W}, none {4}{W}.
#[test]
fn astral_confrontation_costs_less_per_attacked_opponent() {
    use engine::types::player::PlayerId;
    assert_eq!(astral_confrontation_leftover(&[P1, PlayerId(2)]), (2, true));
    assert_eq!(astral_confrontation_leftover(&[P1]), (1, true));
    assert_eq!(astral_confrontation_leftover(&[]), (0, true));
}

#[test]
fn astral_confrontation_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Astral Confrontation",
        &[],
        &["Instant"],
        &[],
        ASTRAL_CONFRONTATION,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const CONCUSSIVE_BOLT: &str = "Concussive Bolt deals 4 damage to target player or planeswalker.\nMetalcraft — If you control three or more artifacts, creatures controlled by that player or by that planeswalker's controller can't block this turn.";

/// Who Concussive Bolt aims at in [`concussive_bolt_blockable`].
#[derive(Clone, Copy)]
enum BoltAim {
    /// The defending player P1.
    Defender,
    /// A planeswalker P1 controls.
    DefendersPlaneswalker,
    /// The third player, who is not attacked.
    Bystander,
}

/// Three players. P0 controls `artifacts` artifacts and casts Concussive Bolt
/// at `aim`; if `lose_artifact`, one artifact leaves afterwards. P0 then
/// attacks P1. Returns P1's life after the Bolt and whether P1's Bears may
/// block.
fn concussive_bolt_blockable(aim: BoltAim, artifacts: usize, lose_artifact: bool) -> (i32, bool) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let trinkets: Vec<ObjectId> = (0..artifacts)
        .map(|i| {
            sc.add_artifact_from_oracle(P0, &format!("Trinket {i}"), "")
                .id()
        })
        .collect();
    let walker = sc
        .add_planeswalker_from_oracle(P1, "Test Walker", "Gideon", 7, "")
        .id();
    let bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let brute = sc.add_creature(P0, "Hill Giant", 3, 3).id();
    let bolt = sc
        .add_spell_to_hand_from_oracle(P0, "Concussive Bolt", false, CONCUSSIVE_BOLT)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    let cast = runner.cast(bolt);
    let _ = match aim {
        BoltAim::Defender => cast.target_players(&[P1]).resolve(),
        BoltAim::DefendersPlaneswalker => cast.target_objects(&[walker]).resolve(),
        BoltAim::Bystander => cast.target_players(&[p2]).resolve(),
    };
    pass_until_stack_empty(&mut runner);
    let life = runner.state().players[1].life;
    if lose_artifact {
        let mut events = Vec::new();
        engine::game::zones::move_to_zone(
            runner.state_mut(),
            trinkets[0],
            Zone::Graveyard,
            &mut events,
        );
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(brute, AttackTarget::Player(P1))])
        .expect("attack declared");
    for _ in 0..12 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => {
                return (life, runner.declare_blockers(&[(bears, brute)]).is_ok());
            }
            WaitingFor::Priority { .. } if runner.state().phase == Phase::DeclareAttackers => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => return (life, false),
        }
    }
    panic!("combat never left the declare-attackers step");
}

/// CR 115.1 + CR 608.2c + CR 509.1a: with metalcraft, creatures controlled by
/// the target player, or by the target planeswalker's controller, can't block
/// this turn; metalcraft is checked as the spell resolves, so losing an
/// artifact later does not end the effect.
#[test]
fn concussive_bolt_stops_the_targets_controllers_blockers_with_metalcraft() {
    assert_eq!(
        concussive_bolt_blockable(BoltAim::Defender, 3, false),
        (16, false)
    );
    assert_eq!(
        concussive_bolt_blockable(BoltAim::DefendersPlaneswalker, 3, false),
        (20, false)
    );
    assert_eq!(
        concussive_bolt_blockable(BoltAim::Defender, 3, true),
        (16, false)
    );
    // Control: no metalcraft, or another player targeted.
    assert_eq!(
        concussive_bolt_blockable(BoltAim::Defender, 2, false),
        (16, true)
    );
    assert_eq!(
        concussive_bolt_blockable(BoltAim::Bystander, 3, false),
        (20, true)
    );
}

#[test]
fn concussive_bolt_has_no_coverage_gaps() {
    assert!(
        gaps_with_subtypes("Concussive Bolt", &[], &["Sorcery"], &[], CONCUSSIVE_BOLT).is_empty()
    );
}

const SCORCHING_LAVA: &str = "Kicker {R} (You may pay an additional {R} as you cast this spell.)\nScorching Lava deals 2 damage to any target. If this spell was kicked, that creature can't be regenerated this turn and if it would die this turn, exile it instead.";

/// Three players. P0 casts Scorching Lava, kicked or not, at P1's 2/2 Bears
/// (or at P1). Returns the Bears' zone and P1's life.
fn scorching_lava_outcome(kicked: bool, at_player: bool) -> (Zone, i32) {
    damage_rider_outcome(SCORCHING_LAVA, kicked, at_player, false)
}

/// Three players. P0 casts `text` (a 2-damage spell with Kicker {R}), kicked
/// or not, at P1's 2/2 Bears (or at P1). With `regenerate`, P1 answers by
/// giving the Bears a regeneration shield. Returns the Bears' zone and P1's
/// life.
fn damage_rider_outcome(
    text: &str,
    kicked: bool,
    at_player: bool,
    regenerate: bool,
) -> (Zone, i32) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_basic_land(P0, ManaColor::Red);
    sc.add_basic_land(P0, ManaColor::Red);
    sc.add_basic_land(P0, ManaColor::Red);
    let bears = sc
        .add_creature_from_oracle(P1, "Grizzly Bears", 2, 2, "{0}: Regenerate this creature.")
        .id();
    let lava = sc
        .add_spell_to_hand_from_oracle(P0, "Damage Spell", true, text)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&lava].card_id;
    let target = if at_player {
        engine::types::ability::TargetRef::Player(P1)
    } else {
        engine::types::ability::TargetRef::Object(bears)
    };
    runner
        .act(GameAction::CastSpell {
            object_id: lava,
            card_id,
            targets: if at_player { vec![] } else { vec![bears] },
            payment_mode: Default::default(),
        })
        .expect("cast Scorching Lava");
    let mut asked_kicker = false;
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => {
                asked_kicker = true;
                runner
                    .act(GameAction::DecideOptionalCost {
                        index: if kicked { 0 } else { 1 },
                    })
                    .expect("kicker decision");
            }
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay");
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![target.clone()],
                    })
                    .expect("target");
            }
            _ => break,
        }
    }
    assert!(asked_kicker, "the kicker must be offered");
    if regenerate {
        runner.act(GameAction::PassPriority).expect("P0 passes");
        runner
            .act(GameAction::ActivateAbility {
                source_id: bears,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("P1 regenerates the Bears");
    }
    pass_until_stack_empty(&mut runner);
    let s = runner.state();
    (s.objects[&bears].zone, s.players[1].life)
}

/// CR 702.33d + CR 608.2c + CR 614.1a: kicked, the struck creature that would
/// die is exiled instead; unkicked it goes to the graveyard. Aimed at a
/// player, the kicked riders have no creature to act on.
#[test]
fn scorching_lava_exiles_the_creature_only_when_kicked() {
    assert_eq!(scorching_lava_outcome(true, false), (Zone::Exile, 20));
    assert_eq!(scorching_lava_outcome(false, false), (Zone::Graveyard, 20));
    assert_eq!(scorching_lava_outcome(true, true), (Zone::Battlefield, 18));
    // CR 701.19c: kicked, the regeneration shield can't save it; unkicked, it
    // regenerates.
    assert_eq!(
        damage_rider_outcome(SCORCHING_LAVA, true, false, true),
        (Zone::Exile, 20)
    );
    assert_eq!(
        damage_rider_outcome(SCORCHING_LAVA, false, false, true),
        (Zone::Battlefield, 20)
    );
}

/// CR 608.2c + CR 109.2 + CR 614.1a: the "If it's a creature, it can't be
/// regenerated this turn, and if it would die this turn, exile it instead."
/// riders (Disintegrate) exile the struck creature through its regeneration
/// shield; aimed at a player they do nothing.
#[test]
fn disintegrate_riders_exile_the_creature_through_regeneration() {
    let disintegrate = "Kicker {R}\nDisintegrate deals 2 damage to any target. If it's a creature, it can't be regenerated this turn, and if it would die this turn, exile it instead.";
    assert_eq!(
        damage_rider_outcome(disintegrate, false, false, false),
        (Zone::Exile, 20)
    );
    assert_eq!(
        damage_rider_outcome(disintegrate, false, false, true),
        (Zone::Exile, 20)
    );
    assert_eq!(
        damage_rider_outcome(disintegrate, false, true, false),
        (Zone::Battlefield, 18)
    );
}

#[test]
fn scorching_lava_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Scorching Lava",
        &["Kicker"],
        &["Instant"],
        &[],
        SCORCHING_LAVA,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const WISHMONGER: &str = "{2}: Target creature gains protection from the color of its controller's choice until end of turn. Any player may activate this ability.";

/// Activates P0's protection granter at `target`, answering the colour prompt
/// with `color`. Returns the player the prompt went to.
fn grant_protection_choice(
    runner: &mut GameRunner,
    source: ObjectId,
    target: ObjectId,
    color: &str,
) -> engine::types::player::PlayerId {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    use engine::types::game_state::WaitingFor;
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the ability can be activated");
    let mut asked = None;
    for _ in 0..20 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(target)),
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice { player, .. } => {
                asked = Some(player);
                GameAction::ChooseOption {
                    choice: color.to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                runner.resolve_top();
                continue;
            }
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the prompt answer is legal");
    }
    asked.expect("a colour must be chosen")
}

fn protection_colors(runner: &GameRunner, id: ObjectId) -> Vec<ManaColor> {
    use engine::types::keywords::ProtectionTarget;
    runner.state().objects[&id]
        .keywords
        .iter()
        .filter_map(|k| match k {
            Keyword::Protection(ProtectionTarget::Color(c)) => Some(*c),
            _ => None,
        })
        .collect()
}

/// CR 608.2d + CR 109.4 + CR 702.16: "protection from the color of its
/// controller's choice" — the target's controller picks the colour, each
/// activation keeps its own answer, and on the activator's own creature the
/// activator picks.
#[test]
fn wishmonger_lets_the_targets_controller_choose_the_color() {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let monger = sc
        .add_creature_from_oracle(P0, "Wishmonger", 3, 3, WISHMONGER)
        .id();
    for _ in 0..6 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let bears = sc.add_creature(P1, "Grizzly Bears", 2, 2).id();
    let giant = sc.add_creature(P1, "Hill Giant", 3, 3).id();
    let mut runner = sc.build();

    assert_eq!(
        grant_protection_choice(&mut runner, monger, bears, "Red"),
        P1
    );
    assert_eq!(
        grant_protection_choice(&mut runner, monger, giant, "Black"),
        P1
    );
    assert_eq!(
        grant_protection_choice(&mut runner, monger, monger, "White"),
        P0
    );
    assert_eq!(protection_colors(&runner, bears), vec![ManaColor::Red]);
    assert_eq!(protection_colors(&runner, giant), vec![ManaColor::Black]);
    assert_eq!(protection_colors(&runner, monger), vec![ManaColor::White]);
}

#[test]
fn wishmonger_and_pale_wayfarer_have_no_coverage_gaps() {
    assert!(
        gaps_with_subtypes("Wishmonger", &[], &["Creature"], &["Djinn"], WISHMONGER).is_empty()
    );
    assert!(gaps_with_subtypes(
        "Pale Wayfarer",
        &[],
        &["Creature"],
        &["Spirit", "Giant"],
        "{2}{W}{W}, {Q}: Target creature gains protection from the color of its controller's choice until end of turn. ({Q} is the untap symbol.)",
    )
    .is_empty());
}

const SHELTERING_PRAYERS: &str = "Basic lands each player controls have shroud as long as that player controls three or fewer lands. (They can't be the targets of spells or abilities.)";

fn has_shroud(runner: &GameRunner, id: ObjectId) -> bool {
    runner.state().objects[&id]
        .keywords
        .contains(&Keyword::Shroud)
}

/// Three players: P0 controls Sheltering Prayers and four Plains, P1 a Forest,
/// an Ancient Tomb and `p1_extra` more Forests, P2 one Mountain. Returns the
/// shroud of P0's first Plains, P1's first Forest, P1's Ancient Tomb and P2's
/// Mountain.
fn sheltering_prayers_board(p1_extra: usize) -> (bool, bool, bool, bool) {
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Sheltering Prayers", SHELTERING_PRAYERS);
    let p0_lands: Vec<ObjectId> = (0..4)
        .map(|_| sc.add_basic_land(P0, ManaColor::White))
        .collect();
    let p1_basic = sc.add_basic_land(P1, ManaColor::Green);
    let p1_nonbasic = sc.add_land(P1, "Ancient Tomb").id();
    for _ in 0..p1_extra {
        sc.add_basic_land(P1, ManaColor::Green);
    }
    let p2_basic = sc.add_basic_land(engine::types::player::PlayerId(2), ManaColor::Red);
    let mut runner = sc.build();
    engine::game::layers::flush_layers(runner.state_mut());
    (
        has_shroud(&runner, p0_lands[0]),
        has_shroud(&runner, p1_basic),
        has_shroud(&runner, p1_nonbasic),
        has_shroud(&runner, p2_basic),
    )
}

/// CR 611.3a + CR 702.18a + CR 109.4: each basic land has shroud while ITS
/// controller controls three or fewer lands; a nonbasic land never does.
#[test]
fn sheltering_prayers_reads_each_lands_controller() {
    // P0 has four lands (no shroud); P1 three (basics shrouded, the Tomb not);
    // P2 one (shrouded).
    assert_eq!(sheltering_prayers_board(1), (false, true, false, true));
    // A fourth land for P1 ends their basics' shroud; P2's stays.
    assert_eq!(sheltering_prayers_board(2), (false, false, false, true));
}

#[test]
fn sheltering_prayers_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "Sheltering Prayers",
        &[],
        &["Enchantment"],
        &[],
        SHELTERING_PRAYERS
    )
    .is_empty());
}

const TSABOS_ASSASSIN: &str = "{T}: Destroy target creature if it shares a color with the most common color among all permanents or a color tied for most common. A creature destroyed this way can't be regenerated.";

/// Three players. P0 controls Tsabo's Assassin (colorless here); P1 a red
/// regenerator ("{0}: Regenerate this creature.") and a red Bears; P2
/// `greens` green Bears. P0 activates the Assassin at `pick` (0 = the red
/// regenerator, 1 = P2's first green Bears); with `regenerate`, P1 gives the
/// regenerator a shield in response. Returns the target's zone.
fn tsabos_assassin(greens: usize, pick: usize, regenerate: bool) -> Zone {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let assassin = sc
        .add_creature_from_oracle(P0, "Tsabo's Assassin", 1, 1, TSABOS_ASSASSIN)
        .id();
    let regenerator = sc
        .add_creature_from_oracle(
            P1,
            "Red Regenerator",
            2,
            2,
            "{0}: Regenerate this creature.",
        )
        .with_color(vec![ManaColor::Red])
        .id();
    sc.add_creature(P1, "Red Bears", 2, 2)
        .with_color(vec![ManaColor::Red]);
    let green_ids: Vec<ObjectId> = (0..greens)
        .map(|i| {
            sc.add_creature(p2, &format!("Green Bears {i}"), 2, 2)
                .with_color(vec![ManaColor::Green])
                .id()
        })
        .collect();
    let mut runner = sc.build();
    let target = if pick == 0 { regenerator } else { green_ids[0] };
    runner
        .act(GameAction::ActivateAbility {
            source_id: assassin,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate Tsabo's Assassin");
    for _ in 0..4 {
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Object(target)],
                    })
                    .expect("target");
            }
            WaitingFor::ManaPayment { .. } => {
                runner.act(GameAction::PassPriority).expect("pay");
            }
            _ => break,
        }
    }
    assert_eq!(runner.state().stack.len(), 1, "the ability is on the stack");
    if regenerate {
        runner.act(GameAction::PassPriority).expect("P0 passes");
        runner
            .act(GameAction::ActivateAbility {
                source_id: regenerator,
                ability_index: 0,
                payment_mode: Default::default(),
            })
            .expect("P1 regenerates");
    }
    pass_until_stack_empty(&mut runner);
    runner.state().objects[&target].zone
}

/// CR 105.2 + CR 608.2c + CR 701.19c: red is the most common color (two red
/// creatures against one green), so the red target is destroyed and its
/// regeneration shield can't save it; the green one is spared — until a
/// second green creature ties green for most common.
#[test]
fn tsabos_assassin_destroys_only_a_creature_of_the_most_common_color() {
    assert_eq!(tsabos_assassin(1, 0, false), Zone::Graveyard);
    assert_eq!(tsabos_assassin(1, 0, true), Zone::Graveyard);
    assert_eq!(tsabos_assassin(1, 1, false), Zone::Battlefield);
    assert_eq!(tsabos_assassin(2, 1, false), Zone::Graveyard);
}

#[test]
fn tsabos_assassin_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "Tsabo's Assassin",
        &[],
        &["Creature"],
        &["Phyrexian", "Zombie", "Assassin"],
        TSABOS_ASSASSIN
    )
    .is_empty());
}

const RHYSTIC_SYPHON: &str =
    "Unless target player pays {3}, that player loses 5 life and you gain 5 life.";
const RHYSTIC_TUTOR: &str = "Unless any player pays {2}, search your library for a card, put that card into your hand, then shuffle.";

/// Three players, each with three Islands. P0 casts the free sorcery `text`
/// (targeting P1 when it targets). Every unless prompt is answered by
/// `pays(player)`; a library search takes its first card. Returns who was
/// asked to pay, in order, P0's and P1's life, and whether P0's tutored card
/// reached P0's hand.
fn rhystic(
    text: &str,
    pays: impl Fn(engine::types::player::PlayerId) -> bool,
) -> (Vec<engine::types::player::PlayerId>, i32, i32, bool) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    for player in [P0, P1, p2] {
        for _ in 0..3 {
            sc.add_basic_land(player, ManaColor::Blue);
        }
    }
    let tutored = sc.add_card_to_library_top(P0, "Hidden Treasure");
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Rhystic Spell", false, text)
        .with_mana_cost(ManaCost::zero())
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
        .expect("cast");
    let mut asked = Vec::new();
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P1)],
            },
            WaitingFor::UnlessPayment { player, .. } => {
                asked.push(*player);
                GameAction::PayUnlessCost { pay: pays(*player) }
            }
            WaitingFor::SearchChoice { cards, .. } => GameAction::SelectCards {
                cards: vec![cards[0]],
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    let in_hand = runner.state().objects[&tutored].zone == Zone::Hand;
    (asked, runner.life(P0), runner.life(P1), in_hand)
}

/// CR 118.12a + CR 115.1a: the targeted player is asked; declining drains 5,
/// paying stops both the loss and the gain.
#[test]
fn rhystic_syphon_drains_only_when_the_target_declines() {
    assert_eq!(
        rhystic(RHYSTIC_SYPHON, |_| false),
        (vec![P1], 25, 15, false)
    );
    assert_eq!(rhystic(RHYSTIC_SYPHON, |_| true), (vec![P1], 20, 20, false));
}

/// CR 118.12a: every player is polled in APNAP order; the first payment stops
/// the search, and the search happens only when nobody pays.
#[test]
fn rhystic_tutor_searches_only_when_no_player_pays() {
    let p2 = engine::types::player::PlayerId(2);
    assert_eq!(
        rhystic(RHYSTIC_TUTOR, |_| false),
        (vec![P0, P1, p2], 20, 20, true)
    );
    assert_eq!(
        rhystic(RHYSTIC_TUTOR, |player| player == P1),
        (vec![P0, P1], 20, 20, false)
    );
}

#[test]
fn rhystic_leading_unless_cards_have_no_coverage_gaps() {
    for (name, text) in [
        ("Rhystic Syphon", RHYSTIC_SYPHON),
        ("Rhystic Tutor", RHYSTIC_TUTOR),
    ] {
        assert!(
            gaps_with_subtypes(name, &[], &["Sorcery"], &[], text).is_empty(),
            "{name}"
        );
    }
}

const SCARWOOD_BANDITS: &str = "Forestwalk (This creature can't be blocked as long as defending player controls a Forest.)\n{2}{G}, {T}: Unless an opponent pays {2}, gain control of target artifact for as long as this creature remains on the battlefield.";

/// Three players. P0 controls Scarwood Bandits and three Forests; P1 controls
/// an artifact; P1 and P2 each control two Islands. P0 activates the Bandits at
/// P1's artifact and each opponent answers with `pays(player)`. Returns who was
/// asked, the artifact's controller after resolution, and its controller after
/// the Bandits then leave the battlefield.
fn scarwood_bandits(
    pays: impl Fn(engine::types::player::PlayerId) -> bool,
) -> (
    Vec<engine::types::player::PlayerId>,
    engine::types::player::PlayerId,
    engine::types::player::PlayerId,
) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let bandits = sc
        .add_creature(P0, "Scarwood Bandits", 2, 2)
        .from_oracle_text_with_keywords(&["Forestwalk"], SCARWOOD_BANDITS)
        .id();
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    for player in [P1, p2] {
        for _ in 0..2 {
            sc.add_basic_land(player, ManaColor::Blue);
        }
    }
    let relic = sc
        .add_artifact_from_oracle(P1, "Brass Relic", "{T}: Add {C}.")
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&bandits)
        .unwrap()
        .summoning_sick = false;
    runner
        .act(GameAction::ActivateAbility {
            source_id: bandits,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("activate the Bandits");
    let mut asked = Vec::new();
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Object(relic)],
            },
            WaitingFor::UnlessPayment { player, .. } => {
                asked.push(*player);
                GameAction::PayUnlessCost { pay: pays(*player) }
            }
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    engine::game::layers::flush_layers(runner.state_mut());
    let after_resolution = runner.state().objects[&relic].controller;
    engine::game::zones::move_to_zone(
        runner.state_mut(),
        bandits,
        Zone::Graveyard,
        &mut Vec::new(),
    );
    engine::game::layers::flush_layers(runner.state_mut());
    let after_leaving = runner.state().objects[&relic].controller;
    (asked, after_resolution, after_leaving)
}

/// CR 118.12a + CR 611.2b: each opponent may pay; if none does, P0 controls the
/// artifact until the Bandits leave the battlefield. One payment stops it.
#[test]
fn scarwood_bandits_steal_unless_an_opponent_pays() {
    let p2 = engine::types::player::PlayerId(2);
    assert_eq!(scarwood_bandits(|_| false), (vec![P1, p2], P0, P1));
    assert_eq!(
        scarwood_bandits(|player| player == p2),
        (vec![P1, p2], P1, P1)
    );
}

#[test]
fn scarwood_bandits_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "Scarwood Bandits",
        &["Forestwalk"],
        &["Creature"],
        &["Human", "Rogue"],
        SCARWOOD_BANDITS
    )
    .is_empty());
}

const MOONHOLD: &str = "Target player can't play lands this turn if {R} was spent to cast this spell and can't cast creature spells this turn if {W} was spent to cast this spell. (Do both if {R}{W} was spent.)";

/// Three players. P0 casts Moonhold ({2}{R/W}) at P1, paying with exactly the
/// given lands. Returns (P1 can't play lands, P1's flash creature is refused,
/// P2 can't play lands).
fn moonhold(lands: &[ManaColor]) -> (bool, bool, bool) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    for color in lands {
        sc.add_basic_land(P0, *color);
    }
    let moonhold = sc
        .add_spell_to_hand_from_oracle(P0, "Moonhold", false, MOONHOLD)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::RedWhite],
            generic: 2,
        })
        .id();
    let flash = sc
        .add_creature_to_hand_from_oracle(P1, "Quick Bear", 2, 2, "Flash")
        .with_keyword(Keyword::Flash)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&moonhold].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: moonhold,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast Moonhold");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P1)],
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    engine::game::layers::flush_layers(runner.state_mut());
    let lands_locked = |player| {
        engine::game::static_abilities::player_has_static_other(
            runner.state(),
            player,
            "CantPlayLand",
        )
    };
    let (p1_lands, p2_lands) = (lands_locked(P1), lands_locked(p2));
    runner
        .act(GameAction::PassPriority)
        .expect("P0 passes to P1");
    let flash_card = runner.state().objects[&flash].card_id;
    let creature_refused = runner
        .act(GameAction::CastSpell {
            object_id: flash,
            card_id: flash_card,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .is_err();
    (p1_lands, creature_refused, p2_lands)
}

/// CR 601.2h + CR 608.2c: each restriction reads its own color of mana spent;
/// both apply when both colors were spent, and only the target is restricted.
#[test]
fn moonhold_restricts_by_the_colors_spent() {
    use ManaColor::{Blue, Red, White};
    assert_eq!(moonhold(&[Red, Blue, Blue]), (true, false, false));
    assert_eq!(moonhold(&[White, Blue, Blue]), (false, true, false));
    assert_eq!(moonhold(&[Red, White, Blue]), (true, true, false));
}

#[test]
fn moonhold_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes("Moonhold", &[], &["Instant"], &[], MOONHOLD).is_empty());
}

const UNDERGROWTH: &str = "As an additional cost to cast this spell, you may pay {2}{R}.\nPrevent all combat damage that would be dealt this turn. If this spell's additional cost was paid, this effect doesn't affect combat damage that would be dealt by red creatures.";

/// Three players. P0 controls a red 3/3 and a green 2/2 plus four lands; P0
/// casts Undergrowth ({G}), paying the {2}{R} additional cost when `kicked`,
/// then both creatures attack P1 unblocked. Returns P1's life after combat.
fn undergrowth(kicked: bool) -> i32 {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    let red = sc
        .add_creature(P0, "Red Brute", 3, 3)
        .with_color(vec![ManaColor::Red])
        .id();
    let green = sc
        .add_creature(P0, "Green Bear", 2, 2)
        .with_color(vec![ManaColor::Green])
        .id();
    sc.add_basic_land(P0, ManaColor::Green);
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Undergrowth", true, UNDERGROWTH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 0,
        })
        .id();
    let mut runner = sc.build();
    for id in [red, green] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("cast Undergrowth");
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => GameAction::DecideOptionalCost {
                index: if kicked { 0 } else { 1 },
            },
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (red, AttackTarget::Player(P1)),
            (green, AttackTarget::Player(P1)),
        ])
        .expect("attack declared");
    for _ in 0..40 {
        let state = runner.state();
        if state.phase == Phase::PostCombatMain && state.stack.is_empty() {
            break;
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
    runner.life(P1)
}

/// CR 615.1a + CR 601.2b: unpaid, every attacker's combat damage is
/// prevented; paid, the red creature's damage gets through and the green
/// creature's is still prevented.
#[test]
fn undergrowth_exempts_red_creatures_only_when_kicked() {
    assert_eq!(undergrowth(false), 20);
    assert_eq!(undergrowth(true), 17);
}

#[test]
fn undergrowth_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes("Undergrowth", &[], &["Instant"], &[], UNDERGROWTH).is_empty());
}

const VALIANT_CHANGELING: &str = "This spell costs {1} less to cast for each creature type among creatures you control. This effect can't reduce the amount of mana this spell costs by more than {5}.\nChangeling (This card is every creature type.)\nDouble strike";
const SPHERE_OF_RESISTANCE: &str = "Spells cost {1} more to cast.";

/// Three players. P1 controls three Spheres of Resistance, so Valiant
/// Changeling ({3}{W}{W}) costs {6}{W}{W} before its own reduction. P0
/// controls six Plains and `ally` (a changeling, or a two-type creature), and
/// casts Valiant Changeling. Returns how many Plains stay untapped, or `None`
/// if the spell could not be cast.
fn valiant_changeling(ally_is_changeling: bool) -> Option<usize> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::PreCombatMain);
    if ally_is_changeling {
        sc.add_creature(P0, "Shapeshifter Ally", 1, 1)
            .from_oracle_text_with_keywords(
                &["Changeling"],
                "Changeling (This card is every creature type.)",
            );
    } else {
        sc.add_creature(P0, "Elf Warrior", 1, 1)
            .with_subtypes(vec!["Elf", "Warrior"]);
    }
    for i in 0..3 {
        sc.add_artifact_from_oracle(
            P1,
            &format!("Sphere of Resistance {i}"),
            SPHERE_OF_RESISTANCE,
        );
    }
    let plains: Vec<ObjectId> = (0..6)
        .map(|_| sc.add_basic_land(P0, ManaColor::White))
        .collect();
    let spell = sc
        .add_creature_to_hand_from_oracle(P0, "Valiant Changeling", 3, 3, VALIANT_CHANGELING)
        .from_oracle_text_with_keywords(&["Changeling", "Double strike"], VALIANT_CHANGELING)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 3,
        })
        .id();
    let mut runner = sc.build();
    // CR 205.3m + CR 702.73a: the game's creature-type list (loaded from the
    // card database in a real game) is what a changeling is every type of.
    runner.state_mut().all_creature_types = [
        "Elf",
        "Warrior",
        "Human",
        "Wizard",
        "Goblin",
        "Soldier",
        "Cleric",
        "Shapeshifter",
    ]
    .map(String::from)
    .to_vec();
    engine::game::layers::flush_layers(runner.state_mut());
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .ok()?;
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).ok()?;
    }
    assert_eq!(runner.state().objects[&spell].zone, Zone::Battlefield);
    Some(
        plains
            .iter()
            .filter(|id| !runner.state().objects[id].tapped)
            .count(),
    )
}

/// CR 601.2f + CR 118.7a: a changeling ally gives every creature type, but the
/// reduction stops at {5}: {6}{W}{W} → {1}{W}{W}, three of six Plains tapped.
/// Control: two creature types reduce by {2}, so the {4}{W}{W} total taps all six.
#[test]
fn valiant_changeling_reduction_stops_at_five() {
    assert_eq!(valiant_changeling(true), Some(3));
    assert_eq!(valiant_changeling(false), Some(0));
}

#[test]
fn valiant_changeling_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "Valiant Changeling",
        &["Changeling", "Double strike"],
        &["Creature"],
        &["Shapeshifter"],
        VALIANT_CHANGELING
    )
    .is_empty());
}

// ── Chorus of the Conclave ─────────────────────────────────────────────────
// CR 601.2b + CR 601.2f + CR 614.1c: "As an additional cost to cast creature
// spells, you may pay any amount of mana. If you do, that creature enters with
// that many additional +1/+1 counters on it." Paying N extra mana is paying
// {1} N times; the creature enters with N counters.

const CHORUS_OF_THE_CONCLAVE: &str = "Forestwalk (This creature can't be blocked as long as defending player controls a Forest.)\nAs an additional cost to cast creature spells, you may pay any amount of mana. If you do, that creature enters with that many additional +1/+1 counters on it.";

/// Casts Grizzly Bears with five Forests while `chorus_controller` controls
/// Chorus of the Conclave, paying the granted cost `payments` times when it is
/// offered. Returns (whether the cost was offered, +1/+1 counters on the
/// Bears, untapped Forests).
fn chorus_of_the_conclave(
    chorus_controller: engine::types::player::PlayerId,
    payments: u32,
) -> (bool, u32, usize) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 48);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature(chorus_controller, "Chorus of the Conclave", 3, 8)
        .from_oracle_text_with_keywords(&["Forestwalk"], CHORUS_OF_THE_CONCLAVE);
    let forests: Vec<ObjectId> = (0..5)
        .map(|_| sc.add_basic_land(P0, ManaColor::Green))
        .collect();
    let bears = sc
        .add_creature_to_hand_from_oracle(P0, "Grizzly Bears", 2, 2, "")
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&bears].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: bears,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("Grizzly Bears can be cast");
    let mut offered = false;
    let mut paid = 0;
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { .. } => {
                offered = true;
                let pay = paid < payments;
                paid += u32::from(pay);
                GameAction::DecideOptionalCost {
                    index: if pay { 0 } else { 1 },
                }
            }
            WaitingFor::ManaPayment { .. } => GameAction::PassPriority,
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the cast proceeds");
    }
    let bears_obj = &runner.state().objects[&bears];
    assert_eq!(bears_obj.zone, Zone::Battlefield);
    (
        offered,
        bears_obj
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0),
        forests
            .iter()
            .filter(|id| !runner.state().objects[id].tapped)
            .count(),
    )
}

#[test]
fn chorus_of_the_conclave_mana_paid_becomes_counters() {
    // Three extra mana: {1}{G} + {3} taps all five Forests, three counters.
    assert_eq!(chorus_of_the_conclave(P0, 3), (true, 3, 0));
    // Control: declining pays only {1}{G} and adds no counter.
    assert_eq!(chorus_of_the_conclave(P0, 0), (true, 0, 3));
    // CR 601.2a: an opponent's Chorus grants nothing to this player's spells.
    assert_eq!(chorus_of_the_conclave(P1, 3), (false, 0, 3));
}

#[test]
fn chorus_of_the_conclave_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "Chorus of the Conclave",
        &["Forestwalk"],
        &["Creature"],
        &["Dryad"],
        CHORUS_OF_THE_CONCLAVE
    )
    .is_empty());
}

const AMINATOUS_AUGURY: &str = "Exile the top eight cards of your library. You may put a land card from among them onto the battlefield. Until end of turn, for each nonland card type, you may cast a spell of that type from among the exiled cards without paying its mana cost.";

/// Drives the runner through every prompt until P0 holds priority on an empty
/// stack, accepting each optional choice and picking the first offered card.
fn settle_with_first_choices(runner: &mut GameRunner) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..40 {
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => return,
            WaitingFor::Priority { .. } | WaitingFor::ManaPayment { .. } => {
                GameAction::PassPriority
            }
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            _ => engine::ai_support::legal_actions(runner.state())
                .into_iter()
                .find(|action| !matches!(action, GameAction::Concede { .. }))
                .expect("the prompt offers an action"),
        };
        runner.act(action).expect("the game proceeds");
    }
    panic!("the game did not settle");
}

fn castable(runner: &GameRunner, object: ObjectId) -> bool {
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(|action| matches!(
            action,
            engine::types::actions::GameAction::CastSpell { object_id, .. } if *object_id == object
        ))
}

fn cast_free(runner: &mut GameRunner, object: ObjectId) {
    let card_id = runner.state().objects[&object].card_id;
    runner
        .act(engine::types::actions::GameAction::CastSpell {
            object_id: object,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("the exiled card can be cast");
    settle_with_first_choices(runner);
    assert_eq!(runner.state().objects[&object].zone, Zone::Battlefield);
}

/// CR 205.2a + CR 608.2c: Aminatou's Augury lets its caster cast one spell of
/// each card type from the exiled cards for free. An artifact creature counts
/// as either type, so after it and a creature are cast a second creature has
/// no type left, while an instant and a sorcery still do.
#[test]
fn aminatous_augury_casts_one_spell_per_card_type() {
    let mut sc = GameScenario::new_n_player(2, 48);
    sc.at_phase(Phase::PreCombatMain);
    for _ in 0..7 {
        sc.add_basic_land(P0, ManaColor::Blue);
    }
    let augury = sc
        .add_spell_to_hand_from_oracle(P0, "Aminatou's Augury", false, AMINATOUS_AUGURY)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic: 6,
        })
        .id();
    // Staged bottom-up: the last card added is the top of the library.
    sc.add_land_to_library_top(P0, "Island");
    let island_b = sc.add_land_to_library_top(P0, "Island").id();
    let island_a = sc.add_land_to_library_top(P0, "Island").id();
    let sorcery = sc.add_spell_to_library_top(P0, "Divination", false).id();
    let instant = sc.add_spell_to_library_top(P0, "Opt", true).id();
    let giant = sc.add_creature_to_library_top(P0, "Hill Giant", 3, 3).id();
    let bears = sc
        .add_creature_to_library_top(P0, "Grizzly Bears", 2, 2)
        .id();
    let ornithopter = sc
        .add_creature_to_library_top(P0, "Ornithopter", 0, 2)
        .as_artifact_creature()
        .id();
    let forest = sc.add_land_to_library_top(P0, "Forest").id();
    let mut runner = sc.build();
    let card_id = runner.state().objects[&augury].card_id;
    runner
        .act(engine::types::actions::GameAction::CastSpell {
            object_id: augury,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("Aminatou's Augury can be cast");
    settle_with_first_choices(&mut runner);

    // CR 608.2d: "a land card" puts exactly one of the exiled lands onto the
    // battlefield; the other permanents stay exiled.
    let lands_entered = [forest, island_a, island_b]
        .iter()
        .filter(|land| runner.state().objects[*land].zone == Zone::Battlefield)
        .count();
    assert_eq!(
        lands_entered, 1,
        "exactly one land card is put onto the battlefield"
    );
    for card in [ornithopter, bears, giant, instant, sorcery] {
        assert_eq!(runner.state().objects[&card].zone, Zone::Exile);
        assert!(
            castable(&runner, card),
            "every nonland card starts castable"
        );
    }

    cast_free(&mut runner, ornithopter);
    assert!(castable(&runner, bears), "a creature slot is still open");
    cast_free(&mut runner, bears);
    assert!(
        !castable(&runner, giant),
        "artifact and creature are both taken: no type is left for Hill Giant"
    );
    assert!(castable(&runner, instant), "the instant type is still open");
    assert!(castable(&runner, sorcery), "the sorcery type is still open");
}

#[test]
fn aminatous_augury_has_no_coverage_gaps() {
    assert!(gaps_with_subtypes(
        "Aminatou's Augury",
        &[],
        &["Sorcery"],
        &[],
        AMINATOUS_AUGURY
    )
    .is_empty());
}

const CLARA_OSWALD: &str = "Impossible Girl \u{2014} If Clara Oswald is your commander, choose a color before the game begins. Clara Oswald is the chosen color.\nIf a triggered ability of a Doctor you control triggers, that ability triggers an additional time.\nDoctor's companion (You can have two commanders if the other is the Doctor.)";

/// CR 603.2d: Clara Oswald makes each triggered ability of a Doctor its controller controls
/// trigger an additional time; a creature that is not a Doctor triggers once.
#[test]
fn clara_oswald_doubles_only_your_doctors_triggers() {
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_creature_from_oracle(P0, "Clara Oswald", 2, 6, CLARA_OSWALD)
        .with_subtypes(vec!["Human", "Advisor"]);
    let etb = "When this creature enters, you gain 1 life.";
    let doctor = sc
        .add_creature_to_hand_from_oracle(P0, "Test Doctor", 2, 2, etb)
        .with_subtypes(vec!["Time Lord", "Doctor"])
        .id();
    let companion = sc
        .add_creature_to_hand_from_oracle(P0, "Test Companion", 2, 2, etb)
        .with_subtypes(vec!["Human"])
        .id();
    let mut runner = sc.build();
    let life = |runner: &GameRunner, player| {
        runner
            .state()
            .players
            .iter()
            .find(|p| p.id == player)
            .unwrap()
            .life
    };

    cast_free(&mut runner, doctor);
    assert_eq!(life(&runner, P0), 22, "the Doctor's trigger happens twice");

    cast_free(&mut runner, companion);
    assert_eq!(life(&runner, P0), 23, "a non-Doctor's trigger happens once");
}

#[test]
fn clara_oswald_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Clara Oswald",
        &["Doctor's companion", "Impossible Girl"],
        &["Creature"],
        &["Human", "Advisor"],
        CLARA_OSWALD,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const HENZIE: &str = "Each creature spell you cast with mana value 4 or greater has blitz. The blitz cost is equal to its mana cost. (You may choose to cast that spell for its blitz cost. If you do, it gains haste and \"When this creature dies, draw a card.\" Sacrifice it at the beginning of the next end step.)\nBlitz costs you pay cost {1} less for each time you've cast your commander from the command zone this game.";

/// Casts a {6} creature under Henzie "Toolbox" Torre, whose controller has cast
/// their commander from the command zone twice, and returns the mana left of {6}.
fn henzie_cast_leaves(decision: engine::types::actions::AlternativeCastDecision) -> u32 {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let henzie = sc
        .add_creature_from_oracle(P0, "Henzie \"Toolbox\" Torre", 3, 3, HENZIE)
        .id();
    let spell = sc
        .add_spell_to_hand(P0, "Six Drop", false)
        .as_creature()
        .with_mana_cost(ManaCost::generic(6))
        .id();
    sc.with_mana_pool(
        P0,
        (0..6)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    runner.state_mut().commander_cast_count.insert(henzie, 2);
    runner.state_mut().commander_cast_owners.insert(henzie, P0);
    let outcome = runner.cast(spell).alternative_cast(decision).resolve();
    assert_eq!(outcome.zone_of(spell), Zone::Battlefield);
    outcome.mana_pool_total(P0)
}

/// CR 601.2f + CR 118.9: Henzie's blitz costs are {1} less per command-zone cast
/// of its controller's commander; the printed cost of the same spell is not.
#[test]
fn henzie_blitz_costs_shrink_per_commander_cast() {
    use engine::types::actions::AlternativeCastDecision;
    assert_eq!(henzie_cast_leaves(AlternativeCastDecision::Alternative), 2);
    assert_eq!(henzie_cast_leaves(AlternativeCastDecision::Normal), 0);
}

#[test]
fn henzie_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Henzie \"Toolbox\" Torre",
        &[],
        &["Creature"],
        &["Devil", "Rogue"],
        HENZIE,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const ROWAN_KENRITH: &str = "+2: During target player's next turn, each creature that player controls attacks if able.\n\u{2212}2: Rowan Kenrith deals 3 damage to each tapped creature target player controls.\n\u{2212}8: Target player gets an emblem with \"Whenever you activate an ability that isn't a mana ability, copy it. You may choose new targets for the copy.\"\nPartner with Will Kenrith\nRowan Kenrith can be your commander.";

/// Three players; P0 activates Rowan Kenrith's +2 targeting P1. Then `declarer`
/// becomes the active player at its declare attackers step with its one bear.
fn rowan_declare(declarer: engine::types::player::PlayerId, attack: bool) -> Result<(), String> {
    use engine::game::combat::{get_valid_attacker_ids, AttackTarget};
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let rowan = sc
        .add_planeswalker_from_oracle(P0, "Rowan Kenrith", "Rowan", 4, ROWAN_KENRITH)
        .id();
    let p2 = engine::types::player::PlayerId(2);
    let p1_bear = sc.add_creature(P1, "P1 Bear", 2, 2).id();
    let p2_bear = sc.add_creature(p2, "P2 Bear", 2, 2).id();
    let mut runner = sc.build();
    runner.activate(rowan, 0).target_player(P1).resolve();
    {
        let state = runner.state_mut();
        state.active_player = declarer;
        state.priority_player = declarer;
        state.phase = Phase::DeclareAttackers;
        state.turn_number += 1;
        for id in state.battlefield.clone() {
            if let Some(obj) = state.objects.get_mut(&id) {
                obj.summoning_sick = false;
            }
        }
        state.layers_dirty.mark_full();
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let valid = get_valid_attacker_ids(runner.state());
    runner.state_mut().waiting_for = WaitingFor::DeclareAttackers {
        player: declarer,
        declaring_for: None,
        valid_attacker_ids: valid,
        valid_attack_targets: vec![],
        valid_attack_targets_by_attacker: None,
        attacker_constraints: Default::default(),
    };
    let bear = if declarer == P1 { p1_bear } else { p2_bear };
    let attacks = if attack {
        vec![(bear, AttackTarget::Player(P0))]
    } else {
        vec![]
    };
    runner
        .act(GameAction::DeclareAttackers {
            attacks,
            bands: vec![],
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

/// CR 508.1d: during the targeted player's next turn each creature they control
/// attacks if able; another opponent's creatures are free to stay home.
#[test]
fn rowan_kenrith_plus_two_forces_only_the_targeted_players_creatures_to_attack() {
    assert!(
        rowan_declare(P1, false).is_err(),
        "the targeted player's bear must attack"
    );
    rowan_declare(P1, true).expect("attacking obeys the requirement");
    rowan_declare(engine::types::player::PlayerId(2), false)
        .expect("a player Rowan did not target may decline to attack");
}

#[test]
fn rowan_kenrith_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Rowan Kenrith",
        &["Partner with", "Partner"],
        &["Planeswalker"],
        &["Rowan"],
        ROWAN_KENRITH,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// C.A.M.P. — "Whenever fortified land is tapped for mana, put a +1/+1 counter on
// target creature you control. If that creature shares a color with the mana that
// land produced, create a Junk token." (CR 106.1a + CR 106.12a + CR 608.2c)
// ---------------------------------------------------------------------------

const CAMP: &str = "Whenever fortified land is tapped for mana, put a +1/+1 counter on target creature you control. If that creature shares a color with the mana that land produced, create a Junk token. (It's an artifact with \"{T}, Sacrifice this token: Exile the top card of your library. You may play that card this turn. Activate only as a sorcery.\")\nFortify {3} ({3}: Attach to target land you control. Fortify only as a sorcery.)";

/// P0 has a `land` fortified by C.A.M.P. and one creature of `colors`. P0 taps the land for
/// mana and the trigger resolves on the creature. Returns the creature's +1/+1 counters and
/// the number of Junk tokens P0 controls.
fn camp_tap(land_name: &str, colors: Vec<ManaColor>) -> (u32, usize) {
    use engine::game::scenario_db::GameScenarioDbExt;
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let db = crate::support::shared_card_db().expect("card database");
    let land = scenario.add_real_card(P0, land_name, Zone::Battlefield, db);
    let camp = scenario.add_artifact_from_oracle(P0, "C.A.M.P.", CAMP).id();
    let creature = scenario
        .add_creature(P0, "Scout", 1, 1)
        .with_color(colors)
        .id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&camp).unwrap();
        obj.card_types.subtypes.push("Fortification".to_string());
        obj.base_card_types = obj.card_types.clone();
    }
    engine::game::effects::attach::attach_to(runner.state_mut(), camp, land);
    let tap = engine::game::mana_sources::activatable_mana_actions_for_player(runner.state(), P0)
        .into_iter()
        .find(|action| match action {
            GameAction::TapLandForMana { selection }
            | GameAction::ActivateManaSource { selection } => selection.source.object_id == land,
            _ => false,
        })
        .expect("the fortified land taps for mana");
    runner.act(tap).expect("tap the fortified land");
    for _ in 0..8 {
        match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(creature)),
                    })
                    .expect("target the creature");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.pass_both_players();
            }
            _ => break,
        }
    }
    let junk = runner
        .state()
        .objects
        .values()
        .filter(|obj| {
            obj.zone == Zone::Battlefield
                && obj.is_token
                && obj.controller == P0
                && obj.name == "Junk"
        })
        .count();
    (plus_counters(&runner, creature), junk)
}

#[test]
fn camp_makes_junk_only_when_the_creature_shares_the_mana_color() {
    // A Forest makes green mana: a green creature shares it.
    assert_eq!(camp_tap("Forest", vec![ManaColor::Green]), (1, 1));
    // Control: a red creature gets the counter and no Junk.
    assert_eq!(camp_tap("Forest", vec![ManaColor::Red]), (1, 0));
    // Control: colorless mana shares a color with nothing (CR 106.1b).
    assert_eq!(camp_tap("Wastes", vec![ManaColor::Green]), (1, 0));
}

#[test]
fn camp_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "C.A.M.P.",
        &["Fortify"],
        &["Artifact"],
        &["Fortification"],
        CAMP,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

// ---------------------------------------------------------------------------
// Midnight Crusader Shuttle — "Whenever this Vehicle attacks, defending player faces a
// villainous choice — That player sacrifices a creature of their choice, or you gain
// control of a creature of your choice that player controls until end of turn. If you
// gain control of a creature this way, tap it, and it's attacking that player."
// (CR 701.55a + CR 613.1b + CR 508.4)
// ---------------------------------------------------------------------------

const MIDNIGHT_CRUSADER_SHUTTLE: &str = "Midnight Entity \u{2014} Whenever this Vehicle attacks, defending player faces a villainous choice \u{2014} That player sacrifices a creature of their choice, or you gain control of a creature of your choice that player controls until end of turn. If you gain control of a creature this way, tap it, and it's attacking that player.\nCrew 2";

struct ShuttleOutcome {
    bear_zone: Zone,
    bear_controller: engine::types::player::PlayerId,
    bear_tapped: bool,
    bear_attacks: Option<engine::game::combat::AttackTarget>,
}

/// Three players. P0's Shuttle (crewed, so a creature) attacks P1, who controls a Bear;
/// P2 controls an Elk. P1 picks the villainous branch `branch`. Returns what became of the
/// Bear.
fn shuttle_attack(branch: usize) -> ShuttleOutcome {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut scenario = GameScenario::new_n_player(3, 42);
    scenario.at_phase(Phase::PreCombatMain);
    let shuttle = scenario
        .add_creature_from_oracle(
            P0,
            "Midnight Crusader Shuttle",
            3,
            4,
            MIDNIGHT_CRUSADER_SHUTTLE,
        )
        .id();
    let bear = scenario.add_creature(P1, "Bear", 2, 2).id();
    let _elk = scenario
        .add_creature(engine::types::player::PlayerId(2), "Elk", 3, 3)
        .id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&shuttle).unwrap();
        obj.card_types.subtypes.push("Vehicle".to_string());
        obj.base_card_types = obj.card_types.clone();
    }
    runner.advance_to_combat();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(shuttle, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("the Shuttle attacks P1");
    for _ in 0..20 {
        match &runner.state().waiting_for {
            WaitingFor::ChooseOneOfBranch { .. } => {
                runner
                    .act(GameAction::ChooseBranch { index: branch })
                    .expect("P1 picks a branch");
            }
            WaitingFor::TargetSelection { .. } | WaitingFor::TriggerTargetSelection { .. } => {
                runner
                    .act(GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(bear)),
                    })
                    .expect("choose the Bear");
            }
            WaitingFor::EffectZoneChoice { .. } => {
                runner
                    .act(GameAction::SelectCards { cards: vec![bear] })
                    .expect("choose the Bear");
            }
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            _ => break,
        }
    }
    let state = runner.state();
    let obj = &state.objects[&bear];
    ShuttleOutcome {
        bear_zone: obj.zone,
        bear_controller: obj.controller,
        bear_tapped: obj.tapped,
        bear_attacks: state.combat.as_ref().and_then(|combat| {
            combat
                .attackers
                .iter()
                .find(|info| info.object_id == bear)
                .map(|info| info.attack_target)
        }),
    }
}

#[test]
fn shuttle_steals_taps_and_sends_the_creature_at_its_owner() {
    use engine::game::combat::AttackTarget;
    let stolen = shuttle_attack(1);
    assert_eq!(stolen.bear_zone, Zone::Battlefield);
    assert_eq!(stolen.bear_controller, P0, "P0 gains control of the Bear");
    assert!(stolen.bear_tapped, "the stolen Bear is tapped");
    assert_eq!(
        stolen.bear_attacks,
        Some(AttackTarget::Player(P1)),
        "the stolen Bear attacks the player who faced the choice"
    );
    // Control: P1 sacrifices instead; nothing is stolen and nothing new attacks.
    let sacrificed = shuttle_attack(0);
    assert_eq!(sacrificed.bear_zone, Zone::Graveyard);
    assert_eq!(sacrificed.bear_attacks, None);
}

#[test]
fn shuttle_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Midnight Crusader Shuttle",
        &["Crew"],
        &["Artifact"],
        &["Vehicle"],
        MIDNIGHT_CRUSADER_SHUTTLE,
    );
    assert!(gaps.is_empty(), "gaps: {gaps:?}");
}

const MAIRSIL: &str = "When Mairsil enters, you may exile an artifact or creature card from your hand or graveyard and put a cage counter on it.\nMairsil has all activated abilities of all cards you own in exile with cage counters on them. You may activate each of those abilities only once each turn.";
const FIREBREATHER: &str = "Flying\n{R}: This creature gets +1/+0 until end of turn.";

/// Casts Mairsil, the Pretender and answers its enters trigger by caging
/// `cage` (or declining when `None`). An opponent's exiled card already
/// carries a cage counter. Returns the runner, Mairsil and the opponent's card.
fn mairsil_board(
    cage: impl FnOnce(&mut GameScenario) -> ObjectId,
    accept: bool,
) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let mairsil = scenario
        .add_creature_to_hand_from_oracle(P0, "Mairsil, the Pretender", 4, 4, MAIRSIL)
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Blue, ManaCostShard::Black],
        })
        .id();
    let caged = cage(&mut scenario);
    let foreign = scenario
        .add_creature_to_exile(P1, "Opponent's Firebreather", 2, 2)
        .from_oracle_text("{G}: This creature gets +0/+1 until end of turn.")
        .id();
    scenario.with_counter(foreign, CounterType::Generic("cage".into()), 1);
    for color in [
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Blue,
        ManaColor::Black,
    ] {
        scenario.add_basic_land(P0, color);
    }
    for _ in 0..2 {
        scenario.add_basic_land(P0, ManaColor::Red);
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&mairsil].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: mairsil,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Mairsil");
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { player: P0, .. } => {
                GameAction::DecideOptionalEffect { accept }
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                assert!(cards.contains(&caged), "the card is offered: {cards:?}");
                assert!(!cards.contains(&foreign));
                GameAction::SelectCards { cards: vec![caged] }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the step is legal");
    }
    assert_eq!(runner.state().objects[&mairsil].zone, Zone::Battlefield);
    (runner, mairsil, caged, foreign)
}

fn activate_mairsil(
    runner: &mut GameRunner,
    mairsil: ObjectId,
    index: usize,
) -> Result<(), String> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    runner
        .act(GameAction::ActivateAbility {
            source_id: mairsil,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

#[test]
fn mairsil_cages_a_graveyard_card_and_uses_its_ability_once_each_turn() {
    let (mut runner, mairsil, caged, _) = mairsil_board(
        |scenario| {
            scenario
                .add_creature_to_graveyard(P0, "Firebreather", 5, 5)
                .from_oracle_text(FIREBREATHER)
                .id()
        },
        true,
    );
    assert_eq!(runner.state().objects[&caged].zone, Zone::Exile);
    assert_eq!(
        runner.state().objects[&caged]
            .counters
            .get(&CounterType::Generic("cage".into())),
        Some(&1)
    );
    // Only the caged card you own donates: the opponent's caged card does not.
    let abilities = &runner.state().objects[&mairsil].abilities;
    assert_eq!(abilities.len(), 1, "{abilities:?}");
    activate_mairsil(&mut runner, mairsil, 0).expect("first activation this turn");
    runner.resolve_top();
    assert_eq!(runner.state().objects[&mairsil].power, Some(5));
    assert!(
        activate_mairsil(&mut runner, mairsil, 0).is_err(),
        "the granted ability is limited to once each turn"
    );
    assert_eq!(runner.state().objects[&mairsil].power, Some(5));
}

#[test]
fn mairsil_cages_a_card_from_hand() {
    let (runner, mairsil, caged, _) = mairsil_board(
        |scenario| {
            scenario
                .add_creature_to_hand_from_oracle(P0, "Firebreather", 5, 5, FIREBREATHER)
                .id()
        },
        true,
    );
    assert_eq!(runner.state().objects[&caged].zone, Zone::Exile);
    assert_eq!(runner.state().objects[&mairsil].abilities.len(), 1);
}

#[test]
fn mairsil_without_a_caged_card_of_yours_has_no_abilities() {
    // Control: declining the trigger leaves only the opponent's caged card.
    let (runner, mairsil, caged, _) = mairsil_board(
        |scenario| {
            scenario
                .add_creature_to_graveyard(P0, "Firebreather", 5, 5)
                .from_oracle_text(FIREBREATHER)
                .id()
        },
        false,
    );
    assert_eq!(runner.state().objects[&caged].zone, Zone::Graveyard);
    assert!(runner.state().objects[&mairsil].abilities.is_empty());
}

// --- Coram, the Undertaker -------------------------------------------------------

const CORAM: &str = "Coram gets +X/+0, where X is the greatest power among creature cards in all graveyards.\nWhenever Coram attacks, each player mills a card.\nDuring each of your turns, you may play a land and cast a spell from among cards in graveyards that were put there from libraries this turn.";

/// P0's Coram attacks P1 and each player mills a card: P1's library top is a
/// land, P2's a creature, P0's a second creature. P1's graveyard also holds a
/// creature card put there before this turn. Returns the runner in P0's
/// postcombat main phase with four Forests, plus the five relevant ids.
fn coram_after_attack() -> (GameRunner, ObjectId, ObjectId, ObjectId, ObjectId, ObjectId) {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::player::PlayerId;
    let two = ManaCost::Cost {
        shards: vec![],
        generic: 2,
    };
    let mut sc = GameScenario::new_n_player(3, 61);
    sc.at_phase(Phase::PreCombatMain);
    let coram = sc
        .add_creature(P0, "Coram, the Undertaker", 3, 4)
        .from_oracle_text(CORAM)
        .id();
    let milled_land = sc.add_land_to_library_top(P1, "Their Plains").id();
    let milled_bear = sc
        .add_creature_to_library_top(PlayerId(2), "Their Bear", 2, 2)
        .with_mana_cost(two.clone())
        .id();
    let own_bear = sc
        .add_creature_to_library_top(P0, "Own Bear", 2, 2)
        .with_mana_cost(two.clone())
        .id();
    let old_bear = sc
        .add_creature_to_graveyard(P1, "Old Bear", 5, 5)
        .with_mana_cost(two)
        .id();
    for _ in 0..4 {
        sc.add_basic_land(P0, ManaColor::Green);
    }
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .act(GameAction::DeclareAttackers {
            attacks: vec![(coram, AttackTarget::Player(P1))],
            bands: vec![],
        })
        .expect("Coram attacks");
    settle(&mut runner);
    for id in [milled_land, milled_bear, own_bear] {
        assert_eq!(runner.state().objects[&id].zone, Zone::Graveyard);
    }
    for _ in 0..40 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        match &runner.state().waiting_for {
            engine::types::game_state::WaitingFor::DeclareBlockers { .. } => {
                runner
                    .act(GameAction::DeclareBlockers {
                        assignments: vec![],
                    })
                    .expect("no blocks");
            }
            _ => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
        }
    }
    assert_eq!(
        runner.state().phase,
        Phase::PostCombatMain,
        "{:?} stack={}",
        runner.state().waiting_for,
        runner.state().stack.len()
    );
    (runner, coram, milled_land, milled_bear, own_bear, old_bear)
}

fn coram_cast(runner: &mut GameRunner, id: ObjectId) -> bool {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    let card_id = runner.state().objects[&id].card_id;
    let ok = runner
        .act(GameAction::CastSpell {
            object_id: id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok();
    settle(runner);
    ok
}

#[test]
fn coram_plays_a_land_and_casts_a_spell_milled_this_turn() {
    use engine::types::actions::GameAction;
    let (mut runner, coram, land, bear, own_bear, _) = coram_after_attack();
    // The greatest power among creature cards in all graveyards is
    // Old Bear's 5.
    assert_eq!(runner.state().objects[&coram].power, Some(8));
    let card_id = runner.state().objects[&land].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: land,
            card_id,
        })
        .expect("the milled land is played from an opponent's graveyard");
    assert_eq!(runner.state().objects[&land].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&land].controller, P0);
    assert!(
        coram_cast(&mut runner, bear),
        "the land play leaves the spell slot open"
    );
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&bear].controller, P0);
    assert!(!coram_cast(&mut runner, own_bear), "one spell each turn");
    assert_eq!(runner.state().objects[&own_bear].zone, Zone::Graveyard);
}

#[test]
fn coram_does_not_reach_a_card_put_in_a_graveyard_before_this_turn() {
    let (mut runner, _, _, bear, _, old_bear) = coram_after_attack();
    assert!(
        !coram_cast(&mut runner, old_bear),
        "a card not put there from a library this turn is out of the pool"
    );
    assert_eq!(runner.state().objects[&old_bear].zone, Zone::Graveyard);
    assert!(coram_cast(&mut runner, bear));
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
}

#[test]
fn coram_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Coram, the Undertaker",
        &[],
        &["Creature"],
        &["Human", "Warrior"],
        CORAM,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Ethereal Valkyrie -------------------------------------------------------------

const ETHEREAL_VALKYRIE: &str = "Flying\nWhenever this creature enters or attacks, draw a card, then exile a card from your hand face down. It becomes foretold. Its foretell cost is its mana cost reduced by {2}. (On a later turn, you may cast it for its foretell cost, even if this creature has left the battlefield.)";

/// P0 casts Ethereal Valkyrie with "Big Bear" ({3}{G}) in hand, exiles Big
/// Bear with the enters trigger, and returns the runner, Big Bear and P0's
/// six lands.
fn valkyrie_foretells_big_bear() -> (GameRunner, ObjectId, Vec<ObjectId>) {
    valkyrie_foretells(|sc| {
        sc.add_creature_to_hand_from_oracle(P0, "Big Bear", 4, 4, "")
            .with_mana_cost(ManaCost::Cost {
                generic: 3,
                shards: vec![ManaCostShard::Green],
            })
            .id()
    })
}

/// Same board as [`valkyrie_foretells_big_bear`], with the card `exiled` adds
/// to P0's hand as the one the trigger exiles.
fn valkyrie_foretells(
    exiled: impl FnOnce(&mut GameScenario) -> ObjectId,
) -> (GameRunner, ObjectId, Vec<ObjectId>) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 67);
    sc.at_phase(Phase::PreCombatMain);
    let valkyrie = sc
        .add_creature_to_hand_from_oracle(P0, "Ethereal Valkyrie", 4, 4, ETHEREAL_VALKYRIE)
        .with_mana_cost(ManaCost::Cost {
            generic: 4,
            shards: vec![ManaCostShard::White, ManaCostShard::Blue],
        })
        .id();
    let bear = exiled(&mut sc);
    for player in [P0, P1, PlayerId(2)] {
        sc.with_library_top(player, &["Filler A", "Filler B", "Filler C", "Filler D"]);
    }
    let mut lands = vec![
        sc.add_basic_land(P0, ManaColor::White),
        sc.add_basic_land(P0, ManaColor::Blue),
    ];
    for _ in 0..4 {
        lands.push(sc.add_basic_land(P0, ManaColor::Green));
    }
    let mut runner = sc.build();
    let card_id = runner.state().objects[&valkyrie].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: valkyrie,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Ethereal Valkyrie");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                assert!(cards.contains(&bear), "Big Bear is offered: {cards:?}");
                GameAction::SelectCards { cards: vec![bear] }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the step is legal");
    }
    assert_eq!(runner.state().objects[&valkyrie].zone, Zone::Battlefield);
    (runner, bear, lands)
}

fn cast_foretold(runner: &mut GameRunner, id: ObjectId) -> bool {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    let card_id = runner.state().objects[&id].card_id;
    let ok = runner
        .act(GameAction::CastSpell {
            object_id: id,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .is_ok();
    settle(runner);
    ok
}

#[test]
fn ethereal_valkyrie_foretells_a_card_for_its_mana_cost_reduced_by_two() {
    use engine::types::ability::CastingPermission;
    let (mut runner, bear, lands) = valkyrie_foretells_big_bear();
    let foretold_turn = runner.state().turn_number;
    {
        let obj = &runner.state().objects[&bear];
        assert_eq!(obj.zone, Zone::Exile);
        assert!(obj.face_down && obj.foretold);
        // CR 702.143d: {3}{G} reduced by {2} is {1}{G}.
        assert!(
            obj.casting_permissions.iter().any(|p| matches!(
                p,
                CastingPermission::Foretold { cost, .. }
                    if *cost == ManaCost::Cost { generic: 1, shards: vec![ManaCostShard::Green] }
            )),
            "{:?}",
            obj.casting_permissions
        );
    }
    // CR 702.143d: not castable the turn it became foretold.
    assert!(!cast_foretold(&mut runner, bear));
    assert_eq!(runner.state().objects[&bear].zone, Zone::Exile);

    to_p0_next_main(&mut runner, foretold_turn);
    assert!(
        cast_foretold(&mut runner, bear),
        "cast for its foretell cost"
    );
    assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
    let tapped = lands
        .iter()
        .filter(|id| runner.state().objects[*id].tapped)
        .count();
    assert_eq!(tapped, 2, "{{1}}{{G}} taps two lands");
}

/// Play the turns out until P0's precombat main phase of a turn after `turn`.
fn to_p0_next_main(runner: &mut GameRunner, turn: u32) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..600 {
        let st = runner.state();
        if st.turn_number > turn
            && st.active_player == P0
            && st.phase == Phase::PreCombatMain
            && matches!(st.waiting_for, WaitingFor::Priority { player: P0 })
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("turn step");
    }
    assert_eq!(runner.state().active_player, P0);
    assert!(runner.state().turn_number > turn);
}

#[test]
fn ethereal_valkyrie_keeps_a_cards_own_foretell_cost_available() {
    use engine::types::ability::CastingPermission;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    // "Mind Drake" ({4}{U}{U}, Foretell {1}{U}): Valkyrie gives it {2}{U}{U};
    // CR 702.143d lets it be cast for either foretell cost it has.
    let (mut runner, drake, lands) = valkyrie_foretells(|sc| {
        sc.add_creature_to_hand_from_oracle(P0, "Mind Drake", 4, 4, "Foretell {1}{U}")
            .with_mana_cost(ManaCost::Cost {
                generic: 4,
                shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
            })
            .id()
    });
    let costs: Vec<ManaCost> = runner.state().objects[&drake]
        .casting_permissions
        .iter()
        .filter_map(|p| match p {
            CastingPermission::Foretold { cost, .. } => Some(cost.clone()),
            _ => None,
        })
        .collect();
    assert!(
        costs.contains(&ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Blue, ManaCostShard::Blue],
        }),
        "{costs:?}"
    );
    assert!(
        costs.contains(&ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Blue],
        }),
        "{costs:?}"
    );
    let turn = runner.state().turn_number;
    to_p0_next_main(&mut runner, turn);
    // Leave only the Island and one Forest untapped: {1}{U} is all P0 can pay.
    for id in lands.iter().skip(2).take(3) {
        runner.state_mut().objects.get_mut(id).unwrap().tapped = true;
    }
    runner
        .state_mut()
        .objects
        .get_mut(&lands[0])
        .unwrap()
        .tapped = true;
    // Both costs are offered; only Foretell {1}{U} is payable now.
    let card_id = runner.state().objects[&drake].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: drake,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast from exile");
    if let WaitingFor::CastingVariantChoice { options, .. } = &runner.state().waiting_for {
        let index = options
            .iter()
            .position(|o| {
                o.mana_cost
                    == ManaCost::Cost {
                        generic: 1,
                        shards: vec![ManaCostShard::Blue],
                    }
            })
            .expect("its own foretell cost is an option");
        runner
            .act(GameAction::ChooseCastingVariant { index })
            .expect("choose its own foretell cost");
    }
    settle(&mut runner);

    assert_eq!(runner.state().objects[&drake].zone, Zone::Battlefield);
}

// --- Kellan Joins Up ---------------------------------------------------------------

const KELLAN_JOINS_UP: &str = "When Kellan Joins Up enters, you may exile a nonland card with mana value 3 or less from your hand. If you do, it becomes plotted. (You may cast it as a sorcery on a later turn without paying its mana cost.)\nWhenever a legendary creature you control enters, put a +1/+1 counter on each creature you control.";

#[test]
fn kellan_joins_up_plots_the_exiled_card_not_itself() {
    use engine::types::ability::CastingPermission;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let mut sc = GameScenario::new_n_player(3, 71);
    sc.at_phase(Phase::PreCombatMain);
    let kellan = sc
        .add_enchantment_to_hand_from_oracle(P0, "Kellan Joins Up", KELLAN_JOINS_UP)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![
                ManaCostShard::Green,
                ManaCostShard::White,
                ManaCostShard::Blue,
            ],
        })
        .id();
    let bear = sc
        .add_creature_to_hand_from_oracle(P0, "Small Bear", 2, 2, "")
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    for color in [ManaColor::Green, ManaColor::White, ManaColor::Blue] {
        sc.add_basic_land(P0, color);
    }
    let mut runner = sc.build();
    let card_id = runner.state().objects[&kellan].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: kellan,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast Kellan Joins Up");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::EffectZoneChoice { cards, .. } => {
                assert!(cards.contains(&bear), "{cards:?}");
                GameAction::SelectCards { cards: vec![bear] }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("the step is legal");
    }
    let st = runner.state();
    assert_eq!(st.objects[&kellan].zone, Zone::Battlefield);
    assert_eq!(st.objects[&bear].zone, Zone::Exile);
    assert!(st.objects[&bear]
        .casting_permissions
        .iter()
        .any(|p| matches!(p, CastingPermission::Plotted { .. })));
    assert!(st.objects[&kellan].casting_permissions.is_empty());
}

// --- Falkenrath Gorger -------------------------------------------------------------

const FALKENRATH_GORGER: &str = "Each Vampire creature card you own that isn't on the battlefield has madness. The madness cost is equal to its mana cost. (If you discard a card with madness, discard it into exile. When you do, cast it for its madness cost or put it into your graveyard.)";

/// P0 casts "Discard a card." and discards "Night Stalker" ({2}{R}), taking the
/// madness offer whenever the engine lists it. Returns the card's final zone
/// and the mana left in P0's pool.
fn discard_with_gorger(gorger: bool, subtype: &str, red: usize) -> (Zone, u32) {
    discard_with_gorger_printed(gorger, subtype, red, None)
}

fn discard_with_gorger_printed(
    gorger: bool,
    subtype: &str,
    red: usize,
    printed: Option<&str>,
) -> (Zone, u32) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaType, ManaUnit};

    let mut sc = GameScenario::new_n_player(3, 73);
    sc.at_phase(Phase::PreCombatMain);
    if gorger {
        sc.add_creature_from_oracle(P0, "Falkenrath Gorger", 2, 1, FALKENRATH_GORGER)
            .with_subtypes(vec!["Vampire", "Berserker"]);
    }
    let stalker = {
        let mut card = sc.add_creature_to_hand(P0, "Night Stalker", 3, 2);
        if let Some(text) = printed {
            card.from_oracle_text(text);
        }
        card.with_subtypes(vec![subtype])
            .with_mana_cost(ManaCost::Cost {
                generic: 2,
                shards: vec![ManaCostShard::Red],
            })
            .id()
    };
    let discard = sc
        .add_spell_to_hand_from_oracle(P0, "Discard Spell", false, "Discard a card.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    sc.with_mana_pool(
        P0,
        (0..red)
            .map(|_| ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    runner.cast(discard).commit();
    for _ in 0..40 {
        let zone = runner.state().objects[&stalker].zone;
        let settled = runner.state().stack.is_empty()
            && matches!(runner.state().waiting_for, WaitingFor::Priority { .. });
        if settled && matches!(zone, Zone::Battlefield | Zone::Graveyard) {
            break;
        }
        let actions = engine::ai_support::legal_actions(runner.state());
        if let Some(cast) = actions
            .iter()
            .find(|a| matches!(a, GameAction::CastSpellAsMadness { .. }))
            .cloned()
        {
            if runner.act(cast).is_ok() {
                continue;
            }
        }
        let next = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DiscardChoice { .. } => GameAction::SelectCards {
                cards: vec![stalker],
            },
            _ => actions
                .iter()
                .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept: false }))
                .cloned()
                .or_else(|| actions.first().cloned())
                .expect("a legal answer to the prompt"),
        };
        runner.act(next).expect("answer the prompt");
    }
    (
        runner.state().objects[&stalker].zone,
        runner.state().players[0].mana_pool.total() as u32,
    )
}

/// CR 702.35a: a Vampire card in hand has madness for its mana cost; the
/// discard exiles it and the trigger lets P0 cast it for {2}{R}.
#[test]
fn falkenrath_gorger_lets_a_discarded_vampire_be_cast_for_madness() {
    assert_eq!(
        discard_with_gorger(true, "Vampire", 3),
        (Zone::Battlefield, 0)
    );
}

/// Control: a non-Vampire card gets no madness — it goes to the graveyard and
/// the mana stays.
#[test]
fn falkenrath_gorger_does_not_grant_madness_to_other_creatures() {
    assert_eq!(discard_with_gorger(true, "Bear", 3), (Zone::Graveyard, 3));
}

/// Control: without Falkenrath Gorger the Vampire has no madness.
#[test]
fn a_vampire_has_no_madness_without_falkenrath_gorger() {
    assert_eq!(
        discard_with_gorger(false, "Vampire", 3),
        (Zone::Graveyard, 3)
    );
}

/// Control: with too little mana for its mana cost the Vampire ends in the
/// graveyard after the madness exile.
#[test]
fn falkenrath_gorger_madness_needs_the_full_mana_cost() {
    assert_eq!(
        discard_with_gorger(true, "Vampire", 2),
        (Zone::Graveyard, 2)
    );
}

/// A Vampire with its own madness keeps that cost: discarded beside Falkenrath
/// Gorger it is exiled once and cast for its printed {R}.
#[test]
fn falkenrath_gorger_leaves_a_printed_madness_cost_available() {
    assert_eq!(
        discard_with_gorger_printed(true, "Vampire", 1, Some("Madness {R}")),
        (Zone::Battlefield, 0)
    );
}

#[test]
fn falkenrath_gorger_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Falkenrath Gorger",
        &[],
        &["Creature"],
        &["Vampire", "Berserker"],
        FALKENRATH_GORGER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Haldan, Avid Arcanist + Pako, Arcane Retriever -------------------------------

const HALDAN: &str = "Partner with Pako, Arcane Retriever (When this creature enters, target player may put Pako into their hand from their library, then shuffle.)\nYou may play lands and cast noncreature spells from among cards you exiled that have fetch counters on them, and you may spend mana as though it were mana of any color to cast those spells.";
const PAKO: &str = "Partner with Haldan, Avid Arcanist\nHaste\nWhenever Pako attacks, exile the top card of each player's library and put a fetch counter on each of them. Put a +1/+1 counter on Pako for each noncreature card exiled this way.";

struct PakoRun {
    runner: GameRunner,
    divination: ObjectId,
    bears: ObjectId,
    forest: ObjectId,
}

/// P0 (Pako, optionally Haldan, three Mountains) attacks P1 with Pako: the
/// trigger exiles Forest (P0), Divination (P1) and Grizzly Bears (P2) with
/// fetch counters. Stops in P0's postcombat main with priority.
fn pako_attacks(haldan: bool) -> PakoRun {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;

    let mut sc = GameScenario::new_n_player(3, 79);
    sc.at_phase(Phase::PreCombatMain);
    let pako = sc
        .add_creature_from_oracle(P0, "Pako, Arcane Retriever", 3, 3, PAKO)
        .id();
    if haldan {
        sc.add_creature_from_oracle(P0, "Haldan, Avid Arcanist", 1, 3, HALDAN);
    }
    for _ in 0..3 {
        sc.add_basic_land(P0, ManaColor::Red);
    }
    for i in 0..3 {
        sc.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    let forest = sc.add_land_to_library_top(P0, "Forest").id();
    let divination = sc
        .add_spell_to_library_top(P1, "Divination", false)
        .from_oracle_text("Draw two cards.")
        .with_mana_cost(ManaCost::Cost {
            generic: 2,
            shards: vec![ManaCostShard::Blue],
        })
        .id();
    let bears = sc
        .add_creature_to_library_top(engine::types::player::PlayerId(2), "Grizzly Bears", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let mut runner = sc.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(pako, AttackTarget::Player(P1))])
        .expect("Pako ataca");
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { player: P0 })
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    for id in [forest, divination, bears] {
        assert_eq!(runner.state().objects[&id].zone, Zone::Exile);
    }
    PakoRun {
        runner,
        divination,
        bears,
        forest,
    }
}

/// Which of (play Forest, cast Divination, cast Grizzly Bears) P0 may do.
fn offered(runner: &GameRunner, run: (ObjectId, ObjectId, ObjectId)) -> (bool, bool, bool) {
    use engine::types::actions::GameAction;
    let actions = engine::ai_support::legal_actions(runner.state());
    let plays = |id: ObjectId| {
        actions.iter().any(|a| {
            matches!(a, GameAction::PlayLand { object_id, .. }
                | GameAction::CastSpell { object_id, .. } if *object_id == id)
        })
    };
    (plays(run.0), plays(run.1), plays(run.2))
}

/// CR 406.2 + CR 305.1 + CR 601.2a: with Haldan, P0 may play the land and
/// cast the noncreature spell it exiled with Pako — from any player's library —
/// but not the creature card.
#[test]
fn haldan_plays_lands_and_noncreature_spells_pako_exiled() {
    let run = pako_attacks(true);
    assert_eq!(
        offered(&run.runner, (run.forest, run.divination, run.bears)),
        (true, true, false)
    );
}

/// CR 609.4b: Divination ({2}{U}) is cast with three Mountains — mana of any
/// color can pay for it — and resolves for P0, drawing two cards.
#[test]
fn haldan_casts_an_exiled_spell_spending_mana_as_any_color() {
    use engine::types::actions::GameAction;
    let mut run = pako_attacks(true);
    let hand = run.runner.state().players[0].hand.len();
    let card_id = run.runner.state().objects[&run.divination].card_id;
    run.runner
        .act(GameAction::CastSpell {
            object_id: run.divination,
            card_id,
            targets: vec![],
            payment_mode: Default::default(),
        })
        .expect("conjura Divination do exílio");
    for _ in 0..20 {
        let st = run.runner.state();
        if st.stack.is_empty()
            && matches!(
                st.waiting_for,
                engine::types::game_state::WaitingFor::Priority { .. }
            )
        {
            break;
        }
        let actions = engine::ai_support::legal_actions(st);
        let next = if matches!(
            st.waiting_for,
            engine::types::game_state::WaitingFor::Priority { .. }
        ) {
            GameAction::PassPriority
        } else {
            actions.first().cloned().expect("a legal answer")
        };
        run.runner.act(next).expect("resolve");
    }
    let st = run.runner.state();
    assert_eq!(st.objects[&run.divination].zone, Zone::Graveyard);
    assert_eq!(st.players[0].hand.len(), hand + 2);
}

/// Control: without Haldan none of the exiled cards can be played.
#[test]
fn pako_alone_offers_nothing_from_exile() {
    let run = pako_attacks(false);
    assert_eq!(
        offered(&run.runner, (run.forest, run.divination, run.bears)),
        (false, false, false)
    );
}

#[test]
fn haldan_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Haldan, Avid Arcanist",
        &["Partner", "Partner with"],
        &["Legendary", "Creature"],
        &["Human", "Wizard"],
        HALDAN,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Yidris, Maelstrom Wielder -----------------------------------------------------

const YIDRIS: &str = "Trample\nWhenever Yidris deals combat damage to a player, as you cast spells from your hand this turn, they gain cascade. (When you cast the spell, exile cards from the top of your library until you exile a nonland card that costs less. You may cast it without paying its mana cost. Put the exiled cards on the bottom in a random order.)";

/// Cascade triggers on the stack.
fn cascade_triggers(runner: &GameRunner) -> usize {
    use engine::types::ability::Effect;
    use engine::types::game_state::StackEntryKind;
    runner
        .state()
        .stack
        .iter()
        .filter(|entry| {
            matches!(&entry.kind, StackEntryKind::TriggeredAbility { ability, .. }
                if matches!(ability.effect, Effect::Cascade))
        })
        .count()
}

/// P0's Yidris attacks P1 (or stays home); in the postcombat main P0 casts
/// a three-mana sorcery from its hand, or a flashback sorcery from its
/// graveyard. Returns the cascade triggers put on the stack by that cast.
fn yidris_then_cast(attacks: bool, from_graveyard: bool) -> usize {
    use engine::game::combat::AttackTarget;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaType, ManaUnit};

    let mut sc = GameScenario::new_n_player(3, 83);
    sc.at_phase(Phase::PreCombatMain);
    let yidris = sc
        .add_creature_from_oracle(P0, "Yidris, Maelstrom Wielder", 5, 5, YIDRIS)
        .id();
    let three = ManaCost::Cost {
        generic: 2,
        shards: vec![ManaCostShard::Black],
    };
    let spell = if from_graveyard {
        sc.add_spell_to_graveyard(P0, "Deep Recall", false)
            .with_mana_cost(three.clone())
            .from_oracle_text("Draw a card.\nFlashback {2}{B}")
            .id()
    } else {
        sc.add_spell_to_hand_from_oracle(P0, "Deep Recall", false, "Draw a card.")
            .with_mana_cost(three.clone())
            .id()
    };
    for i in 0..3 {
        sc.add_card_to_library_top(P0, &format!("Filler {i}"));
    }
    sc.add_spell_to_library_top(P0, "Small Gain", false)
        .from_oracle_text("You gain 2 life.")
        .with_mana_cost(ManaCost::generic(1));
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&yidris)
        .unwrap()
        .summoning_sick = false;
    runner.advance_to_combat();
    let attacks_list = if attacks {
        vec![(yidris, AttackTarget::Player(P1))]
    } else {
        vec![]
    };
    runner
        .declare_attackers(&attacks_list)
        .expect("declara os atacantes");
    for _ in 0..60 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { player: P0 })
        {
            break;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("responde");
    }
    assert_eq!(runner.state().phase, Phase::PostCombatMain);
    assert_eq!(
        runner.state().players[1].life,
        if attacks { 15 } else { 20 }
    );
    {
        let p0 = runner
            .state_mut()
            .players
            .iter_mut()
            .find(|p| p.id == P0)
            .unwrap();
        for _ in 0..3 {
            p0.mana_pool
                .add(ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]));
        }
    }
    runner.cast(spell).commit();
    cascade_triggers(&runner)
}

/// CR 702.85a + CR 611.2a: after Yidris deals combat damage, a spell P0 casts
/// from its hand that turn has cascade — its cascade trigger goes on the stack.
#[test]
fn yidris_gives_cascade_to_spells_cast_from_hand_after_combat_damage() {
    assert_eq!(yidris_then_cast(true, false), 1);
}

/// Control: if Yidris dealt no combat damage, the spell has no cascade.
#[test]
fn yidris_without_combat_damage_grants_no_cascade() {
    assert_eq!(yidris_then_cast(false, false), 0);
}

/// Control: a spell cast from the graveyard (flashback) is not cast from the
/// hand, so it gains no cascade.
#[test]
fn yidris_cascade_skips_spells_cast_from_the_graveyard() {
    assert_eq!(yidris_then_cast(true, true), 0);
}

#[test]
fn yidris_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Yidris, Maelstrom Wielder",
        &["Trample"],
        &["Legendary", "Creature"],
        &["Ogre", "Wizard"],
        YIDRIS,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Revel in Silence --------------------------------------------------------------

const REVEL_IN_SILENCE: &str = "Your opponents can't cast spells or activate planeswalkers' loyalty abilities this turn.\nExile Revel in Silence.";

/// What a player may do on its own main phase, read from the legal actions.
#[derive(Debug, PartialEq)]
struct SilenceView {
    loyalty: bool,
    other_ability: bool,
    spell: bool,
}

/// P0 casts Revel in Silence (or not) on its turn; then each listed player in
/// turn is handed the main phase of this same turn with an empty stack, and
/// the view reports whether it may activate its planeswalker's loyalty
/// ability, its creature's ordinary activated ability, and cast its instant.
fn revel_views(cast_revel: bool, viewers: &[engine::types::player::PlayerId]) -> Vec<SilenceView> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::player::PlayerId;

    let mut sc = GameScenario::new_n_player(3, 89);
    sc.at_phase(Phase::PreCombatMain);
    let revel = sc
        .add_spell_to_hand_from_oracle(P0, "Revel in Silence", true, REVEL_IN_SILENCE)
        .with_mana_cost(ManaCost::Cost {
            generic: 0,
            shards: vec![ManaCostShard::White, ManaCostShard::White],
        })
        .id();
    let mut boards = Vec::new();
    for p in 0..3 {
        let player = PlayerId(p);
        let walker = sc
            .add_planeswalker_from_oracle(
                player,
                &format!("Walker {p}"),
                "Gideon",
                3,
                "+1: You gain 2 life.",
            )
            .id();
        let pilgrim = sc
            .add_creature_from_oracle(
                player,
                &format!("Pilgrim {p}"),
                1,
                1,
                "{T}: You gain 1 life.",
            )
            .id();
        let instant = sc
            .add_spell_to_hand_from_oracle(player, &format!("Insight {p}"), true, "Draw a card.")
            .with_mana_cost(ManaCost::generic(1))
            .id();
        sc.add_card_to_library_top(player, &format!("Card {p}"));
        boards.push((walker, pilgrim, instant));
    }
    let mut runner = sc.build();
    for (_, pilgrim, _) in &boards {
        runner
            .state_mut()
            .objects
            .get_mut(pilgrim)
            .unwrap()
            .summoning_sick = false;
    }
    if cast_revel {
        let p0 = runner
            .state_mut()
            .players
            .iter_mut()
            .find(|p| p.id == P0)
            .unwrap();
        for _ in 0..2 {
            p0.mana_pool
                .add(ManaUnit::new(ManaType::White, ObjectId(0), false, vec![]));
        }
        runner.cast(revel).commit();
        runner.advance_until_stack_empty();
        assert_eq!(runner.state().objects[&revel].zone, Zone::Exile);
    }
    viewers
        .iter()
        .map(|&viewer| {
            {
                let st = runner.state_mut();
                st.active_player = viewer;
                st.priority_player = viewer;
                st.waiting_for = WaitingFor::Priority { player: viewer };
                let pool = &mut st
                    .players
                    .iter_mut()
                    .find(|p| p.id == viewer)
                    .unwrap()
                    .mana_pool;
                pool.add(ManaUnit::new(
                    ManaType::Colorless,
                    ObjectId(0),
                    false,
                    vec![],
                ));
            }
            let (walker, pilgrim, instant) = boards[viewer.0 as usize];
            let actions = engine::ai_support::legal_actions(runner.state());
            let activates = |id: ObjectId| {
                actions.iter().any(|a| {
                    matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == id)
                })
            };
            SilenceView {
                loyalty: activates(walker),
                other_ability: activates(pilgrim),
                spell: actions.iter().any(|a| {
                    matches!(a, GameAction::CastSpell { object_id, .. } if *object_id == instant)
                }),
            }
        })
        .collect()
}

const FREE: SilenceView = SilenceView {
    loyalty: true,
    other_ability: true,
    spell: true,
};

/// CR 101.2 + CR 606.1 + CR 602.5: after Revel in Silence, each opponent can
/// neither cast spells nor activate its planeswalker's loyalty abilities this
/// turn, but its other activated abilities stay legal; the caster is unaffected.
#[test]
fn revel_in_silence_stops_opponents_spells_and_loyalty_abilities() {
    use engine::types::player::PlayerId;
    let silenced = SilenceView {
        loyalty: false,
        other_ability: true,
        spell: false,
    };
    assert_eq!(
        revel_views(true, &[P1, PlayerId(2), P0]),
        vec![
            silenced,
            SilenceView {
                loyalty: false,
                other_ability: true,
                spell: false,
            },
            FREE,
        ]
    );
}

/// Control: without Revel in Silence every player may do all three.
#[test]
fn without_revel_in_silence_loyalty_abilities_and_spells_are_legal() {
    use engine::types::player::PlayerId;
    assert_eq!(
        revel_views(false, &[P1, PlayerId(2), P0]),
        vec![FREE, FREE, FREE]
    );
}

#[test]
fn revel_in_silence_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes("Revel in Silence", &[], &["Instant"], &[], REVEL_IN_SILENCE);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// --- Gideon, Battle-Forged ---------------------------------------------------------

const GIDEON_BATTLE_FORGED: &str = "+2: Up to one target creature an opponent controls attacks Gideon, Battle-Forged during its controller's next turn if able.\n+1: Until your next turn, target creature gains indestructible. Untap that creature.\n0: Until end of turn, Gideon, Battle-Forged becomes a 4/4 Human Soldier creature with indestructible that's still a planeswalker. Prevent all damage that would be dealt to him this turn.";

/// Pass priority (declaring no attackers or blockers along the way) until
/// `player` is asked to declare attackers on its own turn.
fn advance_to_attacks_of(runner: &mut GameRunner, player: engine::types::player::PlayerId) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    for _ in 0..400 {
        let action = match &runner.state().waiting_for {
            WaitingFor::DeclareAttackers { player: p, .. } if *p == player => return,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            WaitingFor::DeclareBlockers { .. } => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!(
                "unexpected prompt: {other:?}; players {:?}",
                runner
                    .state()
                    .players
                    .iter()
                    .map(|p| (p.id, p.life, p.library.len()))
                    .collect::<Vec<_>>()
            ),
        };
        runner.act(action).expect("advance the turn");
    }
    panic!("never reached the declare-attackers step of {player:?}");
}

fn must_attack_effects(runner: &GameRunner) -> usize {
    use engine::types::ability::ContinuousModification;
    use engine::types::statics::StaticMode;
    runner
        .state()
        .transient_continuous_effects
        .iter()
        .filter(|ce| {
            ce.modifications.iter().any(|m| {
                matches!(
                    m,
                    ContinuousModification::AddStaticMode {
                        mode: StaticMode::MustAttackDefender { .. }
                    }
                )
            })
        })
        .count()
}

/// Gideon (P0) uses +2 on P2's creature (or on no creature). Returns the
/// runner at P1's declare-attackers step plus Gideon, P1's and P2's creatures.
fn gideon_plus_two(target_p2: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 97);
    sc.at_phase(Phase::PreCombatMain);
    let gideon = sc
        .add_planeswalker_from_oracle(
            P0,
            "Gideon, Battle-Forged",
            "Gideon",
            3,
            GIDEON_BATTLE_FORGED,
        )
        .id();
    let p1_bear = sc.add_creature(P1, "Bear One", 2, 2).id();
    let p2_bear = sc.add_creature(PlayerId(2), "Bear Two", 2, 2).id();
    for p in 0..3 {
        for i in 0..4 {
            sc.add_card_to_library_top(PlayerId(p), &format!("Card {p}-{i}"));
        }
    }
    let mut runner = sc.build();
    for id in [p1_bear, p2_bear] {
        runner
            .state_mut()
            .objects
            .get_mut(&id)
            .unwrap()
            .summoning_sick = false;
    }
    let targets: &[ObjectId] = if target_p2 { &[p2_bear] } else { &[] };
    runner.activate(gideon, 0).target_objects(targets).resolve();
    assert_eq!(runner.state().objects[&gideon].loyalty, Some(5));
    advance_to_attacks_of(&mut runner, P1);
    (runner, gideon, p1_bear, p2_bear)
}

fn declare_attacks(
    runner: &mut GameRunner,
    attacks: Vec<(ObjectId, engine::game::combat::AttackTarget)>,
) -> bool {
    runner
        .act(engine::types::actions::GameAction::DeclareAttackers {
            attacks,
            bands: vec![],
        })
        .is_ok()
}

/// CR 508.1d + CR 611.2a + CR 109.4: Gideon's +2 makes the targeted creature
/// attack Gideon during its controller's next turn: P1 (whose creature was
/// not targeted) may skip attacking, while on P2's turn declaring no attack
/// or attacking Gideon's controller breaks the requirement and attacking
/// Gideon obeys it. The requirement ends with P2's turn.
#[test]
fn gideon_battle_forged_makes_the_target_attack_him_on_its_controllers_next_turn() {
    use engine::game::combat::AttackTarget;
    use engine::types::player::PlayerId;
    let (mut runner, gideon, _p1_bear, p2_bear) = gideon_plus_two(true);
    assert_eq!(must_attack_effects(&runner), 1);
    assert!(declare_attacks(&mut runner, vec![]), "P1 is not bound");
    advance_to_attacks_of(&mut runner, PlayerId(2));
    assert!(!declare_attacks(&mut runner, vec![]));
    assert!(!declare_attacks(
        &mut runner,
        vec![(p2_bear, AttackTarget::Player(P0))]
    ));
    assert!(declare_attacks(
        &mut runner,
        vec![(p2_bear, AttackTarget::Planeswalker(gideon))]
    ));
    // P0 has no creature, so the next declaration is P1's, a full turn later.
    advance_to_attacks_of(&mut runner, P1);
    assert_eq!(must_attack_effects(&runner), 0, "the window has ended");
}

/// Control: "up to one" — with no target, nothing is required of anyone.
#[test]
fn gideon_battle_forged_without_a_target_requires_nothing() {
    use engine::types::player::PlayerId;
    let (mut runner, ..) = gideon_plus_two(false);
    assert_eq!(must_attack_effects(&runner), 0);
    assert!(declare_attacks(&mut runner, vec![]));
    advance_to_attacks_of(&mut runner, PlayerId(2));
    assert!(declare_attacks(&mut runner, vec![]));
}

#[test]
fn gideon_battle_forged_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Gideon, Battle-Forged",
        &[],
        &["Legendary", "Planeswalker"],
        &["Gideon"],
        GIDEON_BATTLE_FORGED,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const STRANGLING_GRASP: &str = "Enchant creature or planeswalker an opponent controls\nAt the beginning of your upkeep, enchanted permanent's controller sacrifices a nonland permanent of their choice, then that player loses 1 life.";

/// Strangling Grasp (the Aura face of Vengeful Strangler), with MTGJSON's
/// empty `keywords` for that face. Three players: the scenario sits in P0's
/// end step, so P1's upkeep is next; P1 controls the Aura. `host_p2` puts it
/// on P2's creature (P2 also controls an artifact); otherwise it is on P1's
/// own creature. Returns the runner, the host, P2's artifact and P0's bear.
fn strangling_grasp_upkeep(host_p2: bool) -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    use engine::game::effects::attach::attach_to;
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 101);
    sc.at_phase(Phase::End);
    let grasp = {
        let mut b = sc.add_enchantment_from_oracle(P1, "Strangling Grasp", "");
        b.with_subtypes(vec!["Aura"]);
        b.from_oracle_text(STRANGLING_GRASP);
        b.id()
    };
    let p2_bear = sc.add_creature(PlayerId(2), "Bear Two", 2, 2).id();
    let p2_relic = sc
        .add_artifact_from_oracle(PlayerId(2), "Plain Relic", "")
        .id();
    let p1_bear = sc.add_creature(P1, "Bear One", 2, 2).id();
    let p0_bear = sc.add_creature(P0, "Bear Zero", 2, 2).id();
    for p in 0..3 {
        for i in 0..3 {
            sc.add_card_to_library_top(PlayerId(p), &format!("Card {p}-{i}"));
        }
    }
    let mut runner = sc.build();
    let host = if host_p2 { p2_bear } else { p1_bear };
    attach_to(runner.state_mut(), grasp, host);
    runner.advance_to_upkeep();
    assert_eq!(runner.state().active_player, P1, "reach guard: P1's upkeep");
    for _ in 0..8 {
        let waiting = runner.state().waiting_for.clone();
        match waiting {
            engine::types::game_state::WaitingFor::Priority { .. } => {
                if runner.state().stack.is_empty() {
                    break;
                }
                runner.resolve_top();
            }
            // CR 701.21a: the sacrificing player chooses; P2 keeps the bear.
            engine::types::game_state::WaitingFor::EffectZoneChoice { player, cards, .. } => {
                assert_eq!(
                    player,
                    PlayerId(2),
                    "the enchanted permanent's controller chooses"
                );
                assert!(cards.contains(&p2_relic) && !cards.contains(&p1_bear));
                runner
                    .act(engine::types::actions::GameAction::SelectCards {
                        cards: vec![p2_relic],
                    })
                    .expect("choose the relic");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    (runner, host, p2_relic, p0_bear)
}

/// CR 702.5a + CR 603.2 + CR 701.21a: the enchant line is read without the
/// MTGJSON keyword; at its controller's upkeep the enchanted creature's
/// controller (P2) sacrifices a nonland permanent and that player loses 1
/// life, while the Aura's controller and the third player are untouched.
#[test]
fn strangling_grasp_makes_the_enchanted_permanents_controller_pay() {
    let (runner, host, relic, p0_bear) = strangling_grasp_upkeep(true);
    let on_battlefield = |id: ObjectId| runner.state().objects[&id].zone == Zone::Battlefield;
    assert!(
        !on_battlefield(relic),
        "P2 sacrificed the chosen nonland permanent"
    );
    assert!(on_battlefield(host));
    assert_eq!(life_of(&runner, 2), 19, "that player (P2) loses 1 life");
    assert_eq!(
        life_of(&runner, 1),
        20,
        "the Aura's controller loses nothing"
    );
    assert_eq!(life_of(&runner, 0), 20);
    assert!(on_battlefield(p0_bear));
}

/// Control, CR 303.4a + CR 704.5m: attached to its own controller's creature
/// the Aura is illegally attached and goes to the graveyard, so its upkeep
/// trigger never asks anyone to sacrifice or lose life.
#[test]
fn strangling_grasp_on_its_controllers_own_creature_falls_off() {
    let (runner, host, relic, p0_bear) = strangling_grasp_upkeep(false);
    let on_battlefield = |id: ObjectId| runner.state().objects[&id].zone == Zone::Battlefield;
    assert!(on_battlefield(host) && on_battlefield(relic) && on_battlefield(p0_bear));
    assert_eq!(
        (
            life_of(&runner, 0),
            life_of(&runner, 1),
            life_of(&runner, 2)
        ),
        (20, 20, 20)
    );
    let grasp_zone = runner
        .state()
        .objects
        .values()
        .find(|o| o.name == "Strangling Grasp")
        .map(|o| o.zone);
    assert_eq!(grasp_zone, Some(Zone::Graveyard));
}

/// CR 303.4a: Enchant restricts the Aura to an opponent's creature or
/// planeswalker.
#[test]
fn strangling_grasp_enchants_only_an_opponents_creature_or_planeswalker() {
    let parsed = engine::parser::parse_oracle_text(
        STRANGLING_GRASP,
        "Strangling Grasp",
        &[],
        &["Enchantment".to_string()],
        &["Aura".to_string()],
    );
    let enchant: Vec<_> = parsed
        .extracted_keywords
        .iter()
        .filter(|k| matches!(k, Keyword::Enchant(_)))
        .collect();
    assert_eq!(enchant.len(), 1, "{:?}", parsed.extracted_keywords);
    let Keyword::Enchant(engine::types::ability::TargetFilter::Or { filters }) = enchant[0] else {
        panic!("expected a two-leg enchant filter: {enchant:?}");
    };
    assert_eq!(filters.len(), 2);
    for leg in filters {
        let engine::types::ability::TargetFilter::Typed(typed) = leg else {
            panic!("typed leg expected");
        };
        assert_eq!(
            typed.controller,
            Some(engine::types::ability::ControllerRef::Opponent)
        );
    }
}

#[test]
fn strangling_grasp_face_has_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Strangling Grasp",
            &[],
            &["Enchantment"],
            &["Aura"],
            STRANGLING_GRASP
        ),
        Vec::<String>::new()
    );
}

const SPATIAL_BINDING: &str =
    "Pay 1 life: Until your next upkeep, target permanent can't phase out.";
const ERTAIS_FAMILIAR: &str = "Phasing (This phases in or out before you untap during each of your untap steps. While it's phased out, it's treated as though it doesn't exist.)\nWhen this creature phases out or leaves the battlefield, mill three cards.\n{U}: Until your next upkeep, this creature can't phase out.";

/// Three players; P0 holds Spatial Binding, P1 has two creatures with
/// phasing. When `bind` is set, P0 binds the first one in its main phase.
fn spatial_binding_table(bind: bool) -> (GameRunner, ObjectId, ObjectId) {
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 103);
    sc.at_phase(Phase::PreCombatMain);
    let binding = sc
        .add_enchantment_from_oracle(P0, "Spatial Binding", SPATIAL_BINDING)
        .id();
    let bound = {
        let mut b = sc.add_creature(P1, "Bound Imp", 1, 1);
        b.with_keyword(Keyword::Phasing);
        b.id()
    };
    let free = {
        let mut b = sc.add_creature(P1, "Free Imp", 1, 1);
        b.with_keyword(Keyword::Phasing);
        b.id()
    };
    for p in 0..3 {
        for i in 0..6 {
            sc.add_card_to_library_top(PlayerId(p), &format!("Card {p}-{i}"));
        }
    }
    let mut runner = sc.build();
    if bind {
        runner.activate(binding, 0).target_object(bound).resolve();
        assert_eq!(life_of(&runner, 0), 19, "P0 paid 1 life");
    }
    (runner, bound, free)
}

/// CR 702.26a + CR 101.2: the bound creature stays phased in through its
/// controller's untap step while the other phasing creature phases out; the
/// lock lasts until P0's next upkeep, so at P1's following untap step it
/// phases out normally.
#[test]
fn spatial_binding_keeps_the_target_from_phasing_out_until_your_next_upkeep() {
    let (mut runner, bound, free) = spatial_binding_table(true);
    advance_to_upkeep_of(&mut runner, P1);
    assert!(
        runner.state().objects[&bound].is_phased_in(),
        "the bound creature can't phase out"
    );
    assert!(
        runner.state().objects[&free].is_phased_out(),
        "the unbound one phases out as usual"
    );
    // P2's turn, then P0's upkeep ends the lock; P1's next untap step phases
    // the formerly bound creature out (and the free one back in).
    advance_to_upkeep_of(&mut runner, P0);
    advance_to_upkeep_of(&mut runner, P1);
    assert!(
        runner.state().objects[&bound].is_phased_out(),
        "after P0's upkeep the lock is gone"
    );
    assert!(runner.state().objects[&free].is_phased_in());
}

/// Control: without the activation both creatures phase out at P1's untap step.
#[test]
fn spatial_binding_unused_lets_both_creatures_phase_out() {
    let (mut runner, bound, free) = spatial_binding_table(false);
    advance_to_upkeep_of(&mut runner, P1);
    assert!(runner.state().objects[&bound].is_phased_out());
    assert!(runner.state().objects[&free].is_phased_out());
    assert_eq!(life_of(&runner, 0), 20);
}

/// Three players; P0 controls Ertai's Familiar with {U} floating.
fn ertais_familiar_table(lock: bool) -> (GameRunner, ObjectId) {
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 104);
    sc.at_phase(Phase::PreCombatMain);
    let familiar = {
        let mut b = sc.add_creature(P0, "Ertai's Familiar", 2, 2);
        b.from_oracle_text_with_keywords(&["Mill", "Phasing"], ERTAIS_FAMILIAR);
        b.id()
    };
    for p in 0..3 {
        for i in 0..8 {
            sc.add_card_to_library_top(PlayerId(p), &format!("Card {p}-{i}"));
        }
    }
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Blue, ObjectId(0), false, vec![])],
    );
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&familiar)
        .unwrap()
        .summoning_sick = false;
    if lock {
        runner.activate(familiar, 0).resolve();
    }
    (runner, familiar)
}

/// Advance turn by turn until `seat`'s upkeep (CR 503), at most two rounds.
fn advance_to_upkeep_of(runner: &mut GameRunner, seat: engine::types::player::PlayerId) {
    for _ in 0..48 {
        if matches!(
            runner.state().waiting_for,
            engine::types::game_state::WaitingFor::DeclareAttackers { .. }
        ) {
            runner.declare_attackers(&[]).expect("no attack");
        }
        if runner.state().phase == Phase::Upkeep {
            runner.advance_to_phase(Phase::Draw);
        }
        runner.advance_to_upkeep();
        if runner.state().active_player == seat && runner.state().phase == Phase::Upkeep {
            return;
        }
    }
    panic!(
        "never reached {seat:?}'s upkeep: at {:?} of {:?}",
        runner.state().phase,
        runner.state().active_player
    );
}

fn library_size(runner: &GameRunner, seat: usize) -> usize {
    runner.state().players[seat].library.len()
}

/// CR 702.26a + CR 101.2: with the {U} lock the Familiar skips phasing out at
/// P0's next untap step (which comes before P0's upkeep), so it mills nothing.
#[test]
fn ertais_familiar_lock_stops_it_phasing_out_at_your_next_untap_step() {
    let (mut runner, familiar) = ertais_familiar_table(true);
    let before = library_size(&runner, 0);
    advance_to_upkeep_of(&mut runner, P0);
    assert!(
        runner.state().objects[&familiar].is_phased_in(),
        "the Familiar can't phase out during P0's untap step"
    );
    assert_eq!(library_size(&runner, 0), before, "no phase-out, no mill");
}

/// Control: without the lock it phases out at P0's next untap step and its
/// trigger mills three cards.
#[test]
fn ertais_familiar_without_the_lock_phases_out_and_mills_three() {
    let (mut runner, familiar) = ertais_familiar_table(false);
    let before = library_size(&runner, 0);
    advance_to_upkeep_of(&mut runner, P0);
    runner.advance_to_phase(Phase::Draw);
    assert!(runner.state().objects[&familiar].is_phased_out());
    assert_eq!(
        library_size(&runner, 0),
        before - 3 - 1,
        "milled three, then drew one"
    );
}

#[test]
fn spatial_binding_and_ertais_familiar_faces_have_no_coverage_gap() {
    assert_eq!(
        gaps_with_subtypes(
            "Spatial Binding",
            &[],
            &["Enchantment"],
            &[],
            SPATIAL_BINDING
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps_with_subtypes(
            "Ertai's Familiar",
            &["Mill", "Phasing"],
            &["Creature"],
            &["Illusion"],
            ERTAIS_FAMILIAR
        ),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------
// Forger's Foundry
// ---------------------------------------------------------------------------

const FORGERS_FOUNDRY: &str = "{T}: Add {U}. When you spend this mana to cast an instant or sorcery spell with mana value 3 or less, you may exile that spell instead of putting it into its owner's graveyard as it resolves.\n{3}{U}{U}, {T}: You may cast any number of spells from among cards exiled with this artifact without paying their mana costs. Activate only as a sorcery.";

/// Three players. P0 controls Forger's Foundry and holds an instant ("Draw a
/// card.") costing `{generic}{U}`; `colorless` colorless mana floats, so the
/// {U} can only come from the Foundry. Casts it (accepting or declining the
/// spend trigger) and returns the runner, the Foundry and the spell.
fn forgers_foundry_cast(generic: u32, accept: bool) -> (GameRunner, ObjectId, ObjectId) {
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 105);
    sc.at_phase(Phase::PreCombatMain);
    let foundry = sc
        .add_artifact_from_oracle(P0, "Forger's Foundry", FORGERS_FOUNDRY)
        .id();
    let spell = {
        let mut b = sc.add_spell_to_hand(P0, "Quick Study", true);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Blue],
            generic,
        })
        .from_oracle_text("Draw a card.");
        b.id()
    };
    for p in 0..3 {
        for i in 0..6 {
            sc.add_card_to_library_top(PlayerId(p), &format!("Card {p}-{i}"));
        }
    }
    sc.with_mana_pool(
        P0,
        (0..generic)
            .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();
    let cast = runner.cast(spell);
    let cast = if accept {
        cast.accept_optional()
    } else {
        cast.decline_optional()
    };
    cast.resolve();
    assert!(
        runner.state().objects[&foundry].tapped,
        "the {{U}} was paid by tapping the Foundry"
    );
    (runner, foundry, spell)
}

fn exiled_with(runner: &GameRunner, source: ObjectId) -> Vec<ObjectId> {
    engine::game::players::linked_exile_cards_for_source(runner.state(), source)
        .iter()
        .map(|link| link.exiled_id)
        .collect()
}

/// CR 106.6 + CR 603.3 + CR 614.1a + CR 607.2b: the instant paid with the
/// Foundry's mana is exiled as it resolves instead of going to the graveyard,
/// and it is exiled with the Foundry.
#[test]
fn forgers_foundry_exiles_the_cheap_instant_it_paid_for() {
    let (runner, foundry, spell) = forgers_foundry_cast(0, true);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Exile);
    assert_eq!(exiled_with(&runner, foundry), vec![spell]);
    assert_eq!(
        runner.state().players[0].hand.len(),
        1,
        "the spell resolved"
    );
}

/// Control ("you may"): declining leaves the spell to its graveyard.
#[test]
fn forgers_foundry_declined_lets_the_spell_go_to_the_graveyard() {
    let (runner, foundry, spell) = forgers_foundry_cast(0, false);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    assert!(exiled_with(&runner, foundry).is_empty());
}

/// Control (CR 202.3): a mana value 4 instant paid with the Foundry's {U} does
/// not trigger it.
#[test]
fn forgers_foundry_ignores_a_spell_with_mana_value_four() {
    let (runner, foundry, spell) = forgers_foundry_cast(3, true);
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    assert!(exiled_with(&runner, foundry).is_empty());
}

/// CR 601.2b + CR 118.9: the second ability lets P0 cast the card exiled with
/// the Foundry without paying its mana cost.
#[test]
fn forgers_foundry_casts_what_it_exiled_for_free() {
    use engine::types::ability::CastingPermission;
    use engine::types::mana::{ManaType, ManaUnit};
    let (mut runner, foundry, spell) = forgers_foundry_cast(0, true);
    runner.state_mut().objects.get_mut(&foundry).unwrap().tapped = false;
    let unit = |color| ManaUnit::new(color, ObjectId(0), false, vec![]);
    runner.state_mut().players[0]
        .mana_pool
        .add(unit(ManaType::Blue));
    runner.state_mut().players[0]
        .mana_pool
        .add(unit(ManaType::Blue));
    for _ in 0..3 {
        runner.state_mut().players[0]
            .mana_pool
            .add(unit(ManaType::Colorless));
    }
    runner.activate(foundry, 1).accept_optional().resolve();
    let obj = &runner.state().objects[&spell];
    assert!(
        obj.casting_permissions.iter().any(|p| matches!(
            p,
            CastingPermission::ExileWithAltCost { cost, .. } if cost.is_without_paying_mana()
        )),
        "the exiled card is castable for free: {:?}",
        obj.casting_permissions
    );
}

#[test]
fn forgers_foundry_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes("Forger's Foundry", &[], &["Artifact"], &[], FORGERS_FOUNDRY);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Toralf's Hammer
// ---------------------------------------------------------------------------

const TORALFS_HAMMER: &str = "Equipped creature has \"{1}{R}, {T}, Unattach Toralf's Hammer: It deals 3 damage to any target. Return Toralf's Hammer to its owner's hand.\"\nEquipped creature gets +3/+0 as long as it's legendary.\nEquip {1}{R}";

const RAZOR_BOOMERANG: &str = "Equipped creature has \"{T}, Unattach Razor Boomerang: It deals 1 damage to any target. Return Razor Boomerang to its owner's hand.\"\nEquip {2}";

/// Three players. P0's Bear (legendary or not) carries Toralf's Hammer and has
/// {1}{R} floating.
fn toralfs_hammer_table(legendary: bool) -> (GameRunner, ObjectId, ObjectId) {
    granter_equipment_table(
        "Toralf's Hammer",
        TORALFS_HAMMER,
        ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 1,
        },
        legendary,
    )
}

/// Three players. P0's Bear carries the named Equipment (whose granted body
/// unattaches it) and has {R} plus {C} floating.
fn granter_equipment_table(
    name: &str,
    oracle: &str,
    cost: ManaCost,
    legendary: bool,
) -> (GameRunner, ObjectId, ObjectId) {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 106);
    sc.at_phase(Phase::PreCombatMain);
    let hammer = {
        let mut b = sc.add_artifact_from_oracle(P0, name, oracle);
        b.with_subtypes(vec!["Equipment"]).with_mana_cost(cost);
        b.id()
    };
    let bear = {
        let mut b = sc.add_creature(P0, "Hammer Bearer", 2, 2);
        if legendary {
            b.as_legendary();
        }
        b.id()
    };
    sc.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]),
        ],
    );
    let mut runner = sc.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), hammer, bear);
    runner
        .state_mut()
        .objects
        .get_mut(&bear)
        .unwrap()
        .summoning_sick = false;
    engine::game::layers::evaluate_layers(runner.state_mut());
    (runner, hammer, bear)
}

/// CR 201.5a + CR 120.3 + CR 701.3d: the granted ability unattaches the Hammer
/// as a cost; the Hammer (not the creature) deals the 3 damage and then returns
/// to its owner's hand.
#[test]
fn toralfs_hammer_deals_its_damage_and_returns_to_hand() {
    use engine::types::ability::Effect;
    use engine::types::events::GameEvent;
    let (mut runner, hammer, bear) = toralfs_hammer_table(false);
    let index = runner.state().objects[&bear]
        .abilities
        .iter()
        .position(|a| matches!(*a.effect, Effect::DealDamage { .. }))
        .expect("the Bearer has the Hammer's ability");
    let out = runner
        .activate(bear, index)
        .target_player(P1)
        .pay_with(&[hammer])
        .resolve();
    assert_eq!(life_of(&runner, 1), 17);
    assert!(
        out.events().iter().any(|e| matches!(
            e,
            GameEvent::DamageDealt { source_id, .. } if *source_id == hammer
        )),
        "the Hammer is the source of the damage"
    );
    assert_eq!(runner.state().objects[&hammer].zone, Zone::Hand);
    assert!(runner.state().objects[&bear].tapped);
    assert_eq!(life_of(&runner, 2), 20, "the other opponent is untouched");
}

/// CR 201.5a + CR 120.3 + CR 701.3d: Razor Boomerang, the same shape: the
/// Boomerang deals 1 damage and comes back to hand.
#[test]
fn razor_boomerang_deals_its_damage_and_returns_to_hand() {
    use engine::types::ability::Effect;
    use engine::types::events::GameEvent;
    let (mut runner, boomerang, bear) = granter_equipment_table(
        "Razor Boomerang",
        RAZOR_BOOMERANG,
        ManaCost::generic(1),
        false,
    );
    let index = runner.state().objects[&bear]
        .abilities
        .iter()
        .position(|a| matches!(*a.effect, Effect::DealDamage { .. }))
        .expect("the Bearer has the Boomerang's ability");
    let out = runner
        .activate(bear, index)
        .target_player(engine::types::player::PlayerId(2))
        .pay_with(&[boomerang])
        .resolve();
    assert_eq!(life_of(&runner, 2), 19);
    assert_eq!(life_of(&runner, 1), 20);
    assert!(out.events().iter().any(|e| matches!(
        e,
        GameEvent::DamageDealt { source_id, .. } if *source_id == boomerang
    )));
    assert_eq!(runner.state().objects[&boomerang].zone, Zone::Hand);
}

/// CR 613.4c: +3/+0 only while the equipped creature is legendary (control:
/// the non-legendary Bearer stays 2/2).
#[test]
fn toralfs_hammer_pumps_only_a_legendary_creature() {
    let (runner, _, legend) = toralfs_hammer_table(true);
    assert_eq!(pt(&runner, legend), (Some(5), Some(2)));
    let (runner, _, plain) = toralfs_hammer_table(false);
    assert_eq!(pt(&runner, plain), (Some(2), Some(2)));
}

#[test]
fn toralfs_hammer_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Toralf's Hammer",
        &["Equip"],
        &["Artifact"],
        &["Equipment"],
        TORALFS_HAMMER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Henge Walker — "Adamant — If at least three mana of the same color was spent
// to cast this spell, this creature enters with a +1/+1 counter on it."
// The cast-and-resolve rows live in `adamant_enters_with_leading_if_gate.rs`.
// ---------------------------------------------------------------------------

const HENGE_WALKER: &str = "Adamant — If at least three mana of the same color was spent to cast this spell, this creature enters with a +1/+1 counter on it.";

#[test]
fn henge_walker_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Henge Walker",
        &[],
        &["Artifact", "Creature"],
        &["Golem"],
        HENGE_WALKER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Chaos Lord — "First strike / At the beginning of your upkeep, target opponent
// gains control of this creature if the number of permanents is even. / This
// creature can attack as though it had haste unless it entered this turn."
// ---------------------------------------------------------------------------

const CHAOS_LORD: &str = "First strike\nAt the beginning of your upkeep, target opponent gains control of this creature if the number of permanents is even.\nThis creature can attack as though it had haste unless it entered this turn.";

/// Three players; P0 controls Chaos Lord and `extra` other permanents, then the
/// game advances into P0's upkeep, choosing P2 as the target opponent.
/// Returns Chaos Lord's controller once the trigger has resolved.
fn chaos_lord_upkeep_controller(extra: usize) -> engine::types::player::PlayerId {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let p2 = engine::types::player::PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::Untap);
    let lord = sc
        .add_creature_from_oracle(P0, "Chaos Lord", 7, 7, CHAOS_LORD)
        .id();
    for i in 0..extra {
        sc.add_creature(P1, &format!("Bystander {i}"), 1, 1);
    }
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(p2)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("answer");
    }
    assert_eq!(runner.state().phase, Phase::Upkeep);
    runner.state().objects[&lord].controller
}

/// CR 107.1 + CR 603.2: two permanents (Chaos Lord and one bystander) is an
/// even number, so the chosen opponent gains control of Chaos Lord.
#[test]
fn chaos_lord_changes_control_when_the_permanent_count_is_even() {
    assert_eq!(
        chaos_lord_upkeep_controller(1),
        engine::types::player::PlayerId(2)
    );
}

/// Control: three permanents is odd, so Chaos Lord stays with P0.
#[test]
fn chaos_lord_stays_when_the_permanent_count_is_odd() {
    assert_eq!(chaos_lord_upkeep_controller(2), P0);
}

/// P0's precombat main with Chaos Lord under P0's control, summoning-sick.
/// `entered_now` decides whether it also entered the battlefield this turn
/// (otherwise P0 only gained control of it this turn). Returns whether the
/// attack on P1 is accepted.
fn chaos_lord_can_attack(entered_now: bool) -> bool {
    use engine::game::combat::AttackTarget;
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let mut builder = sc.add_creature_from_oracle(P0, "Chaos Lord", 7, 7, CHAOS_LORD);
    builder.with_summoning_sickness();
    let lord = builder.id();
    let mut runner = sc.build();
    if !entered_now {
        // CR 302.6: it came under P0's control this turn, but entered on an
        // earlier turn.
        let turn = runner.state().turn_number;
        runner
            .state_mut()
            .objects
            .get_mut(&lord)
            .expect("lord")
            .entered_battlefield_turn = Some(turn.saturating_sub(1));
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(lord, AttackTarget::Player(P1))])
        .is_ok()
}

/// CR 302.6 + CR 702.10b: a Chaos Lord P0 gained control of this turn, but that
/// entered earlier, can attack as though it had haste.
#[test]
fn chaos_lord_attacks_the_turn_control_of_it_changes() {
    assert!(chaos_lord_can_attack(false));
}

/// Control: a Chaos Lord that entered this turn has no haste and can't attack.
#[test]
fn chaos_lord_cannot_attack_the_turn_it_entered() {
    assert!(!chaos_lord_can_attack(true));
}

#[test]
fn chaos_lord_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Chaos Lord",
        &["First strike"],
        &["Creature"],
        &["Human"],
        CHAOS_LORD,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Wiretapping — "Hideaway 5 / Whenever you draw your first card during each of
// your draw steps, draw a card. Then if you have nine or more cards in hand,
// you may play the exiled card without paying its mana cost."
// ---------------------------------------------------------------------------

const WIRETAPPING: &str = "Hideaway 5 (When this enchantment enters, look at the top five cards of your library, exile one face down, then put the rest on the bottom in a random order.)\nWhenever you draw your first card during each of your draw steps, draw a card. Then if you have nine or more cards in hand, you may play the exiled card without paying its mana cost.";

/// P0 controls Wiretapping with a face-down creature card hidden under it and
/// `in_hand` cards in hand; the game runs from P0's upkeep through the draw
/// step, accepting the free play. Returns (hand size, hidden card's zone).
fn wiretapping_draw_step(in_hand: usize) -> (usize, Zone) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{ExileLink, ExileLinkKind, LookGrant, WaitingFor};
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::Upkeep);
    sc.with_library_top(P0, &["Draw 1", "Draw 2", "Draw 3", "Draw 4"]);
    sc.with_library_top(P1, &["Draw A", "Draw B"]);
    let tap = sc
        .add_enchantment_from_oracle(P0, "Wiretapping", WIRETAPPING)
        .id();
    let hidden = sc.add_creature_to_exile(P0, "Hidden Bear", 2, 2).id();
    for i in 0..in_hand {
        sc.add_card_to_hand(P0, &format!("Held {i}"));
    }
    let mut runner = sc.build();
    let incarnation = runner.state().objects[&tap].incarnation;
    let state = runner.state_mut();
    state.objects.get_mut(&hidden).expect("hidden").face_down = true;
    state.exile_links.push(ExileLink {
        exiled_id: hidden,
        source_id: tap,
        kind: ExileLinkKind::HideawayLookable {
            grant: LookGrant::SourceController,
            lookers: std::collections::BTreeSet::from([P0]),
            source_incarnation: incarnation,
        },
        supplier: None,
    });
    runner.advance_to_phase(Phase::Draw);
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                GameAction::DecideOptionalEffect { accept: true }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("answer");
    }
    (
        runner.state().players[0].hand.len(),
        runner.state().objects[&hidden].zone,
    )
}

/// CR 504.1 + CR 603.2: the draw step's draw triggers one extra draw (the
/// trigger's own draw is not the step's first, so it does not trigger again);
/// with nine cards in hand the hidden card is played for free (CR 702.75a).
#[test]
fn wiretapping_draws_and_plays_the_hidden_card_at_nine_cards() {
    let (hand, zone) = wiretapping_draw_step(7);
    assert_eq!(zone, Zone::Battlefield, "the hidden creature was played");
    assert_eq!(hand, 9, "seven + the step's draw + the trigger's draw");
}

/// Control: with five cards after both draws there is no free play.
#[test]
fn wiretapping_below_nine_cards_keeps_the_card_hidden() {
    let (hand, zone) = wiretapping_draw_step(3);
    assert_eq!(hand, 5, "three + the step's draw + the trigger's draw");
    assert_eq!(zone, Zone::Exile);
}

#[test]
fn wiretapping_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Wiretapping",
        &["Hideaway"],
        &["Enchantment"],
        &[],
        WIRETAPPING,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Public Enemy — "Enchant creature / All creatures attack enchanted creature's
// controller each combat if able. / When enchanted creature dies, draw a card."
// ---------------------------------------------------------------------------

const PUBLIC_ENEMY: &str = "Enchant creature\nAll creatures attack enchanted creature's controller each combat if able.\nWhen enchanted creature dies, draw a card.";

/// Three players; P0 controls Public Enemy attached to a creature `host_owner`
/// controls and an untapped attacker, and the game is at P0's
/// declare-attackers step. Returns whether declaring `attack` (None = no
/// attack) is accepted.
fn public_enemy_declare(
    host_owner: engine::types::player::PlayerId,
    attack: Option<engine::types::player::PlayerId>,
) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::game::game_object::AttachTarget;
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let host = sc.add_creature(host_owner, "Marked Bear", 2, 2).id();
    let attacker = sc.add_creature(P0, "Mob Bear", 2, 2).id();
    let aura = {
        let mut b = sc.add_enchantment_from_oracle(P0, "Public Enemy", PUBLIC_ENEMY);
        b.with_subtypes(vec!["Aura"]);
        b.id()
    };
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.objects.get_mut(&aura).unwrap().attached_to = Some(AttachTarget::Object(host));
        st.objects.get_mut(&host).unwrap().attachments.push(aura);
        engine::game::layers::mark_layers_full(st);
        engine::game::layers::flush_layers(st);
    }
    runner.advance_to_combat();
    assert!(
        matches!(
            runner.state().waiting_for,
            engine::types::game_state::WaitingFor::DeclareAttackers { .. }
        ),
        "reach-guard: P0 has an attacker"
    );
    let attacks: Vec<(ObjectId, AttackTarget)> = attack
        .map(|p| vec![(attacker, AttackTarget::Player(p))])
        .unwrap_or_default();
    runner.declare_attackers(&attacks).is_ok()
}

/// CR 508.1d + CR 303.4: P0's creature must attack P1, who controls the
/// enchanted creature: attacking the other opponent or not attacking is
/// illegal.
#[test]
fn public_enemy_forces_attacks_on_the_enchanted_creatures_controller() {
    let p2 = engine::types::player::PlayerId(2);
    assert!(!public_enemy_declare(P1, None), "it must attack");
    assert!(
        !public_enemy_declare(P1, Some(p2)),
        "only P1 is the required defender"
    );
    assert!(public_enemy_declare(P1, Some(P1)));
}

/// Control: moved onto P2's creature, the requirement follows the new host's
/// controller.
#[test]
fn public_enemy_requirement_follows_the_host_controller() {
    let p2 = engine::types::player::PlayerId(2);
    assert!(!public_enemy_declare(p2, Some(P1)));
    assert!(public_enemy_declare(p2, Some(p2)));
}

#[test]
fn public_enemy_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Public Enemy",
        &["Enchant"],
        &["Enchantment"],
        &["Aura"],
        PUBLIC_ENEMY,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Roiling Horror — "Roiling Horror's power and toughness are each equal to
// your life total minus the life total of an opponent with the most life."
// ---------------------------------------------------------------------------

const ROILING_HORROR: &str = "Roiling Horror's power and toughness are each equal to your life total minus the life total of an opponent with the most life.\nSuspend X—{X}{B}{B}{B}. X can't be 0. (Rather than cast this card from your hand, you may pay {X}{B}{B}{B} and exile it with X time counters on it. At the beginning of your upkeep, remove a time counter. When the last is removed, you may cast it without paying its mana cost. It has haste.)\nWhenever a time counter is removed from this card while it's exiled, target player loses 1 life and you gain 1 life.";

/// Three players at the given life totals; P0 controls Roiling Horror.
fn roiling_horror_pt(p0: i32, p1: i32, p2: i32) -> (Option<i32>, Option<i32>) {
    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    sc.with_life(P0, p0);
    sc.with_life(P1, p1);
    sc.with_life(engine::types::player::PlayerId(2), p2);
    let horror = sc
        .add_creature_from_oracle(P0, "Roiling Horror", 0, 0, ROILING_HORROR)
        .id();
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        engine::game::layers::mark_layers_full(st);
        engine::game::layers::flush_layers(st);
    }
    pt(&runner, horror)
}

/// CR 604.3 + CR 119.1: 20 minus the opponent with the most life (15), not
/// the opponents' total.
#[test]
fn roiling_horror_subtracts_the_opponent_with_the_most_life() {
    assert_eq!(roiling_horror_pt(20, 15, 12), (Some(5), Some(5)));
}

/// Control: with an opponent above P0 the difference goes negative.
#[test]
fn roiling_horror_goes_negative_behind_the_life_leader() {
    assert_eq!(roiling_horror_pt(20, 12, 23), (Some(-3), Some(-3)));
}

#[test]
fn roiling_horror_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Roiling Horror",
        &["Suspend"],
        &["Creature"],
        &["Horror"],
        ROILING_HORROR,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Fiery Bombardment — "Chroma — {2}, Sacrifice a creature: This enchantment
// deals damage to any target equal to the number of red mana symbols in the
// sacrificed creature's mana cost."
// ---------------------------------------------------------------------------

const FIERY_BOMBARDMENT: &str = "Chroma — {2}, Sacrifice a creature: This enchantment deals damage to any target equal to the number of red mana symbols in the sacrificed creature's mana cost.";

/// P0 sacrifices a creature with the given mana cost to Fiery Bombardment,
/// aiming at P1 (three players); returns P1's life afterwards.
fn fiery_bombardment_hits_p1_for(cost: ManaCost) -> i32 {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, PayCostKind, WaitingFor};

    let mut sc = GameScenario::new_n_player(3, 7);
    sc.at_phase(Phase::PreCombatMain);
    let bombardment = sc
        .add_enchantment_from_oracle(P0, "Fiery Bombardment", FIERY_BOMBARDMENT)
        .id();
    let fodder = sc
        .add_creature(P0, "Fodder", 2, 2)
        .with_mana_cost(cost)
        .id();
    sc.add_basic_land(P0, ManaColor::Red);
    sc.add_basic_land(P0, ManaColor::Red);
    let mut runner = sc.build();
    let before = life_of(&runner, 1);
    runner
        .act(GameAction::ActivateAbility {
            source_id: bombardment,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Fiery Bombardment activates");
    let mut sacrificed = false;
    for _ in 0..40 {
        match runner.state().waiting_for.clone() {
            WaitingFor::PayCost {
                kind: PayCostKind::Sacrifice,
                ..
            } => {
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![fodder],
                    })
                    .expect("the creature is sacrificed");
                sacrificed = true;
            }
            WaitingFor::TargetSelection { .. } => {
                runner
                    .act(GameAction::SelectTargets {
                        targets: vec![TargetRef::Player(P1)],
                    })
                    .expect("P1 is targeted");
            }
            _ => {
                runner.advance_until_stack_empty();
                if runner.state().stack.is_empty()
                    && matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
                {
                    break;
                }
            }
        }
    }
    assert!(sacrificed, "the sacrifice cost was paid");
    assert_eq!(runner.state().objects[&fodder].zone, Zone::Graveyard);
    before - life_of(&runner, 1)
}

/// CR 107.4 + CR 202.1 + CR 608.2k: {1}{R}{R} has two red symbols — 2 damage;
/// the hybrid {R/W} also contributes to red.
#[test]
fn fiery_bombardment_counts_the_sacrificed_creatures_red_symbols() {
    let cost = ManaCost::Cost {
        shards: vec![ManaCostShard::Red, ManaCostShard::Red],
        generic: 1,
    };
    assert_eq!(fiery_bombardment_hits_p1_for(cost), 2);
    let hybrid = ManaCost::Cost {
        shards: vec![ManaCostShard::Red, ManaCostShard::RedWhite],
        generic: 0,
    };
    assert_eq!(fiery_bombardment_hits_p1_for(hybrid), 2);
}

/// Control: a creature with no red symbol deals no damage.
#[test]
fn fiery_bombardment_deals_nothing_for_a_creature_without_red() {
    let cost = ManaCost::Cost {
        shards: vec![ManaCostShard::Green, ManaCostShard::Green],
        generic: 2,
    };
    assert_eq!(fiery_bombardment_hits_p1_for(cost), 0);
}

#[test]
fn fiery_bombardment_face_has_no_coverage_gap() {
    let gaps = gaps_with_subtypes(
        "Fiery Bombardment",
        &[],
        &["Enchantment"],
        &[],
        FIERY_BOMBARDMENT,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---------------------------------------------------------------------------
// Karplusan Minotaur — "Cumulative upkeep—Flip a coin." (CR 702.24a + CR 118.1:
// one coin flipped per age counter as the cost; CR 705.2: each flip is won or
// lost by the flipper and triggers the matching ability. CR 614.1a + CR
// 118.12: under Krark's Thumb each flip asks for a keep choice, which parks
// the payment until the flipper keeps one.)
// ---------------------------------------------------------------------------

const KARPLUSAN_MINOTAUR: &str = "Cumulative upkeep\u{2014}Flip a coin. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever you win a coin flip, this creature deals 1 damage to any target.\nWhenever you lose a coin flip, this creature deals 1 damage to any target of an opponent's choice.";

/// What Karplusan Minotaur's upkeep left: its zone, age counters, each
/// player's life, and the coin flips that happened (won = true).
type KarplusanOutcome = (Zone, u32, [i32; 3], Vec<bool>);

/// Runs Karplusan Minotaur's upkeep with one age counter already on it (so the
/// tick makes two flips owed) and answers the payment prompt. The RNG is
/// pinned at the prompt so the coins come up as `coins`; with Krark's Thumb,
/// each keep prompt keeps the coin at the next index of `keeps`. The winner's
/// trigger targets P1; the loser's trigger, chosen by an opponent, targets P0.
fn karplusan_upkeep(pay: bool, thumb: bool, coins: &[bool], keeps: &[usize]) -> KarplusanOutcome {
    use engine::types::ability::{AbilityCost, Effect, TargetRef};
    use engine::types::actions::GameAction;
    use engine::types::events::GameEvent;
    use engine::types::game_state::{RandomDraw, WaitingFor};
    use rand::Rng;
    let mut sc = GameScenario::new_n_player(3, 47);
    sc.at_phase(Phase::Untap);
    let minotaur = sc
        .add_creature(P0, "Karplusan Minotaur", 3, 3)
        .with_subtypes(vec!["Minotaur", "Warrior"])
        .from_oracle_text_with_keywords(&["Cumulative upkeep"], KARPLUSAN_MINOTAUR)
        .id();
    if thumb {
        sc.add_artifact_from_oracle(
            P0,
            "Krark's Thumb",
            "If you would flip a coin, instead flip two coins and ignore one.",
        );
    }
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&minotaur)
        .expect("Karplusan Minotaur exists")
        .counters
        .insert(CounterType::Age, 1);
    runner.auto_advance_to_main_phase();
    runner.advance_until_stack_empty();
    match &runner.state().waiting_for {
        WaitingFor::UnlessPayment { cost, .. } => {
            let AbilityCost::Composite { costs } = cost else {
                panic!("two age counters owe two flips, got {cost:?}");
            };
            assert_eq!(costs.len(), 2, "one flip per age counter: {costs:?}");
            assert!(
                costs.iter().all(|leg| matches!(
                    leg,
                    AbilityCost::EffectCost { effect } if matches!(**effect, Effect::FlipCoins { .. })
                )),
                "each leg flips a coin: {costs:?}"
            );
        }
        other => panic!("expected the cumulative-upkeep payment prompt, got {other:?}"),
    }
    let seed = (0..100_000u64)
        .find(|&seed| {
            let mut rng = engine::types::game_state::GameRng::seed_from_u64(seed);
            coins
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("a seed yields the requested coins");
    {
        let state = runner.state_mut();
        state.rng_seed = seed;
        state.rng_word_pos = 0;
        state.rng = engine::types::game_state::GameRng::seed_from_u64(seed);
    }
    let mut flips = Vec::new();
    let mut record = |events: &[GameEvent], flips: &mut Vec<bool>| {
        flips.extend(events.iter().filter_map(|event| match event {
            GameEvent::CoinFlipped { player_id, won } if *player_id == P0 => Some(*won),
            _ => None,
        }));
    };
    let events = runner
        .act(GameAction::PayUnlessCost { pay })
        .expect("answering the upkeep cost is legal")
        .events;
    record(&events, &mut flips);
    let mut keeps = keeps.iter();
    for _ in 0..60 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::CoinFlipKeepChoice { player, .. } => {
                assert_eq!(player, P0, "the flipper keeps a coin");
                GameAction::SelectCoinFlips {
                    keep_indices: vec![*keeps.next().expect("a keep index per prompt")],
                }
            }
            WaitingFor::TriggerTargetSelection { player, .. }
            | WaitingFor::TargetSelection { player, .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(if player == P0 { P1 } else { P0 })),
            },
            // CR 603.3b: both coin-flip triggers wait together; their controller orders them.
            WaitingFor::OrderTriggers { triggers, .. } => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        let events = runner.act(action).expect("act").events;
        record(&events, &mut flips);
    }
    assert!(keeps.next().is_none(), "every keep index was used");
    let state = runner.state();
    let obj = &state.objects[&minotaur];
    (
        obj.zone,
        obj.counters.get(&CounterType::Age).copied().unwrap_or(0),
        [
            state.players[0].life,
            state.players[1].life,
            state.players[2].life,
        ],
        flips,
    )
}

#[test]
fn karplusan_minotaur_pays_one_flip_per_age_counter_and_each_flip_triggers() {
    assert_eq!(
        karplusan_upkeep(true, false, &[true, false], &[]),
        (Zone::Battlefield, 2, [19, 19, 20], vec![true, false]),
        "two flips: the win pings P1, the loss pings P0 by an opponent's choice"
    );
}

#[test]
fn karplusan_minotaur_unpaid_is_sacrificed_without_flipping() {
    assert_eq!(
        karplusan_upkeep(false, false, &[true, false], &[]),
        (Zone::Graveyard, 0, [20, 20, 20], vec![]),
        "declining sacrifices it and flips no coin"
    );
}

#[test]
fn karplusan_minotaur_under_krarks_thumb_keeps_one_coin_per_flip() {
    // Four coins: the first doubled flip shows (lose, win) and keeps the win;
    // the second shows (win, lose) and keeps the loss. Only kept flips happen.
    assert_eq!(
        karplusan_upkeep(true, true, &[false, true, true, false], &[1, 1]),
        (Zone::Battlefield, 2, [19, 19, 20], vec![true, false]),
        "each keep choice settles one flip and the payment resumes"
    );
}

#[test]
fn karplusan_minotaur_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Karplusan Minotaur",
        &["Cumulative upkeep"],
        &["Creature"],
        &["Minotaur", "Warrior"],
        KARPLUSAN_MINOTAUR,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const SHARED_FATE: &str = "If a player would draw a card, that player exiles the top card of one of their opponents' libraries face down instead.\nEach player may look at cards they exiled with this enchantment, and they may play lands and cast spells from among those cards.";

/// Three players: P0 controls Shared Fate and a "{T}: Target player draws a
/// card." artifact; each player's library holds a land card on top. P0 makes
/// `drawer` draw, and the drawer's opponent choice is answered with `chosen`.
/// Returns the runner, the top cards `[P0, P1, P2]`, and the choice prompt as
/// `(chooser, options)`.
fn shared_fate_draw(
    drawer: engine::types::player::PlayerId,
    chosen: engine::types::player::PlayerId,
) -> (
    GameRunner,
    [ObjectId; 3],
    (engine::types::player::PlayerId, Vec<String>),
) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::card_type::CoreType;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::PreCombatMain);
    sc.add_enchantment_from_oracle(P0, "Shared Fate", SHARED_FATE);
    let peek = sc
        .add_artifact_from_oracle(P0, "Peeking Lens", "{T}: Target player draws a card.")
        .id();
    let tops = [
        sc.add_card_to_library_top(P0, "Fate Plains"),
        sc.add_card_to_library_top(P1, "Fate Island"),
        sc.add_card_to_library_top(PlayerId(2), "Fate Swamp"),
    ];
    let mut runner = sc.build();
    for id in tops {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.card_types.core_types.push(CoreType::Land);
        obj.base_card_types = obj.card_types.clone();
    }
    runner
        .act(GameAction::ActivateAbility {
            source_id: peek,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the draw ability can be activated");
    let mut prompt = None;
    for _ in 0..30 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(drawer)),
            },
            WaitingFor::NamedChoice {
                player, options, ..
            } => {
                assert!(prompt.is_none(), "one opponent choice per draw");
                prompt = Some((player, options));
                GameAction::ChooseOption {
                    choice: chosen.0.to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("act");
    }
    (
        runner,
        tops,
        prompt.expect("the drawing player chooses an opponent"),
    )
}

fn can_play_land_now(runner: &GameRunner, land: ObjectId) -> bool {
    use engine::types::actions::GameAction;
    engine::ai_support::legal_actions(runner.state())
        .iter()
        .any(
            |action| matches!(action, GameAction::PlayLand { object_id, .. } if *object_id == land),
        )
}

fn seen_name(runner: &GameRunner, viewer: engine::types::player::PlayerId, id: ObjectId) -> String {
    engine::game::visibility::filter_state_for_viewer(runner.state(), viewer).objects[&id]
        .name
        .clone()
}

/// CR 121.6 + CR 614.6 + CR 608.2d + CR 102.3: an opponent's draw is replaced:
/// that player chooses one of THEIR opponents (Shared Fate's controller
/// included) and exiles the top card of that player's library face down. The
/// card is recorded as exiled by the drawing player (CR 406.6), so only they
/// may look at it (CR 406.3) and play it — not Shared Fate's controller.
#[test]
fn shared_fate_opponent_draw_exiles_a_chosen_opponents_top_card_face_down() {
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let (runner, [p0_top, p1_top, p2_top], (chooser, mut options)) = shared_fate_draw(P1, p2);
    options.sort();
    assert_eq!(chooser, P1, "the drawing player makes the choice");
    assert_eq!(
        options,
        vec!["0".to_string(), "2".to_string()],
        "CR 102.3: the drawing player's opponents"
    );
    let state = runner.state();
    let card = &state.objects[&p2_top];
    assert_eq!(
        card.zone,
        Zone::Exile,
        "the chosen opponent's top card is exiled"
    );
    assert!(card.face_down, "CR 406.3: exiled face down");
    assert_eq!(card.exiled_by, Some(P1), "the drawing player exiled it");
    assert_eq!(
        state.objects[&p1_top].zone,
        Zone::Library,
        "the draw never happened"
    );
    assert_eq!(
        state.objects[&p0_top].zone,
        Zone::Library,
        "no other library is touched"
    );
    assert_eq!(
        seen_name(&runner, P1, p2_top),
        "Fate Swamp",
        "its exiler may look at it"
    );
    assert_ne!(seen_name(&runner, P0, p2_top), "Fate Swamp");
    assert_ne!(seen_name(&runner, p2, p2_top), "Fate Swamp");
    assert!(
        !can_play_land_now(&runner, p2_top),
        "Shared Fate's controller may not play a card another player exiled"
    );
}

/// CR 121.6 + CR 305.1 + CR 406.3a: the controller's own draw is replaced the
/// same way, and the controller may play the face-down land they exiled from
/// an opponent's library; it enters the battlefield face up under their
/// control.
#[test]
fn shared_fate_controller_plays_the_land_they_exiled_from_an_opponent() {
    use engine::types::actions::GameAction;
    let (mut runner, [p0_top, p1_top, _], (chooser, mut options)) = shared_fate_draw(P0, P1);
    options.sort();
    assert_eq!(chooser, P0);
    assert_eq!(options, vec!["1".to_string(), "2".to_string()]);
    assert_eq!(runner.state().objects[&p0_top].zone, Zone::Library);
    assert_eq!(runner.state().objects[&p1_top].exiled_by, Some(P0));
    assert_eq!(seen_name(&runner, P0, p1_top), "Fate Island");
    assert_ne!(seen_name(&runner, P1, p1_top), "Fate Island");
    assert!(can_play_land_now(&runner, p1_top));
    let card_id = runner.state().objects[&p1_top].card_id;
    runner
        .act(GameAction::PlayLand {
            object_id: p1_top,
            card_id,
        })
        .expect("the exiled land can be played");
    let land = &runner.state().objects[&p1_top];
    assert_eq!(land.zone, Zone::Battlefield);
    assert_eq!(land.controller, P0);
    assert!(!land.face_down, "it is played face up");
}

#[test]
fn shared_fate_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Shared Fate", &[], &["Enchantment"], &[], SHARED_FATE);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// The turn's draw goes through the same replacement: the active player picks
/// which opponent's library to exile from, and the rest of the replacement
/// (the exile) runs after that choice.
#[test]
fn shared_fate_replaces_the_draw_step_draw() {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 31);
    sc.at_phase(Phase::Upkeep);
    sc.add_enchantment_from_oracle(P0, "Shared Fate", SHARED_FATE);
    let own_top = sc.add_card_to_library_top(P0, "Fate Plains");
    let chosen_top = sc.add_card_to_library_top(P1, "Fate Island");
    let other_top = sc.add_card_to_library_top(PlayerId(2), "Fate Swamp");
    let mut runner = sc.build();
    let hand_before = runner.state().players[0].hand.len();
    let mut chooser = None;
    for _ in 0..12 {
        let action = match runner.state().waiting_for.clone() {
            WaitingFor::NamedChoice { player, .. } => {
                chooser = Some(player);
                GameAction::ChooseOption {
                    choice: "1".to_string(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().phase == Phase::PreCombatMain => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("act");
    }
    let state = runner.state();
    assert_eq!(chooser, Some(P0), "the drawing player chooses the opponent");
    assert_eq!(state.objects[&chosen_top].zone, Zone::Exile);
    assert!(state.objects[&chosen_top].face_down);
    assert_eq!(state.objects[&chosen_top].exiled_by, Some(P0));
    assert_eq!(
        state.objects[&own_top].zone,
        Zone::Library,
        "no card is drawn"
    );
    assert_eq!(state.objects[&other_top].zone, Zone::Library);
    assert_eq!(state.players[0].hand.len(), hand_before);
}

// ---- Nahiri's Wrath --------------------------------------------------------

const NAHIRIS_WRATH: &str = "As an additional cost to cast this spell, discard X cards.\nNahiri's Wrath deals damage equal to the total mana value of the discarded cards to each of up to X target creatures and/or planeswalkers.";

/// Three players: P0 casts Nahiri's Wrath with X = 2, discarding a card of
/// mana value 3 and one of mana value 2. The damage is their total (5), dealt
/// to each target: P1's 5/5 dies and P2's planeswalker drops from 6 to 1
/// loyalty. The untargeted creature and the card kept in hand are untouched.
#[test]
fn nahiris_wrath_deals_the_discarded_cards_total_mana_value_to_each_target() {
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut sc = GameScenario::new_n_player(3, 41);
    sc.at_phase(Phase::PreCombatMain);
    let wrath = sc
        .add_spell_to_hand_from_oracle(P0, "Nahiri's Wrath", false, NAHIRIS_WRATH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let three = sc
        .add_creature_to_hand(P0, "Discarded Three", 3, 3)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 2,
        })
        .id();
    let two = sc
        .add_creature_to_hand(P0, "Discarded Two", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let kept = sc
        .add_creature_to_hand(P0, "Kept Seven", 7, 7)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 6,
        })
        .id();
    let big = sc.add_creature(P1, "Wrath Target", 5, 5).id();
    let walker = sc
        .add_planeswalker_from_oracle(p2, "Wrath Walker", "Nahiri", 6, "+1: You gain 1 life.")
        .id();
    let bystander = sc.add_creature(P1, "Untargeted Bear", 2, 2).id();
    sc.with_mana_pool(
        P0,
        [ManaType::Red, ManaType::Colorless, ManaType::Colorless]
            .iter()
            .map(|&kind| ManaUnit::new(kind, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();

    let outcome = runner
        .cast(wrath)
        .x(2)
        .target_objects(&[big, walker])
        .pay_cost_with(&[three, two])
        .resolve();

    assert_eq!(outcome.zone_of(three), Zone::Graveyard);
    assert_eq!(outcome.zone_of(two), Zone::Graveyard);
    assert_eq!(
        outcome.zone_of(kept),
        Zone::Hand,
        "only X cards are discarded"
    );
    assert_eq!(
        outcome.zone_of(big),
        Zone::Graveyard,
        "5 damage kills the 5/5"
    );
    let state = outcome.state();
    assert_eq!(state.objects[&walker].zone, Zone::Battlefield);
    assert_eq!(
        state.objects[&walker].loyalty,
        Some(1),
        "5 damage removes 5 of 6 loyalty"
    );
    assert_eq!(state.objects[&bystander].damage_marked, 0);
}

/// "up to X": with X = 2 a single target is legal, and it still takes the
/// whole total (here 3 + 2 = 5).
#[test]
fn nahiris_wrath_may_target_fewer_than_x() {
    use engine::types::mana::{ManaType, ManaUnit};
    let mut sc = GameScenario::new_n_player(3, 42);
    sc.at_phase(Phase::PreCombatMain);
    let wrath = sc
        .add_spell_to_hand_from_oracle(P0, "Nahiri's Wrath", false, NAHIRIS_WRATH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Red],
            generic: 2,
        })
        .id();
    let three = sc
        .add_creature_to_hand(P0, "Discarded Three", 3, 3)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 2,
        })
        .id();
    let two = sc
        .add_creature_to_hand(P0, "Discarded Two", 2, 2)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 1,
        })
        .id();
    let target = sc.add_creature(P1, "Lone Target", 4, 6).id();
    sc.with_mana_pool(
        P0,
        [ManaType::Red, ManaType::Colorless, ManaType::Colorless]
            .iter()
            .map(|&kind| ManaUnit::new(kind, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = sc.build();

    let outcome = runner
        .cast(wrath)
        .x(2)
        .target_objects(&[target])
        .pay_cost_with(&[three, two])
        .resolve();

    assert_eq!(outcome.zone_of(target), Zone::Battlefield);
    assert_eq!(outcome.state().objects[&target].damage_marked, 5);
}

#[test]
fn nahiris_wrath_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Nahiri's Wrath", &[], &["Sorcery"], &[], NAHIRIS_WRATH);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---- Veiled Serpent ---------------------------------------------------------

const VEILED_SERPENT: &str = "When an opponent casts a spell, if this permanent is an enchantment, it becomes a 4/4 Serpent creature with \"This creature can't attack unless defending player controls an Island.\"\nCycling {2} ({2}, Discard this card: Draw a card.)";

/// Builds a three-player game with P0's Veiled Serpent and an instant in
/// `caster`'s hand, casts that instant in P0's main phase (priority passed
/// round to the caster), and resolves everything. P2 controls an Island; P1
/// does not.
fn veiled_serpent_after_cast_by(caster: engine::types::player::PlayerId) -> (GameRunner, ObjectId) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::player::PlayerId;
    let mut sc = GameScenario::new_n_player(3, 51);
    sc.at_phase(Phase::PreCombatMain);
    let serpent = sc
        .add_enchantment_from_oracle(P0, "Veiled Serpent", VEILED_SERPENT)
        .id();
    sc.add_basic_land(PlayerId(2), ManaColor::Blue);
    let spell = sc
        .add_spell_to_hand_from_oracle(caster, "Opening Gambit", true, "You gain 1 life.")
        .with_mana_cost(ManaCost::generic(1))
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
    for _ in 0..6 {
        match runner.state().waiting_for.clone() {
            WaitingFor::Priority { player } if player == caster => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    runner.cast(spell).resolve();
    runner.advance_until_stack_empty();
    (runner, serpent)
}

/// CR 603.4 + CR 205.1a: an opponent's spell turns the enchantment into a 4/4
/// Serpent creature, which is no longer an enchantment (so the "if this
/// permanent is an enchantment" check stops it from happening again); it can't
/// attack the player without an Island (P1) but can attack the one who
/// controls one (P2).
#[test]
fn veiled_serpent_becomes_a_serpent_when_an_opponent_casts_a_spell() {
    use engine::game::combat::AttackTarget;
    use engine::types::card_type::CoreType;
    use engine::types::player::PlayerId;
    let (mut runner, serpent) = veiled_serpent_after_cast_by(P1);
    let obj = &runner.state().objects[&serpent];
    assert!(obj.card_types.core_types.contains(&CoreType::Creature));
    assert!(
        !obj.card_types.core_types.contains(&CoreType::Enchantment),
        "CR 205.1a: becoming a creature replaces its card types"
    );
    assert!(obj.card_types.subtypes.iter().any(|s| s == "Serpent"));
    assert_eq!((obj.power, obj.toughness), (Some(4), Some(4)));

    runner.advance_to_phase(Phase::DeclareAttackers);
    let mut no_island = GameRunner::from_state(runner.state().clone());
    assert!(
        no_island
            .declare_attackers(&[(serpent, AttackTarget::Player(P1))])
            .is_err(),
        "P1 controls no Island"
    );
    runner
        .declare_attackers(&[(serpent, AttackTarget::Player(PlayerId(2)))])
        .expect("P2 controls an Island");
    assert!(runner.state().objects[&serpent].tapped);
}

/// Control: its controller's own spell does not trigger it.
#[test]
fn veiled_serpent_ignores_its_controllers_spell() {
    use engine::types::card_type::CoreType;
    let (runner, serpent) = veiled_serpent_after_cast_by(P0);
    let obj = &runner.state().objects[&serpent];
    assert!(!obj.card_types.core_types.contains(&CoreType::Creature));
}

#[test]
fn veiled_serpent_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes("Veiled Serpent", &[], &["Enchantment"], &[], VEILED_SERPENT);
    assert!(gaps.is_empty(), "{gaps:?}");
}

// ---- Rampaging Soulrager: coverage -----------------------------------------
// Its behaviour is played by the engine tests in mf_cobertura_20261226_jog23
// (unlocked doors among Rooms); this pins that the reading has no gap left.

#[test]
fn rampaging_soulrager_has_no_coverage_gaps() {
    let gaps = gaps_with_subtypes(
        "Rampaging Soulrager",
        &[],
        &["Creature"],
        &["Spirit"],
        "This creature gets +3/+0 as long as there are two or more unlocked doors among Rooms you control.",
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const SHIELD_DANCER: &str = "{2}{W}: The next time target attacking creature would deal combat damage to this creature this turn, that creature deals that damage to itself instead.";

struct ShieldDancerRun {
    runner: GameRunner,
    dancer: ObjectId,
    big: ObjectId,
    small: ObjectId,
    p0_life_before: i32,
}

/// Three players. P1 (active) attacks P0 with a 3/3 and a 2/2; P0's Shield
/// Dancer (1/3) blocks the 3/3 and the 2/2 is unblocked. With `activate`, P0
/// activates the Dancer in the declare blockers step targeting the 3/3; then
/// combat damage is dealt.
fn shield_dancer_run(activate: bool) -> ShieldDancerRun {
    use engine::game::combat::AttackTarget;
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut sc = GameScenario::new_n_player(3, 71);
    sc.at_phase(Phase::PreCombatMain);
    let dancer = sc
        .add_creature_from_oracle(P0, "Shield Dancer", 1, 3, SHIELD_DANCER)
        .id();
    let big = sc.add_creature(P1, "Big Raider", 3, 3).id();
    let small = sc.add_creature(P1, "Small Raider", 2, 2).id();
    let mut runner = sc.build();
    {
        let st = runner.state_mut();
        st.active_player = P1;
        st.priority_player = P1;
        st.waiting_for = WaitingFor::Priority { player: P1 };
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (big, AttackTarget::Player(P0)),
            (small, AttackTarget::Player(P0)),
        ])
        .expect("attackers declared");
    for _ in 0..12 {
        match &runner.state().waiting_for {
            WaitingFor::DeclareBlockers { .. } => break,
            WaitingFor::Priority { .. } => {
                runner.act(GameAction::PassPriority).expect("pass");
            }
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    runner
        .declare_blockers(&[(dancer, big)])
        .expect("the Dancer blocks the 3/3");
    if activate {
        let mut activated = false;
        for _ in 0..30 {
            let state = runner.state();
            let action =
                match &state.waiting_for {
                    WaitingFor::Priority { player } if *player == P0 && !activated => {
                        activated = true;
                        for unit in colorless_pool(2).into_iter().chain([
                            engine::types::mana::ManaUnit::new(
                                engine::types::mana::ManaType::White,
                                ObjectId(0),
                                false,
                                vec![],
                            ),
                        ]) {
                            runner.state_mut().players[0].mana_pool.add(unit);
                        }
                        GameAction::ActivateAbility {
                            source_id: dancer,
                            ability_index: 0,
                            payment_mode: Default::default(),
                        }
                    }
                    WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                        target: Some(TargetRef::Object(big)),
                    },
                    WaitingFor::Priority { .. } if activated && state.stack.is_empty() => break,
                    WaitingFor::Priority { .. } => GameAction::PassPriority,
                    other => panic!("unexpected prompt {other:?}"),
                };
            runner.act(action).expect("accepted");
        }
        assert!(activated, "P0 got priority in the declare blockers step");
    }
    let p0_life_before = runner.state().players[0].life;
    runner.combat_damage();
    ShieldDancerRun {
        runner,
        dancer,
        big,
        small,
        p0_life_before,
    }
}

/// CR 614.9 + CR 510.2: the targeted 3/3's combat damage to the Dancer is
/// dealt to the 3/3 itself instead, so the 3/3 dies and the Dancer survives;
/// the unblocked 2/2's damage to P0 is not affected.
#[test]
fn shield_dancer_turns_the_attackers_damage_back_on_itself() {
    let run = shield_dancer_run(true);
    let state = run.runner.state();
    assert_eq!(state.objects[&run.big].zone, Zone::Graveyard, "3 to itself");
    assert_eq!(state.objects[&run.dancer].zone, Zone::Battlefield);
    assert_eq!(state.objects[&run.dancer].damage_marked, 0);
    assert_eq!(state.objects[&run.small].zone, Zone::Battlefield);
    assert_eq!(state.players[0].life, run.p0_life_before - 2);
}

#[test]
fn without_shield_dancer_activation_the_dancer_takes_the_damage() {
    // Control: no activation — the 3/3 kills the 1/3 Dancer and survives.
    let run = shield_dancer_run(false);
    let state = run.runner.state();
    assert_eq!(state.objects[&run.dancer].zone, Zone::Graveyard);
    assert_eq!(state.objects[&run.big].zone, Zone::Battlefield);
    assert_eq!(state.objects[&run.big].damage_marked, 1);
    assert_eq!(state.players[0].life, run.p0_life_before - 2);
}

const ATALYA: &str = "{X}, {T}: Choose one —\n• Prevent the next X damage that would be dealt to target creature this turn. Spend only white mana on X.\n• You gain X life. Spend only white mana on X.";

/// Activates Atalya for X = 2 in `mode` with two units of `mana` in the pool;
/// the mode-0 target is a 2/2 of P0. Returns (put on the stack and resolved,
/// P0 life).
fn atalya_for_two(mana: engine::types::mana::ManaType, mode: usize) -> (bool, i32) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    use engine::types::mana::ManaUnit;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let atalya = sc
        .add_creature_from_oracle(P0, "Atalya, Samite Master", 2, 3, ATALYA)
        .id();
    let bear = sc.add_creature(P0, "Bear", 2, 2).id();
    let mut runner = sc.build();
    for index in 0..2u64 {
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            mana,
            ObjectId(20_000 + index),
            false,
            vec![],
        ));
    }
    let mut accepted = runner
        .act(GameAction::ActivateAbility {
            source_id: atalya,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok();
    let mut put_on_stack = false;
    for _ in 0..20 {
        if !accepted {
            break;
        }
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::AbilityModeChoice { .. } => GameAction::SelectModes {
                indices: vec![mode],
            },
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 2 },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(bear)),
            },
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => {
                put_on_stack = true;
                GameAction::PassPriority
            }
            _ => break,
        };
        accepted = runner.act(action).is_ok();
    }
    (accepted && put_on_stack, runner.state().players[0].life)
}

/// CR 107.3 + CR 601.2h: both modes say "Spend only white mana on X", so X is
/// paid only with white mana whichever mode is chosen.
#[test]
fn atalya_gains_x_life_paid_with_white_mana() {
    use engine::types::mana::ManaType;
    let (accepted, life) = atalya_for_two(ManaType::White, 1);
    assert!(accepted, "two white mana pay X = 2");
    assert_eq!(life, 22);
    let (accepted, life) = atalya_for_two(ManaType::White, 0);
    assert!(accepted, "white mana also pays X in the prevention mode");
    assert_eq!(life, 20);
}

#[test]
fn atalya_x_cannot_be_paid_with_red_mana() {
    // Control: red mana cannot pay X in either mode.
    use engine::types::mana::ManaType;
    for mode in [0, 1] {
        let (accepted, life) = atalya_for_two(ManaType::Red, mode);
        assert!(!accepted, "red mana must not pay Atalya's X (mode {mode})");
        assert_eq!(life, 20);
    }
}

#[test]
fn atalya_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Atalya, Samite Master",
            &[],
            &["Legendary", "Creature"],
            &["Human", "Cleric"],
            ATALYA
        ),
        Vec::<String>::new()
    );
}

const HAZDUHR: &str = "{X}, {T}: The next X damage that would be dealt this turn to target white creature you control is dealt to Hazduhr instead.";

/// Answers X, the declared target and priority until the stack is empty.
fn drive_x_and_target(runner: &mut GameRunner, x: u32, target: ObjectId) -> Vec<ObjectId> {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let mut offered = Vec::new();
    for _ in 0..20 {
        let state = runner.state();
        let action = match &state.waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: x },
            WaitingFor::TargetSelection { target_slots, .. } => {
                offered = target_slots
                    .iter()
                    .flat_map(|slot| slot.legal_targets.iter())
                    .filter_map(|t| match t {
                        TargetRef::Object(o) => Some(*o),
                        TargetRef::Player(_) => None,
                    })
                    .collect();
                GameAction::ChooseTarget {
                    target: Some(TargetRef::Object(target)),
                }
            }
            WaitingFor::Priority { .. } if state.stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    offered
}

/// P0 controls Hazduhr (2/5), two white creatures and a red 2/4; it activates
/// Hazduhr for X = 2 on the white creature, then Lightning Bolts it.
/// Returns (runner, Hazduhr, white, red, objects offered as targets).
fn hazduhr_run(x: u32) -> (GameRunner, ObjectId, ObjectId, ObjectId, Vec<ObjectId>) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::CastPaymentMode;
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    let hazduhr = sc
        .add_creature_from_oracle(P0, "Hazduhr the Abbot", 2, 5, HAZDUHR)
        .id();
    let white = sc
        .add_creature(P0, "White Acolyte", 2, 4)
        .with_color(vec![ManaColor::White])
        .id();
    let red = sc
        .add_creature(P0, "Red Grunt", 2, 4)
        .with_color(vec![ManaColor::Red])
        .id();
    // A second white creature keeps the target choice a real prompt.
    sc.add_creature(P0, "White Squire", 1, 1)
        .with_color(vec![ManaColor::White]);
    let bolt = sc.add_bolt_to_hand(P0);
    sc.with_mana_pool(P0, colorless_pool(x as usize));
    let mut runner = sc.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: hazduhr,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Hazduhr activated");
    let offered = drive_x_and_target(&mut runner, x, white);
    let card_id = runner.state().objects[&bolt].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: bolt,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Bolt cast");
    drive_x_and_target(&mut runner, 0, white);
    (runner, hazduhr, white, red, offered)
}

/// CR 614.9 + CR 107.3a: X = 2 — of the Bolt's 3 damage to the white
/// creature, the next 2 are dealt to Hazduhr and the third stays.
#[test]
fn hazduhr_takes_the_next_x_damage_dealt_to_the_white_creature() {
    let (runner, hazduhr, white, red, offered) = hazduhr_run(2);
    assert!(offered.contains(&white));
    assert!(
        !offered.contains(&red),
        "a nonwhite creature is not a legal target"
    );
    let state = runner.state();
    assert_eq!(state.objects[&hazduhr].damage_marked, 2);
    assert_eq!(state.objects[&white].damage_marked, 1);
}

#[test]
fn hazduhr_with_x_zero_redirects_nothing() {
    // Control: X = 0 leaves all 3 damage on the white creature.
    let (runner, hazduhr, white, _, _) = hazduhr_run(0);
    let state = runner.state();
    assert_eq!(state.objects[&hazduhr].damage_marked, 0);
    assert_eq!(state.objects[&white].damage_marked, 3);
}

const PERSONAL_INCARNATION: &str = "{0}: The next 1 damage that would be dealt to this creature this turn is dealt to its owner instead. Only this creature's owner may activate this ability.\nWhen this creature dies, its owner loses half their life, rounded up.";

/// Personal Incarnation (6/6) owned by P0 but controlled by P1, three players,
/// plus P0's free "deal 3 damage" and "destroy" spells.
fn personal_incarnation_board() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 20);
    sc.at_phase(Phase::PreCombatMain);
    let avatar = sc
        .add_creature_from_oracle(P0, "Personal Incarnation", 6, 6, PERSONAL_INCARNATION)
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(
            P0,
            "Probe Shock",
            true,
            "This spell deals 3 damage to target creature.",
        )
        .with_mana_cost(ManaCost::zero())
        .id();
    let blade = sc
        .add_spell_to_hand_from_oracle(P0, "Doom Blade", true, DOOM_BLADE)
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    runner
        .state_mut()
        .objects
        .get_mut(&avatar)
        .unwrap()
        .controller = P1;
    engine::game::layers::flush_layers(runner.state_mut());
    (runner, avatar, shock, blade)
}

fn activate_as(
    runner: &mut GameRunner,
    player: engine::types::player::PlayerId,
    source: ObjectId,
) -> Result<(), String> {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let st = runner.state_mut();
    st.priority_player = player;
    st.waiting_for = WaitingFor::Priority { player };
    runner
        .act(GameAction::ActivateAbility {
            source_id: source,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .map(|_| ())
        .map_err(|e| format!("{e:?}"))
}

/// CR 602.2 + CR 108.3 + CR 614.9: only the owner may activate it, even while
/// an opponent controls it, and the next 1 damage to it goes to the owner.
#[test]
fn personal_incarnation_owner_activates_and_takes_the_next_damage() {
    let (mut runner, avatar, shock, _) = personal_incarnation_board();
    assert!(
        activate_as(&mut runner, P1, avatar).is_err(),
        "the controller who does not own it may not activate it"
    );
    activate_as(&mut runner, P0, avatar).expect("the owner activates");
    runner.resolve_top();
    runner.cast(shock).target_objects(&[avatar]).resolve();
    let st = runner.state();
    assert_eq!(st.players[0].life, 19, "the owner takes the next 1 damage");
    assert_eq!(st.players[1].life, 20, "the controller takes none");
    assert_eq!(st.objects[&avatar].damage_marked, 2);
}

#[test]
fn without_activation_personal_incarnation_keeps_all_the_damage() {
    // Control: no activation, the 3 damage stays on the creature.
    let (mut runner, avatar, shock, _) = personal_incarnation_board();
    runner.cast(shock).target_objects(&[avatar]).resolve();
    let st = runner.state();
    assert_eq!(st.players[0].life, 20);
    assert_eq!(st.objects[&avatar].damage_marked, 3);
}

/// CR 107.1a: when it dies, its owner (not its controller) loses half their
/// life, rounded up — 15 life loses 8.
#[test]
fn personal_incarnation_dying_costs_its_owner_half_their_life() {
    let (mut runner, avatar, _, blade) = personal_incarnation_board();
    runner.state_mut().players[0].life = 15;
    runner.cast(blade).target_objects(&[avatar]).resolve();
    while !runner.state().stack.is_empty() {
        runner.resolve_top();
    }
    let st = runner.state();
    assert_eq!(st.objects[&avatar].zone, Zone::Graveyard);
    assert_eq!(st.players[0].life, 7, "the owner loses 8 of 15");
    assert_eq!(st.players[1].life, 20, "the controller loses nothing");
}

#[test]
fn personal_incarnation_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Personal Incarnation",
            &[],
            &["Creature"],
            &["Avatar", "Incarnation"],
            PERSONAL_INCARNATION
        ),
        Vec::<String>::new()
    );
}

const THE_FIVE_DOCTORS: &str = "Kicker {5}\nSearch your library and/or graveyard for up to five Doctor cards, reveal them, and put them into your hand. If you search your library this way, shuffle. If this spell was kicked, put those cards onto the battlefield instead of putting them into your hand.";

/// What a cast of The Five Doctors did: the library and graveyard Doctors, the
/// cards the search offered, the zone elections asked and the shuffles made.
struct FiveDoctorsRun {
    runner: GameRunner,
    found: [ObjectId; 2],
    offered: Vec<ObjectId>,
    elections: usize,
    shuffles: usize,
    /// Every object the resolution put into a hand.
    to_hand: Vec<ObjectId>,
}

/// Casts The Five Doctors with or without its kicker, answers the zone election
/// (CR 608.2d) with or without the library, and picks every Doctor offered.
fn five_doctors(kicked: bool, with_library: bool) -> FiveDoctorsRun {
    use engine::types::actions::GameAction;
    use engine::types::events::{GameEvent, PlayerActionKind};
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "The Five Doctors", false, THE_FIVE_DOCTORS)
        .with_mana_cost(ManaCost::Cost {
            generic: 5,
            shards: vec![ManaCostShard::Green],
        })
        .from_oracle_text_with_keywords(&["Kicker"], THE_FIVE_DOCTORS)
        .id();
    let in_library = scenario
        .add_creature_to_library_top(P0, "Library Doctor", 2, 2)
        .with_subtypes(vec!["Time Lord", "Doctor"])
        .id();
    let in_graveyard = scenario
        .add_creature_to_graveyard(P0, "Graveyard Doctor", 3, 3)
        .with_subtypes(vec!["Time Lord", "Doctor"])
        .id();
    scenario.add_creature_to_library_top(P0, "Not a Doctor", 1, 1);
    for _ in 0..11 {
        scenario.add_basic_land(P0, ManaColor::Green);
    }
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("cast The Five Doctors");
    let (mut offered, mut elections, mut shuffles) = (Vec::new(), 0, 0);
    let mut to_hand = Vec::new();
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::OptionalCostChoice { player: P0, .. } => GameAction::DecideOptionalCost {
                index: usize::from(!kicked),
            },
            WaitingFor::ChooseOneOfBranch { player: P0, .. } => {
                elections += 1;
                GameAction::ChooseBranch {
                    index: usize::from(!with_library),
                }
            }
            WaitingFor::SearchChoice { cards, .. } => {
                offered = cards.clone();
                GameAction::SelectCards {
                    cards: cards.clone(),
                }
            }
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        let result = runner.act(action).expect("the step is legal");
        shuffles += result
            .events
            .iter()
            .filter(|event| {
                matches!(
                    event,
                    GameEvent::PlayerPerformedAction {
                        player_id: P0,
                        action: PlayerActionKind::ShuffledLibrary,
                        ..
                    }
                )
            })
            .count();
        to_hand.extend(result.events.iter().filter_map(|event| match event {
            GameEvent::ZoneChanged {
                object_id,
                to: Zone::Hand,
                ..
            } => Some(*object_id),
            _ => None,
        }));
    }
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    assert!(runner.state().resolution_stack.is_empty());
    FiveDoctorsRun {
        runner,
        found: [in_library, in_graveyard],
        offered,
        elections,
        shuffles,
        to_hand,
    }
}

#[test]
fn the_five_doctors_kicked_puts_the_found_doctors_onto_the_battlefield() {
    let run = five_doctors(true, true);
    assert_eq!(run.elections, 1);
    assert_eq!(run.offered.len(), 2, "only Doctors are offered");
    for id in run.found {
        let object = &run.runner.state().objects[&id];
        assert_eq!(object.zone, Zone::Battlefield);
        assert_eq!(object.controller, P0);
        // CR 614.1a: "instead" replaces the hand delivery; the cards never
        // pass through the hand on their way to the battlefield.
        assert!(!run.to_hand.contains(&id), "{id:?} went through the hand");
    }
    assert_eq!(run.shuffles, 1, "the library was searched");
}

#[test]
fn the_five_doctors_unkicked_puts_the_found_doctors_into_hand() {
    // Control: without the kicker the printed delivery stands.
    let run = five_doctors(false, true);
    assert_eq!(run.offered.len(), 2);
    for id in run.found {
        assert_eq!(run.runner.state().objects[&id].zone, Zone::Hand);
    }
    assert_eq!(run.shuffles, 1);
}

#[test]
fn the_five_doctors_searching_only_the_graveyard_does_not_shuffle() {
    // CR 608.2d + CR 701.24a: electing not to search the library offers only the
    // graveyard Doctor, and "if you search your library this way" is false.
    let run = five_doctors(false, false);
    let [in_library, in_graveyard] = run.found;
    assert_eq!(run.elections, 1);
    assert_eq!(run.offered, vec![in_graveyard]);
    assert_eq!(run.runner.state().objects[&in_graveyard].zone, Zone::Hand);
    assert_eq!(run.runner.state().objects[&in_library].zone, Zone::Library);
    assert_eq!(run.shuffles, 0);
}

#[test]
fn the_five_doctors_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "The Five Doctors",
            &["Kicker"],
            &["Sorcery"],
            &[],
            THE_FIVE_DOCTORS
        ),
        Vec::<String>::new()
    );
}

const TREACHEROUS_LINK: &str = "Enchant creature\nAll damage that would be dealt to enchanted creature is dealt to its controller instead.";

/// Three players: P0's Treacherous Link enchants P1's 2/20 creature beside a
/// plain P1 creature; P2's 3/3 is the damage source. Returns the runner and
/// `[host, plain, aura, source]`.
fn treacherous_link_board() -> (GameRunner, [ObjectId; 4]) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P1, "Linked Bear", 2, 20).id();
    let plain = scenario.add_creature(P1, "Plain Bear", 2, 20).id();
    let aura = scenario
        .add_enchantment_from_oracle(P0, "Treacherous Link", TREACHEROUS_LINK)
        .with_subtypes(vec!["Aura"])
        .id();
    let source = scenario
        .add_creature(engine::types::player::PlayerId(2), "Damage Source", 3, 3)
        .id();
    let mut runner = scenario.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
    assert_eq!(
        runner.state().objects[&aura].attached_to,
        Some(engine::game::game_object::AttachTarget::Object(host))
    );
    (runner, [host, plain, aura, source])
}

fn deal(runner: &mut GameRunner, source: ObjectId, target: engine::types::ability::TargetRef) {
    use engine::types::ability::{Effect, QuantityExpr, ResolvedAbility, TargetFilter};
    let controller = runner.state().objects[&source].controller;
    let ability = ResolvedAbility::new(
        Effect::DealDamage {
            amount: QuantityExpr::Fixed { value: 3 },
            target: TargetFilter::Any,
            damage_source: None,
            excess: None,
        },
        vec![target],
        source,
        controller,
    );
    let mut events = Vec::new();
    engine::game::effects::deal_damage::resolve(runner.state_mut(), &ability, &mut events)
        .expect("the damage resolves");
}

/// Treacherous Link: damage that would be dealt to the enchanted creature is
/// dealt to that creature's controller instead (CR 614.9 + CR 109.4) — P1, not
/// the Aura's controller P0 nor the source's controller P2.
#[test]
fn treacherous_link_deals_the_enchanted_creatures_damage_to_its_controller() {
    use engine::types::ability::TargetRef;
    let (mut runner, [host, _, _, source]) = treacherous_link_board();
    let lives = |r: &GameRunner| {
        [
            r.life(P0),
            r.life(P1),
            r.life(engine::types::player::PlayerId(2)),
        ]
    };
    let before = lives(&runner);
    deal(&mut runner, source, TargetRef::Object(host));
    assert_eq!(runner.state().objects[&host].damage_marked, 0);
    assert_eq!(lives(&runner), [before[0], before[1] - 3, before[2]]);
}

/// Control: damage to P1's other creature and to P1 itself is dealt as usual.
#[test]
fn treacherous_link_leaves_other_damage_alone() {
    use engine::types::ability::TargetRef;
    let (mut runner, [_, plain, _, source]) = treacherous_link_board();
    let p1_life = runner.life(P1);
    deal(&mut runner, source, TargetRef::Object(plain));
    assert_eq!(runner.state().objects[&plain].damage_marked, 3);
    assert_eq!(runner.life(P1), p1_life);
    deal(&mut runner, source, TargetRef::Player(P1));
    assert_eq!(runner.life(P1), p1_life - 3);
}

/// The recipient is read when the damage is replaced: after P0 gains control
/// of the enchanted creature, its damage goes to P0 (CR 109.4).
#[test]
fn treacherous_link_follows_the_enchanted_creatures_current_controller() {
    use engine::types::ability::TargetRef;
    let (mut runner, [host, _, _, source]) = treacherous_link_board();
    runner
        .state_mut()
        .objects
        .get_mut(&host)
        .unwrap()
        .controller = P0;
    let (p0_life, p1_life) = (runner.life(P0), runner.life(P1));
    deal(&mut runner, source, TargetRef::Object(host));
    assert_eq!(runner.life(P0), p0_life - 3);
    assert_eq!(runner.life(P1), p1_life);
    assert_eq!(runner.state().objects[&host].damage_marked, 0);
}

#[test]
fn treacherous_link_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Treacherous Link",
            &[],
            &["Enchantment"],
            &["Aura"],
            TREACHEROUS_LINK
        ),
        Vec::<String>::new()
    );
}

const MARTYRDOM: &str = "Until end of turn, target creature you control gains \"{0}: The next 1 damage that would be dealt to target creature, planeswalker, or player this turn is dealt to this creature instead.\" Only you may activate this ability.";
/// The same grant without its closing sentence: the default CR 602.2 permission.
const MARTYRDOM_WITHOUT_ACTIVATOR: &str = "Until end of turn, target creature you control gains \"{0}: The next 1 damage that would be dealt to target creature, planeswalker, or player this turn is dealt to this creature instead.\"";

/// Three players: P0 casts `oracle` on its own 2/20 creature, then the creature
/// passes to P1's control. Returns the runner and `[creature, damage source]`.
fn martyrdom_board(oracle: &str) -> (GameRunner, [ObjectId; 2]) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let martyr = scenario.add_creature(P0, "Martyr Bear", 2, 20).id();
    let source = scenario
        .add_creature(engine::types::player::PlayerId(2), "Damage Source", 3, 3)
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Martyrdom", true, oracle)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::White, ManaCostShard::White],
            generic: 1,
        })
        .id();
    scenario.with_mana_pool(
        P0,
        [ManaType::White, ManaType::White, ManaType::Colorless]
            .into_iter()
            .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("Martyrdom is cast");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(martyr)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    assert_eq!(runner.state().objects[&spell].zone, Zone::Graveyard);
    let granted = runner.state().objects[&martyr].abilities.len();
    assert_eq!(granted, 1, "the creature has the granted ability");
    // CR 108.4 + CR 613.1b: the creature changes control after the grant.
    let obj = runner.state_mut().objects.get_mut(&martyr).unwrap();
    obj.controller = P1;
    obj.base_controller = Some(P1);
    (runner, [martyr, source])
}

/// Martyrdom: "Only you may activate this ability" is the spell's own text, so
/// its "you" is Martyrdom's controller (CR 109.5). The permission stays with P0
/// after P1 gains control of the creature (CR 602.2): P0 activates it and the
/// next 1 damage to P0 is dealt to the creature instead; P1 may not.
#[test]
fn martyrdom_keeps_the_granted_ability_for_its_caster_after_a_control_change() {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    let (mut runner, [martyr, source]) = martyrdom_board(MARTYRDOM);
    assert!(engine::game::casting::can_activate_ability_now(
        runner.state(),
        P0,
        martyr,
        0
    ));
    assert!(!engine::game::casting::can_activate_ability_now(
        runner.state(),
        P1,
        martyr,
        0
    ));
    runner
        .act(GameAction::ActivateAbility {
            source_id: martyr,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P0 activates the granted ability");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Player(P0)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    let life = runner.life(P0);
    deal(&mut runner, source, TargetRef::Player(P0));
    assert_eq!(runner.life(P0), life - 2, "1 of the 3 damage is redirected");
    assert_eq!(runner.state().objects[&martyr].damage_marked, 1);
}

/// Control case: without the closing sentence the granted ability follows the
/// creature's controller (CR 602.2) — P1 may activate it, P0 no longer may.
#[test]
fn a_grant_without_the_activator_sentence_follows_the_creatures_controller() {
    let (runner, [martyr, _]) = martyrdom_board(MARTYRDOM_WITHOUT_ACTIVATOR);
    assert!(!engine::game::casting::can_activate_ability_now(
        runner.state(),
        P0,
        martyr,
        0
    ));
    assert!(
        !engine::game::casting::object_permits_non_controller_activation(
            runner.state(),
            P0,
            &runner.state().objects[&martyr]
        )
    );
    let (runner, [martyr, _]) = martyrdom_board(MARTYRDOM);
    assert!(
        engine::game::casting::object_permits_non_controller_activation(
            runner.state(),
            P0,
            &runner.state().objects[&martyr]
        )
    );
}

#[test]
fn martyrdom_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes("Martyrdom", &[], &["Instant"], &[], MARTYRDOM),
        Vec::<String>::new()
    );
}

const KILL_SUIT_CULTIST: &str = "This creature attacks each combat if able.\n{B}, Sacrifice this creature: The next time damage would be dealt to target creature this turn, destroy that creature instead.";

/// Kill-Suit Cultist on P0's side, P2's "Victim" (2/5) and P1's "Bystander"
/// (2/5) as possible recipients, and P1's "Damage Source". P0 activates the
/// Cultist's ability targeting the Victim and the stack resolves.
fn kill_suit_board(victim_indestructible: bool) -> (GameRunner, [ObjectId; 4]) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let cultist = scenario
        .add_creature_from_oracle(P0, "Kill-Suit Cultist", 1, 1, KILL_SUIT_CULTIST)
        .id();
    let mut victim = scenario.add_creature(engine::types::player::PlayerId(2), "Victim", 2, 5);
    if victim_indestructible {
        victim.with_keyword(Keyword::Indestructible);
    }
    let victim = victim.id();
    let bystander = scenario.add_creature(P1, "Bystander", 2, 5).id();
    let source = scenario.add_creature(P1, "Damage Source", 3, 3).id();
    scenario.with_mana_pool(
        P0,
        vec![ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![])],
    );
    let mut runner = scenario.build();
    let index = runner.state().objects[&cultist]
        .abilities
        .iter()
        .position(|a| a.kind == engine::types::ability::AbilityKind::Activated)
        .expect("the Cultist has its activated ability");
    runner
        .act(GameAction::ActivateAbility {
            source_id: cultist,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P0 activates the Cultist");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(victim)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    assert_eq!(
        runner.state().objects[&cultist].zone,
        Zone::Graveyard,
        "the Cultist was sacrificed as a cost"
    );
    (runner, [cultist, victim, bystander, source])
}

/// Kill-Suit Cultist: the next damage to the target is replaced by its
/// destruction (CR 614.1a) — 3 damage to a 2/5 destroys it. Damage to another
/// creature is untouched.
#[test]
fn kill_suit_cultist_destroys_the_target_instead_of_damaging_it() {
    use engine::types::ability::TargetRef;
    let (mut runner, [_, victim, bystander, source]) = kill_suit_board(false);
    deal(&mut runner, source, TargetRef::Object(bystander));
    assert_eq!(runner.state().objects[&bystander].damage_marked, 3);
    assert_eq!(runner.state().objects[&bystander].zone, Zone::Battlefield);
    deal(&mut runner, source, TargetRef::Object(victim));
    assert_eq!(
        runner.state().objects[&victim].zone,
        Zone::Graveyard,
        "the damage is replaced by destroying the creature"
    );
}

/// The substitute replaces the damage rather than adding to it (CR 614.6): an
/// indestructible target survives the destruction and has no damage marked.
/// The shield is spent by that one event (CR 614.5): the next damage is dealt.
#[test]
fn kill_suit_cultist_replaces_the_damage_once() {
    use engine::types::ability::TargetRef;
    let (mut runner, [_, victim, _, source]) = kill_suit_board(true);
    deal(&mut runner, source, TargetRef::Object(victim));
    assert_eq!(runner.state().objects[&victim].zone, Zone::Battlefield);
    assert_eq!(
        runner.state().objects[&victim].damage_marked,
        0,
        "no damage was dealt"
    );
    deal(&mut runner, source, TargetRef::Object(victim));
    assert_eq!(runner.state().objects[&victim].damage_marked, 3);
}

#[test]
fn kill_suit_cultist_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Kill-Suit Cultist",
            &[],
            &["Creature"],
            &["Goblin", "Berserker"],
            KILL_SUIT_CULTIST
        ),
        Vec::<String>::new()
    );
}

const PYRAMIDS: &str = "{2}: Choose one —\n• Destroy target Aura attached to a land.\n• The next time target land would be destroyed this turn, remove all damage marked on it instead.";

/// Pyramids on P0's side and P2's "Victim Land" with 2 damage marked. P0
/// activates the second mode targeting the land and the stack resolves.
fn pyramids_board() -> (GameRunner, ObjectId) {
    use engine::types::ability::TargetRef;
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let pyramids = scenario
        .add_artifact_from_oracle(P0, "Pyramids", PYRAMIDS)
        .id();
    let land = scenario
        .add_land(engine::types::player::PlayerId(2), "Victim Land")
        .id();
    scenario.add_land(P1, "Other Land");
    scenario.with_mana_pool(
        P0,
        [ManaType::Colorless, ManaType::Colorless]
            .into_iter()
            .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&land)
        .unwrap()
        .damage_marked = 2;
    runner
        .act(GameAction::ActivateAbility {
            source_id: pyramids,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P0 activates Pyramids");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::AbilityModeChoice { .. } => GameAction::SelectModes { indices: vec![1] },
            WaitingFor::TargetSelection { .. } => GameAction::ChooseTarget {
                target: Some(TargetRef::Object(land)),
            },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    (runner, land)
}

fn destroy(runner: &mut GameRunner, target: ObjectId, cant_regenerate: bool) {
    use engine::types::ability::{Effect, ResolvedAbility, TargetFilter, TargetRef};
    let ability = ResolvedAbility::new(
        Effect::Destroy {
            target: TargetFilter::Any,
            cant_regenerate,
        },
        vec![TargetRef::Object(target)],
        target,
        P1,
    );
    let mut events = Vec::new();
    engine::game::effects::destroy::resolve(runner.state_mut(), &ability, &mut events)
        .expect("the destruction resolves");
}

/// Pyramids: the next destruction of the target land is replaced by removing
/// the damage marked on it (CR 614.1a); the shield is then spent (CR 614.5) and
/// the next destruction happens.
#[test]
fn pyramids_replaces_the_next_destruction_of_the_land() {
    let (mut runner, land) = pyramids_board();
    destroy(&mut runner, land, false);
    assert_eq!(runner.state().objects[&land].zone, Zone::Battlefield);
    assert_eq!(runner.state().objects[&land].damage_marked, 0);
    destroy(&mut runner, land, false);
    assert_eq!(runner.state().objects[&land].zone, Zone::Graveyard);
}

/// The shield is not regeneration (CR 701.19c): destruction that "can't be
/// regenerated" is still replaced.
#[test]
fn pyramids_is_not_stopped_by_cant_be_regenerated() {
    let (mut runner, land) = pyramids_board();
    destroy(&mut runner, land, true);
    assert_eq!(runner.state().objects[&land].zone, Zone::Battlefield);
    assert!(!runner.state().objects[&land].tapped, "it is not tapped");
}

#[test]
fn pyramids_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes("Pyramids", &[], &["Artifact"], &[], PYRAMIDS),
        Vec::<String>::new()
    );
}

const ALADDINS_LAMP: &str = "{X}, {T}: The next time you would draw a card this turn, instead look at the top X cards of your library, put all but one of them on the bottom of your library in a random order, then draw a card. X can't be 0.";

/// Aladdin's Lamp on P0's side with library (top first) A, B, C, D, E. P0
/// activates it with X = 3 and the stack resolves.
fn aladdins_lamp_board() -> (GameRunner, [ObjectId; 5]) {
    use engine::types::actions::GameAction;
    use engine::types::game_state::{CastPaymentMode, WaitingFor};
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let lamp = scenario
        .add_artifact_from_oracle(P0, "Aladdin's Lamp", ALADDINS_LAMP)
        .id();
    let mut cards = [ObjectId(0); 5];
    for (slot, name) in ["E", "D", "C", "B", "A"].into_iter().enumerate() {
        cards[4 - slot] = scenario.add_card_to_library_top(P0, name);
    }
    scenario.with_mana_pool(
        P0,
        [ManaType::Colorless; 3]
            .into_iter()
            .map(|t| ManaUnit::new(t, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: lamp,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("P0 activates the Lamp");
    for _ in 0..30 {
        let action = match &runner.state().waiting_for {
            WaitingFor::ChooseXValue { .. } => GameAction::ChooseX { value: 3 },
            WaitingFor::Priority { .. } if runner.state().stack.is_empty() => break,
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt {other:?}"),
        };
        runner.act(action).expect("accepted");
    }
    (runner, cards)
}

fn draw_one(runner: &mut GameRunner) {
    use engine::types::ability::{Effect, QuantityExpr, ResolvedAbility, TargetFilter, TargetRef};
    let ability = ResolvedAbility::new(
        Effect::Draw {
            count: QuantityExpr::Fixed { value: 1 },
            target: TargetFilter::Player,
        },
        vec![TargetRef::Player(P0)],
        ObjectId(0),
        P0,
    );
    let mut events = Vec::new();
    engine::game::effects::draw::resolve(runner.state_mut(), &ability, &mut events)
        .expect("the draw resolves");
}

/// Aladdin's Lamp: the next draw looks at the top X = 3 cards (CR 701.20e),
/// keeps the chosen one on top, puts the other two on the bottom (CR 401.4),
/// then draws it. The shield is spent (CR 614.5): the next draw is normal.
#[test]
fn aladdins_lamp_draws_the_chosen_card_of_the_top_x() {
    use engine::types::actions::GameAction;
    use engine::types::game_state::WaitingFor;
    let (mut runner, [a, b, c, d, e]) = aladdins_lamp_board();
    draw_one(&mut runner);
    let WaitingFor::DigChoice { cards, .. } = &runner.state().waiting_for else {
        panic!("expected the look, got {:?}", runner.state().waiting_for);
    };
    let mut seen = cards.clone();
    seen.sort();
    let mut top_three = vec![a, b, c];
    top_three.sort();
    assert_eq!(seen, top_three, "X = 3 cards are looked at");
    runner
        .act(GameAction::SelectCards { cards: vec![c] })
        .expect("P0 keeps C");
    for _ in 0..10 {
        match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => break,
            other => panic!("unexpected prompt {other:?}"),
        }
    }
    let state = runner.state();
    assert_eq!(state.objects[&c].zone, Zone::Hand, "the kept card is drawn");
    assert_eq!(state.objects[&a].zone, Zone::Library);
    assert_eq!(state.objects[&b].zone, Zone::Library);
    let library: Vec<ObjectId> = state.players[0].library.iter().copied().collect();
    assert_eq!(&library[..2], &[d, e], "D is now on top");
    let mut bottom = library[2..].to_vec();
    bottom.sort();
    let mut ab = vec![a, b];
    ab.sort();
    assert_eq!(bottom, ab, "A and B went to the bottom");
    draw_one(&mut runner);
    assert_eq!(runner.state().objects[&d].zone, Zone::Hand);
}

#[test]
fn aladdins_lamp_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes("Aladdin's Lamp", &[], &["Artifact"], &[], ALADDINS_LAMP),
        Vec::<String>::new()
    );
}

// ---------------------------------------------------------------------------
// Bewitching Leechcraft — "Enchanted creature has 'If this creature would
// untap during your untap step, remove a +1/+1 counter from it instead. If you
// do, untap it.' (Otherwise, it doesn't untap.)"
// ---------------------------------------------------------------------------

const BEWITCHING_LEECHCRAFT: &str = "Enchant creature\nWhen this Aura enters, tap enchanted creature.\nEnchanted creature has \"If this creature would untap during your untap step, remove a +1/+1 counter from it instead. If you do, untap it.\" (Otherwise, it doesn't untap.)";

/// Three players; P0 controls a tapped enchanted creature with `counters`
/// +1/+1 counters and a tapped bystander, then runs P0's untap step.
/// Returns (enchanted creature, bystander) after the untap step.
fn leechcraft_untap(counters: u32) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(3, 20);
    let host = sc.add_creature(P0, "Leeched Bear", 2, 2).id();
    let bystander = sc.add_creature(P0, "Free Bear", 2, 2).id();
    let aura = sc
        .add_enchantment_from_oracle(P1, "Bewitching Leechcraft", BEWITCHING_LEECHCRAFT)
        .with_subtypes(vec!["Aura"])
        .id();
    if counters > 0 {
        sc.with_counter(host, CounterType::Plus1Plus1, counters);
    }
    let mut runner = sc.build();
    engine::game::effects::attach::attach_to(runner.state_mut(), aura, host);
    {
        let st = runner.state_mut();
        st.objects.get_mut(&host).unwrap().tapped = true;
        st.objects.get_mut(&bystander).unwrap().tapped = true;
        st.active_player = P0;
        st.phase = Phase::Untap;
    }
    engine::game::layers::evaluate_layers(runner.state_mut());
    let mut events = Vec::new();
    engine::game::turns::execute_untap(runner.state_mut(), &mut events);
    (runner, host, bystander)
}

/// CR 614.6 + CR 614.5: one counter comes off and the creature untaps; the
/// untap the replacement performs is not replaced again, so only one counter
/// is removed.
#[test]
fn bewitching_leechcraft_trades_one_counter_for_the_untap() {
    let (runner, host, bystander) = leechcraft_untap(2);
    assert!(!runner.state().objects[&host].tapped);
    assert_eq!(plus_counters(&runner, host), 1);
    assert!(!runner.state().objects[&bystander].tapped);
}

/// CR 608.2c: with no +1/+1 counter to remove, it doesn't untap.
#[test]
fn bewitching_leechcraft_without_a_counter_keeps_it_tapped() {
    let (runner, host, bystander) = leechcraft_untap(0);
    assert!(runner.state().objects[&host].tapped);
    assert!(
        !runner.state().objects[&bystander].tapped,
        "a creature without the granted ability untaps normally"
    );
}

#[test]
fn bewitching_leechcraft_reads_without_gaps() {
    assert_eq!(
        gaps_with_subtypes(
            "Bewitching Leechcraft",
            &[],
            &["Enchantment"],
            &["Aura"],
            BEWITCHING_LEECHCRAFT
        ),
        Vec::<String>::new()
    );
}
