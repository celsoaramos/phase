//! Cobertura de cartas, 31/12/2026: troca de texto, de controle e perda de mana.

use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::card_type::CoreType;
use engine::types::game_state::{CastPaymentMode, GameState, PileSide, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::keywords::Keyword;
use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

fn mana(color: ManaType, amount: usize) -> Vec<ManaUnit> {
    (0..amount)
        .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
        .collect()
}

fn has(runner: &GameRunner, id: ObjectId, keyword: &Keyword) -> bool {
    runner.state().objects[&id].has_keyword(keyword)
}

fn pool(runner: &GameRunner, player: PlayerId) -> Vec<ManaType> {
    runner.state().players[player.0 as usize]
        .mana_pool
        .units()
        .map(|unit| unit.color)
        .collect()
}

fn activation_index(runner: &GameRunner, id: ObjectId, text: &str) -> usize {
    runner.state().objects[&id]
        .abilities
        .iter()
        .position(|a| a.description.as_deref().is_some_and(|d| d.contains(text)))
        .unwrap_or_else(|| panic!("no ability with {text:?}"))
}

/// Resolve a pilha com respostas próprias para os pedidos.
fn settle_with(runner: &mut GameRunner, mut answer: impl FnMut(&WaitingFor) -> Option<GameAction>) {
    for _ in 0..80 {
        let waiting = runner.state().waiting_for.clone();
        let action = match (answer(&waiting), &waiting) {
            (Some(action), _) => action,
            (None, WaitingFor::Priority { .. }) if runner.state().stack.is_empty() => return,
            (None, WaitingFor::Priority { .. }) => GameAction::PassPriority,
            (None, WaitingFor::OrderTriggers { triggers, .. }) => GameAction::OrderTriggers {
                order: (0..triggers.len()).collect(),
            },
            (None, other) => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("the stack never settled");
}

fn pass_until(runner: &mut GameRunner, done: impl Fn(&GameState) -> bool) {
    for _ in 0..200 {
        if done(runner.state()) {
            return;
        }
        let action = match &runner.state().waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::DeclareAttackers { .. } => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    panic!("never got there");
}

// ---------------------------------------------------------------------------
// Caixas de texto
// ---------------------------------------------------------------------------

const EXCHANGE_OF_WORDS: &str = "When this enchantment enters, choose two target creatures. For as long as this enchantment remains on the battlefield, exchange the text boxes of those creatures.";
const LORD: &str = "Flying\nOther creatures you control get +1/+1.\n{T}: You gain 1 life.";
const GROWER: &str = "Trample\nWhenever you gain life, put a +1/+1 counter on this creature.";

/// CR 701.12h + CR 612.5: cada criatura fica com todo o texto da outra, inclusive a estática
/// que afeta outras criaturas; nome, tipos e P/R ficam. O que outra mágica concedeu fica onde
/// está (CR 612.3), e tudo volta quando o encantamento sai.
#[test]
fn exchange_of_words_swaps_the_rules_text_while_it_stays() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lord = scenario
        .add_creature(P0, "Quiet Lord", 2, 2)
        .from_oracle_text_with_keywords(&["Flying"], LORD)
        .id();
    let friend = scenario.add_creature(P0, "Quiet Friend", 1, 1).id();
    let grower = scenario
        .add_creature(P1, "Quiet Grower", 3, 3)
        .from_oracle_text_with_keywords(&["Trample"], GROWER)
        .id();
    let their_friend = scenario.add_creature(P1, "Their Friend", 1, 1).id();
    let gift = scenario
        .add_spell_to_hand_from_oracle(
            P0,
            "Quiet Gift",
            true,
            "Target creature gains vigilance until end of turn.",
        )
        .id();
    let words = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Exchange of Words", EXCHANGE_OF_WORDS)
        .id();
    let erase = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Erase", true, "Destroy target enchantment.")
        .id();
    let mut runner = scenario.build();
    runner.cast(gift).target_object(lord).resolve();
    runner.cast(words).target_objects(&[lord, grower]).resolve();

    let power = |runner: &GameRunner, id: ObjectId| runner.state().objects[&id].power;
    assert_eq!(runner.state().objects[&lord].name, "Quiet Lord");
    assert!(has(&runner, lord, &Keyword::Trample));
    assert!(!has(&runner, lord, &Keyword::Flying));
    assert!(
        has(&runner, lord, &Keyword::Vigilance),
        "a granted ability stays"
    );
    assert!(has(&runner, grower, &Keyword::Flying));
    assert!(!has(&runner, grower, &Keyword::Trample));
    assert!(!has(&runner, grower, &Keyword::Vigilance));
    assert_eq!(power(&runner, friend), Some(1), "no longer a lord");
    assert_eq!(power(&runner, their_friend), Some(2), "the other one is");
    assert_eq!(power(&runner, lord), Some(2));
    assert_eq!(power(&runner, grower), Some(3));

    // A habilidade desencadeada e a ativada mudaram de lugar.
    assert!(runner.state().objects[&lord].abilities.is_empty());
    assert_eq!(runner.state().objects[&lord].trigger_definitions.len(), 1);
    assert_eq!(runner.state().objects[&grower].trigger_definitions.len(), 0);
    let index = activation_index(&runner, grower, "You gain 1 life");
    runner.act(GameAction::PassPriority).expect("P1's priority");
    runner.activate(grower, index).resolve();
    assert_eq!(runner.life(P1), 21);

    pass_until(&mut runner, |state| {
        matches!(state.waiting_for, WaitingFor::Priority { player } if player == P0)
            && state.stack.is_empty()
    });
    runner.cast(erase).target_object(words).resolve();
    assert!(has(&runner, lord, &Keyword::Flying));
    assert!(!has(&runner, lord, &Keyword::Trample));
    assert!(has(&runner, grower, &Keyword::Trample));
    assert_eq!(power(&runner, friend), Some(2), "a lord again");
    assert_eq!(power(&runner, their_friend), Some(1));
}

/// CR 701.12a: se um dos alvos sai antes de resolver, nenhum dos dois muda.
#[test]
fn exchange_of_words_does_nothing_with_one_target_gone() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let lord = scenario
        .add_creature(P0, "Quiet Lord", 2, 2)
        .from_oracle_text_with_keywords(&["Flying"], LORD)
        .id();
    let grower = scenario
        .add_creature(P1, "Quiet Grower", 3, 3)
        .from_oracle_text_with_keywords(&["Trample"], GROWER)
        .id();
    let words = scenario
        .add_enchantment_to_hand_from_oracle(P0, "Exchange of Words", EXCHANGE_OF_WORDS)
        .id();
    let doom = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Doom", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    runner.cast(words).commit();
    let mut picks = vec![grower, lord];
    while !picks.is_empty() {
        let action = match &runner.state().waiting_for {
            WaitingFor::TriggerTargetSelection { .. } => GameAction::ChooseTarget {
                target: picks.pop().map(TargetRef::Object),
            },
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            other => panic!("unexpected prompt: {other:?}"),
        };
        runner.act(action).expect("legal");
    }
    assert!(!runner.state().stack.is_empty(), "the trigger waits");
    runner.cast(doom).target_object(lord).resolve();
    settle_with(&mut runner, |_| None);
    assert_ne!(runner.state().objects[&lord].zone, Zone::Battlefield);
    assert!(has(&runner, grower, &Keyword::Trample));
    assert!(!has(&runner, grower, &Keyword::Flying));
}

const DEADPOOL: &str = "As Deadpool enters, you may exchange his text box and another creature's.\nAt the beginning of your upkeep, you lose 3 life.\n{3}, Sacrifice this creature: Each other player draws a card.";

fn deadpool(accept: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let grower = scenario
        .add_creature(P1, "Quiet Grower", 3, 3)
        .from_oracle_text_with_keywords(&["Trample"], GROWER)
        .id();
    let bear = scenario.add_creature(P1, "Quiet Bear", 2, 2).id();
    let deadpool = scenario
        .add_creature_to_hand_from_oracle(P0, "Deadpool, Trading Card", 5, 3, DEADPOOL)
        .id();
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 6]);
    }
    let mut runner = scenario.build();
    runner
        .cast(deadpool)
        .replacement_choice(usize::from(!accept))
        .resolve();
    if accept {
        // O próprio Deadpool não está entre as opções.
        let WaitingFor::ChooseObjectsSelection { eligible, .. } = &runner.state().waiting_for
        else {
            panic!("{:?}", runner.state().waiting_for);
        };
        assert_eq!(*eligible, [grower, bear].map(TargetRef::Object).to_vec());
        runner
            .act(GameAction::SelectTargets {
                targets: vec![TargetRef::Object(grower)],
            })
            .expect("legal choice");
    }
    (runner, deadpool, grower)
}

