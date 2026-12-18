//! Cartas da fila de cobertura do motor (rodada das 11h UTC de 18/12/2026).
//! A triagem mediu estas cartas no motor publicado e elas já jogam sem
//! lacuna; cada uma ganha aqui um teste que a JOGA e o caso de controle.

#![allow(dead_code)]

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::{GameState, WaitingFor};
use engine::types::identifiers::ObjectId;
use engine::types::mana::ManaCost;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;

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
    let mut face_keywords: Vec<engine::types::keywords::Keyword> = keywords
        .iter()
        .filter_map(|k| k.parse::<engine::types::keywords::Keyword>().ok())
        .filter(|k| !matches!(k, engine::types::keywords::Keyword::Unknown(_)))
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

fn free() -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: 0,
    }
}

fn try_cast(runner: &mut GameRunner, spell: ObjectId) -> bool {
    let card_id = runner.state().objects[&spell].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: spell,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .is_ok()
}

/// Responde às perguntas até a pilha esvaziar. `pick` escolhe entre as ações
/// legais de quem decide; `None` = a primeira legal.
fn drive(
    runner: &mut GameRunner,
    mut pick: impl FnMut(&GameState, Option<PlayerId>, &[GameAction]) -> Option<GameAction>,
) {
    for _ in 0..80 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::Priority { .. }) {
            if st.stack.is_empty() {
                return;
            }
            runner.act(GameAction::PassPriority).expect("passa");
            continue;
        }
        let who = st.waiting_for.acting_player();
        let actions = engine::ai_support::legal_actions(st);
        let action = pick(st, who, &actions)
            .or_else(|| actions.first().cloned())
            .expect("uma ação legal");
        runner.act(action).expect("ação aceita");
    }
    panic!("a pilha não esvaziou");
}

fn accept(actions: &[GameAction], yes: bool) -> Option<GameAction> {
    actions
        .iter()
        .find(|a| matches!(a, GameAction::DecideOptionalEffect { accept, .. } if *accept == yes))
        .cloned()
}

fn zone_of(runner: &GameRunner, id: ObjectId) -> Zone {
    runner.state().objects[&id].zone
}

fn count_named(runner: &GameRunner, owner: PlayerId, name: &str, zone: Zone) -> usize {
    runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == zone && o.controller == owner && o.name == name)
        .count()
}

// ---------------------------------------------------------------------------
// Rendmaw, Creaking Nest — "When Rendmaw enters and whenever you play a card
// with two or more card types, each player creates a tapped 2/2 black Bird
// creature token with flying. The tokens are goaded for the rest of the game."
// ---------------------------------------------------------------------------

const RENDMAW: &str = "Reach, menace\nWhen Rendmaw enters and whenever you play a card with two or more card types, each player creates a tapped 2/2 black Bird creature token with flying. The tokens are goaded for the rest of the game. (They attack each combat if able and attack a player other than you if able.)";

#[test]
fn rendmaw_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Rendmaw, Creaking Nest",
        &["Reach", "Menace"],
        &["Legendary", "Artifact", "Creature"],
        &["Scarecrow"],
        RENDMAW,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Conjura Rendmaw e depois uma mágica de mão: artefato-criatura
/// (`two_types`) ou só criatura. Devolve as Aves de cada jogador.
fn rendmaw_birds(two_types: bool) -> (usize, usize, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let rendmaw = s
        .add_creature_to_hand_from_oracle(P0, "Rendmaw, Creaking Nest", 5, 5, RENDMAW)
        .with_mana_cost(free())
        .id();
    let second = {
        let mut b = s.add_creature_to_hand(P0, "Segunda", 1, 1);
        b.with_mana_cost(free());
        if two_types {
            b.as_artifact_creature();
        }
        b.id()
    };
    let mut runner = s.build();
    assert!(try_cast(&mut runner, rendmaw), "conjura Rendmaw");
    drive(&mut runner, |_, _, _| None);
    // A entrada já deu uma Ave a cada jogador.
    assert_eq!(count_named(&runner, P0, "Bird", Zone::Battlefield), 1);
    assert_eq!(count_named(&runner, P1, "Bird", Zone::Battlefield), 1);
    assert!(try_cast(&mut runner, second), "conjura a segunda");
    drive(&mut runner, |_, _, _| None);
    let tapped = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.name == "Bird")
        .all(|o| o.tapped);
    (
        count_named(&runner, P0, "Bird", Zone::Battlefield),
        count_named(&runner, P1, "Bird", Zone::Battlefield),
        tapped,
    )
}

#[test]
fn rendmaw_two_card_types_gives_each_player_another_tapped_bird() {
    assert_eq!(rendmaw_birds(true), (2, 2, true));
}

/// Controle: carta de um tipo só não dispara de novo.
#[test]
fn rendmaw_single_type_card_does_not_trigger() {
    assert_eq!(rendmaw_birds(false), (1, 1, true));
}

// ---------------------------------------------------------------------------
// Borderland Explorer — "When this creature enters, each player may discard a
// card. Each player who discarded a card this way may search their library
// for a basic land card, reveal it, put it into their hand, then shuffle."
// ---------------------------------------------------------------------------

