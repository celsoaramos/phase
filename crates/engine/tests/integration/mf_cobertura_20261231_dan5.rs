//! Cobertura de cartas, 31/12/2026: porta-bandeiras, mana de certa origem e pilhas.

use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::game_state::{CastPaymentMode, PileSide, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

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

fn begin_cast(runner: &mut GameRunner, spell: ObjectId) {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("castable");
}

/// As opções oferecidas agora ao escolher um alvo de mágica ou habilidade ativada.
fn offered(runner: &GameRunner) -> Vec<TargetRef> {
    match &runner.state().waiting_for {
        WaitingFor::TargetSelection { selection, .. } => selection.current_legal_targets.clone(),
        other => panic!("not choosing targets: {other:?}"),
    }
}

fn pick(runner: &mut GameRunner, target: TargetRef) {
    runner
        .act(GameAction::ChooseTarget {
            target: Some(target),
        })
        .expect("legal target");
}

const FLAGBEARER: &str = "While an opponent is choosing targets as part of casting a spell they control or activating an ability they control, that player must choose at least one Flagbearer on the battlefield if able.";

struct Flags {
    runner: GameRunner,
    mine: ObjectId,
    guard: ObjectId,
    other: ObjectId,
    pinger: ObjectId,
    spells: Vec<ObjectId>,
}

/// P1 tem a Coalition Honor Guard; o terceiro jogador, um Flagbearer sem a habilidade.
fn flags(caster: PlayerId, spells: &[&str]) -> Flags {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    let guard = scenario
        .add_creature_from_oracle(P1, "Coalition Honor Guard", 2, 4, FLAGBEARER)
        .with_subtypes(vec!["Human", "Flagbearer"])
        .id();
    scenario.add_creature(P1, "Quiet Ox", 3, 3);
    let other = scenario
        .add_creature(PlayerId(2), "Quiet Banner", 1, 1)
        .with_subtypes(vec!["Flagbearer"])
        .id();
    let pinger = scenario
        .add_creature_from_oracle(
            P0,
            "Quiet Archer",
            1,
            1,
            "{0}: Quiet Archer deals 1 damage to any target.",
        )
        .id();
    let spells = spells
        .iter()
        .map(|text| {
            scenario
                .add_spell_to_hand_from_oracle(caster, "Quiet Spell", true, text)
                .id()
        })
        .collect();
    Flags {
        runner: scenario.build(),
        mine,
        guard,
        other,
        pinger,
        spells,
    }
}

fn objects(ids: &[ObjectId]) -> Vec<TargetRef> {
    ids.iter().copied().map(TargetRef::Object).collect()
}

/// CR 601.2c: vale para mágica e habilidade ativada do oponente, com qualquer Flagbearer em
/// campo; com dois alvos basta um deles.
#[test]
fn coalition_honor_guard_draws_an_opponents_targets() {
    let mut f = flags(
        P0,
        &[
            "Quiet Spell deals 1 damage to any target.",
            "Quiet Spell deals 1 damage to each of two targets.",
        ],
    );
    begin_cast(&mut f.runner, f.spells[0]);
    assert_eq!(offered(&f.runner), objects(&[f.guard, f.other]));
    let guard = TargetRef::Object(f.guard);
    pick(&mut f.runner, guard.clone());
    settle_with(&mut f.runner, |_| None);

    f.runner
        .act(GameAction::ActivateAbility {
            source_id: f.pinger,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("activation");
    assert_eq!(offered(&f.runner), objects(&[f.guard, f.other]));
    pick(&mut f.runner, guard);
    settle_with(&mut f.runner, |_| None);

    begin_cast(&mut f.runner, f.spells[1]);
    let first = offered(&f.runner);
    assert!(first.contains(&TargetRef::Player(P1)), "{first:?}");
    pick(&mut f.runner, TargetRef::Object(f.mine));
    assert_eq!(offered(&f.runner), objects(&[f.guard, f.other]));
}

/// CR 101.3: sem um Flagbearer possível, a mágica escolhe à vontade; e a exigência não vale
/// para quem controla a Guard.
#[test]
fn coalition_honor_guard_asks_only_opponents_and_only_if_able() {
    let mut f = flags(P0, &["Target player gains 2 life."]);
    begin_cast(&mut f.runner, f.spells[0]);
    assert_eq!(offered(&f.runner).len(), 3);

    let mut f = flags(P1, &["Quiet Spell deals 1 damage to any target."]);
    f.runner
        .act(GameAction::PassPriority)
        .expect("P1's priority");
    begin_cast(&mut f.runner, f.spells[0]);
    assert!(offered(&f.runner).contains(&TargetRef::Object(f.mine)));
}

/// Habilidade desencadeada não precisa ter um Flagbearer como alvo.
#[test]
fn coalition_honor_guard_leaves_triggered_abilities_alone() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mine = scenario.add_creature(P0, "Quiet Bear", 2, 2).id();
    scenario
        .add_creature_from_oracle(P1, "Coalition Honor Guard", 2, 4, FLAGBEARER)
        .with_subtypes(vec!["Human", "Flagbearer"]);
    let entering = scenario
        .add_creature_to_hand_from_oracle(
            P0,
            "Quiet Herald",
            1,
            1,
            "When this creature enters, target creature gets -2/-2 until end of turn.",
        )
        .id();
    let mut runner = scenario.build();
    runner.cast(entering).commit();
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::TriggerTargetSelection { selection, .. } => {
            let target = TargetRef::Object(mine);
            assert!(selection.current_legal_targets.contains(&target));
            Some(GameAction::ChooseTarget {
                target: Some(target),
            })
        }
        _ => None,
    });
    assert_eq!(runner.state().objects[&mine].zone, Zone::Graveyard);
}

