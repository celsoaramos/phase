//! Cobertura de cartas, 31/12/2026: fichas com nome de carta e mana de uso restrito.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::game::zones::create_object;
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card::CardFace;
use engine::types::card_type::{CardType, CoreType};
use engine::types::game_state::{CastOfferKind, CastPaymentMode, PileSide, WaitingFor};
use engine::types::identifiers::{CardId, ObjectId};
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::resolution::{DieResultChange, DieRollAdjustmentOption};
use engine::types::zones::Zone;

/// Resolve a pilha com respostas próprias para os pedidos.
fn settle_with(runner: &mut GameRunner, mut answer: impl FnMut(&WaitingFor) -> Option<GameAction>) {
    for _ in 0..80 {
        let waiting = runner.state().waiting_for.clone();
        let action = match (answer(&waiting), &waiting) {
            (Some(action), _) => action,
            (None, WaitingFor::Priority { .. }) if runner.state().stack.is_empty() => return,
            (None, WaitingFor::Priority { .. }) => GameAction::PassPriority,
            (None, other) => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the stack never settled");
}

// ---------------------------------------------------------------------------
// Fichas com nome de carta
// ---------------------------------------------------------------------------

fn face(name: &str, types: (CoreType, &[&str]), cost: ManaCost, text: &str) -> CardFace {
    let subtypes: Vec<String> = types.1.iter().map(|s| s.to_string()).collect();
    let parsed =
        engine::parser::parse_oracle_text(text, name, &[], &[format!("{:?}", types.0)], &subtypes);
    CardFace {
        name: name.to_string(),
        mana_cost: cost,
        card_type: CardType {
            core_types: vec![types.0],
            subtypes,
            ..Default::default()
        },
        oracle_text: Some(text.to_string()),
        static_abilities: parsed.statics,
        keywords: parsed.extracted_keywords,
        ..Default::default()
    }
}

/// Ativa a única habilidade de lealdade de um planeswalker com `text`; devolve as fichas.
fn tokens_of(name: &str, text: &str, reference: CardFace) -> (GameRunner, Vec<ObjectId>) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let walker = scenario
        .add_planeswalker_from_oracle(P0, name, "Quiet", 9, text)
        .id();
    let mut runner = scenario.build();
    super::support::install_synthetic_card_db(runner.state_mut(), &[reference]);
    runner.activate(walker, 0).resolve();
    let tokens = runner
        .state()
        .battlefield
        .iter()
        .copied()
        .filter(|id| runner.state().objects[id].is_token)
        .collect();
    (runner, tokens)
}

/// CR 111.11: a ficha tem as características da carta com aquele nome, custo de mana incluído.
#[test]
fn worzel_creates_ten_scryb_sprites_with_their_mana_cost() {
    let green = ManaCost::Cost {
        generic: 0,
        shards: vec![ManaCostShard::Green],
    };
    let mut sprites = face(
        "Scryb Sprites",
        (CoreType::Creature, &["Faerie"]),
        green.clone(),
        "Flying",
    );
    sprites.power = Some(engine::types::ability::PtValue::Fixed(1));
    sprites.toughness = Some(engine::types::ability::PtValue::Fixed(1));
    sprites.keywords = vec![Keyword::Flying];
    let (runner, tokens) = tokens_of(
        "Worzel, the Protector",
        "[−8]: Create ten Scryb Sprites tokens. (They're {G} 1/1 Faerie creatures with flying.)",
        sprites,
    );
    assert_eq!(tokens.len(), 10);
    for id in &tokens {
        let token = &runner.state().objects[id];
        assert_eq!(token.name, "Scryb Sprites");
        assert_eq!(token.mana_cost, green);
        assert_eq!(token.color, [ManaColor::Green]);
        assert_eq!((token.power, token.toughness), (Some(1), Some(1)));
        assert!(token.has_keyword(&Keyword::Flying));
    }
}

/// A ficha Feroz's Ban encarece as mágicas de criatura em {2}.
#[test]
fn feroz_creates_a_ban_that_taxes_creature_spells() {
    let six = ManaCost::Cost {
        generic: 6,
        shards: vec![],
    };
    let ban = face(
        "Feroz's Ban",
        (CoreType::Artifact, &[]),
        six.clone(),
        "Creature spells cost {2} more to cast.",
    );
    let (runner, tokens) = tokens_of(
        "Feroz, Ulgrotha's Warden",
        "[−7]: Create a Feroz's Ban token. (It's a {6} artifact with \"Creature spells cost {2} more to cast.\")",
        ban,
    );
    let [token] = tokens[..] else {
        panic!("one token: {tokens:?}");
    };
    let token = &runner.state().objects[&token];
    assert_eq!(token.name, "Feroz's Ban");
    assert_eq!(token.mana_cost, six);
    assert_eq!(token.card_types.core_types, [CoreType::Artifact]);
    assert_eq!(token.static_definitions.iter_all().count(), 1);
}

// ---------------------------------------------------------------------------
// Mana de uso restrito
// ---------------------------------------------------------------------------

const ELFHAME_DRUID: &str = "{T}: Add {G}. Spend this mana only to cast kicked spells.";
const VOLSHE: &str =
    "{T}: Add {U}. Spend this mana only to cast an instant or sorcery spell or a kicked spell.";

/// Conjura uma mágica de {U} com duas Volshe; `kick` paga o reforço de {U}, se houver.
fn volshe_pays(instant: bool, text: &str, kick: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for _ in 0..2 {
        scenario.add_creature_from_oracle(P0, "Volshe Tideturner", 1, 3, VOLSHE);
    }
    let blue = ManaCost::Cost {
        generic: 0,
        shards: vec![ManaCostShard::Blue],
    };
    let spell = if instant {
        scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Spell", true, text)
            .with_mana_cost(blue)
            .id()
    } else {
        scenario
            .add_creature_to_hand_from_oracle(P0, "Quiet Drake", 2, 2, text)
            .with_mana_cost(blue)
            .id()
    };
    let mut runner = scenario.build();
    let card_id = runner.state().objects[&spell].card_id;
    let cast = runner.act(GameAction::CastSpell {
        object_id: spell,
        card_id,
        targets: vec![],
        payment_mode: engine::types::game_state::CastPaymentMode::Auto,
    });
    if cast.is_err() {
        return false;
    }
    if let WaitingFor::OptionalCostChoice { .. } = runner.state().waiting_for {
        if runner
            .act(GameAction::DecideOptionalCost {
                index: usize::from(!kick),
            })
            .is_err()
        {
            return false;
        }
    }
    settle_with(&mut runner, |_| None);
    runner.state().objects[&spell].zone != Zone::Hand
}

/// CR 106.6: a mana paga mágica instantânea, feitiço ou mágica reforçada, e nada mais.
#[test]
fn volshe_tideturner_pays_for_instants_and_kicked_spells() {
    assert!(volshe_pays(true, "You gain 1 life.", false));
    assert!(volshe_pays(false, "Kicker {U}", true));
    assert!(!volshe_pays(false, "Flying", false));
}

/// CR 702.33d: "kicked spells" olha o reforço declarado, não um tipo de mágica. Os terrenos pagam
/// o custo base; o reforço de {G} só pode sair da Druid.
#[test]
fn elfhame_druid_pays_for_a_kicked_spell() {
    for kick in [true, false] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let druid = scenario
            .add_creature_from_oracle(P0, "Elfhame Druid", 0, 2, ELFHAME_DRUID)
            .id();
        scenario.add_basic_land(P0, ManaColor::Green);
        let spell = scenario
            .add_creature_to_hand_from_oracle(P0, "Quiet Drake", 2, 2, "Kicker {G}")
            .with_mana_cost(ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Green],
            })
            .id();
        let mut runner = scenario.build();
        cast_with_kicker(&mut runner, spell, kick);
        assert_eq!(runner.state().objects[&spell].zone, Zone::Battlefield);
        assert_eq!(
            !runner.state().objects[&spell].kickers_paid.is_empty(),
            kick
        );
        assert_eq!(runner.state().objects[&druid].tapped, kick);
    }
}

