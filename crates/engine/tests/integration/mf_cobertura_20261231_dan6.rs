//! Cobertura de cartas, 31/12/2026: fichas com nome de carta e mana de uso restrito.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::card::CardFace;
use engine::types::card_type::{CardType, CoreType};
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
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