const BORDERLAND: &str = "When this creature enters, each player may discard a card. Each player who discarded a card this way may search their library for a basic land card, reveal it, put it into their hand, then shuffle.";

#[test]
fn borderland_explorer_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Borderland Explorer",
        &[],
        &["Creature"],
        &["Elf", "Scout"],
        BORDERLAND,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 conjura o Explorer; cada jogador tem uma carta na mão e uma Floresta no
/// grimório. `p0`/`p1` = se cada um descarta. Devolve (Florestas na mão de P0,
/// Florestas na mão de P1).
fn borderland(p0: bool, p1: bool) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let explorer = s
        .add_creature_to_hand_from_oracle(P0, "Borderland Explorer", 3, 1, BORDERLAND)
        .with_mana_cost(free())
        .id();
    s.add_creature_to_hand(P0, "Lixo de P0", 1, 1);
    s.add_creature_to_hand(P1, "Lixo de P1", 1, 1);
    for p in [P0, P1] {
        s.add_creature_to_library_top(p, "Island", 1, 1);
        s.add_land_to_library_top(p, "Forest")
            .with_subtypes(vec!["Forest"]);
    }
    let mut runner = s.build();
    let forests: Vec<ObjectId> = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Library && o.name == "Forest")
        .map(|o| o.id)
        .collect();
    for id in forests {
        let obj = runner.state_mut().objects.get_mut(&id).unwrap();
        obj.card_types
            .supertypes
            .push(engine::types::Supertype::Basic);
        obj.base_card_types = obj.card_types.clone();
    }
    assert!(try_cast(&mut runner, explorer), "conjura");
    drive(&mut runner, |_, who, actions| {
        let wants = match who {
            Some(p) if p == P1 => p1,
            _ => p0,
        };
        accept(actions, wants).or_else(|| {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::SelectCards { cards } if !cards.is_empty()))
                .cloned()
        })
    });
    (
        count_named(&runner, P0, "Forest", Zone::Hand),
        count_named(&runner, P1, "Forest", Zone::Hand),
    )
}

#[test]
fn borderland_explorer_only_who_discarded_gets_a_basic() {
    assert_eq!(borderland(true, false), (1, 0));
    assert_eq!(borderland(false, true), (0, 1));
}

/// Controle: ninguém descarta, ninguém busca.
#[test]
fn borderland_explorer_nobody_discards_nobody_searches() {
    assert_eq!(borderland(false, false), (0, 0));
}

// ---------------------------------------------------------------------------
// Sadistic Shell Game — "Starting with the next opponent in turn order, each
// player chooses a creature you don't control. Destroy the chosen creatures."
// ---------------------------------------------------------------------------

const SHELL_GAME: &str = "Starting with the next opponent in turn order, each player chooses a creature you don't control. Destroy the chosen creatures.";

