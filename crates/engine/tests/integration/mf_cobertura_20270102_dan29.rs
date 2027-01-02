//! Quatorze cartas antigas lidas por inteiro: custos pagos do cemitério ou pelo encantado, mana
//! só para manutenção cumulativa, pares de gêmeos, números lembrados e escolhas dos oponentes.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::ChosenAttribute;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, ManaChoice, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::{Keyword, ProtectionTarget};
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

use super::mf_cobertura_20270101_dan19::{
    activate, at, attack, cast, colorless, give, libraries, offered, play_until, pool, settle,
    tapped, target, target_player, to_attack, zone, P2,
};

fn game() -> GameScenario {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    libraries(&mut scenario, &[P0, P1, P2]);
    scenario
}

fn cost(generic: u32, shards: Vec<ManaCostShard>) -> ManaCost {
    ManaCost::Cost { shards, generic }
}

fn stats(runner: &GameRunner, id: ObjectId) -> (Option<i32>, Option<i32>) {
    let object = &runner.state().objects[&id];
    (object.power, object.toughness)
}

fn castable(runner: &GameRunner, id: ObjectId) -> bool {
    offered(
        runner,
        |action| matches!(action, GameAction::CastSpell { object_id, .. } if *object_id == id),
    )
    .is_some()
}

const WORLDHEART_PHOENIX: &str = "Flying\nYou may cast this card from your graveyard by paying {W}{U}{B}{R}{G} rather than paying its mana cost. If you do, it enters with two +1/+1 counters on it.";

/// CR 702.138a + CR 702.138c: do cemitério só pelas cinco cores, e só assim vem com os marcadores.
#[test]
fn worldheart_phoenix_rises_for_five_colors() {
    for from_graveyard in [true, false] {
        let mut scenario = game();
        let phoenix = if from_graveyard {
            scenario
                .add_creature_to_graveyard(P0, "Worldheart Phoenix", 2, 2)
                .from_oracle_text_with_keywords(&["flying"], WORLDHEART_PHOENIX)
                .with_mana_cost(cost(3, vec![ManaCostShard::Red]))
                .id()
        } else {
            scenario
                .add_creature_to_hand_from_oracle(
                    P0,
                    "Worldheart Phoenix",
                    2,
                    2,
                    WORLDHEART_PHOENIX,
                )
                .with_mana_cost(cost(3, vec![ManaCostShard::Red]))
                .id()
        };
        let mut runner = scenario.build();
        give(&mut runner, P0, pool(ManaType::Red, 4));
        assert_eq!(castable(&runner, phoenix), !from_graveyard, "{{3}}{{R}}");
        if from_graveyard {
            for color in [
                ManaType::White,
                ManaType::Blue,
                ManaType::Black,
                ManaType::Green,
            ] {
                give(&mut runner, P0, pool(color, 1));
            }
        }
        cast(&mut runner, phoenix);
        settle(&mut runner, |_| None);
        assert_eq!(zone(&runner, phoenix), Zone::Battlefield);
        let size = if from_graveyard { 4 } else { 2 };
        assert_eq!(stats(&runner, phoenix), (Some(size), Some(size)));
    }
}

const DANIELS: &str = "When Daniels enters, return target creature card from your graveyard to your hand.\n{2}, Put this card from your graveyard on the bottom of your library: You gain 2 life.";

/// CR 113.6m: a habilidade só funciona no cemitério, e a carta vai para o fundo como custo.
#[test]
fn daniels_goes_under_the_library_from_the_graveyard_only() {
    for buried in [true, false] {
        let mut scenario = game();
        let daniels = if buried {
            scenario
                .add_creature_to_graveyard(P0, "Daniels, Temporal Agent", 3, 1)
                .from_oracle_text(DANIELS)
                .id()
        } else {
            scenario
                .add_creature_from_oracle(P0, "Daniels, Temporal Agent", 3, 1, DANIELS)
                .id()
        };
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(2));
        let life = runner.life(P0);
        assert_eq!(activate(&mut runner, daniels, 0), buried);
        if buried {
            assert_eq!(
                runner.state().players[0].library.last(),
                Some(&daniels),
                "é o custo: já está no fundo"
            );
            settle(&mut runner, |_| None);
            assert_eq!(runner.life(P0), life + 2);
        }
    }
}

