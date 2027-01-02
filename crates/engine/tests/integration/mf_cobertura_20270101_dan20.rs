//! Cartas que dependem de regras compartilhadas do motor: o que sobra de uma oferta recusada,
//! alvos ligados a outro alvo, custo por jogador encantado, landwalk do tipo escolhido.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card_type::Supertype;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, attack, blocked_combat, cast, colorless, copied, give, libraries, may_block,
    offered, play_until, pool, quiet, settle, tapped, target, target_player, to_attack, zone, P2,
};

/// CR 118.12a + CR 603.12: descartando, ela fica e destrói uma permanente de valor de mana até o do
/// card descartado; sem descartar, é sacrificada.
#[test]
fn argentum_masticore_destroys_by_the_discarded_card() {
    for discards in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let masticore = scenario.add_creature_from_oracle(P1, "Argentum Masticore", 5, 5, "First strike, protection from multicolored\nAt the beginning of your upkeep, sacrifice this creature unless you discard a card. When you discard a card this way, destroy target nonland permanent an opponent controls with mana value less than or equal to the mana value of the discarded card.").id();
        let fodder = scenario
            .add_spell_to_hand(P1, "Costly Word", true)
            .with_mana_cost(ManaCost::generic(3))
            .id();
        let cheap = scenario
            .add_creature(P0, "Cheap Bear", 2, 2)
            .with_mana_cost(ManaCost::generic(3))
            .id();
        let dear = scenario
            .add_creature(P2, "Dear Bear", 2, 2)
            .with_mana_cost(ManaCost::generic(4))
            .id();
        let mut runner = scenario.build();
        play_until(&mut runner, at(P1, Phase::Draw), |runner| {
            match &runner.state().waiting_for {
                WaitingFor::OptionalEffectChoice { .. } => {
                    Some(GameAction::DecideOptionalEffect { accept: discards })
                }
                WaitingFor::DiscardChoice { .. } => Some(GameAction::SelectCards {
                    cards: vec![fodder],
                }),
                WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                    assert!(offered(runner, |a| *a == target(dear)).is_none());
                    Some(target(cheap))
                }
                _ => None,
            }
        });
        assert_eq!(zone(&runner, masticore) == Zone::Battlefield, discards);
        assert_eq!(zone(&runner, fodder) == Zone::Graveyard, discards);
        assert_eq!(zone(&runner, cheap) == Zone::Graveyard, discards);
        assert_eq!(zone(&runner, dear), Zone::Battlefield);
    }
}

/// CR 305.1 + CR 101.4: terrenos não entram; na manutenção, quem aceitar sacrifica dois terrenos
/// ou toma 5 de dano, e só então o encantamento é destruído.
#[test]
fn worms_of_the_earth_ends_by_lands_or_by_blood() {
    for (who, branch) in [(None, 0), (Some(P1), 0), (Some(P2), 1)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let worms = scenario.add_enchantment_from_oracle(P0, "Worms of the Earth", "Players can't play lands.\nLands can't enter the battlefield.\nAt the beginning of each upkeep, any player may sacrifice two lands of their choice or have this enchantment deal 5 damage to that player. If a player does either, destroy this enchantment.").id();
        let card = scenario.add_land_to_hand(P0, "Plain Field").id();
        let lands: Vec<ObjectId> = (0..3)
            .map(|_| scenario.add_basic_land(P1, ManaColor::Green))
            .collect();
        let mut runner = scenario.build();
        assert!(offered(
            &runner,
            |a| matches!(a, GameAction::PlayLand { object_id, .. } if *object_id == card)
        )
        .is_none());
        let mut choices = vec![];
        play_until(&mut runner, at(P1, Phase::Draw), |runner| {
            match &runner.state().waiting_for {
                WaitingFor::OptionalEffectChoice { player, .. }
                | WaitingFor::OpponentMayChoice { player, .. } => {
                    Some(GameAction::DecideOptionalEffect {
                        accept: Some(*player) == who,
                    })
                }
                WaitingFor::ChooseOneOfBranch { player, .. } => {
                    choices.push(*player);
                    Some(GameAction::ChooseBranch { index: branch })
                }
                WaitingFor::EffectZoneChoice { player, .. } => {
                    assert_eq!(*player, P1);
                    Some(GameAction::SelectCards {
                        cards: lands[..2].to_vec(),
                    })
                }
                _ => None,
            }
        });
        assert_eq!(choices, who.into_iter().collect::<Vec<_>>());
        assert_eq!(zone(&runner, worms) == Zone::Graveyard, who.is_some());
        let kept = lands
            .iter()
            .filter(|id| zone(&runner, **id) == Zone::Battlefield)
            .count();
        assert_eq!(kept, if who == Some(P1) { 1 } else { 3 });
        assert_eq!(runner.life(P2), if who == Some(P2) { 15 } else { 20 });
        assert_eq!((runner.life(P0), runner.life(P1)), (20, 20));
    }
}