#[test]
fn sadistic_shell_game_has_no_gap() {
    let gaps = gaps_with_subtypes("Sadistic Shell Game", &[], &["Sorcery"], &[], SHELL_GAME);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 tem `mine` criaturas e P1 tem 3. Devolve (criaturas de P0 vivas,
/// criaturas de P1 vivas).
fn shell_game(mine: usize) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Sadistic Shell Game", false, SHELL_GAME)
        .with_mana_cost(free())
        .id();
    let mut own = Vec::new();
    for i in 0..mine {
        own.push(s.add_creature(P0, &format!("Minha {i}"), 2, 2).id());
    }
    let theirs: Vec<ObjectId> = (0..3)
        .map(|i| s.add_creature(P1, &format!("Dele {i}"), 2, 2).id())
        .collect();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    drive(&mut runner, |_, _, _| None);
    (
        own.iter()
            .filter(|c| zone_of(&runner, **c) == Zone::Battlefield)
            .count(),
        theirs
            .iter()
            .filter(|c| zone_of(&runner, **c) == Zone::Battlefield)
            .count(),
    )
}

#[test]
fn sadistic_shell_game_destroys_only_creatures_the_caster_does_not_control() {
    let (mine, theirs) = shell_game(2);
    assert_eq!(mine, 2, "as do conjurador nunca são escolhidas");
    // Dois jogadores escolhem; podem escolher a mesma, então morre 1 ou 2.
    assert!((1..=2).contains(&(3 - theirs)), "morreram {}", 3 - theirs);
}

/// Controle: sem criatura do conjurador, o resultado do lado dele é zero e o
/// do oponente segue o mesmo.
#[test]
fn sadistic_shell_game_without_own_creatures() {
    let (mine, theirs) = shell_game(0);
    assert_eq!(mine, 0);
    assert!(theirs < 3);
}

// ---------------------------------------------------------------------------
// Rejoin the Fight — "Mill three cards. Then starting with the next opponent
// in turn order, each opponent chooses a creature card in your graveyard that
// hasn't been chosen. Return each card chosen this way to the battlefield
// under your control."
// ---------------------------------------------------------------------------

const REJOIN: &str = "Mill three cards. Then starting with the next opponent in turn order, each opponent chooses a creature card in your graveyard that hasn't been chosen. Return each card chosen this way to the battlefield under your control.";

#[test]
fn rejoin_the_fight_has_no_gap() {
    let gaps = gaps_with_subtypes("Rejoin the Fight", &[], &["Sorcery"], &[], REJOIN);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// O cemitério de P0 tem `creatures` criaturas. Devolve (criaturas de P0 no
/// campo, cartas moídas para o cemitério).
fn rejoin(creatures: usize) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Rejoin the Fight", false, REJOIN)
        .with_mana_cost(free())
        .id();
    for i in 0..creatures {
        s.add_creature_to_graveyard(P0, &format!("Morta {i}"), 2, 2);
    }
    s.with_library_top(P0, &["Topo 1", "Topo 2", "Topo 3", "Topo 4"]);
    let mut runner = s.build();
    assert!(try_cast(&mut runner, spell), "conjura");
    drive(&mut runner, |_, _, _| None);
    let st = runner.state();
    let on_field = st
        .objects
        .values()
        .filter(|o| {
            o.zone == Zone::Battlefield && o.controller == P0 && o.name.starts_with("Morta")
        })
        .count();
    let milled = st
        .objects
        .values()
        .filter(|o| o.zone == Zone::Graveyard && o.name.starts_with("Topo"))
        .count();
    (on_field, milled)
}

#[test]
fn rejoin_the_fight_returns_one_creature_per_opponent() {
    // Um oponente: volta uma das duas criaturas, e as três do topo são moídas.
    assert_eq!(rejoin(2), (1, 3));
}

/// Controle: sem criatura no cemitério, só moe.
#[test]
fn rejoin_the_fight_without_creatures_only_mills() {
    assert_eq!(rejoin(0), (0, 3));
}

// ---------------------------------------------------------------------------
// Manifold Insights — "Reveal the top ten cards of your library. Starting
// with the next opponent in turn order, each opponent chooses a different
// nonland card from among them. Put the chosen cards into your hand and the
// rest on the bottom of your library in a random order."
// ---------------------------------------------------------------------------

const MANIFOLD: &str = "Reveal the top ten cards of your library. Starting with the next opponent in turn order, each opponent chooses a different nonland card from among them. Put the chosen cards into your hand and the rest on the bottom of your library in a random order.";

#[test]
fn manifold_insights_has_no_gap() {
    let gaps = gaps_with_subtypes("Manifold Insights", &[], &["Sorcery"], &[], MANIFOLD);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Grimório de P0: `nonland` criaturas no topo e terrenos embaixo. Devolve
/// (cartas que entraram na mão, terrenos entre elas).
fn manifold(nonland: usize) -> (usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Manifold Insights", false, MANIFOLD)
        .with_mana_cost(free())
        .id();
    for i in 0..4 {
        s.add_land_to_library_top(P0, &format!("Terreno {i}"));
    }
    for i in 0..nonland {
        s.add_creature_to_library_top(P0, &format!("Bicho {i}"), 1, 1);
    }
    let mut runner = s.build();
    let before: Vec<ObjectId> = runner.state().players[0].hand.iter().copied().collect();
    assert!(try_cast(&mut runner, spell), "conjura");
    drive(&mut runner, |_, _, _| None);
    let st = runner.state();
    let new: Vec<ObjectId> = st.players[0]
        .hand
        .iter()
        .copied()
        .filter(|c| !before.contains(c) && *c != spell)
        .collect();
    let lands = new
        .iter()
        .filter(|c| st.objects[*c].name.starts_with("Terreno"))
        .count();
    (new.len(), lands)
}

#[test]
fn manifold_insights_each_opponent_gives_one_nonland_card() {
    assert_eq!(manifold(3), (1, 0));
}

/// Controle: só terrenos revelados — nada é escolhido.
#[test]
fn manifold_insights_with_only_lands_gives_nothing() {
    assert_eq!(manifold(0), (0, 0));
}

// ---------------------------------------------------------------------------
// Soul Foundry — "Imprint — When this artifact enters, you may exile a
// creature card from your hand. {X}, {T}: Create a token that's a copy of the
// exiled card. X is the mana value of that card."
// ---------------------------------------------------------------------------

const SOUL_FOUNDRY: &str = "Imprint — When this artifact enters, you may exile a creature card from your hand.\n{X}, {T}: Create a token that's a copy of the exiled card. X is the mana value of that card.";

#[test]
fn soul_foundry_has_no_gap() {
    let gaps = gaps_with_subtypes("Soul Foundry", &[], &["Artifact"], &[], SOUL_FOUNDRY);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Conjura a Fundição; `imprint` = aceita exilar a criatura da mão. Devolve
/// (zona da criatura, fichas criadas pela ativação).
fn soul_foundry(imprint: bool) -> (Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let foundry = s
        .add_artifact_to_hand_from_oracle(P0, "Soul Foundry", SOUL_FOUNDRY)
        .with_mana_cost(free())
        .id();
    let bear = s
        .add_creature_to_hand(P0, "Urso Gravado", 2, 2)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, foundry), "conjura");
    drive(&mut runner, |_, _, actions| {
        accept(actions, imprint).or_else(|| {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::SelectCards { cards } if cards.contains(&bear)))
                .cloned()
        })
    });
    let zone = zone_of(&runner, bear);
    let card_id = runner.state().objects[&foundry].card_id;
    let _ = card_id;
    let ok = runner
        .act(GameAction::ActivateAbility {
            source_id: foundry,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .is_ok();
    if ok {
        drive(&mut runner, |_, _, _| None);
    }
    let tokens = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.is_token && o.name == "Urso Gravado")
        .count();
    (zone, tokens)
}