/// A Aura faz da criatura um Flagbearer, e é a habilidade da Aura que cobra.
#[test]
fn coalition_flag_makes_the_enchanted_creature_a_flagbearer() {
    let text =
        format!("Enchant creature you control\nEnchanted creature is a Flagbearer.\n{FLAGBEARER}");
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = scenario.add_creature(P1, "Quiet Ox", 3, 3).id();
    scenario.add_creature(P1, "Quiet Cow", 3, 3);
    scenario.add_creature(P0, "Quiet Bear", 2, 2);
    let flag = scenario
        .add_enchantment_from_oracle(P1, "Coalition Flag", &text)
        .with_subtypes(vec!["Aura"])
        .id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Quiet Doom", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&flag).unwrap().attached_to = Some(AttachTarget::Object(host));
        state.objects.get_mut(&host).unwrap().attachments.push(flag);
        state.layers_dirty.mark_full();
    }
    // Com um só alvo possível, ele é escolhido sozinho.
    runner.cast(spell).commit();
    settle_with(&mut runner, |_| None);
    assert_eq!(runner.state().objects[&host].zone, Zone::Graveyard);
}

// ---------------------------------------------------------------------------
// Mana de certa origem
// ---------------------------------------------------------------------------

const SUPERION: &str = "Spend only mana produced by creatures to cast this spell.";
const IMPERIOSAUR: &str = "Spend only mana produced by basic lands to cast this spell.";
const TAP_FOR_GREEN: &str = "{T}: Add {G}.";

/// Tenta conjurar `text` ({1}{G}) com duas fontes: `true` se resolve em campo.
fn cast_with(text: &str, sources: impl FnOnce(&mut GameScenario) -> Vec<ObjectId>) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sources = sources(&mut scenario);
    let spell = scenario
        .add_creature_to_hand_from_oracle(P0, "Quiet Colossus", 5, 6, text)
        .with_mana_cost(ManaCost::Cost {
            generic: 1,
            shards: vec![ManaCostShard::Green],
        })
        .id();
    let mut runner = scenario.build();
    let done = runner.cast(spell).try_resolve().is_ok()
        && runner.state().objects[&spell].zone == Zone::Battlefield;
    if !done {
        assert!(
            sources.iter().all(|id| !runner.state().objects[id].tapped),
            "nothing is tapped for a spell that can't be paid for"
        );
    }
    done
}

fn mana_creature(scenario: &mut GameScenario) -> ObjectId {
    scenario
        .add_creature_from_oracle(P0, "Quiet Druid", 1, 1, TAP_FOR_GREEN)
        .id()
}