/// CR 614.12a + CR 701.12h: a outra criatura é escolhida ao entrar, sem alvo.
#[test]
fn deadpool_trades_his_text_box_as_he_enters() {
    let (mut runner, deadpool, grower) = deadpool(true);
    assert_eq!(
        runner.state().objects[&deadpool].name,
        "Deadpool, Trading Card"
    );
    assert!(has(&runner, deadpool, &Keyword::Trample));
    assert!(!has(&runner, grower, &Keyword::Trample));
    activation_index(&runner, grower, "Each other player draws");
    let life = runner.life(P1);
    pass_until(&mut runner, |state| {
        state.active_player == P1 && state.phase == Phase::Draw
    });
    assert_eq!(runner.life(P1), life - 3, "the upkeep cost moved to them");
}

#[test]
fn deadpool_may_keep_his_text_box() {
    let (runner, deadpool, grower) = deadpool(false);
    assert!(!has(&runner, deadpool, &Keyword::Trample));
    assert!(has(&runner, grower, &Keyword::Trample));
    activation_index(&runner, deadpool, "Each other player draws");
}

// ---------------------------------------------------------------------------
// Mana não gasta
// ---------------------------------------------------------------------------

const MANA_SHORT: &str =
    "Tap all lands target player controls and that player loses all unspent mana.";