#[test]
fn soul_foundry_imprints_and_copies_the_exiled_creature() {
    assert_eq!(soul_foundry(true), (Zone::Exile, 1));
}

/// Controle: sem gravar nada, a criatura fica na mão e a ativação não cria
/// ficha.
#[test]
fn soul_foundry_without_imprint_makes_no_token() {
    assert_eq!(soul_foundry(false), (Zone::Hand, 0));
}

/// Escolhe alvos só entre `want`: a seleção com mais alvos de `want`, ou
/// "nenhum" quando o alvo oferecido não está em `want`.
fn pick_targets(actions: &[GameAction], want: &[ObjectId]) -> Option<GameAction> {
    use engine::types::ability::TargetRef;
    let ok = |t: &TargetRef| matches!(t, TargetRef::Object(id) if want.contains(id));
    let select = actions
        .iter()
        .filter_map(|a| match a {
            GameAction::SelectTargets { targets } if targets.iter().all(ok) => {
                Some((targets.len(), a.clone()))
            }
            _ => None,
        })
        .max_by_key(|(n, _)| *n)
        .map(|(_, a)| a);
    select
        .or_else(|| {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::ChooseTarget { target: Some(t) } if ok(t)))
                .cloned()
        })
        .or_else(|| {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::ChooseTarget { target: None }))
                .cloned()
        })
}

// ---------------------------------------------------------------------------
// Demonic Junker — "When this Vehicle enters, for each player, destroy up to
// one target creature that player controls. If a creature you controlled was
// destroyed this way, put two +1/+1 counters on this Vehicle."
// ---------------------------------------------------------------------------

const JUNKER: &str = "Affinity for artifacts (This spell costs {1} less to cast for each artifact you control.)\nWhen this Vehicle enters, for each player, destroy up to one target creature that player controls. If a creature you controlled was destroyed this way, put two +1/+1 counters on this Vehicle.\nCrew 2";

#[test]
fn demonic_junker_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Demonic Junker",
        &["Affinity:Artifact", "Crew:2"],
        &["Artifact"],
        &["Vehicle"],
        JUNKER,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// O Junker entra; `own` = mira também a criatura do conjurador. Devolve
/// (minha criatura viva, a do oponente viva, marcadores +1/+1 no Junker).
fn junker(own: bool) -> (bool, bool, u32) {
    use engine::types::counter::CounterType;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let junker = s
        .add_artifact_to_hand_from_oracle(P0, "Demonic Junker", JUNKER)
        .with_subtypes(vec!["Vehicle"])
        .with_mana_cost(free())
        .id();
    let mine = s.add_creature(P0, "Minha", 2, 2).id();
    let theirs = s.add_creature(P1, "Dele", 2, 2).id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, junker), "conjura");
    let want: Vec<ObjectId> = if own {
        vec![mine, theirs]
    } else {
        vec![theirs]
    };
    drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
    let st = runner.state();
    let counters = st.objects[&junker]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0);
    (
        st.objects[&mine].zone == Zone::Battlefield,
        st.objects[&theirs].zone == Zone::Battlefield,
        counters,
    )
}

#[test]
fn demonic_junker_destroying_your_own_creature_grows_it() {
    assert_eq!(junker(true), (false, false, 2));
}

/// Controle: só a criatura do oponente morre, o Junker não cresce.
#[test]
fn demonic_junker_destroying_only_the_opponents_creature_gives_no_counters() {
    assert_eq!(junker(false), (true, false, 0));
}

// ---------------------------------------------------------------------------
// Prototype Portal — "Imprint — When this artifact enters, you may exile an
// artifact card from your hand. {X}, {T}: Create a token that's a copy of the
// exiled card. X is the mana value of that card."
// ---------------------------------------------------------------------------

const PORTAL: &str = "Imprint — When this artifact enters, you may exile an artifact card from your hand.\n{X}, {T}: Create a token that's a copy of the exiled card. X is the mana value of that card.";

#[test]
fn prototype_portal_has_no_gap() {
    let gaps = gaps_with_subtypes("Prototype Portal", &[], &["Artifact"], &[], PORTAL);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// A mão tem um artefato e uma criatura. Devolve (zona do artefato, zona da
/// criatura, fichas do artefato depois de ativar).
fn portal() -> (Zone, Zone, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let portal = s
        .add_artifact_to_hand_from_oracle(P0, "Prototype Portal", PORTAL)
        .with_mana_cost(free())
        .id();
    let relic = s
        .add_artifact_to_hand_from_oracle(P0, "Relíquia", "")
        .with_mana_cost(free())
        .id();
    let bear = s
        .add_creature_to_hand(P0, "Urso", 2, 2)
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, portal), "conjura");
    drive(&mut runner, |_, _, actions| {
        accept(actions, true).or_else(|| {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::SelectCards { cards } if cards.contains(&relic)))
                .cloned()
        })
    });
    runner
        .act(GameAction::ActivateAbility {
            source_id: portal,
            ability_index: 0,
            payment_mode: Default::default(),
        })
        .expect("ativa");
    drive(&mut runner, |_, _, _| None);
    let tokens = runner
        .state()
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.is_token && o.name == "Relíquia")
        .count();
    (zone_of(&runner, relic), zone_of(&runner, bear), tokens)
}