/// CR 106.3: a mana guarda quem a produziu; terrenos não pagam a Superion.
#[test]
fn myr_superion_is_paid_for_by_creatures_only() {
    assert!(cast_with(SUPERION, |s| vec![
        mana_creature(s),
        mana_creature(s)
    ]));
    assert!(!cast_with(SUPERION, |s| vec![
        mana_creature(s),
        s.add_basic_land(P0, ManaColor::Green)
    ]));
    assert!(!cast_with(SUPERION, |s| vec![
        s.add_basic_land(P0, ManaColor::Green),
        s.add_basic_land(P0, ManaColor::Green)
    ]));
    assert!(cast_with("Vigilance", |s| vec![
        mana_creature(s),
        s.add_basic_land(P0, ManaColor::Green)
    ]));
}

/// Terreno não básico e criatura não pagam a Imperiosaur, mesmo com a mana já na reserva.
#[test]
fn imperiosaur_is_paid_for_by_basic_lands_only() {
    assert!(cast_with(IMPERIOSAUR, |s| vec![
        s.add_basic_land(P0, ManaColor::Green),
        s.add_basic_land(P0, ManaColor::Green)
    ]));
    assert!(!cast_with(IMPERIOSAUR, |s| vec![
        s.add_basic_land(P0, ManaColor::Green),
        s.add_land_from_oracle(P0, "Quiet Field", TAP_FOR_GREEN)
            .id()
    ]));
    assert!(!cast_with(IMPERIOSAUR, |s| vec![
        s.add_basic_land(P0, ManaColor::Green),
        mana_creature(s)
    ]));
    assert!(!cast_with(IMPERIOSAUR, |s| {
        s.with_mana_pool(
            P0,
            vec![ManaUnit::new(ManaType::Green, ObjectId(0), false, vec![])],
        );
        vec![s.add_basic_land(P0, ManaColor::Green)]
    }));
}

const FORGOTTEN_LORE: &str = "Target opponent chooses a card in your graveyard. You may pay {G}. If you do, repeat this process except that opponent can't choose a card already chosen for Forgotten Lore. Then put the last chosen card into your hand.";

/// Três cartas no seu cemitério e uma no do oponente; `payments` pagamentos aceitos com `mana`
/// disponível. O terceiro jogador é o alvo e escolhe sempre a última carta oferecida.
/// Devolve as ofertas de cada rodada e a zona final das suas três cartas.
fn forgotten_lore(payments: usize) -> (Vec<Vec<ObjectId>>, Vec<ObjectId>, Vec<Zone>) {
    lore("Forgotten Lore", FORGOTTEN_LORE, ManaType::Green, payments)
}

fn lore(
    name: &str,
    text: &str,
    color: ManaType,
    payments: usize,
) -> (Vec<Vec<ObjectId>>, Vec<ObjectId>, Vec<Zone>) {
    let third = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    let mine: Vec<ObjectId> = ["Old Bear", "Old Ox", "Old Elk"]
        .iter()
        .map(|name| scenario.add_creature_to_graveyard(P0, name, 2, 2).id())
        .collect();
    let theirs = scenario
        .add_creature_to_graveyard(P1, "Their Bear", 2, 2)
        .id();
    let lore = scenario
        .add_spell_to_hand_from_oracle(P0, name, false, text)
        .id();
    scenario.with_mana_pool(
        P0,
        (0..payments)
            .map(|_| ManaUnit::new(color, ObjectId(0), false, vec![]))
            .collect(),
    );
    let mut runner = scenario.build();
    begin_cast(&mut runner, lore);
    assert_eq!(
        offered(&runner),
        [TargetRef::Player(P1), TargetRef::Player(third)]
    );
    pick(&mut runner, TargetRef::Player(third));
    let mut offers: Vec<Vec<ObjectId>> = vec![];
    let mut paid = 0;
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
            assert_eq!(*player, third, "the targeted opponent chooses");
            offers.push(cards.clone());
            Some(GameAction::SelectCards {
                cards: vec![*cards.last().expect("a card to choose")],
            })
        }
        WaitingFor::OptionalEffectChoice { player, .. } => {
            assert_eq!(*player, P0);
            let accept = paid < payments;
            paid += usize::from(accept);
            Some(GameAction::DecideOptionalEffect { accept })
        }
        _ => None,
    });
    assert_eq!(runner.state().objects[&theirs].zone, Zone::Graveyard);
    let zones = mine
        .iter()
        .map(|id| runner.state().objects[id].zone)
        .collect();
    (offers, mine, zones)
}