/// CR 603.2c: cada card que um oponente fez você descartar volta; os que você descartou não.
#[test]
fn pure_intentions_returns_what_an_opponent_made_you_discard() {
    for forced in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let vow = scenario.add_spell_to_hand_from_oracle(P0, "Pure Intentions", true, "Whenever a spell or ability an opponent controls causes you to discard cards this turn, return those cards from your graveyard to your hand.\nWhen a spell or ability an opponent controls causes you to discard this card, return this card from your graveyard to your hand at the beginning of the next end step.").id();
        let held = ["Held Card", "Kept Card"].map(|name| scenario.add_card_to_hand(P0, name));
        let caster = if forced { P1 } else { P0 };
        let rot = scenario
            .add_spell_to_hand_from_oracle(
                caster,
                "Mind Rot",
                true,
                "Target player discards two cards.",
            )
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, vow);
        settle(&mut runner, |_| None);
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == caster,
            |_| None,
        );
        cast(&mut runner, rot);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target_player(P0)),
            WaitingFor::DiscardChoice { .. } => Some(GameAction::SelectCards {
                cards: held.to_vec(),
            }),
            WaitingFor::OrderTriggers { triggers, .. } => Some(GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            }),
            _ => None,
        });
        let end = if forced { Zone::Hand } else { Zone::Graveyard };
        for card in held {
            assert_eq!(zone(&runner, card), end);
        }
    }
}

/// CR 601.2c + CR 502.3: a criatura que a muralha bloqueou recebe tantos marcadores quanto o
/// poder dela e só volta a desvirar quando o último sai.
#[test]
fn glyph_of_delusion_holds_what_the_wall_blocked() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let attackers = [
        scenario.add_vanilla(P0, 2, 9),
        scenario.add_vanilla(P0, 1, 9),
    ];
    let wall = scenario
        .add_creature(P1, "Plain Wall", 0, 9)
        .with_subtypes(vec!["Wall"])
        .id();
    let glyph = scenario.add_spell_to_hand_from_oracle(P1, "Glyph of Delusion", true, "Put X glyph counters on target creature that target Wall blocked this turn, where X is the power of that blocked creature. The creature gains \"This creature doesn't untap during your untap step if it has a glyph counter on it\" and \"At the beginning of your upkeep, remove a glyph counter from this creature.\"").id();
    let mut runner = scenario.build();
    blocked_combat(&mut runner, &attackers, vec![(wall, attackers[0])]);
    play_until(
        &mut runner,
        |runner| quiet(runner) && runner.state().priority_player == P1,
        |_| None,
    );
    cast(&mut runner, glyph);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => {
            if offered(runner, |a| *a == target(wall)).is_some() {
                return Some(target(wall));
            }
            assert!(offered(runner, |a| *a == target(attackers[1])).is_none());
            Some(target(attackers[0]))
        }
        _ => None,
    });
    let glyphs = |runner: &GameRunner| {
        runner.state().objects[&attackers[0]]
            .counters
            .get(&CounterType::Generic("glyph".to_string()))
            .copied()
            .unwrap_or(0)
    };
    assert_eq!(glyphs(&runner), 2);
    for (left, held) in [(1, true), (0, true), (0, false)] {
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
        assert_eq!(glyphs(&runner), left);
        assert_eq!(tapped(&runner, attackers[0]), held);
        assert!(!tapped(&runner, attackers[1]));
    }
}