/// Só artefato pode ser gravado (a criatura fica na mão) e a ativação copia
/// o gravado.
#[test]
fn prototype_portal_imprints_an_artifact_and_copies_it() {
    assert_eq!(portal(), (Zone::Exile, Zone::Hand, 1));
}

// ---------------------------------------------------------------------------
// Mog, Moogle Warrior — "Dance — At the beginning of your end step, each
// player may discard a card. Each player who discarded a card this way draws
// a card. If a creature card was discarded this way, you create a 1/2 white
// Moogle creature token with lifelink. Then if a noncreature card was
// discarded this way, put a +1/+1 counter on each Moogle you control."
// ---------------------------------------------------------------------------

const MOG: &str = "Lifelink\nDance — At the beginning of your end step, each player may discard a card. Each player who discarded a card this way draws a card. If a creature card was discarded this way, you create a 1/2 white Moogle creature token with lifelink. Then if a noncreature card was discarded this way, put a +1/+1 counter on each Moogle you control.";

#[test]
fn mog_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Mog, Moogle Warrior",
        &["Lifelink"],
        &["Legendary", "Creature"],
        &["Moogle", "Warrior"],
        MOG,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// P0 tem uma criatura na mão, P1 uma terra. `p0`/`p1` = quem descarta.
/// Devolve (fichas Moogle de P0, força do Mog, cartas na mão de P1).
fn mog(p0: bool, p1: bool) -> (usize, i32, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PostCombatMain);
    let mog = s
        .add_creature_from_oracle(P0, "Mog, Moogle Warrior", 1, 2, MOG)
        .with_subtypes(vec!["Moogle", "Warrior"])
        .id();
    s.add_creature_to_hand(P0, "Bicho", 1, 1);
    s.add_land_to_hand(P1, "Terra");
    for p in [P0, P1] {
        for i in 0..3 {
            s.add_land_to_library_top(p, &format!("Compra {i}"));
        }
    }
    let mut runner = s.build();
    for _ in 0..20 {
        if runner.state().phase == Phase::End
            && !matches!(runner.state().waiting_for, WaitingFor::Priority { .. })
            || !runner.state().stack.is_empty()
        {
            break;
        }
        runner.act(GameAction::PassPriority).expect("passa");
    }
    drive(&mut runner, |_, who, actions| {
        let wants = if who == Some(P1) { p1 } else { p0 };
        let n = usize::from(wants);
        accept(actions, wants).or_else(|| {
            actions
                .iter()
                .find(|a| matches!(a, GameAction::SelectCards { cards } if cards.len() == n))
                .cloned()
        })
    });
    let st = runner.state();
    let moogle_tokens = st
        .objects
        .values()
        .filter(|o| o.zone == Zone::Battlefield && o.is_token && o.controller == P0)
        .count();
    (
        moogle_tokens,
        st.objects[&mog].power.unwrap_or_default(),
        st.players[1].hand.len(),
    )
}

#[test]
fn mog_creature_and_noncreature_discards_make_a_moogle_and_grow_moogles() {
    // P0 descarta criatura (ficha Moogle), P1 descarta terra (marcador em
    // cada Moogle: o Mog vira 2/3) e compra de volta.
    let (tokens, power, p1_hand) = mog(true, true);
    assert_eq!(tokens, 1);
    assert_eq!(power, 2);
    assert_eq!(p1_hand, 1);
}

/// Controle: ninguém descarta — sem ficha, sem marcador, sem compra.
#[test]
fn mog_nobody_discards_nothing_happens() {
    assert_eq!(mog(false, false), (0, 1, 1));
}

// ---------------------------------------------------------------------------
// Battle at the Helvault — "I, II — For each player, exile up to one target
// non-Saga, nonland permanent that player controls until this Saga leaves the
// battlefield. III — Create Avacyn, …"
// ---------------------------------------------------------------------------

const HELVAULT: &str = "(As this Saga enters and after your draw step, add a lore counter. Sacrifice after III.)\nI, II — For each player, exile up to one target non-Saga, nonland permanent that player controls until this Saga leaves the battlefield.\nIII — Create Avacyn, a legendary 8/8 white Angel creature token with flying, vigilance, and indestructible.";

#[test]
fn battle_at_the_helvault_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Battle at the Helvault",
        &[],
        &["Enchantment"],
        &["Saga"],
        HELVAULT,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// A Saga entra e o capítulo I exila a criatura do oponente (e o terreno dele