/// CR 106.4: a mana some; "essa mana se torna" de outro efeito ainda a substitui (CR 614.1a), e
/// "vocês não perdem mana conforme etapas e fases terminam" não a protege.
#[test]
fn mana_short_empties_the_target_players_pool() {
    for (keeper, left) in [
        (None, vec![]),
        (
            Some("Players don't lose unspent mana as steps and phases end."),
            vec![],
        ),
        (
            Some("If you would lose unspent mana, that mana becomes colorless instead."),
            vec![ManaType::Colorless; 2],
        ),
    ] {
        let mut scenario = GameScenario::new_n_player(3, 7);
        scenario.at_phase(Phase::PreCombatMain);
        let third = PlayerId(2);
        let lands: Vec<ObjectId> = [P1, P1, third]
            .iter()
            .map(|player| scenario.add_land(*player, "Quiet Field").id())
            .collect();
        if let Some(text) = keeper {
            scenario.add_enchantment_from_oracle(P1, "Quiet Keeper", text);
        }
        let short = scenario
            .add_spell_to_hand_from_oracle(P0, "Mana Short", true, MANA_SHORT)
            .id();
        for player in [P0, P1, third] {
            scenario.with_mana_pool(player, mana(ManaType::Green, 2));
        }
        let mut runner = scenario.build();
        runner.cast(short).target_player(P1).resolve();
        assert_eq!(pool(&runner, P1), left, "{keeper:?}");
        assert_eq!(pool(&runner, third).len(), 2);
        assert_eq!(pool(&runner, P0).len(), 2);
        let tapped: Vec<bool> = lands
            .iter()
            .map(|id| runner.state().objects[id].tapped)
            .collect();
        assert_eq!(tapped, [true, true, false]);
    }
}

const POWER_SINK: &str = "Counter target spell unless its controller pays {X}. If that player doesn't, they tap all lands with mana abilities they control and lose all unspent mana.";

/// CR 118.12a: só quem não pagou vira os terrenos e perde a mana.
#[test]
fn power_sink_empties_the_pool_only_when_unpaid() {
    for pays in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let land = scenario
            .add_land_from_oracle(P0, "Quiet Field", "{T}: Add {G}.")
            .id();
        let rest = scenario
            .add_spell_to_hand_from_oracle(P0, "Quiet Rest", true, "You gain 4 life.")
            .id();
        let sink = scenario
            .add_spell_to_hand(P1, "Power Sink", true)
            .from_oracle_text(POWER_SINK)
            .with_mana_cost(ManaCost::Cost {
                generic: 0,
                shards: vec![ManaCostShard::X, ManaCostShard::Blue],
            })
            .id();
        scenario.with_mana_pool(P0, mana(ManaType::Green, 3));
        scenario.with_mana_pool(P1, mana(ManaType::Blue, 3));
        let mut runner = scenario.build();
        runner.cast(rest).commit();
        runner.act(GameAction::PassPriority).expect("P1's priority");
        runner.cast(sink).x(2).target_object(rest).commit();
        settle_with(&mut runner, |waiting| match waiting {
            WaitingFor::UnlessPayment { .. } => Some(GameAction::PayUnlessCost { pay: pays }),
            _ => None,
        });
        assert_eq!(runner.life(P0), if pays { 24 } else { 20 });
        assert_eq!(pool(&runner, P0).len(), usize::from(pays));
        assert_eq!(runner.state().objects[&land].tapped, !pays);
    }
}

// ---------------------------------------------------------------------------
// Trocas de controle
// ---------------------------------------------------------------------------