/// CR 608.2c: sem pagar, a única carta escolhida vai para a mão.
#[test]
fn forgotten_lore_returns_the_only_card_chosen() {
    let (offers, mine, zones) = forgotten_lore(0);
    assert_eq!(offers, [mine]);
    assert_eq!(zones, [Zone::Graveyard, Zone::Graveyard, Zone::Hand]);
}

/// Cada pagamento repete a escolha sem as cartas já escolhidas, e só a última vai para a mão.
#[test]
fn forgotten_lore_repeats_without_the_cards_already_chosen() {
    let (offers, mine, zones) = forgotten_lore(1);
    assert_eq!(offers, [mine.clone(), mine[..2].to_vec()]);
    assert_eq!(zones, [Zone::Graveyard, Zone::Hand, Zone::Graveyard]);
}

/// Pagar sem haver carta nova pula a escolha; a última escolhida continua valendo.
#[test]
fn forgotten_lore_keeps_the_last_card_when_none_is_left_to_choose() {
    let (offers, mine, zones) = forgotten_lore(3);
    assert_eq!(
        offers,
        [mine.clone(), mine[..2].to_vec(), mine[..1].to_vec()]
    );
    assert_eq!(zones, [Zone::Hand, Zone::Graveyard, Zone::Graveyard]);
}

/// A mesma carta em preto: repete por {B}.
#[test]
fn shrouded_lore_repeats_for_black_mana() {
    let text = FORGOTTEN_LORE
        .replace("{G}", "{B}")
        .replace("Forgotten Lore", "Shrouded Lore");
    let (offers, mine, zones) = lore("Shrouded Lore", &text, ManaType::Black, 1);
    assert_eq!(offers, [mine.clone(), mine[..2].to_vec()]);
    assert_eq!(zones, [Zone::Graveyard, Zone::Hand, Zone::Graveyard]);
}

const TRUTH_OR_TALE: &str = "Reveal the top five cards of your library and separate them into two piles. An opponent chooses one of those piles. Put a card from the chosen pile into your hand, then put all other cards revealed this way on the bottom of your library in any order.";
const RIDDLES: &str = "Look at the top four cards of your library and separate them into a face-down pile and a face-up pile. An opponent chooses one of the piles. Put that pile into your hand and the other into your graveyard.";
const HOSTILE: &str = "Exile the top three cards of your library in a face-down pile, then exile the top three cards of your library in another face-down pile. Look at the cards in each pile, then turn a pile of your choice face up. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard. You lose 3 life.";

/// Conjura uma carta de pilhas com dez cartas no seu grimório, em mesa de três.
fn pile_spell(name: &str, text: &str) -> (GameRunner, Vec<ObjectId>) {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(
        P0,
        &["A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8", "A9", "A10"],
    );
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, true, text)
        .id();
    let mut runner = scenario.build();
    let library = runner.state().players[0].library.iter().copied().collect();
    begin_cast(&mut runner, spell);
    (runner, library)
}

/// O nome que `viewer` vê para cada carta.
fn seen_names(runner: &GameRunner, viewer: PlayerId, cards: &[ObjectId]) -> Vec<String> {
    let view = engine::game::visibility::filter_state_for_viewer(runner.state(), viewer);
    cards
        .iter()
        .map(|id| view.objects[id].name.clone())
        .collect()
}

fn hidden_from(runner: &GameRunner, viewer: PlayerId, cards: &[ObjectId]) -> bool {
    let real: Vec<String> = cards
        .iter()
        .map(|id| runner.state().objects[id].name.clone())
        .collect();
    seen_names(runner, viewer, cards)
        .iter()
        .zip(&real)
        .all(|(seen, real)| seen != real)
}

