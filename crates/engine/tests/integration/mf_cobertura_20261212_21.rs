//! Cartas da fila de cobertura do motor (rodada de 12/12/2026, 18h).
//!
//! - **Sphinx's Tutelage**: "If two nonland cards that share a color were
//!   milled this way, repeat this process." O gate do Grindstone só aceitava
//!   "two cards"; com "nonland" no meio a condição não era lida, o "repeat
//!   this process" ficava sem gate e virava lacuna. Agora a contagem por cor
//!   olha só as cartas não-terreno moídas nesta passada.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;

fn answer_prompts(runner: &mut GameRunner) {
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

fn gaps(name: &str, types: &[&str], oracle: &str) -> Vec<String> {
    let types: Vec<String> = types.iter().map(|t| t.to_string()).collect();
    let parsed = engine::parser::parse_oracle_text(oracle, name, &[], &types, &[]);
    let mut keywords = Vec::new();
    keywords.extend(parsed.extracted_keywords.iter().cloned());
    let face = engine::types::card::CardFace {
        name: name.to_string(),
        oracle_text: Some(oracle.to_string()),
        keywords,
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

const SPHINXS_TUTELAGE: &str = "Whenever you draw a card, target opponent mills two cards. If two nonland cards that share a color were milled this way, repeat this process.\n{5}{U}: Draw a card, then discard a card.";

const TUTELAGE_TRIGGER: &str = "Whenever you draw a card, target opponent mills two cards. If two nonland cards that share a color were milled this way, repeat this process.";

/// The Grindstone wording on the same trigger: every milled card counts.
const ANY_CARD_TRIGGER: &str = "Whenever you draw a card, target opponent mills two cards. If two cards that share a color were milled this way, repeat this process.";

/// A card in P1's library, top-to-bottom order given by the caller.
#[derive(Clone, Copy)]
enum Milled {
    Spell(ManaCostShard),
    /// A land that is the given color (Dryad Arbor shape).
    ColoredLand(ManaColor),
}

/// P0 draws once with `trigger` on the battlefield; P1's library is `library`
/// (top first). Returns how many cards P1 milled.
fn milled_after_draw(trigger: &str, library: &[Milled]) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_enchantment_from_oracle(P0, "Sphinx's Tutelage", trigger);
    let drawer = scenario
        .add_artifact_from_oracle(P0, "Drawer", "{0}: Draw a card.")
        .id();
    scenario.add_spell_to_library_top(P0, "P0 Card", false);
    for (idx, card) in library.iter().enumerate().rev() {
        match *card {
            Milled::Spell(shard) => {
                scenario
                    .add_spell_to_library_top(P1, &format!("Spell {idx}"), false)
                    .with_mana_cost(ManaCost::Cost {
                        generic: 1,
                        shards: vec![shard],
                    });
            }
            Milled::ColoredLand(color) => {
                scenario
                    .add_land_to_library_top(P1, &format!("Land {idx}"))
                    .with_color(vec![color]);
            }
        }
    }
    let mut runner = scenario.build();
    let before = runner.state().players[P1.0 as usize].library.len();
    activate_drawer(&mut runner, drawer);
    let after = runner.state().players[P1.0 as usize].library.len();
    before - after
}

fn activate_drawer(runner: &mut GameRunner, drawer: ObjectId) {
    runner.activate(drawer, 0).resolve();
    for _ in 0..6 {
        answer_prompts(runner);
        runner.advance_until_stack_empty();
        if runner.state().stack.is_empty() {
            break;
        }
    }
}

/// Repeats while the pair shares a color, stops on the first pair that doesn't.
#[test]
fn sphinxs_tutelage_repeats_on_shared_color_pairs() {
    use ManaCostShard::{Blue, Green};
    let library = [
        Milled::Spell(Blue),
        Milled::Spell(Blue),
        Milled::Spell(Blue),
        Milled::Spell(Green),
        Milled::Spell(Blue),
        Milled::Spell(Blue),
    ];
    // BB repeats, BG stops: four milled, the last two stay.
    assert_eq!(milled_after_draw(TUTELAGE_TRIGGER, &library), 4);
}

/// Control: a different-color first pair mills two and stops.
#[test]
fn sphinxs_tutelage_stops_when_the_pair_does_not_share_a_color() {
    use ManaCostShard::{Blue, Green};
    let library = [
        Milled::Spell(Blue),
        Milled::Spell(Green),
        Milled::Spell(Blue),
        Milled::Spell(Blue),
    ];
    assert_eq!(milled_after_draw(TUTELAGE_TRIGGER, &library), 2);
}

/// "Nonland" narrows the pair: a blue spell with a blue land does not repeat
/// for Tutelage, while the Grindstone wording (every card) does.
#[test]
fn sphinxs_tutelage_ignores_a_colored_land_in_the_pair() {
    let library = [
        Milled::Spell(ManaCostShard::Blue),
        Milled::ColoredLand(ManaColor::Blue),
        Milled::Spell(ManaCostShard::Blue),
        Milled::Spell(ManaCostShard::Green),
    ];
    assert_eq!(
        milled_after_draw(TUTELAGE_TRIGGER, &library),
        2,
        "the land is not a nonland card: one nonland blue card, no repeat"
    );
    assert_eq!(
        milled_after_draw(ANY_CARD_TRIGGER, &library),
        4,
        "control: counting every milled card, the blue land pairs and repeats"
    );
}

#[test]
fn sphinxs_tutelage_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Sphinx's Tutelage", &["Enchantment"], SPHINXS_TUTELAGE),
        Vec::<String>::new()
    );
}
