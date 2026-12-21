//! Cobertura (MEC, bloco mec13): cartas da fila jogadas pelo motor.

use engine::game::combat::AttackTarget;
use engine::game::effects::attach::attach_to_player;
use engine::game::scenario::{GameScenario, P0, P1};
use engine::types::ability::TargetFilter;
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

const CURSE_OF_SHAKEN_FAITH: &str = "Enchant player\nWhenever enchanted player casts a spell other than the first spell they cast each turn or copies a spell, this Aura deals 2 damage to them.";

/// P0's Curse of Shaken Faith enchants P1. On P1's turn P1 casts Shock at P0
/// and, when `copy_it`, holds priority and casts a copy spell on it. Returns
/// the life P1 lost to the Curse (Shock hits P0, never P1).
fn shaken_faith_damage(copy_it: bool) -> i32 {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let curse = sc
        .add_enchantment_from_oracle(P0, "Curse of Shaken Faith", CURSE_OF_SHAKEN_FAITH)
        .with_subtypes(vec!["Aura", "Curse"])
        .with_keyword(Keyword::Enchant(TargetFilter::Player))
        .id();
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let echo = sc
        .add_spell_to_hand_from_oracle(
            P1,
            "Echo Spell",
            true,
            "Copy target instant or sorcery spell.",
        )
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    attach_to_player(runner.state_mut(), curse, P1);
    runner.state_mut().active_player = P1;
    runner.state_mut().priority_player = P1;
    runner.state_mut().waiting_for = WaitingFor::Priority { player: P1 };
    let before = runner.life(P1);
    if copy_it {
        runner.cast(shock).target_player(P0).commit();
        runner.cast(echo).target_object(shock).resolve();
    } else {
        runner.cast(shock).target_player(P0).resolve();
    }
    before - runner.life(P1)
}

/// Control: Shock is P1's first spell this turn, so the Curse does nothing.
#[test]
fn curse_of_shaken_faith_ignores_the_first_spell() {
    assert_eq!(shaken_faith_damage(false), 0);
}

/// CR 603.2 + CR 707.10: the copy spell is P1's second spell (2 damage) and it
/// copies Shock (2 more damage, a copy isn't cast but the copy branch fires).
#[test]
fn curse_of_shaken_faith_punishes_the_second_spell_and_the_copy() {
    assert_eq!(shaken_faith_damage(true), 4);
}

const MOTIVATED_PONY: &str = "Whenever this creature attacks, attacking creatures get +1/+1 until end of turn. If a Food entered the battlefield under your control this turn, untap those creatures and they get an additional +2/+2 until end of turn.";

/// P0 attacks with Motivated Pony and a 2/2; when `food`, a Food entered under
/// P0's control earlier this turn. Returns the 2/2's power after the attack
/// trigger resolves and whether both attackers are untapped.
fn pony_attack(food: bool) -> (i32, bool) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let pony = sc
        .add_creature(P0, "Motivated Pony", 3, 3)
        .from_oracle_text_with_keywords(&["Trample", "Haste"], MOTIVATED_PONY)
        .id();
    let bear = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let snack = sc
        .add_spell_to_hand_from_oracle(P0, "Snack", false, "Create a Food token.")
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    if food {
        runner.cast(snack).resolve();
    }
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (pony, AttackTarget::Player(P1)),
            (bear, AttackTarget::Player(P1)),
        ])
        .expect("declara o ataque");
    for _ in 0..20 {
        if runner.state().stack.is_empty() {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("resolve o gatilho");
    }
    let state = runner.state();
    let power = state.objects[&bear].power.unwrap_or_default();
    let untapped = !state.objects[&pony].tapped && !state.objects[&bear].tapped;
    (power, untapped)
}

/// Control: no Food entered this turn, so only the +1/+1 applies and the
/// attackers stay tapped.
#[test]
fn motivated_pony_without_food_only_pumps() {
    assert_eq!(pony_attack(false), (3, false));
}

/// CR 611.2c: with a Food entered this turn, those attacking creatures untap
/// and get an additional +2/+2 (2/2 → 5/5).
#[test]
fn motivated_pony_with_food_untaps_and_pumps_again() {
    assert_eq!(pony_attack(true), (5, true));
}

const SMELTING_VAT: &str = "{1}, {T}, Sacrifice another artifact: Reveal the top eight cards of your library. Put up to two noncreature artifact cards with total mana value less than or equal to the sacrificed artifact's mana value from among them onto the battlefield and the rest on the bottom of your library in a random order.";

/// A noncreature artifact card of mana value `mv` on top of P0's library.
fn vat_library_artifact(sc: &mut GameScenario, name: &str, mv: u32) -> ObjectId {
    let mut card = sc.add_creature_to_library_top(P0, name, 0, 0);
    card.as_artifact().with_mana_cost(ManaCost::generic(mv));
    card.id()
}