/// Responde até o pedido `stop`, sem respondê-lo.
fn advance_to(runner: &mut GameRunner, stop: impl Fn(&WaitingFor) -> bool) {
    for _ in 0..20 {
        let waiting = runner.state().waiting_for.clone();
        if stop(&waiting) {
            return;
        }
        assert!(
            matches!(waiting, WaitingFor::Priority { .. }) && !runner.state().stack.is_empty(),
            "unexpected prompt: {waiting:?}"
        );
        runner.act(GameAction::PassPriority).expect("pass");
    }
    panic!("the prompt never came");
}

fn zones_of(runner: &GameRunner, cards: &[ObjectId]) -> Vec<Zone> {
    cards
        .iter()
        .map(|id| runner.state().objects[id].zone)
        .collect()
}

/// CR 700.3: da pilha escolhida você fica com uma carta; todas as outras reveladas vão para o
/// fundo do grimório.
fn truth_or_tale(chosen: PileSide) -> (GameRunner, Vec<ObjectId>, Vec<ObjectId>) {
    let (mut runner, library) = pile_spell("Truth or Tale", TRUTH_OR_TALE);
    let third = PlayerId(2);
    let mut pool = vec![];
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::SeparatePilesPartition { player, .. } => {
            assert_eq!(*player, P0);
            Some(GameAction::SubmitPilePartition {
                pile_a: library[..2].to_vec(),
            })
        }
        WaitingFor::SeparatePilesChooseOpponent { .. } => {
            Some(GameAction::ChoosePileOpponent { opponent: third })
        }
        WaitingFor::SeparatePilesChoice { player, .. } => {
            assert_eq!(*player, third);
            Some(GameAction::ChoosePile { pile: chosen })
        }
        WaitingFor::ChooseFromZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P0, "you pick from the chosen pile");
            pool.clone_from(cards);
            Some(GameAction::SelectCards {
                cards: vec![cards[1]],
            })
        }
        other => arrange(other),
    });
    (runner, library, pool)
}

/// A ordem das cartas que vão para o fundo.
fn arrange(waiting: &WaitingFor) -> Option<GameAction> {
    match waiting {
        WaitingFor::EffectZoneChoice { player, cards, .. } => {
            assert_eq!(*player, P0, "you order the rest");
            assert_eq!(cards.len(), 4);
            Some(GameAction::SelectCards {
                cards: cards.clone(),
            })
        }
        _ => None,
    }
}

#[test]
fn truth_or_tale_takes_one_card_from_the_chosen_pile() {
    let (runner, library, pool) = truth_or_tale(PileSide::B);
    assert_eq!(pool, library[2..5]);
    assert_eq!(
        zones_of(&runner, &library[..5]),
        [
            Zone::Library,
            Zone::Library,
            Zone::Library,
            Zone::Hand,
            Zone::Library
        ]
    );
    let now: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();
    assert_eq!(now[..5], library[5..], "the rest went to the bottom");
    assert_eq!(now.len(), 9);
}

/// CR 701.20e: só você vê a pilha virada para baixo; a outra é vista por quem escolhe.
#[test]
fn riddles_in_the_dark_hides_the_face_down_pile_from_the_chooser() {
    let third = PlayerId(2);
    let (mut runner, library) = pile_spell("Riddles in the Dark", RIDDLES);
    advance_to(&mut runner, |waiting| {
        matches!(waiting, WaitingFor::SeparatePilesPartition { .. })
    });
    assert_eq!(
        seen_names(&runner, P0, &library[..4]),
        ["A1", "A2", "A3", "A4"]
    );
    assert!(hidden_from(&runner, third, &library[..4]));
    runner
        .act(GameAction::SubmitPilePartition {
            pile_a: library[..1].to_vec(),
        })
        .expect("piles");
    runner
        .act(GameAction::ChoosePileOpponent { opponent: third })
        .expect("chooser");
    assert!(hidden_from(&runner, third, &library[..1]));
    assert_eq!(
        seen_names(&runner, third, &library[1..4]),
        ["A2", "A3", "A4"]
    );
    runner
        .act(GameAction::ChoosePile { pile: PileSide::A })
        .expect("face-down pile");
    settle_with(&mut runner, |_| None);
    assert_eq!(
        zones_of(&runner, &library[..5]),
        [
            Zone::Hand,
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Graveyard,
            Zone::Library
        ]
    );
    assert!(hidden_from(&runner, third, &library[..1]));
}