fn attach(runner: &mut GameRunner, attachment: ObjectId, host: ObjectId) {
    let state = runner.state_mut();
    state.objects.get_mut(&attachment).unwrap().attached_to = Some(AttachTarget::Object(host));
    let host = state.objects.get_mut(&host).unwrap();
    host.attachments.push(attachment);
    state.layers_dirty.mark_full();
}

fn controller(runner: &GameRunner, id: ObjectId) -> PlayerId {
    runner.state().objects[&id].controller
}

const GAUNTLETS: &str = "{5}, Sacrifice this artifact: Exchange control of target artifact, creature, or land you control and target permanent an opponent controls that shares one of those types with it. If those permanents are exchanged this way, destroy all Auras attached to them.";

/// CR 601.2c + CR 701.12b: o segundo alvo compartilha artefato, criatura ou terreno com o
/// primeiro; trocados, as Auras dos dois são destruídas e as outras ficam.
#[test]
fn gauntlets_of_chaos_exchanges_and_destroys_the_auras() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let gauntlets = scenario
        .add_artifact_from_oracle(P0, "Gauntlets of Chaos", GAUNTLETS)
        .id();
    let mine = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Quiet Ox", 3, 3).id();
    let bystander = scenario.add_creature(PlayerId(2), "Quiet Cow", 3, 3).id();
    let relic = scenario
        .add_artifact_from_oracle(P1, "Quiet Relic", "{T}: You gain 1 life.")
        .id();
    let hosts = [mine, theirs, bystander];
    let auras: Vec<ObjectId> = hosts
        .iter()
        .map(|_| {
            scenario
                .add_enchantment_from_oracle(
                    P0,
                    "Quiet Mantle",
                    "Enchant creature\nEnchanted creature gets +1/+1.",
                )
                .with_subtypes(vec!["Aura"])
                .id()
        })
        .collect();
    scenario.with_mana_pool(P0, mana(ManaType::Colorless, 5));
    let mut runner = scenario.build();
    for (aura, host) in auras.iter().zip(hosts) {
        attach(&mut runner, *aura, host);
    }
    let index = activation_index(&runner, gauntlets, "Exchange control");
    let mut second = None;
    runner
        .act(GameAction::ActivateAbility {
            source_id: gauntlets,
            ability_index: index,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activation");
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::TargetSelection { selection, .. } => {
            let legal = &selection.current_legal_targets;
            let pick = if legal.contains(&TargetRef::Object(mine)) {
                mine
            } else {
                second = Some(legal.clone());
                theirs
            };
            Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(pick)),
            })
        }
        _ => None,
    });
    let second = second.expect("a second target");
    assert!(second.contains(&TargetRef::Object(bystander)));
    assert!(
        !second.contains(&TargetRef::Object(relic)),
        "no shared type"
    );
    assert_eq!(controller(&runner, mine), P1);
    assert_eq!(controller(&runner, theirs), P0);
    let on_battlefield: Vec<bool> = auras
        .iter()
        .map(|id| runner.state().objects[id].zone == Zone::Battlefield)
        .collect();
    assert_eq!(on_battlefield, [false, false, true]);
}

const LEGERDEMAIN: &str = "Exchange control of target artifact or creature and another target permanent that shares one of those types with it. (This effect lasts indefinitely.)";

/// CR 205.2a: "one of those types" é artefato ou criatura; encantamento em comum não basta.
#[test]
fn legerdemain_needs_a_shared_artifact_or_creature_type() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Quiet Ox", 3, 3).id();
    let relic = scenario
        .add_artifact_from_oracle(P1, "Quiet Relic", "{T}: You gain 1 life.")
        .id();
    let trick = scenario
        .add_spell_to_hand_from_oracle(P0, "Legerdemain", false, LEGERDEMAIN)
        .id();
    let mut runner = scenario.build();
    for id in [mine, relic] {
        let object = runner.state_mut().objects.get_mut(&id).unwrap();
        object.card_types.core_types.push(CoreType::Enchantment);
        object
            .base_card_types
            .core_types
            .push(CoreType::Enchantment);
    }
    let card_id = runner.state().objects[&trick].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: trick,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
    let mut offered = vec![];
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::TargetSelection { selection, .. } => {
            offered.push(selection.current_legal_targets.clone());
            let pick = if offered.len() == 1 { mine } else { theirs };
            Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(pick)),
            })
        }
        _ => None,
    });
    assert_eq!(offered[1], vec![TargetRef::Object(theirs)]);
    assert_eq!(controller(&runner, mine), P1);
    assert_eq!(controller(&runner, theirs), P0);
}

const CONFUSION: &str = "Whenever an artifact, creature, or enchantment enters, its controller chooses target permanent another player controls that shares a card type with it. Exchange control of those permanents.";