const MERSEINE: &str = "Enchant creature\nThis Aura enters with three net counters on it.\nEnchanted creature doesn't untap during its controller's untap step if this Aura has a net counter on it.\nPay enchanted creature's mana cost: Remove a net counter from this Aura. Only the controller of the enchanted creature may activate this ability.";

fn nets(runner: &GameRunner, aura: ObjectId) -> u32 {
    runner.state().objects[&aura].counters.values().sum()
}

/// CR 602.2 + CR 118.6: só quem controla a criatura ativa, pagando o custo de mana dela; sem
/// custo de mana, ninguém consegue pagar.
#[test]
fn merseine_is_cut_at_the_price_of_its_creature() {
    for printed in [true, false] {
        let mut scenario = game();
        let aura = scenario
            .add_spell_to_hand(P0, "Merseine", false)
            .as_enchantment()
            .with_subtypes(vec!["Aura"])
            .from_oracle_text_with_keywords(&["enchant"], MERSEINE)
            .with_mana_cost(cost(0, vec![]))
            .id();
        let mut caught = scenario.add_creature(P1, "Quiet Bear", 2, 2);
        if printed {
            caught.with_mana_cost(cost(1, vec![ManaCostShard::Green]));
        } else {
            caught.with_mana_cost(ManaCost::NoCost);
        }
        let caught = caught.id();
        let mut runner = scenario.build();
        runner.state_mut().objects.get_mut(&caught).unwrap().tapped = true;
        cast(&mut runner, aura);
        settle(&mut runner, |runner| {
            matches!(
                runner.state().waiting_for,
                WaitingFor::TargetSelection { .. }
            )
            .then(|| target(caught))
        });
        assert_eq!(nets(&runner, aura), 3);
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        assert!(tapped(&runner, caught), "a rede segura");
        for player in [P0, P1, P2] {
            give(&mut runner, player, pool(ManaType::Green, 1));
            give(&mut runner, player, colorless(1));
        }
        for (player, may) in [(P1, printed), (P2, false), (P0, false)] {
            play_until(
                &mut runner,
                |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player: p } if p == player),
                |_| None,
            );
            let mut copy = GameRunner::from_state(runner.state().clone());
            assert_eq!(activate(&mut copy, aura, 0), may, "{player:?}, {printed}");
            if may {
                settle(&mut copy, |_| None);
                assert_eq!(nets(&copy, aura), 2);
                assert_eq!(
                    copy.state().players[1].mana_pool.total(),
                    0,
                    "pagou {{1}}{{G}}"
                );
            }
        }
    }
}

const ADARKAR_UNICORN: &str =
    "{T}: Add {U} or {C}{U}. Spend this mana only to pay cumulative upkeep costs.";

/// CR 106.6 + CR 702.24a: a mana não conjura nada, mas paga a manutenção cumulativa.
#[test]
fn adarkar_unicorn_pays_only_cumulative_upkeep() {
    let mut scenario = game();
    let unicorn = scenario
        .add_creature_from_oracle(P0, "Adarkar Unicorn", 2, 2, ADARKAR_UNICORN)
        .id();
    let ice = scenario
        .add_enchantment_from_oracle(P0, "Old Ice", "Cumulative upkeep {1}{U}")
        .id();
    let word = scenario
        .add_spell_to_hand_from_oracle(P0, "Cheap Word", true, "You gain 1 life.")
        .with_mana_cost(cost(0, vec![ManaCostShard::Blue]))
        .id();
    let mut runner = scenario.build();
    let choices = runner.state().objects[&unicorn].abilities.len();
    assert_eq!(choices, 2, "{{U}} ou {{C}}{{U}}");
    assert!(!castable(&runner, word));
    let mut paid = 0;
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    play_until(
        &mut runner,
        at(P0, Phase::PreCombatMain),
        |runner| match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P0);
                paid += 1;
                Some(GameAction::PayUnlessCost { pay: true })
            }
            _ => None,
        },
    );
    assert_eq!(paid, 1);
    assert_eq!(zone(&runner, ice), Zone::Battlefield);
    assert!(tapped(&runner, unicorn));
}

const DEAD_RINGERS: &str = "Destroy two target nonblack creatures unless either one is a color the other isn't. They can't be regenerated.";