/// CR 702.14c: só não pode ser bloqueada se o defensor tem um terreno da neve do tipo dito; e a
/// criatura volta para a mão no fim do turno.
#[test]
fn barbarian_guides_walks_through_snow_lands_of_the_chosen_type() {
    for (said, snow, blockable) in [
        ("Forest", true, false),
        ("Forest", false, true),
        ("Island", true, true),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let guides = scenario.add_creature_from_oracle(P0, "Barbarian Guides", 1, 2, "{2}{R}, {T}: Choose a land type. Target creature you control gains snow landwalk of the chosen type until end of turn. Return that creature to its owner's hand at the beginning of the next end step.").id();
        let walker = scenario.add_vanilla(P0, 2, 2);
        let guard = scenario.add_vanilla(P1, 2, 2);
        let land = scenario.add_basic_land(P1, ManaColor::Green);
        let mut runner = scenario.build();
        if snow {
            let land = runner.state_mut().objects.get_mut(&land).unwrap();
            land.card_types.supertypes.push(Supertype::Snow);
            land.base_card_types = land.card_types.clone();
        }
        give(&mut runner, P0, pool(ManaType::Red, 3));
        assert!(activate(&mut runner, guides, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(walker)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: said.to_string(),
            }),
            _ => None,
        });
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(walker, AttackTarget::Player(P1))]);
        assert_eq!(
            may_block(&mut runner, vec![(guard, walker)]),
            blockable,
            "{said} {snow}"
        );
        play_until(&mut runner, at(P1, Phase::Upkeep), |_| None);
        assert_eq!(zone(&runner, walker), Zone::Hand);
    }
}

/// CR 702.14a: o tipo escolhido ao entrar vale para a criatura encantada.
#[test]
fn travelers_cloak_walks_the_type_chosen_as_it_entered() {
    for (said, blockable) in [("Forest", false), ("Island", true)] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        let cloak = scenario.add_spell_to_hand_from_oracle(P0, "Traveler's Cloak", false, "Enchant creature\nAs this Aura enters, choose a land type.\nWhen this Aura enters, draw a card.\nEnchanted creature has landwalk of the chosen type.").as_enchantment().with_subtypes(vec!["Aura"]).id();
        let walker = scenario.add_vanilla(P0, 2, 2);
        let guard = scenario.add_vanilla(P1, 2, 2);
        scenario.add_basic_land(P1, ManaColor::Green);
        let mut runner = scenario.build();
        cast(&mut runner, cloak);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(walker)),
            WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
                choice: said.to_string(),
            }),
            _ => None,
        });
        to_attack(&mut runner, P0);
        attack(&mut runner, vec![(walker, AttackTarget::Player(P1))]);
        assert_eq!(
            may_block(&mut runner, vec![(guard, walker)]),
            blockable,
            "{said}"
        );
    }
}

/// CR 608.2k: só anula a mágica com o nome do card posto no cemitério como custo.
#[test]
fn jesters_scepter_counters_only_the_spent_name() {
    for same in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        for name in [
            "Buried Word",
            "Spoken Word",
            "Filler A",
            "Filler B",
            "Filler C",
        ] {
            scenario.add_card_to_library_top(P1, name);
        }
        let scepter = scenario
            .add_artifact_to_hand_from_oracle(P0, "Jester's Scepter", "When this artifact enters, exile the top five cards of target player's library face down. You may look at those cards for as long as they remain exiled.\n{2}, {T}, Put a card exiled with this artifact into its owner's graveyard: Counter target spell if it has the same name as that card.")
            .id();
        let word = scenario
            .add_spell_to_hand_from_oracle(P1, "Spoken Word", true, "You gain 1 life.")
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, scepter);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. } => {
                Some(target_player(P1))
            }
            _ => None,
        });
        let spent = runner
            .state()
            .exile
            .iter()
            .copied()
            .find(|id| (runner.state().objects[id].name == "Spoken Word") == same)
            .expect("exiled");
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == P1,
            |_| None,
        );
        cast(&mut runner, word);
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
            |_| None,
        );
        give(&mut runner, P0, colorless(2));
        assert!(activate(&mut runner, scepter, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::PayCost { .. } => Some(GameAction::SelectCards { cards: vec![spent] }),
            WaitingFor::TargetSelection { .. } => Some(target(word)),
            _ => None,
        });
        assert_eq!(zone(&runner, spent), Zone::Graveyard);
        assert_eq!(runner.life(P1), if same { 20 } else { 21 });
    }
}