/// CR 601.2c: quem controla a permanente que entrou escolhe o alvo, entre as dos outros
/// jogadores que compartilham um tipo com ela.
#[test]
fn confusion_in_the_ranks_lets_the_entering_side_choose() {
    let third = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let ranks = scenario
        .add_enchantment_from_oracle(P1, "Confusion in the Ranks", CONFUSION)
        .id();
    let mine = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let theirs = scenario.add_creature(P1, "Quiet Ox", 3, 3).id();
    let far = scenario.add_creature(third, "Quiet Cow", 4, 4).id();
    let relic = scenario
        .add_artifact_from_oracle(third, "Quiet Relic", "{T}: You gain 1 life.")
        .id();
    let entering = scenario.add_creature_to_hand(P0, "Quiet Cub", 1, 1).id();
    let mut runner = scenario.build();
    runner.cast(entering).commit();
    let mut offered = None;
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::TriggerTargetSelection {
            player, selection, ..
        } => {
            assert_eq!(*player, P0, "the entering creature's controller chooses");
            offered = Some(selection.current_legal_targets.clone());
            Some(GameAction::ChooseTarget {
                target: Some(TargetRef::Object(far)),
            })
        }
        _ => None,
    });
    let offered = offered.expect("a choice");
    assert_eq!(offered.len(), 2, "{offered:?}");
    for (id, legal) in [
        (theirs, true),
        (far, true),
        (mine, false),
        (entering, false),
        (relic, false),
        (ranks, false),
    ] {
        assert_eq!(offered.contains(&TargetRef::Object(id)), legal, "{id:?}");
    }
    assert_eq!(controller(&runner, entering), third);
    assert_eq!(controller(&runner, far), P0);
    assert_eq!(controller(&runner, theirs), P1);
}

// ---------------------------------------------------------------------------
// Pilhas
// ---------------------------------------------------------------------------

const INTRUDE: &str = "Reveal the top five cards of your library and separate them into two piles. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard. Create a 0/0 colorless Thopter artifact creature token with flying, then put a +1/+1 counter on it for each card put into your graveyard this way.";

const STEAM_AUGURY: &str = "Reveal the top five cards of your library and separate them into two piles. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard.";

/// Você separa duas cartas de três; o terceiro jogador escolhe a pilha de duas.
fn your_piles(name: &str, text: &str) -> GameRunner {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(
        P0,
        &["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"],
    );
    let intrude = scenario
        .add_spell_to_hand_from_oracle(P0, name, true, text)
        .id();
    let mut runner = scenario.build();
    let top: Vec<ObjectId> = runner.state().players[0]
        .library
        .iter()
        .take(5)
        .copied()
        .collect();
    let third = PlayerId(2);
    runner.cast(intrude).commit();
    let mut asked = vec![];
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::SeparatePilesPartition {
            player, eligible, ..
        } => {
            assert_eq!(*player, P0, "you separate them");
            assert_eq!(eligible.iter().copied().collect::<Vec<_>>(), top);
            Some(GameAction::SubmitPilePartition {
                pile_a: top[..2].to_vec(),
            })
        }
        WaitingFor::SeparatePilesChooseOpponent {
            player, candidates, ..
        } => {
            assert_eq!(*player, P0);
            assert_eq!(*candidates, vec![P1, third]);
            Some(GameAction::ChoosePileOpponent { opponent: third })
        }
        WaitingFor::SeparatePilesChoice { player, .. } => {
            asked.push(*player);
            Some(GameAction::ChoosePile { pile: PileSide::A })
        }
        _ => None,
    });
    assert_eq!(asked, [third]);
    let zone = |id: &ObjectId| runner.state().objects[id].zone;
    assert!(top[..2].iter().all(|id| zone(id) == Zone::Hand));
    assert!(top[2..].iter().all(|id| zone(id) == Zone::Graveyard));
    runner
}

/// CR 700.3: você separa as cartas reveladas e um oponente escolhe a pilha.
#[test]
fn steam_augury_lets_an_opponent_choose_your_pile() {
    your_piles("Steam Augury", STEAM_AUGURY);
}

/// A ficha conta as cartas que foram para o cemitério deste modo.
#[test]
fn intrude_on_the_mind_counts_the_pile_put_into_the_graveyard() {
    let runner = your_piles("Intrude on the Mind", INTRUDE);
    let thopter = runner
        .state()
        .battlefield
        .iter()
        .map(|id| &runner.state().objects[id])
        .find(|object| object.is_token)
        .expect("the Thopter");
    assert_eq!((thopter.power, thopter.toughness), (Some(3), Some(3)));
}