fn cast_with_kicker(runner: &mut GameRunner, spell: ObjectId, kick: bool) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: engine::types::game_state::CastPaymentMode::Auto,
        })
        .expect("castable");
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::OptionalCostChoice { .. }
        ),
        "the kicker is offered: {:?}",
        runner.state().waiting_for
    );
    settle_with(runner, |waiting| {
        matches!(waiting, WaitingFor::OptionalCostChoice { .. }).then_some(
            GameAction::DecideOptionalCost {
                index: usize::from(!kick),
            },
        )
    });
}

const ABSTRUSE: &str = "Devoid (This card has no color.)\nExile target nonland permanent. You may cast that card for as long as it remains exiled, and you may spend colorless mana as though it were mana of any color to cast that spell.";

/// CR 609.4b: a mana incolor paga o {G} da carta exilada; a vermelha continua só vermelha.
#[test]
fn abstruse_appropriation_lets_only_colorless_mana_pay_any_color() {
    for (mana, castable) in [(ManaType::Colorless, true), (ManaType::Red, false)] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let bear = scenario
            .add_creature(P1, "Quiet Bear", 2, 2)
            .with_mana_cost(ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::Green],
            })
            .id();
        let abstruse = scenario
            .add_spell_to_hand_from_oracle(P0, "Abstruse Appropriation", true, ABSTRUSE)
            .id();
        let mut runner = scenario.build();
        runner.cast(abstruse).target_object(bear).resolve();
        assert_eq!(runner.state().objects[&bear].zone, Zone::Exile);
        runner.state_mut().players[0].mana_pool.add(ManaUnit::new(
            mana,
            ObjectId(0),
            false,
            vec![],
        ));
        let cast = runner.cast(bear).try_resolve().is_ok();
        assert_eq!(cast, castable, "{mana:?}");
        if castable {
            assert_eq!(runner.state().objects[&bear].zone, Zone::Battlefield);
            assert_eq!(runner.state().objects[&bear].controller, P0);
        }
    }
}

/// "Its controller creates": a ficha com nome de carta vai para quem controlava o terreno.
#[test]
fn a_named_token_goes_to_the_player_the_text_names() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let land = scenario
        .add_land_from_oracle(P1, "Quiet Field", "{T}: Add {C}.")
        .id();
    let confluencer = scenario
        .add_creature_from_oracle(
            P0,
            "Dwarven Confluencer",
            1,
            1,
            "{T}: Destroy target nontoken land. Its controller creates a Mana Confluence token. (It's a land with \"{T}, Pay 1 life: Add one mana of any color.\")",
        )
        .id();
    let mut runner = scenario.build();
    let confluence = face(
        "Mana Confluence",
        (CoreType::Land, &[]),
        ManaCost::NoCost,
        "{T}, Pay 1 life: Add one mana of any color.",
    );
    super::support::install_synthetic_card_db(runner.state_mut(), &[confluence]);
    runner
        .activate(confluencer, 0)
        .target_object(land)
        .resolve();
    let owners: Vec<_> = runner
        .state()
        .battlefield
        .iter()
        .map(|id| &runner.state().objects[id])
        .filter(|object| object.is_token)
        .map(|token| (token.name.clone(), token.controller))
        .collect();
    assert_eq!(owners, [("Mana Confluence".to_string(), P1)]);
}