/// CR 105.2: destrói o par só se as duas têm exatamente as mesmas cores.
#[test]
fn dead_ringers_kills_only_a_matching_pair() {
    use ManaColor::{Green, Red};
    for (one, other, dies) in [
        (vec![Red], vec![Red], true),
        (vec![], vec![], true),
        (vec![Red, Green], vec![Green, Red], true),
        (vec![Red], vec![Red, Green], false),
        (vec![Red], vec![Green], false),
    ] {
        let mut scenario = game();
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Dead Ringers", false, DEAD_RINGERS)
            .id();
        let pair = [(P1, one.clone()), (P2, other.clone())].map(|(player, colors)| {
            scenario
                .add_creature(player, "Quiet Twin", 2, 2)
                .with_color(colors)
                .id()
        });
        let black = scenario
            .add_creature(P1, "Dark Twin", 2, 2)
            .with_color(vec![ManaColor::Black])
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, spell);
        let mut aimed = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => {
                assert!(offered(runner, |action| *action == target(black)).is_none());
                aimed += 1;
                Some(target(pair[aimed - 1]))
            }
            _ => None,
        });
        assert_eq!(aimed, 2);
        for twin in pair {
            let gone = zone(&runner, twin) == Zone::Graveyard;
            assert_eq!(gone, dies, "{one:?} e {other:?}");
        }
    }
}

const SHAPESHIFTER: &str = "As this creature enters, choose a number between 0 and 7.\nAt the beginning of your upkeep, you may choose a number between 0 and 7.\nShapeshifter's power is equal to the last chosen number and its toughness is equal to 7 minus that number.";

/// CR 607.2d: vale o último número escolhido, e recusar mantém o anterior.
#[test]
fn shapeshifter_follows_the_last_number() {
    for again in [Some("2"), None] {
        let mut scenario = game();
        let shifter = scenario
            .add_creature_to_hand_from_oracle(P0, "Shapeshifter", 0, 0, SHAPESHIFTER)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, shifter);
        let pick = |number: &str| {
            Some(GameAction::ChooseOption {
                choice: number.to_string(),
            })
        };
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { options, .. } => {
                assert_eq!(options.len(), 8);
                pick("5")
            }
            _ => None,
        });
        assert_eq!(stats(&runner, shifter), (Some(5), Some(2)));
        play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
        play_until(
            &mut runner,
            at(P0, Phase::PreCombatMain),
            |runner| match &runner.state().waiting_for {
                WaitingFor::OptionalEffectChoice { .. } => Some(GameAction::DecideOptionalEffect {
                    accept: again.is_some(),
                }),
                WaitingFor::NamedChoice { .. } => pick(again.expect("recusou")),
                _ => None,
            },
        );
        let wanted = if again.is_some() { (2, 5) } else { (5, 2) };
        assert_eq!(stats(&runner, shifter), (Some(wanted.0), Some(wanted.1)));
    }
}

const WOOD_ELEMENTAL: &str = "As this creature enters, sacrifice any number of untapped Forests.\nWood Elemental's power and toughness are each equal to the number of Forests sacrificed as it entered.";

/// CR 614.1c + CR 607.2d: só as Florestas desviradas de quem a controla; o tamanho fica guardado.
#[test]
fn wood_elemental_is_as_big_as_the_forests_it_ate() {
    for eaten in [0usize, 2] {
        let mut scenario = game();
        let elemental = scenario
            .add_creature_to_hand_from_oracle(P0, "Wood Elemental", 0, 0, WOOD_ELEMENTAL)
            .id();
        let forests: Vec<_> = (0..4)
            .map(|_| scenario.add_basic_land(P0, ManaColor::Green))
            .collect();
        let others = [
            scenario.add_basic_land(P0, ManaColor::Red),
            scenario.add_basic_land(P1, ManaColor::Green),
        ];
        let mut runner = scenario.build();
        runner
            .state_mut()
            .objects
            .get_mut(&forests[3])
            .unwrap()
            .tapped = true;
        cast(&mut runner, elemental);
        let mut offers = vec![];
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::EffectZoneChoice { cards, .. } => {
                offers = cards.clone();
                Some(GameAction::SelectCards {
                    cards: forests[..eaten].to_vec(),
                })
            }
            _ => None,
        });
        offers.sort();
        assert_eq!(offers, forests[..3].to_vec());
        for (index, forest) in forests.iter().enumerate() {
            assert_eq!(zone(&runner, *forest) == Zone::Graveyard, index < eaten);
        }
        for land in others {
            assert_eq!(zone(&runner, land), Zone::Battlefield);
        }
        if eaten == 0 {
            assert_eq!(zone(&runner, elemental), Zone::Graveyard, "0/0");
        } else {
            assert_eq!(stats(&runner, elemental), (Some(2), Some(2)));
            assert!(runner.state().objects[&elemental]
                .chosen_attributes
                .contains(&ChosenAttribute::Number(2)));
        }
    }
}