/// CR 406.3: as duas pilhas são exiladas viradas para baixo; você vira uma, e quem escolhe só
/// conhece essa.
#[test]
fn hostile_negotiations_turns_the_pile_you_choose_face_up() {
    let third = PlayerId(2);
    let (mut runner, library) = pile_spell("Hostile Negotiations", HOSTILE);
    advance_to(&mut runner, |waiting| {
        matches!(waiting, WaitingFor::SeparatePilesChoice { .. })
    });
    let WaitingFor::SeparatePilesChoice {
        player, current, ..
    } = &runner.state().waiting_for
    else {
        unreachable!()
    };
    assert_eq!(*player, P0, "you choose the pile to turn face up");
    assert_eq!(
        current.pile_a.iter().copied().collect::<Vec<_>>(),
        library[..3]
    );
    assert_eq!(
        current.pile_b.iter().copied().collect::<Vec<_>>(),
        library[3..6]
    );
    assert!(hidden_from(&runner, third, &library[..6]));
    assert_eq!(
        seen_names(&runner, P0, &library[..6]),
        ["A1", "A2", "A3", "A4", "A5", "A6"]
    );
    runner
        .act(GameAction::ChoosePile { pile: PileSide::B })
        .expect("turn the second pile face up");
    runner
        .act(GameAction::ChoosePileOpponent { opponent: third })
        .expect("chooser");
    assert!(hidden_from(&runner, third, &library[..3]));
    assert_eq!(
        seen_names(&runner, third, &library[3..6]),
        ["A4", "A5", "A6"]
    );
    // A pilha A são as cartas viradas para baixo.
    runner
        .act(GameAction::ChoosePile { pile: PileSide::B })
        .expect("face-up pile");
    settle_with(&mut runner, |_| None);
    assert_eq!(zones_of(&runner, &library[..3]), [Zone::Graveyard; 3]);
    assert_eq!(zones_of(&runner, &library[3..6]), [Zone::Hand; 3]);
    assert_eq!(runner.state().players[0].life, 17);
}

const CURATOR: &str = "Flying\nWhen this creature enters, look at the top five cards of your library and separate them into a face-down pile and a face-up pile. An opponent chooses one of those piles. Put that pile into your hand and the other into your graveyard.";

/// A mesma separação numa habilidade desencadeada.
#[test]
fn curator_of_destinies_separates_a_face_down_and_a_face_up_pile() {
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.with_library_top(P0, &["A1", "A2", "A3", "A4", "A5", "A6"]);
    let curator = scenario
        .add_creature_to_hand_from_oracle(P0, "Curator of Destinies", 5, 5, CURATOR)
        .id();
    let mut runner = scenario.build();
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();
    begin_cast(&mut runner, curator);
    settle_with(&mut runner, |waiting| match waiting {
        WaitingFor::SeparatePilesPartition {
            player, eligible, ..
        } => {
            assert_eq!(*player, P0);
            assert_eq!(eligible.len(), 5);
            Some(GameAction::SubmitPilePartition {
                pile_a: library[..2].to_vec(),
            })
        }
        WaitingFor::SeparatePilesChooseOpponent { .. } => {
            Some(GameAction::ChoosePileOpponent { opponent: P1 })
        }
        WaitingFor::SeparatePilesChoice { player, .. } => {
            assert_eq!(*player, P1);
            Some(GameAction::ChoosePile { pile: PileSide::B })
        }
        _ => None,
    });
    assert_eq!(zones_of(&runner, &library[..2]), [Zone::Graveyard; 2]);
    assert_eq!(zones_of(&runner, &library[2..5]), [Zone::Hand; 3]);
    assert_eq!(runner.state().objects[&library[5]].zone, Zone::Library);
}