// ---------------------------------------------------------------------------
// Controle para um jogador escolhido
// ---------------------------------------------------------------------------

const PEACEKEEPER: &str = "At the beginning of your upkeep, the player with the lowest life total gains control of this creature. If two or more players are tied for lowest life total, you choose one of them, and that player gains control of this creature.";

/// Passa até a manutenção de P0 com as vidas dadas; devolve as opções oferecidas e quem controla.
fn peacekeeper(life: [i32; 3], pick: PlayerId) -> (Vec<String>, PlayerId) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::Untap);
    let loxodon = scenario
        .add_creature_from_oracle(P0, "Loxodon Peacekeeper", 4, 4, PEACEKEEPER)
        .id();
    let mut runner = scenario.build();
    for (player, life) in runner.state_mut().players.iter_mut().zip(life) {
        player.life = life;
    }
    runner.advance_to_upkeep();
    let mut offered = vec![];
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::NamedChoice {
            player, options, ..
        } => {
            assert_eq!(*player, P0, "you choose among the tied players");
            offered.clone_from(options);
            Some(GameAction::ChooseOption {
                choice: pick.0.to_string(),
            })
        }
        _ => None,
    });
    (offered, runner.state().objects[&loxodon].controller)
}

/// CR 608.2d: o de menor vida leva; no empate, você escolhe entre os empatados.
#[test]
fn loxodon_peacekeeper_goes_to_the_lowest_life_total() {
    let third = PlayerId(2);
    let (_, controller) = peacekeeper([20, 15, 9], third);
    assert_eq!(controller, third);
    let (offered, controller) = peacekeeper([20, 9, 9], third);
    assert_eq!(offered, ["1", "2"]);
    assert_eq!(controller, third);
    let (_, controller) = peacekeeper([5, 9, 9], P0);
    assert_eq!(controller, P0);
}

const STARDEW: &str = "{T}: Add {C}.\n{2}, {T}, Tap an untapped creature you control: Create a Food token.\n{3}, {T}: Choose target permanent you control. Draw a card, then another player of your choice may gain control of that permanent. Activate only as a sorcery.";

/// Você escolhe o outro jogador, e é ele quem decide se fica com a permanente.
#[test]
fn stardew_valley_offers_the_permanent_to_the_player_you_choose() {
    let third = PlayerId(2);
    for accept in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.with_library_top(P0, &["Quiet Card"]);
        let bear = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
        let valley = scenario
            .add_land_from_oracle(P0, "Stardew Valley", STARDEW)
            .id();
        scenario.with_mana_pool(
            P0,
            (0..3)
                .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
                .collect(),
        );
        let mut runner = scenario.build();
        runner
            .act(GameAction::ActivateAbility {
                source_id: valley,
                ability_index: 2,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("activates");
        let mut asked = vec![];
        settle_with(&mut runner, |waiting| match waiting {
            WaitingFor::NamedChoice {
                player, options, ..
            } => {
                assert_eq!(*player, P0);
                assert_eq!(*options, ["1", "2"], "never yourself");
                Some(GameAction::ChooseOption {
                    choice: "2".to_string(),
                })
            }
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(bear)],
            }),
            WaitingFor::OptionalEffectChoice { player, .. } => {
                asked.push(*player);
                Some(GameAction::DecideOptionalEffect { accept })
            }
            _ => None,
        });
        assert_eq!(asked, [third], "the chosen player decides");
        assert_eq!(runner.state().players[0].hand.len(), 1);
        assert_eq!(
            runner.state().objects[&bear].controller,
            if accept { third } else { P0 }
        );
    }
}

// ---------------------------------------------------------------------------
// Jogar uma das pilhas durante a resolução
// ---------------------------------------------------------------------------

const BRILLIANT: &str = "Exile the top five cards of your library. An opponent separates those cards into two piles. You may play lands and cast spells from one of those piles. If you cast a spell this way, you cast it without paying its mana cost.";

/// CR 700.3 + CR 608.2g: um oponente à sua escolha separa; você joga terreno e mágicas da
/// pilha escolhida, de graça, e o resto fica exilado.
#[test]
fn brilliant_ultimatum_plays_one_pile_for_free() {
    let third = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let ultimatum = scenario
        .add_spell_to_hand_from_oracle(P0, "Brilliant Ultimatum", false, BRILLIANT)
        .id();
    let mut runner = scenario.build();
    let mut cards = vec![];
    for (name, land) in [
        ("Quiet Land", true),
        ("Second Land", true),
        ("Quiet Bear", false),
        ("Quiet Ox", false),
        ("Quiet Elk", false),
    ] {
        let state = runner.state_mut();
        let id = create_object(
            state,
            CardId(state.next_object_id),
            P0,
            name.to_string(),
            Zone::Library,
        );
        let object = state.objects.get_mut(&id).unwrap();
        if land {
            object.card_types.core_types = vec![CoreType::Land];
        } else {
            object.card_types.core_types = vec![CoreType::Creature];
            object.power = Some(2);
            object.toughness = Some(2);
            object.base_power = Some(2);
            object.base_toughness = Some(2);
            object.mana_cost = ManaCost::Cost {
                generic: 4,
                shards: vec![],
            };
            object.base_mana_cost = object.mana_cost.clone();
        }
        object.base_card_types = object.card_types.clone();
        cards.push(id);
    }
    let [land, second_land, bear, ox, elk] = cards[..] else {
        unreachable!()
    };
    let card_id = runner.state().objects[&ultimatum].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: ultimatum,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts");
    let mut offers = vec![];
    let mut separated_by = None;
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::SeparatePilesChooseOpponent { player, .. } => {
            assert_eq!(*player, P0);
            Some(GameAction::ChoosePileOpponent { opponent: third })
        }
        WaitingFor::SeparatePilesPartition {
            player, eligible, ..
        } => {
            separated_by = Some(*player);
            assert_eq!(eligible.len(), 5);
            Some(GameAction::SubmitPilePartition {
                pile_a: vec![land, second_land, bear, ox],
            })
        }
        WaitingFor::SeparatePilesChoice { player, .. } => {
            assert_eq!(*player, P0);
            Some(GameAction::ChoosePile { pile: PileSide::A })
        }
        WaitingFor::CastOffer {
            kind: CastOfferKind::FreeCastWindow { candidates, .. },
            ..
        } => {
            let mut offer = candidates.clone();
            offer.sort_by_key(|id| id.0);
            offers.push(offer);
            let picks = [land, bear];
            Some(GameAction::FreeCastWindowChoice {
                selection: picks.get(offers.len() - 1).copied(),
            })
        }
        _ => None,
    });
    assert_eq!(separated_by, Some(third));
    assert_eq!(
        offers,
        [vec![land, second_land, bear, ox], vec![bear, ox], vec![ox]],
        "one land for the turn; the other pile is never offered"
    );
    let zone = |id: ObjectId| runner.state().objects[&id].zone;
    assert_eq!(zone(land), Zone::Battlefield);
    assert_eq!(zone(bear), Zone::Battlefield);
    assert_eq!([zone(second_land), zone(ox), zone(elk)], [Zone::Exile; 3]);
}