const TAINTED_SPECTER: &str = "Flying\n{1}{B}{B}, {T}: Target player discards a card unless they put a card from their hand on top of their library. If that player discards a card this way, this creature deals 1 damage to each creature and each player. Activate only as a sorcery.";

/// CR 118.12a: o alvo escolhe entre devolver uma carta ao topo e descartar; só o descarte causa o
/// dano, e uma mão vazia não descarta nada.
#[test]
fn tainted_specter_hurts_everyone_only_when_a_card_is_discarded() {
    for (cards, returns) in [(2, true), (2, false), (0, false)] {
        let mut scenario = game();
        let specter = scenario
            .add_creature_from_oracle(P0, "Tainted Specter", 2, 2, TAINTED_SPECTER)
            .id();
        let bystander = scenario.add_vanilla(P2, 2, 2);
        for index in 0..cards {
            scenario.add_card_to_hand(P1, &format!("Held Card {index}"));
        }
        let mut runner = scenario.build();
        give(&mut runner, P0, pool(ManaType::Black, 3));
        let library = runner.state().players[1].library.len();
        assert!(activate(&mut runner, specter, 0));
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => Some(target_player(P1)),
            WaitingFor::UnlessPayment { player, .. } => {
                assert_eq!(*player, P1);
                Some(GameAction::PayUnlessCost { pay: returns })
            }
            WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
                cards: vec![choices[0]],
            }),
            WaitingFor::DiscardChoice { cards, .. } => Some(GameAction::SelectCards {
                cards: vec![cards[0]],
            }),
            _ => None,
        });
        let discarded = cards > 0 && !returns;
        let target = &runner.state().players[1];
        assert_eq!(target.hand.len(), usize::from(cards > 0));
        assert_eq!(target.library.len(), library + usize::from(returns));
        let hurt = u32::from(discarded);
        for id in [specter, bystander] {
            assert_eq!(runner.state().objects[&id].damage_marked, hurt);
        }
        for player in [P0, P1, P2] {
            assert_eq!(runner.life(player), 20 - hurt as i32, "{cards} {returns}");
        }
    }
}

const DEVELOPMENT: &str = "Create a 3/1 red Elemental creature token unless any opponent has you draw a card. Repeat this process two more times.";

/// CR 118.12a + CR 101.4: a cada uma das três vezes, qualquer oponente pode dar a carta no lugar
/// da ficha.
#[test]
fn development_asks_the_opponents_three_times() {
    for answers in [vec![], vec![P1], vec![P2, P1], vec![P1, P1, P2]] {
        let mut scenario = game();
        let spell = scenario
            .add_spell_to_hand_from_oracle(P0, "Development", true, DEVELOPMENT)
            .id();
        let mut runner = scenario.build();
        cast(&mut runner, spell);
        let hand = runner.state().players[0].hand.len();
        let mut given = 0;
        let mut asked = 0;
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::UnlessPayment { player, .. } => {
                assert_ne!(*player, P0);
                asked += 1;
                let pay = answers.get(given) == Some(player);
                given += usize::from(pay);
                Some(GameAction::PayUnlessCost { pay })
            }
            _ => None,
        });
        assert_eq!(given, answers.len(), "{asked} perguntas");
        let tokens = runner
            .state()
            .battlefield
            .iter()
            .filter(|id| runner.state().objects[id].is_token)
            .count();
        assert_eq!(tokens, 3 - given);
        assert_eq!(runner.state().players[0].hand.len(), hand + given);
    }
}

const ESCAPED_SHAPESHIFTER: &str = "As long as an opponent controls a creature with flying not named Escaped Shapeshifter, this creature has flying. The same is true for first strike, trample, and protection from any color.";