/// CR 603.4 + CR 701.21a: um artefato destruído oferece a compra; um sacrificado, não.
#[test]
fn urzas_miter_ignores_sacrificed_artifacts() {
    for sacrificed in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        libraries(&mut scenario, &[P0, P1, P2]);
        scenario.add_artifact_from_oracle(P0, "Urza's Miter", "Whenever an artifact you control is put into a graveyard from the battlefield, if it wasn't sacrificed, you may pay {3}. If you do, draw a card.");
        let trinket = scenario
            .add_artifact_from_oracle(
                P0,
                "Trinket",
                "{0}, Sacrifice this artifact: You gain 1 life.",
            )
            .id();
        let smash = scenario
            .add_spell_to_hand_from_oracle(P0, "Smash", true, "Destroy target artifact.")
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(3));
        if sacrificed {
            assert!(activate(&mut runner, trinket, 0));
        } else {
            cast(&mut runner, smash);
        }
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target(trinket)),
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        });
        assert_eq!(zone(&runner, trinket), Zone::Graveyard);
        let hand = runner.state().players[0].hand.len();
        assert_eq!(hand, usize::from(sacrificed) + usize::from(!sacrificed));
        assert_eq!(
            runner.state().players[0].mana_pool.total(),
            if sacrificed { 3 } else { 0 }
        );
    }
}

/// CR 303.4 + CR 601.2f: a taxa e o gatilho só valem para o jogador encantado e o nome dito.
#[test]
fn curse_of_silence_taxes_and_hears_the_enchanted_player() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    let curse = scenario.add_spell_to_hand_from_oracle(P0, "Curse of Silence", false, "Enchant player\nAs this Aura enters, choose a card name.\nSpells with the chosen name enchanted player casts cost {2} more to cast.\nWhenever enchanted player casts a spell with the chosen name, you may sacrifice this Aura. If you do, draw a card.").as_enchantment().with_subtypes(vec!["Aura"]).id();
    let words: Vec<ObjectId> = [P1, P2]
        .into_iter()
        .map(|player| {
            scenario
                .add_spell_to_hand_from_oracle(player, "Spoken Word", true, "You gain 1 life.")
                .with_mana_cost(ManaCost::generic(1))
                .id()
        })
        .collect();
    let mut runner = scenario.build();
    runner.state_mut().all_card_names =
        std::sync::Arc::from(["Spoken Word".to_string(), "Other Word".to_string()]);
    cast(&mut runner, curse);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::NamedChoice { .. } => Some(GameAction::ChooseOption {
            choice: "Spoken Word".to_string(),
        }),
        WaitingFor::TargetSelection { .. } => Some(target_player(P1)),
        _ => None,
    });
    assert_eq!(zone(&runner, curse), Zone::Battlefield);
    for (player, word, cost) in [(P2, words[1], 1), (P1, words[0], 3)] {
        play_until(
            &mut runner,
            |runner| quiet(runner) && runner.state().priority_player == player,
            |_| None,
        );
        give(&mut runner, player, colorless(3));
        let hand = runner.state().players[0].hand.len();
        cast(&mut runner, word);
        let left = runner.state().players[player.0 as usize].mana_pool.total();
        assert_eq!(left, 3 - cost, "{player:?}");
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::OptionalEffectChoice { .. } => {
                Some(GameAction::DecideOptionalEffect { accept: true })
            }
            _ => None,
        });
        let heard = player == P1;
        assert_eq!(
            runner.state().players[0].hand.len() - hand,
            usize::from(heard)
        );
        assert_eq!(zone(&runner, curse) == Zone::Graveyard, heard);
    }
}