// ---------------------------------------------------------------------------
// Troca de controle do que cada lado escolheu
// ---------------------------------------------------------------------------

const JUXTAPOSE: &str = "You and target player exchange control of the creature you each control with the greatest mana value. Then exchange control of artifacts the same way. If two or more permanents a player controls are tied for greatest, their controller chooses one of them.";
const CULTURAL: &str = "Choose any number of creatures target player controls. Choose the same number of creatures another target player controls. Those players exchange control of those creatures. (This effect lasts indefinitely.)";

/// Põe em campo uma permanente com valor de mana dado.
fn costed(
    scenario: &mut GameScenario,
    player: PlayerId,
    name: &str,
    mana_value: u32,
    creature: bool,
) -> ObjectId {
    let cost = ManaCost::Cost {
        generic: mana_value,
        shards: vec![],
    };
    if creature {
        scenario
            .add_creature(player, name, 2, 2)
            .with_mana_cost(cost)
            .id()
    } else {
        scenario
            .add_artifact_from_oracle(player, name, "")
            .with_mana_cost(cost)
            .id()
    }
}

fn cast_plain(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("casts");
}

/// CR 701.12a: cada lado leva a maior criatura do outro; no empate, quem controla escolhe;
/// sem artefato de um dos lados, nenhum artefato troca. O terceiro jogador não participa.
#[test]
fn juxtapose_swaps_the_greatest_creatures_then_artifacts() {
    let third = PlayerId(2);
    for with_artifact in [true, false] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let mine = costed(&mut scenario, P0, "Quiet Bear", 3, true);
        let my_small = costed(&mut scenario, P0, "Quiet Cub", 1, true);
        let tied = costed(&mut scenario, third, "Quiet Ox", 5, true);
        let chosen = costed(&mut scenario, third, "Quiet Elk", 5, true);
        let bystander = costed(&mut scenario, P1, "Quiet Wurm", 9, true);
        let my_relic = costed(&mut scenario, P0, "Quiet Relic", 2, false);
        let their_relic =
            with_artifact.then(|| costed(&mut scenario, third, "Loud Relic", 4, false));
        let juxtapose = scenario
            .add_spell_to_hand_from_oracle(P0, "Juxtapose", false, JUXTAPOSE)
            .id();
        let mut runner = scenario.build();
        cast_plain(&mut runner, juxtapose);
        let mut pickers = vec![];
        settle_with(&mut runner, |waiting| match waiting {
            WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
                targets: vec![TargetRef::Player(third)],
            }),
            WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
                pickers.push(*player);
                let pick = if cards.contains(&chosen) {
                    assert_eq!(cards.len(), 2, "only the tied ones: {tied:?}, {chosen:?}");
                    chosen
                } else {
                    assert_eq!(cards.len(), 1);
                    cards[0]
                };
                Some(GameAction::SelectCards { cards: vec![pick] })
            }
            _ => None,
        });
        let holder = |id: ObjectId| runner.state().objects[&id].controller;
        assert_eq!([holder(mine), holder(chosen)], [third, P0]);
        assert_eq!([holder(my_small), holder(tied)], [P0, third]);
        assert_eq!(holder(bystander), P1);
        assert!(!pickers.contains(&P1));
        match their_relic {
            Some(relic) => assert_eq!([holder(my_relic), holder(relic)], [third, P0]),
            None => assert_eq!(holder(my_relic), P0, "nothing to exchange it for"),
        }
    }
}