/// CR 611.3a: cada habilidade depende de um oponente ter uma criatura com ela, e outra Escaped
/// Shapeshifter não conta.
#[test]
fn escaped_shapeshifter_copies_each_ability_apart() {
    let mut scenario = game();
    let shifter = scenario
        .add_creature_from_oracle(P0, "Escaped Shapeshifter", 3, 4, ESCAPED_SHAPESHIFTER)
        .id();
    scenario.add_creature(P0, "My Ogre", 2, 2).trample();
    scenario
        .add_creature(P2, "Quick Knight", 2, 2)
        .first_strike();
    scenario
        .add_creature(P1, "Warded Knight", 2, 2)
        .with_keyword(Keyword::Protection(ProtectionTarget::Color(ManaColor::Red)));
    scenario
        .add_creature(P1, "Escaped Shapeshifter", 3, 4)
        .flying();
    let bird = scenario.add_creature(P2, "Quiet Bird", 1, 1).flying().id();
    let mut runner = scenario.build();
    let has = |runner: &GameRunner, keyword: &Keyword| {
        runner.state().objects[&shifter].keywords.contains(keyword)
    };
    let guard = |color| Keyword::Protection(ProtectionTarget::Color(color));
    engine::game::layers::evaluate_layers(runner.state_mut());
    for (keyword, wanted) in [
        (Keyword::Flying, true),
        (Keyword::FirstStrike, true),
        (Keyword::Trample, false),
        (guard(ManaColor::Red), true),
        (guard(ManaColor::Blue), false),
    ] {
        assert_eq!(has(&runner, &keyword), wanted, "{keyword:?}");
    }
    runner
        .state_mut()
        .objects
        .get_mut(&bird)
        .unwrap()
        .controller = P0;
    runner
        .state_mut()
        .objects
        .get_mut(&bird)
        .unwrap()
        .base_controller = Some(P0);
    engine::game::layers::evaluate_layers(runner.state_mut());
    assert!(!has(&runner, &Keyword::Flying), "só sobrou a outra igual");
}

const CALL_TO_ARMS: &str = "As this enchantment enters, choose a color and an opponent.\nWhite creatures get +1/+1 as long as the chosen color is the most common color among nontoken permanents the chosen player controls but isn't tied for most common.\nWhen the chosen color isn't the most common color among nontoken permanents the chosen player controls or is tied for most common, sacrifice this enchantment.";

/// CR 603.8: enquanto a cor lidera sozinha, o bônus; com um empate, a própria carta se sacrifica.
#[test]
fn call_to_arms_lasts_while_the_color_leads() {
    for rivals in [1, 2] {
        let mut scenario = game();
        let call = scenario
            .add_enchantment_to_hand_from_oracle(P0, "Call to Arms", CALL_TO_ARMS)
            .id();
        let soldier = scenario
            .add_creature(P0, "White Soldier", 2, 2)
            .with_color(vec![ManaColor::White])
            .id();
        for index in 0..2 {
            scenario
                .add_creature(P1, &format!("Red Ogre {index}"), 2, 2)
                .with_color(vec![ManaColor::Red]);
        }
        for index in 0..rivals {
            scenario
                .add_creature(P1, &format!("Green Elf {index}"), 1, 1)
                .with_color(vec![ManaColor::Green]);
        }
        let mut runner = scenario.build();
        cast(&mut runner, call);
        settle(&mut runner, |runner| match &runner.state().waiting_for {
            WaitingFor::NamedChoice { options, .. } => {
                let red = options.iter().find(|option| *option == "Red");
                let choice = red.cloned().unwrap_or_else(|| {
                    options
                        .iter()
                        .find(|option| option.contains('1') || option.contains('2'))
                        .expect("um oponente")
                        .clone()
                });
                Some(GameAction::ChooseOption { choice })
            }
            _ => None,
        });
        let stays = rivals == 1;
        let wanted = if stays {
            Zone::Battlefield
        } else {
            Zone::Graveyard
        };
        assert_eq!(zone(&runner, call), wanted, "{rivals} rivais");
        let size = if stays { 3 } else { 2 };
        assert_eq!(stats(&runner, soldier), (Some(size), Some(size)));
    }
}

const RUNESWORD: &str = "{3}, {T}: Target attacking creature gets +2/+0 until end of turn. When that creature leaves the battlefield this turn, sacrifice this artifact. If the creature deals damage to a creature this turn, the creature dealt damage can't be regenerated this turn. If a creature dealt damage by the targeted creature would die this turn, exile that creature instead.";