/// não é alvo). Depois um "Destroy target enchantment." tira a Saga.
/// Devolve (zona da criatura após o capítulo I, zona do terreno, zona da
/// criatura depois que a Saga saiu).
fn helvault() -> (Zone, Zone, Zone) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let saga = s
        .add_spell_to_hand(P0, "Battle at the Helvault", false)
        .as_enchantment()
        .with_subtypes(vec!["Saga"])
        .from_oracle_text(HELVAULT)
        .with_mana_cost(free())
        .id();
    let shatter = s
        .add_spell_to_hand_from_oracle(P0, "Quebra", true, "Destroy target enchantment.")
        .with_mana_cost(free())
        .id();
    let theirs = s.add_creature(P1, "Dele", 2, 2).id();
    let land = s.add_land(P1, "Terreno dele").id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, saga), "conjura a Saga");
    let want = vec![theirs, land];
    drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
    let after_one = zone_of(&runner, theirs);
    let land_zone = zone_of(&runner, land);
    let card_id = runner.state().objects[&shatter].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: shatter,
            card_id,
            targets: Vec::new(),
            payment_mode: Default::default(),
        })
        .expect("conjura a Quebra");
    let want = vec![saga];
    drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
    assert_eq!(zone_of(&runner, saga), Zone::Graveyard, "a Saga saiu");
    (after_one, land_zone, zone_of(&runner, theirs))
}

#[test]
fn battle_at_the_helvault_exiles_until_the_saga_leaves() {
    // Controle dentro do mesmo teste: o terreno nunca é alvo, e a criatura
    // volta quando a Saga sai.
    assert_eq!(
        helvault(),
        (Zone::Exile, Zone::Battlefield, Zone::Battlefield)
    );
}

// ---------------------------------------------------------------------------
// Will of the Temur — "Choose one. If you control a commander as you cast
// this spell, you may choose both instead. • Create a token that's a copy of
// target permanent, except it's a 4/4 Dragon creature with flying in
// addition to its other types. • Target player draws cards equal to the
// greatest mana value among permanents you control."
// ---------------------------------------------------------------------------

const TEMUR: &str = "Choose one. If you control a commander as you cast this spell, you may choose both instead.\n• Create a token that's a copy of target permanent, except it's a 4/4 Dragon creature with flying in addition to its other types.\n• Target player draws cards equal to the greatest mana value among permanents you control.";

#[test]
fn will_of_the_temur_has_no_gap() {
    let gaps = gaps_with_subtypes("Will of the Temur", &[], &["Sorcery"], &[], TEMUR);
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Conjura com o modo de compra; o maior valor de mana no campo de P0 é 3.
/// `commander` = P0 controla um comandante. Devolve (modos que o motor
/// aceitou escolher de uma vez, cartas compradas por P0).
fn temur(commander: bool) -> (usize, usize) {
    use engine::types::mana::ManaCostShard;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let spell = s
        .add_spell_to_hand_from_oracle(P0, "Will of the Temur", false, TEMUR)
        .with_mana_cost(free())
        .id();
    {
        let mut b = s.add_creature(P0, "Três", 2, 2);
        b.with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green],
            generic: 2,
        });
        if commander {
            b.commander();
        }
    }
    for i in 0..5 {
        s.add_land_to_library_top(P0, &format!("Compra {i}"));
    }
    let mut runner = s.build();
    let before = runner.state().players[0].hand.len();
    assert!(try_cast(&mut runner, spell), "conjura");
    let mut widest = 0;
    drive(&mut runner, |_, _, actions| {
        let modes = actions
            .iter()
            .filter_map(|a| match a {
                GameAction::SelectModes { indices } => Some(indices.clone()),
                _ => None,
            })
            .collect::<Vec<_>>();
        if !modes.is_empty() {
            widest = modes.iter().map(Vec::len).max().unwrap_or(0);
            return Some(GameAction::SelectModes { indices: vec![1] });
        }
        actions
            .iter()
            .find(|a| {
                matches!(a, GameAction::SelectTargets { targets } if targets.len() == 1
                    && matches!(targets[0], engine::types::ability::TargetRef::Player(p) if p == P0))
                    || matches!(a, GameAction::ChooseTarget { target: Some(engine::types::ability::TargetRef::Player(p)) } if *p == P0)
            })
            .cloned()
    });
    let drawn = runner.state().players[0].hand.len() + 1 - before;
    (widest, drawn)
}

#[test]
fn will_of_the_temur_draws_the_greatest_mana_value() {
    let (_, drawn) = temur(false);
    assert_eq!(drawn, 3);
}

/// Com comandante os dois modos podem ser escolhidos; sem, só um.
#[test]
fn will_of_the_temur_both_modes_only_with_a_commander() {
    assert_eq!(temur(true).0, 2);
    assert_eq!(temur(false).0, 1);
}

// ---------------------------------------------------------------------------
// Kaheera, the Orphanguard — "Companion — Each creature card in your starting
// deck is a Cat, Elemental, Nightmare, Dinosaur, or Beast card." A linha era
// cortada nas vírgulas pelo leitor de lista de palavras-chave e virava
// lacuna: a Kaheera não valia como companheira.
// ---------------------------------------------------------------------------