/// CR 608.2d + CR 701.12a: o mesmo número de cada um dos dois jogadores alvo, que podem ser
/// os seus dois oponentes; número desigual é recusado.
#[test]
fn cultural_exchange_swaps_as_many_from_each_player() {
    let third = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let own = costed(&mut scenario, P0, "Quiet Cub", 1, true);
    let first: Vec<_> = ["Quiet Bear", "Quiet Ox", "Quiet Elk"]
        .map(|name| costed(&mut scenario, P1, name, 2, true))
        .to_vec();
    let second: Vec<_> = ["Quiet Wurm", "Quiet Crab"]
        .map(|name| costed(&mut scenario, third, name, 2, true))
        .to_vec();
    let exchange = scenario
        .add_spell_to_hand_from_oracle(P0, "Cultural Exchange", false, CULTURAL)
        .id();
    let mut runner = scenario.build();
    cast_plain(&mut runner, exchange);
    let mut stage = 0;
    for _ in 0..20 {
        let action = match &runner.state().waiting_for {
            WaitingFor::TargetSelection { .. } => GameAction::SelectTargets {
                targets: vec![TargetRef::Player(P1), TargetRef::Player(third)],
            },
            WaitingFor::ChooseFromZoneChoice {
                player,
                cards,
                count,
                ..
            } => {
                assert_eq!(*player, P0);
                assert_eq!(*count, 4, "two of each at most");
                assert!(!cards.contains(&own));
                assert_eq!(cards.len(), 5);
                break;
            }
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        stage += 1;
        runner.act(action).expect("legal");
    }
    assert!(stage > 0);
    runner
        .act(GameAction::SelectCards {
            cards: vec![first[0], first[1], second[0]],
        })
        .expect_err("two against one is not the same number");
    runner
        .act(GameAction::SelectCards {
            cards: vec![first[0], first[2], second[0], second[1]],
        })
        .expect("two against two");
    let holder = |id: ObjectId| runner.state().objects[&id].controller;
    assert_eq!([holder(first[0]), holder(first[2])], [third; 2]);
    assert_eq!([holder(second[0]), holder(second[1])], [P1; 2]);
    assert_eq!([holder(first[1]), holder(own)], [P1, P0]);
}

// ---------------------------------------------------------------------------
// Um jogador ao acaso para cada permanente
// ---------------------------------------------------------------------------

const SCRAMBLEVERSE: &str = "For each nonland permanent, choose a player at random. Then each player gains control of each permanent for which they were chosen. Untap those permanents.";

/// CR 608.2d: cada permanente que não é terreno sorteia o seu jogador; terrenos ficam onde
/// estão, e as sorteadas desviram.
#[test]
fn scrambleverse_deals_every_nonland_permanent_at_random() {
    let third = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let mut permanents = vec![];
    for player in [P0, P1, third] {
        for index in 0..6 {
            let name = format!("Quiet Bear {}{index}", player.0);
            permanents.push((player, scenario.add_creature(player, &name, 2, 2).id()));
        }
    }
    let land = scenario.add_land_from_oracle(P1, "Quiet Land", "").id();
    let scramble = scenario
        .add_spell_to_hand_from_oracle(P0, "Scrambleverse", false, SCRAMBLEVERSE)
        .id();
    let mut runner = scenario.build();
    for id in permanents.iter().map(|(_, id)| *id).chain([land]) {
        runner.state_mut().objects.get_mut(&id).unwrap().tapped = true;
    }
    cast_plain(&mut runner, scramble);
    settle_with(&mut runner, |_| None);
    let state = runner.state();
    let mut held = [0; 3];
    let mut moved = 0;
    for (before, id) in &permanents {
        let object = &state.objects[id];
        assert!(!object.tapped, "those permanents untap");
        held[usize::from(object.controller.0)] += 1;
        moved += usize::from(object.controller != *before);
    }
    assert!(held.iter().all(|count| *count > 0), "{held:?}");
    assert!(moved > 0);
    assert_eq!(state.objects[&land].controller, P1);
    assert!(state.objects[&land].tapped);
}

/// Sem nada para sortear, a mágica só resolve.
#[test]
fn scrambleverse_with_only_lands_does_nothing() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let land = scenario.add_land_from_oracle(P1, "Quiet Land", "").id();
    let scramble = scenario
        .add_spell_to_hand_from_oracle(P0, "Scrambleverse", false, SCRAMBLEVERSE)
        .id();
    let mut runner = scenario.build();
    cast_plain(&mut runner, scramble);
    settle_with(&mut runner, |_| None);
    assert_eq!(runner.state().objects[&land].controller, P1);
}

/// O mesmo sorteio sobre "cada uma daquelas criaturas" que a própria mágica revelou.
#[test]
fn a_random_opponent_per_revealed_creature_takes_that_creature() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let revealed: Vec<ObjectId> = (0..2)
        .map(|index| {
            scenario
                .add_creature_to_library_top(P0, &format!("Quiet Bear {index}"), 2, 2)
                .id()
        })
        .collect();
    let bystander = scenario.add_creature(P0, "Quiet Elk", 2, 2).id();
    let muster = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Muster",
            false,
            "Reveal cards from the top of your library until you reveal two creature cards. Put \
             those creature cards onto the battlefield, then shuffle. For each of those creatures, \
             choose an opponent at random. Each opponent gains control of the permanent for which \
             they were chosen.",
        )
        .id();
    let mut runner = scenario.build();
    cast_plain(&mut runner, muster);
    settle_with(&mut runner, |_| None);
    let state = runner.state();
    for id in &revealed {
        assert_eq!(state.objects[id].zone, Zone::Battlefield);
        assert_ne!(state.objects[id].controller, P0, "an opponent holds it");
    }
    assert_eq!(state.objects[&bystander].controller, P0);
}

// ---------------------------------------------------------------------------
// A tabela do dado define o X do texto
// ---------------------------------------------------------------------------

const WAND: &str = "{4}, {T}: Roll a d20. Each opponent exiles cards from the top of their library until they exile an instant or sorcery card, then shuffles the rest into their library. You may cast up to X instant and/or sorcery spells from among cards exiled this way without paying their mana costs.\n1—9 | X is one.\n10—19 | X is two.\n20 | X is three.";