/// CR 614.1a + CR 701.15: a vítima não regenera e vai para o exílio; a espada se vai com quem a
/// empunhava.
#[test]
fn runesword_exiles_the_victims_and_leaves_with_its_bearer() {
    for bearer_survives in [true, false] {
        let mut scenario = game();
        let sword = scenario
            .add_artifact_from_oracle(P0, "Runesword", RUNESWORD)
            .id();
        let toughness = if bearer_survives { 9 } else { 1 };
        let bearer = scenario.add_vanilla(P0, 1, toughness);
        let troll = scenario
            .add_creature_from_oracle(P1, "Quiet Troll", 2, 3, "{0}: Regenerate this creature.")
            .id();
        let mut runner = scenario.build();
        give(&mut runner, P0, colorless(3));
        // A mana some entre as fases; só é dada quando há o que pagar.
        to_attack(&mut runner, P0);
        attack(
            &mut runner,
            vec![(
                bearer,
                engine::types::attack_target::AttackTarget::Player(P1),
            )],
        );
        give(&mut runner, P0, colorless(3));
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P0),
            |_| None,
        );
        assert!(activate(&mut runner, sword, 0));
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        ) {
            runner.act(target(bearer)).expect("o atacante");
        }
        play_until(
            &mut runner,
            |runner| {
                matches!(
                    runner.state().waiting_for,
                    WaitingFor::DeclareBlockers { .. }
                )
            },
            |_| None,
        );
        assert_eq!(stats(&runner, bearer).0, Some(3));
        runner
            .act(GameAction::DeclareBlockers {
                assignments: vec![(troll, bearer)],
            })
            .expect("bloqueia");
        play_until(
            &mut runner,
            |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1),
            |_| None,
        );
        assert!(activate(&mut runner, troll, 0), "escudo de regeneração");
        play_until(
            &mut runner,
            |runner| runner.state().phase == Phase::PostCombatMain,
            |_| None,
        );
        assert_eq!(zone(&runner, troll), Zone::Exile);
        let sword_zone = if bearer_survives {
            Zone::Battlefield
        } else {
            Zone::Graveyard
        };
        assert_eq!(zone(&runner, sword), sword_zone);
    }
}

const BALDUVIAN_SHAMAN: &str = "{T}: Change the text of target white enchantment you control that doesn't have cumulative upkeep by replacing all instances of one color word with another. (For example, you may change \"black creatures can't attack\" to \"blue creatures can't attack.\") That enchantment gains \"Cumulative upkeep {1}.\" (At the beginning of its controller's upkeep, that player puts an age counter on it, then sacrifices it unless they pay its upkeep cost for each age counter on it.)";

/// CR 612.1 + CR 702.24a: a palavra de cor muda no texto, e o encantamento passa a ter
/// manutenção cumulativa — por isso não serve de alvo outra vez.
#[test]
fn balduvian_shaman_rewrites_a_white_enchantment() {
    let mut scenario = game();
    let shaman = scenario
        .add_creature_from_oracle(P0, "Balduvian Shaman", 1, 1, BALDUVIAN_SHAMAN)
        .id();
    let charm = scenario
        .add_enchantment_from_oracle(P0, "Quiet Banner", "Black creatures get +1/+1.")
        .with_color(vec![ManaColor::White])
        .id();
    let dark = scenario
        .add_enchantment_from_oracle(P0, "Dark Banner", "Black creatures get +1/+1.")
        .with_color(vec![ManaColor::Black])
        .id();
    let theirs = scenario
        .add_enchantment_from_oracle(P1, "Their Banner", "Black creatures get +1/+1.")
        .with_color(vec![ManaColor::White])
        .id();
    let [green, black] = [ManaColor::Green, ManaColor::Black].map(|color| {
        scenario
            .add_creature(P2, "Quiet Ogre", 2, 2)
            .with_color(vec![color])
            .id()
    });
    let mut runner = scenario.build();
    assert!(activate(&mut runner, shaman, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::TargetSelection { .. } => {
            for other in [dark, theirs] {
                assert!(offered(runner, |action| *action == target(other)).is_none());
            }
            Some(target(charm))
        }
        WaitingFor::NamedChoice { options, .. } => Some(GameAction::ChooseOption {
            choice: options
                .iter()
                .find(|option| {
                    let option = option.to_lowercase();
                    option
                        .find("black")
                        .is_some_and(|from| option.find("green").is_some_and(|to| from < to))
                })
                .expect("preto por verde")
                .clone(),
        }),
        _ => None,
    });
    assert_eq!(stats(&runner, green), (Some(3), Some(3)));
    assert_eq!(stats(&runner, black), (Some(4), Some(4)), "as outras duas");
    assert!(runner.state().objects[&charm]
        .keywords
        .iter()
        .any(|keyword| matches!(keyword, Keyword::CumulativeUpkeep(_))));
    runner.state_mut().objects.get_mut(&shaman).unwrap().tapped = false;
    assert!(!activate(&mut runner, shaman, 0), "já tem a manutenção");
}