/// P0 activates Smelting Vat, sacrificing a mana value 3 artifact, and tries
/// to keep the revealed artifacts `pick` names ("one", "two a", "two b",
/// "four"). Returns whether the keep was accepted and which of the four ended
/// on the battlefield.
fn smelting_vat_keep(pick: &[&str]) -> (bool, Vec<&'static str>) {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    for filler in ["Filler 1", "Filler 2", "Filler 3", "Filler 4"] {
        sc.add_card_to_library_top(P0, filler);
    }
    let named: Vec<(&'static str, ObjectId)> = vec![
        ("four", vat_library_artifact(&mut sc, "Relic Four", 4)),
        ("two b", vat_library_artifact(&mut sc, "Relic Two B", 2)),
        ("two a", vat_library_artifact(&mut sc, "Relic Two A", 2)),
        ("one", vat_library_artifact(&mut sc, "Relic One", 1)),
    ];
    let vat = sc
        .add_artifact_from_oracle(P0, "Smelting Vat", SMELTING_VAT)
        .with_mana_cost(ManaCost::generic(4))
        .id();
    let fodder = sc
        .add_artifact_from_oracle(P0, "Fodder Engine", "{T}: Add {C}.")
        .with_mana_cost(ManaCost::generic(3))
        .id();
    sc.with_mana_pool(
        P0,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = sc.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: vat,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa a Smelting Vat");
    for _ in 0..12 {
        match &runner.state().waiting_for {
            WaitingFor::DigChoice { .. } => break,
            WaitingFor::Priority { .. } if !runner.state().stack.is_empty() => {
                runner.act(GameAction::PassPriority).expect("resolve");
            }
            other => {
                let name = other.variant_name();
                runner
                    .act(GameAction::SelectCards {
                        cards: vec![fodder],
                    })
                    .unwrap_or_else(|e| panic!("escolhe o sacrifício em {name}: {e:?}"));
            }
        }
    }
    assert_eq!(
        runner.state().objects[&fodder].zone,
        Zone::Graveyard,
        "o artefato de valor 3 foi sacrificado"
    );
    let cards: Vec<ObjectId> = pick
        .iter()
        .map(|p| named.iter().find(|(n, _)| n == p).unwrap().1)
        .collect();
    let accepted = runner.act(GameAction::SelectCards { cards }).is_ok();
    let on_battlefield = named
        .iter()
        .filter(|(_, id)| runner.state().objects[id].zone == Zone::Battlefield)
        .map(|(n, _)| *n)
        .collect();
    (accepted, on_battlefield)
}

/// CR 202.3 + CR 608.2h: the budget is the sacrificed artifact's mana value
/// (3); mana values 1 + 2 fit and both enter the battlefield.
#[test]
fn smelting_vat_keeps_artifacts_within_the_sacrificed_value() {
    let (accepted, mut kept) = smelting_vat_keep(&["one", "two a"]);
    kept.sort();
    assert!(accepted);
    assert_eq!(kept, vec!["one", "two a"]);
}

/// Control: 2 + 2 exceeds the budget of 3, so the keep is refused and nothing
/// enters.
#[test]
fn smelting_vat_refuses_a_pair_over_the_budget() {
    assert_eq!(smelting_vat_keep(&["two a", "two b"]), (false, vec![]));
}

const EARTHSHAPE: &str = "Earthbend 3. Then each creature you control with power less than or equal to that land's power gains hexproof and indestructible until end of turn. You gain hexproof until end of turn.";

/// P0 casts Earthshape on a Forest with a 2/2 and a 5/5 on the battlefield.
/// Returns which of (land, 2/2, 5/5) are indestructible afterward.
fn earthshape_indestructible() -> [bool; 3] {
    let mut sc = GameScenario::new();
    sc.at_phase(Phase::PreCombatMain);
    sc.with_library_top(P0, &["Filler A", "Filler B"]);
    sc.with_library_top(P1, &["Filler C", "Filler D"]);
    let land = sc.add_land(P0, "Forest").id();
    let small = sc.add_creature(P0, "Grizzly Bears", 2, 2).id();
    let big = sc.add_creature(P0, "Craw Wurm", 5, 5).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P0, "Earthshape", true, EARTHSHAPE)
        .with_mana_cost(ManaCost::generic(0))
        .id();
    let mut runner = sc.build();
    runner.cast(spell).target_object(land).resolve();
    let state = runner.state();
    [land, small, big].map(|id| state.objects[&id].has_keyword(&Keyword::Indestructible))
}

/// CR 611.2c: the earthbent land is a 3/3, so it and the 2/2 (power ≤ 3) gain
/// indestructible; control: the 5/5 does not.
#[test]
fn earthshape_protects_creatures_up_to_the_lands_power() {
    assert_eq!(earthshape_indestructible(), [true, true, false]);
}