/// CR 706.3a: o resultado diz quantas das mágicas exiladas dá para conjurar de graça; o
/// resto de cada grimório volta para ele.
#[test]
fn wand_of_wonder_casts_as_many_as_the_roll_says() {
    let third = PlayerId(2);
    let mut casts_seen = std::collections::BTreeSet::new();
    for seed in 0..12 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::PreCombatMain);
        let wand = scenario
            .add_artifact_from_oracle(P0, "Wand of Wonder", WAND)
            .id();
        scenario.with_mana_pool(
            P0,
            (0..4)
                .map(|_| ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]))
                .collect(),
        );
        let mut runner = scenario.build();
        let mut spells = vec![];
        for player in [P1, third] {
            for (name, core) in [
                ("Quiet Land", CoreType::Land),
                ("Quiet Bear", CoreType::Creature),
                ("Quiet Bolt", CoreType::Instant),
                ("Deep Bolt", CoreType::Instant),
            ] {
                let state = runner.state_mut();
                let id = create_object(
                    state,
                    CardId(state.next_object_id),
                    player,
                    name.to_string(),
                    Zone::Library,
                );
                let object = state.objects.get_mut(&id).unwrap();
                object.card_types.core_types = vec![core];
                object.base_card_types = object.card_types.clone();
                object.mana_cost = ManaCost::Cost {
                    generic: 3,
                    shards: vec![],
                };
                object.base_mana_cost = object.mana_cost.clone();
                if name == "Quiet Bolt" {
                    spells.push(id);
                }
            }
        }
        runner
            .act(GameAction::ActivateAbility {
                source_id: wand,
                ability_index: 0,
                payment_mode: CastPaymentMode::Auto,
            })
            .expect("activates");
        let mut offered = vec![];
        settle_with(&mut runner, |waiting| match waiting {
            WaitingFor::CastOffer {
                player,
                kind: CastOfferKind::FreeCastWindow { candidates, .. },
            } => {
                assert_eq!(*player, P0);
                let mut offer = candidates.clone();
                offer.sort_by_key(|id| id.0);
                offered.push(offer);
                Some(GameAction::FreeCastWindowChoice {
                    selection: Some(candidates[0]),
                })
            }
            _ => None,
        });
        assert_eq!(offered[0], spells, "one card from each opponent");
        casts_seen.insert(offered.len());
        let state = runner.state();
        for player in [P1, third] {
            assert_eq!(state.library_of(player).len(), 3, "the rest went back");
        }
        let exiled = spells
            .iter()
            .filter(|id| state.objects[id].zone == Zone::Exile)
            .count();
        assert_eq!(exiled, spells.len() - offered.len());
    }
    assert_eq!(casts_seen.into_iter().collect::<Vec<_>>(), [1, 2]);
}

// ---------------------------------------------------------------------------
// Mudar o resultado do dado depois de rolar
// ---------------------------------------------------------------------------

const NIGHT_SHIFT: &str = "After you roll a die, you may pay 1 life. If you do, increase or decrease the result by 1. Do this only once each turn.\nWhenever you roll a 6, create a 2/2 black Zombie Employee creature token.";
const XENOSQUIRRELS: &str = "This creature enters with two +1/+1 counters on it.\nAfter you roll a die, you may remove a +1/+1 counter from this creature. If you do, increase or decrease the result by 1.";
const MONITOR: &str = "When this creature enters, open an Attraction. (Put the top card of your Attraction deck onto the battlefield.)\nOnce each turn, you may pay {1} to reroll one or more dice you rolled.";
const CLAM: &str = "If you roll a 3 on a six-sided die, you may reroll that die.";
const WHACKER: &str = "As this creature enters, roll a six-sided die twice. Its base power becomes the first result and its base toughness becomes the second result.\nIf you would roll one or more six-sided dice, instead roll them and you may exchange one result with this creature's base power or base toughness.";
const IMPERSONATORS: &str = "As this creature enters, roll a six-sided die twice. Its base power becomes the first result and its base toughness becomes the second result.";
const BEEBLE: &str = "Protection from Robots\n{1}, {T}: The next time target player would roll one or more dice this turn, instead they roll that many dice plus one and you choose one of those rolls to ignore.";
const LIFE_ROLL: &str = "Roll a six-sided die. You gain life equal to the result.";

/// Conjura "role um d6 e ganhe essa vida" e responde às janelas do dado com `answer`, que
/// recebe os resultados e as opções. Devolve os resultados vistos em cada janela.
fn roll_for_life(
    runner: &mut GameRunner,
    spell: ObjectId,
    mut answer: impl FnMut(&[u8], &[DieRollAdjustmentOption]) -> usize,
) -> Vec<Vec<u8>> {
    let mut seen = vec![];
    cast_plain(runner, spell);
    settle_with(runner, |waiting| match waiting {
        WaitingFor::DieRollAdjustment {
            player,
            results,
            options,
            ..
        } => {
            assert_eq!(*player, P0, "the roller decides");
            seen.push(results.clone());
            Some(GameAction::ChooseBranch {
                index: answer(results, options),
            })
        }
        _ => None,
    });
    seen
}

fn option_index(options: &[DieRollAdjustmentOption], change: &DieResultChange) -> usize {
    1 + options
        .iter()
        .position(|option| option.change == *change)
        .unwrap_or_else(|| panic!("{change:?} is offered: {options:?}"))
}

fn life_rollers(scenario: &mut GameScenario, count: usize) -> Vec<ObjectId> {
    (0..count)
        .map(|index| {
            scenario
                .add_spell_to_hand_from_oracle(P0, &format!("Quiet Roll {index}"), false, LIFE_ROLL)
                .id()
        })
        .collect()
}