const FIRESTORM_PHOENIX: &str = "Flying\nIf this creature would die, return it to its owner's hand instead. Until that player's next turn, that player plays with that card revealed in their hand and can't play it.";

/// CR 614.1a + CR 101.2: volta para a mão, à vista de todos, e só pode ser jogada a partir do
/// próximo turno do dono.
#[test]
fn firestorm_phoenix_waits_a_turn_in_hand() {
    let mut scenario = game();
    let phoenix = scenario
        .add_creature_from_oracle(P0, "Firestorm Phoenix", 3, 2, FIRESTORM_PHOENIX)
        .with_mana_cost(cost(0, vec![]))
        .id();
    let bolt = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Small Bolt",
            true,
            "Small Bolt deals 3 damage to any target.",
        )
        .id();
    let mut runner = scenario.build();
    cast(&mut runner, bolt);
    settle(&mut runner, |runner| {
        matches!(
            runner.state().waiting_for,
            WaitingFor::TargetSelection { .. }
        )
        .then(|| target(phoenix))
    });
    assert_eq!(zone(&runner, phoenix), Zone::Hand);
    assert!(runner.state().public_revealed_cards.contains(&phoenix));
    let card_id = runner.state().objects[&phoenix].card_id;
    let cast = |runner: &mut GameRunner| {
        runner
            .act(GameAction::CastSpell {
                object_id: phoenix,
                card_id,
                targets: vec![],
                payment_mode: CastPaymentMode::Auto,
            })
            .is_ok()
    };
    assert!(!cast(&mut runner), "ainda não");
    play_until(&mut runner, at(P2, Phase::PreCombatMain), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    assert!(cast(&mut runner), "já é o próximo turno");
    settle(&mut runner, |_| None);
    assert_eq!(zone(&runner, phoenix), Zone::Battlefield);
}

/// As duas formas do sacrifício ao entrar: com ou sem "you may", escolher nenhuma é recusar.
#[test]
fn shimatsu_counts_what_it_ate() {
    let mut scenario = game();
    let shimatsu = scenario
        .add_creature_to_hand_from_oracle(P0, "Shimatsu the Bloodcloaked", 0, 0, "As Shimatsu enters, sacrifice any number of permanents. Shimatsu enters with that many +1/+1 counters on it.")
        .id();
    let food = [
        scenario.add_vanilla(P0, 1, 1),
        scenario.add_basic_land(P0, ManaColor::Red),
    ];
    let theirs = scenario.add_vanilla(P1, 1, 1);
    let mut runner = scenario.build();
    cast(&mut runner, shimatsu);
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::EffectZoneChoice { cards, .. } => {
            assert!(!cards.contains(&theirs));
            Some(GameAction::SelectCards {
                cards: food.to_vec(),
            })
        }
        _ => None,
    });
    for id in food {
        assert_eq!(zone(&runner, id), Zone::Graveyard);
    }
    assert_eq!(stats(&runner, shimatsu), (Some(2), Some(2)));
}

const HARVEST_MAGE: &str = "{G}, {T}, Discard a card: Until end of turn, if you tap a land for mana, it produces one mana of a color of your choice instead of any other type and amount.";