const KAHEERA: &str = "Companion — Each creature card in your starting deck is a Cat, Elemental, Nightmare, Dinosaur, or Beast card. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nVigilance\nEach other creature you control that's a Cat, Elemental, Nightmare, Dinosaur, or Beast gets +1/+1 and has vigilance.";

fn companion_of(name: &str, oracle: &str) -> Option<engine::types::keywords::CompanionCondition> {
    let parsed = engine::parser::parse_oracle_text(
        oracle,
        name,
        &["Companion".to_string(), "Vigilance".to_string()],
        &["Legendary".to_string(), "Creature".to_string()],
        &["Cat".to_string(), "Beast".to_string()],
    );
    parsed.extracted_keywords.iter().find_map(|k| match k {
        engine::types::keywords::Keyword::Companion(c) => Some(c.clone()),
        _ => None,
    })
}

fn deck_creature(name: &str, subtype: &str) -> engine::game::deck_loading::DeckEntry {
    engine::game::deck_loading::DeckEntry {
        card: engine::types::card::CardFace {
            name: name.to_string(),
            mana_cost: ManaCost::Cost {
                shards: vec![],
                generic: 2,
            },
            card_type: engine::types::CardType {
                supertypes: vec![],
                core_types: vec![engine::types::CoreType::Creature],
                subtypes: vec![subtype.to_string()],
            },
            ..Default::default()
        },
        count: 4,
    }
}

#[test]
fn kaheera_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Kaheera, the Orphanguard",
        &["Companion", "Vigilance"],
        &["Legendary", "Creature"],
        &["Cat", "Beast"],
        KAHEERA,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

#[test]
fn kaheera_companion_accepts_only_the_listed_creature_types() {
    use engine::game::companion::validate_companion_condition;
    let condition = companion_of("Kaheera, the Orphanguard", KAHEERA).expect("companheira");
    let ok = vec![
        deck_creature("Gato", "Cat"),
        deck_creature("Fera", "Beast"),
        deck_creature("Dino", "Dinosaur"),
    ];
    assert!(validate_companion_condition(&condition, &ok));
    // Controle: um Goblin no deck quebra a condição.
    let mut bad = ok.clone();
    bad.push(deck_creature("Goblin", "Goblin"));
    assert!(!validate_companion_condition(&condition, &bad));
}

/// Controle: outra companheira sem vírgula na condição segue igual.
#[test]
fn lutri_companion_still_parses_as_singleton() {
    let lutri = "Companion — Each nonland card in your starting deck has a different name. (If this card is your chosen companion, you may put it into your hand from outside the game for {3} as a sorcery.)\nFlash";
    assert_eq!(
        companion_of("Lutri, the Spellchaser", lutri),
        Some(engine::types::keywords::CompanionCondition::Singleton)
    );
}

// ---------------------------------------------------------------------------
// Jared Carthalion — "[−3]: Choose up to two target creatures. For each of
// them, put a number of +1/+1 counters on it equal to the number of colors it
// is." e "[−6]: Return target multicolored card from your graveyard to your
// hand. If that card was all colors, draw a card and create two Treasure
// tokens." O "colors it is" e o "that card was all colors" não eram lidos.
// ---------------------------------------------------------------------------

const JARED: &str = "[+1]: Create a 3/3 Kavu creature token with trample that's all colors.\n[−3]: Choose up to two target creatures. For each of them, put a number of +1/+1 counters on it equal to the number of colors it is.\n[−6]: Return target multicolored card from your graveyard to your hand. If that card was all colors, draw a card and create two Treasure tokens.\nJared Carthalion can be your commander.";

#[test]
fn jared_carthalion_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Jared Carthalion",
        &[],
        &["Legendary", "Planeswalker"],
        &["Jared"],
        JARED,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

const ALL_COLORS: [engine::types::mana::ManaColor; 5] = [
    engine::types::mana::ManaColor::White,
    engine::types::mana::ManaColor::Blue,
    engine::types::mana::ManaColor::Black,
    engine::types::mana::ManaColor::Red,
    engine::types::mana::ManaColor::Green,
];

#[test]
fn jared_minus_three_counts_each_creatures_own_colors() {
    use engine::types::counter::CounterType;
    use engine::types::mana::ManaColor;
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jared = s
        .add_planeswalker_from_oracle(P0, "Jared Carthalion", "Jared", 6, JARED)
        .id();
    let two = s
        .add_creature(P0, "Duas cores", 2, 2)
        .with_color(vec![ManaColor::Red, ManaColor::Green])
        .id();
    let five = s
        .add_creature(P0, "Cinco cores", 2, 2)
        .with_color(ALL_COLORS.to_vec())
        .id();
    let mut runner = s.build();
    runner
        .act(GameAction::ActivateAbility {
            source_id: jared,
            ability_index: 1,
            payment_mode: Default::default(),
        })
        .expect("ativa o −3");
    let want = vec![two, five];
    drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
    let counters = |id: ObjectId| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    // Cada uma ganha o número das PRÓPRIAS cores, não as da primeira.
    assert_eq!(counters(two), 2);
    assert_eq!(counters(five), 5);
}