/// CR 706.2: paga 1 vida e muda o resultado em 1, uma vez por turno; a mudança vale para a
/// mágica e para "sempre que rolar um 6". O dado do oponente não abre a janela.
#[test]
fn night_shift_changes_one_result_each_turn() {
    let mut zombies = 0;
    for seed in 0..30 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_enchantment_from_oracle(P0, "Night Shift of the Living Dead", NIGHT_SHIFT);
        scenario.add_enchantment_from_oracle(P1, "Rival Shift", NIGHT_SHIFT);
        let spells = life_rollers(&mut scenario, 2);
        let mut runner = scenario.build();
        let before = runner.state().players[0].life;
        let mut wanted = 0;
        let seen = roll_for_life(&mut runner, spells[0], |results, options| {
            assert_eq!(options.len(), 2, "only yours, up or down");
            wanted = results[0] + 1;
            option_index(options, &DieResultChange::Increase { die: 0 })
        });
        assert_eq!(seen.len(), 1);
        assert_eq!(
            runner.state().players[0].life,
            before - 1 + i32::from(wanted)
        );
        let made = runner
            .state()
            .objects
            .values()
            .filter(|object| object.name == "Zombie Employee")
            .count();
        assert_eq!(made, usize::from(wanted == 6));
        zombies += made;
        assert!(
            roll_for_life(&mut runner, spells[1], |_, _| 0).is_empty(),
            "only once each turn"
        );
    }
    assert!(zombies > 0);
}

/// Xenosquirrels: um marcador por mudança, enquanto houver.
#[test]
fn xenosquirrels_spend_counters_to_change_results() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let squirrels = scenario
        .add_creature_from_oracle(P0, "Xenosquirrels", 0, 0, XENOSQUIRRELS)
        .with_plus_counters(2)
        .id();
    let spells = life_rollers(&mut scenario, 3);
    let mut runner = scenario.build();
    let before = runner.state().players[0].life;
    let mut gained = 0;
    for &spell in &spells[..1] {
        roll_for_life(&mut runner, spell, |results, options| {
            gained += i32::from(results[0]) - 1;
            option_index(options, &DieResultChange::Decrease { die: 0 })
        });
    }
    assert_eq!(runner.state().players[0].life, before + gained);
    assert_eq!(runner.state().objects[&squirrels].power, Some(1));
}

/// CR 706.2: a cada turno, {1} para rolar de novo; o segundo resultado é o que vale.
#[test]
fn monitor_monitor_rerolls_for_one_mana() {
    let mut changed = 0;
    for seed in 0..8 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_creature_from_oracle(P0, "Monitor Monitor", 3, 3, MONITOR);
        scenario.with_mana_pool(
            P0,
            vec![ManaUnit::new(
                ManaType::Colorless,
                ObjectId(0),
                false,
                vec![],
            )],
        );
        let spells = life_rollers(&mut scenario, 2);
        let mut runner = scenario.build();
        let before = runner.state().players[0].life;
        let mut first = 0;
        let seen = roll_for_life(&mut runner, spells[0], |results, options| {
            first = results[0];
            option_index(options, &DieResultChange::Reroll { dice: vec![0] })
        });
        assert_eq!(seen.len(), 1);
        assert!(runner.state().players[0].mana_pool.is_empty());
        let gained = runner.state().players[0].life - before;
        assert!((1..=6).contains(&gained));
        changed += usize::from(gained != i32::from(first));
        assert!(roll_for_life(&mut runner, spells[1], |_, _| 0).is_empty());
    }
    assert!(changed > 0);
}

/// Clam-I-Am: só um 3 num d6 pode ser rolado de novo.
#[test]
fn clam_i_am_rerolls_only_a_three() {
    let mut threes = 0;
    for seed in 0..12 {
        let mut scenario = GameScenario::new_n_player(2, seed);
        scenario.at_phase(Phase::PreCombatMain);
        scenario.add_creature_from_oracle(P0, "Clam-I-Am", 1, 2, CLAM);
        let spells = life_rollers(&mut scenario, 1);
        let mut runner = scenario.build();
        let before = runner.state().players[0].life;
        let seen = roll_for_life(&mut runner, spells[0], |results, _| {
            assert_eq!(results, [3]);
            1
        });
        threes += seen.len();
        assert_ne!(runner.state().players[0].life - before, 3);
    }
    assert!(threes > 0);
}

/// Vedalken Squirrel-Whacker: entra com os dois resultados como base e troca um resultado
/// pela sua força base (o dado passa a valer a força antiga).
#[test]
fn squirrel_whacker_swaps_a_result_with_its_base_power() {
    let mut stats = std::collections::BTreeSet::new();
    for seed in 0..6 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::PreCombatMain);
        let whacker = scenario
            .add_creature_to_hand_from_oracle(P0, "Vedalken Squirrel-Whacker", 0, 0, WHACKER)
            .id();
        let spells = life_rollers(&mut scenario, 1);
        let mut runner = scenario.build();
        cast_plain(&mut runner, whacker);
        settle_with(&mut runner, |_| None);
        let object = &runner.state().objects[&whacker];
        assert_eq!(object.zone, Zone::Battlefield);
        let (power, toughness) = (object.power.unwrap(), object.toughness.unwrap());
        assert!((1..=6).contains(&power) && (1..=6).contains(&toughness));
        stats.insert((power, toughness));
        let before = runner.state().players[0].life;
        let mut rolled = 0;
        let seen = roll_for_life(&mut runner, spells[0], |results, options| {
            assert_eq!(options.len(), 2, "power or toughness");
            rolled = i32::from(results[0]);
            option_index(options, &DieResultChange::ExchangeWithBasePower { die: 0 })
        });
        assert_eq!(seen.len(), 1, "one result per roll");
        let object = &runner.state().objects[&whacker];
        assert_eq!(
            (object.power, object.toughness),
            (Some(rolled), Some(toughness))
        );
        assert_eq!(runner.state().players[0].life - before, power);
    }
    assert!(stats.len() > 1, "{stats:?}");
}