fn tap_for(runner: &mut GameRunner, land: ObjectId, color: ManaColor) {
    runner
        .act(GameAction::ActivateAbility {
            source_id: land,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("vira o terreno");
    play_until(
        runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { .. }),
        |runner| match &runner.state().waiting_for {
            WaitingFor::ChooseManaColor { .. } => Some(GameAction::ChooseManaColor {
                choice: ManaChoice::SingleColor(color.into()),
                count: 1,
            }),
            _ => None,
        },
    );
}

/// CR 106.12b: qualquer terreno seu dá uma mana só, da cor escolhida a cada vez, também o que
/// entra depois; os dos outros não mudam, e no turno seguinte tudo volta ao normal.
#[test]
fn harvest_mage_turns_each_land_into_one_mana_of_any_color() {
    let mut scenario = game();
    let mage = scenario
        .add_creature_from_oracle(P0, "Harvest Mage", 1, 1, HARVEST_MAGE)
        .id();
    let mountain = scenario.add_basic_land(P0, ManaColor::Red);
    let tomb = scenario
        .add_land_from_oracle(P0, "Old Tomb", "{T}: Add {C}{C}.")
        .id();
    let theirs = scenario.add_basic_land(P1, ManaColor::Red);
    let later = scenario
        .add_land_to_hand(P0, "Quiet Grove")
        .from_oracle_text("{T}: Add {G}.")
        .id();
    scenario.add_card_to_hand(P0, "Spare Card");
    let mut runner = scenario.build();
    give(&mut runner, P0, pool(ManaType::Green, 1));
    assert!(activate(&mut runner, mage, 0));
    settle(&mut runner, |runner| match &runner.state().waiting_for {
        WaitingFor::PayCost { choices, .. } => Some(GameAction::SelectCards {
            cards: choices
                .iter()
                .copied()
                .filter(|card| *card != later)
                .collect(),
        }),
        _ => None,
    });
    runner
        .act(GameAction::PlayLand {
            object_id: later,
            card_id: runner.state().objects[&later].card_id,
        })
        .expect("joga o terreno");
    for (land, color, mana) in [
        (mountain, ManaColor::Blue, ManaType::Blue),
        (tomb, ManaColor::White, ManaType::White),
        (later, ManaColor::Black, ManaType::Black),
    ] {
        tap_for(&mut runner, land, color);
        let pool = &runner.state().players[0].mana_pool;
        assert_eq!(pool.count_color(mana), 1, "{color:?}");
    }
    assert_eq!(runner.state().players[0].mana_pool.total(), 3);
    play_until(
        &mut runner,
        |runner| matches!(runner.state().waiting_for, WaitingFor::Priority { player } if player == P1),
        |_| None,
    );
    tap_for(&mut runner, theirs, ManaColor::Blue);
    let theirs = &runner.state().players[1].mana_pool;
    assert_eq!((theirs.total(), theirs.count_color(ManaType::Red)), (1, 1));
    play_until(&mut runner, at(P1, Phase::PreCombatMain), |_| None);
    play_until(&mut runner, at(P0, Phase::PreCombatMain), |_| None);
    tap_for(&mut runner, mountain, ManaColor::Blue);
    tap_for(&mut runner, tomb, ManaColor::Blue);
    let pool = &runner.state().players[0].mana_pool;
    assert_eq!(
        (
            pool.total(),
            pool.count_color(ManaType::Red),
            pool.count_color(ManaType::Colorless)
        ),
        (3, 1, 2)
    );
}

/// CR 106.12b: só os terrenos básicos de quem controla o encantamento, e só enquanto ele está lá.
#[test]
fn pulse_of_llanowar_frees_the_color_of_basic_lands() {
    let mut scenario = game();
    let pulse = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Pulse of Llanowar", "If a basic land you control is tapped for mana, it produces mana of a color of your choice instead of any other type.")
        .id();
    let lands = [
        scenario.add_basic_land(P0, ManaColor::Red),
        scenario.add_basic_land(P0, ManaColor::Red),
    ];
    let tomb = scenario
        .add_land_from_oracle(P0, "Old Tomb", "{T}: Add {C}{C}.")
        .id();
    let blue = scenario
        .add_spell_to_hand_from_oracle(P0, "Blue Word", true, "You gain 1 life.")
        .with_mana_cost(cost(0, vec![ManaCostShard::Blue]))
        .id();
    let mut runner = scenario.build();
    assert!(!castable(&runner, blue));
    cast(&mut runner, pulse);
    settle(&mut runner, |_| None);
    assert!(castable(&runner, blue), "a montanha serve para o azul");
    tap_for(&mut runner, lands[0], ManaColor::Blue);
    tap_for(&mut runner, tomb, ManaColor::Blue);
    let pool = &runner.state().players[0].mana_pool;
    assert_eq!(
        (
            pool.count_color(ManaType::Blue),
            pool.count_color(ManaType::Colorless)
        ),
        (1, 2)
    );
    let mut events = Vec::new();
    engine::game::zones::move_to_zone(runner.state_mut(), pulse, Zone::Graveyard, &mut events);
    engine::game::layers::flush_layers(runner.state_mut());
    tap_for(&mut runner, lands[1], ManaColor::Blue);
    let pool = &runner.state().players[0].mana_pool;
    assert_eq!(pool.count_color(ManaType::Red), 1);
}