/// O −6 devolve uma carta do cemitério com `colors`. Devolve (carta voltou
/// para a mão, cartas compradas, Tesouros criados).
fn jared_minus_six(colors: Vec<engine::types::mana::ManaColor>) -> (bool, usize, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let jared = s
        .add_planeswalker_from_oracle(P0, "Jared Carthalion", "Jared", 6, JARED)
        .id();
    let card = s
        .add_creature_to_graveyard(P0, "Multicolorida", 2, 2)
        .with_color(colors)
        .id();
    for i in 0..3 {
        s.add_land_to_library_top(P0, &format!("Compra {i}"));
    }
    let mut runner = s.build();
    let before = runner.state().players[0].hand.len();
    runner
        .act(GameAction::ActivateAbility {
            source_id: jared,
            ability_index: 2,
            payment_mode: Default::default(),
        })
        .expect("ativa o −6");
    let want = vec![card];
    drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
    let st = runner.state();
    let back = st.objects[&card].zone == Zone::Hand;
    let drawn = st.players[0].hand.len() - before - usize::from(back);
    (
        back,
        drawn,
        count_named(&runner, P0, "Treasure", Zone::Battlefield),
    )
}

#[test]
fn jared_minus_six_all_colors_draws_and_makes_treasures() {
    assert_eq!(jared_minus_six(ALL_COLORS.to_vec()), (true, 1, 2));
}

/// Controle: carta de duas cores volta, mas sem compra nem Tesouro.
#[test]
fn jared_minus_six_two_colors_only_returns_the_card() {
    use engine::types::mana::ManaColor;
    assert_eq!(
        jared_minus_six(vec![ManaColor::White, ManaColor::Blue]),
        (true, 0, 0)
    );
}

// ---------------------------------------------------------------------------
// Kang, Suspicious Captain — "When Kang enters, choose target creature an
// opponent controls. Kang and that creature are goaded for as long as you
// control Kang." O sujeito composto "Kang and that creature" não era lido.
// ---------------------------------------------------------------------------

const KANG: &str = "When Kang enters, choose target creature an opponent controls. Kang and that creature are goaded for as long as you control Kang. (They attack each combat if able and attack a player other than you if able.)\nWhenever one or more goaded creatures attack, put a +1/+1 counter on target creature you control.";

#[test]
fn kang_has_no_gap() {
    let gaps = gaps_with_subtypes(
        "Kang, Suspicious Captain",
        &[],
        &["Legendary", "Creature"],
        &["Human", "Pirate"],
        KANG,
    );
    assert!(gaps.is_empty(), "{gaps:?}");
}

/// Objetos que um efeito vivo do motor marca como goaded por `goader`.
fn goaded_by_effect(runner: &GameRunner, goader: PlayerId) -> Vec<ObjectId> {
    use engine::types::ability::{ContinuousModification, TargetFilter};
    use engine::types::statics::StaticMode;
    runner
        .state()
        .transient_continuous_effects
        .iter()
        .filter(|tce| {
            tce.controller == goader
                && tce.modifications.iter().any(|m| {
                    matches!(
                        m,
                        ContinuousModification::AddStaticMode {
                            mode: StaticMode::Goaded
                        }
                    )
                })
        })
        .filter_map(|tce| match tce.affected {
            TargetFilter::SpecificObject { id } => Some(id),
            _ => None,
        })
        .collect()
}

/// Kang entra e escolhe a criatura do oponente. Devolve (Kang goaded, a
/// escolhida goaded, a outra criatura do oponente goaded) depois de
/// `leave` = Kang sair do campo.
fn kang(leave: bool) -> (bool, bool, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let kang = s
        .add_creature_to_hand_from_oracle(P0, "Kang, Suspicious Captain", 3, 3, KANG)
        .with_mana_cost(free())
        .id();
    let chosen = s.add_creature(P1, "Escolhida", 2, 2).id();
    let other = s.add_creature(P1, "Outra", 2, 2).id();
    let bounce = s
        .add_spell_to_hand_from_oracle(
            P0,
            "Volta",
            true,
            "Return target creature to its owner's hand.",
        )
        .with_mana_cost(free())
        .id();
    let mut runner = s.build();
    assert!(try_cast(&mut runner, kang), "conjura");
    let want = vec![chosen];
    drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
    if leave {
        assert!(try_cast(&mut runner, bounce), "conjura a Volta");
        let want = vec![kang];
        drive(&mut runner, |_, _, actions| pick_targets(actions, &want));
        assert_eq!(zone_of(&runner, kang), Zone::Hand);
    }
    let goaded: Vec<ObjectId> = goaded_by_effect(&runner, P0)
        .into_iter()
        .filter(|id| {
            let tce_live = runner
                .state()
                .objects
                .get(id)
                .is_some_and(|o| o.zone == Zone::Battlefield);
            tce_live
        })
        .collect();
    (
        goaded.contains(&kang),
        goaded.contains(&chosen),
        goaded.contains(&other),
    )
}

#[test]
fn kang_goads_itself_and_the_chosen_creature() {
    assert_eq!(kang(false), (true, true, false));
}

/// Controle: Kang saiu de baixo do controle — a designação acaba.
#[test]
fn kang_leaving_ends_the_goad() {
    assert_eq!(kang(true), (false, false, false));
}