/// Elvish Impersonators: os dois resultados viram força e resistência base, para sempre.
#[test]
fn elvish_impersonators_keep_their_rolled_stats() {
    let mut scenario = GameScenario::new_n_player(2, 5);
    scenario.at_phase(Phase::PreCombatMain);
    let elf = scenario
        .add_creature_to_hand_from_oracle(P0, "Elvish Impersonators", 0, 0, IMPERSONATORS)
        .id();
    let spells = life_rollers(&mut scenario, 1);
    let mut runner = scenario.build();
    cast_plain(&mut runner, elf);
    settle_with(&mut runner, |_| None);
    let stats = |runner: &GameRunner| {
        let object = &runner.state().objects[&elf];
        (object.power, object.toughness)
    };
    let entered = stats(&runner);
    assert!(entered.0 > Some(0) && entered.1 > Some(0));
    roll_for_life(&mut runner, spells[0], |_, _| 0);
    assert_eq!(stats(&runner), entered, "a later roll changes nothing");
}

/// CR 706.6: o alvo rola um dado a mais e quem controla o Beeble escolhe qual ignorar; só na
/// próxima vez.
#[test]
fn bamboozling_beeble_picks_the_roll_another_player_ignores() {
    let third = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let beeble = scenario
        .add_creature_from_oracle(third, "Bamboozling Beeble", 1, 1, BEEBLE)
        .id();
    let spells = life_rollers(&mut scenario, 2);
    scenario.with_mana_pool(
        third,
        vec![ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        )],
    );
    let mut runner = scenario.build();
    for _ in 0..2 {
        runner.act(GameAction::PassPriority).expect("passes");
    }
    runner
        .act(GameAction::ActivateAbility {
            source_id: beeble,
            ability_index: 1,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activates");
    let mut kept = None;
    let answer = |waiting: &WaitingFor, kept: &mut Option<u8>| match waiting {
        WaitingFor::TargetSelection { .. } => Some(GameAction::SelectTargets {
            targets: vec![TargetRef::Player(P0)],
        }),
        WaitingFor::DieKeepChoice {
            player,
            results,
            ignorable_indices,
            ignore_count,
        } => {
            assert_eq!(*player, third, "the Beeble's controller picks");
            assert_eq!((results.len(), *ignore_count), (2, 1));
            assert_eq!(*ignorable_indices, [0, 1], "any of the rolls");
            *kept = Some(results[1]);
            Some(GameAction::SelectDieRolls {
                ignore_indices: vec![0],
            })
        }
        _ => None,
    };
    settle_with(&mut runner, |waiting| answer(waiting, &mut kept));
    let before = runner.state().players[0].life;
    cast_plain(&mut runner, spells[0]);
    settle_with(&mut runner, |waiting| answer(waiting, &mut kept));
    let kept_result = kept.take().expect("the roll was replaced");
    assert_eq!(
        runner.state().players[0].life - before,
        i32::from(kept_result)
    );
    cast_plain(&mut runner, spells[1]);
    settle_with(&mut runner, |waiting| answer(waiting, &mut kept));
    assert_eq!(kept, None, "only the next time");
}

/// CR 703.4g + CR 706.2: a rolagem para visitar Atrações é um dado como outro: a janela abre
/// antes da visita, o número mudado é o que acende, e a fase principal segue normal.
#[test]
fn night_shift_changes_the_roll_to_visit_attractions() {
    use engine::types::events::GameEvent;
    let mut visits = 0;
    for seed in 0..6 {
        let mut scenario = GameScenario::new_n_player(3, seed);
        scenario.at_phase(Phase::Upkeep);
        scenario.add_enchantment_from_oracle(P0, "Night Shift of the Living Dead", NIGHT_SHIFT);
        let ride = scenario.add_artifact_from_oracle(P0, "Quiet Ride", "").id();
        for player in [P0, P1, PlayerId(2)] {
            scenario.with_library_top(player, &["Quiet Card", "Quiet Card"]);
        }
        let mut runner = scenario.build();
        let object = runner.state_mut().objects.get_mut(&ride).unwrap();
        object.card_types.subtypes = vec!["Attraction".to_string()];
        object.base_card_types = object.card_types.clone();
        let mut rolled = None;
        let mut events = vec![];
        for _ in 0..40 {
            let waiting = runner.state().waiting_for.clone();
            let action = match &waiting {
                WaitingFor::DieRollAdjustment {
                    player,
                    results,
                    options,
                    ..
                } => {
                    assert_eq!(*player, P0);
                    let wanted = results[0] + 1;
                    rolled = Some(wanted);
                    runner
                        .state_mut()
                        .objects
                        .get_mut(&ride)
                        .unwrap()
                        .attraction_lights = vec![wanted];
                    GameAction::ChooseBranch {
                        index: option_index(options, &DieResultChange::Increase { die: 0 }),
                    }
                }
                WaitingFor::Priority { .. }
                    if runner.state().phase == Phase::PreCombatMain
                        && runner.state().stack.is_empty() =>
                {
                    break
                }
                WaitingFor::Priority { .. } => GameAction::PassPriority,
                other => panic!("unexpected prompt: {other:?}"),
            };
            events.extend(runner.act(action).expect("legal").events);
        }
        let rolled = rolled.expect("the roll to visit opens the window");
        assert_eq!(runner.state().phase, Phase::PreCombatMain);
        assert!(events.iter().any(|event| matches!(
            event,
            GameEvent::DieRolled { result: Some(result), natural: Some(natural), .. }
                if *result == rolled && natural + 1 == rolled
        )));
        visits += events
            .iter()
            .filter(|event| {
                matches!(event, GameEvent::AttractionVisited { attraction_id, roll, .. }
                    if *attraction_id == ride && *roll == rolled)
            })
            .count();
    }
    assert_eq!(visits, 6, "the changed result is what visits");
}
