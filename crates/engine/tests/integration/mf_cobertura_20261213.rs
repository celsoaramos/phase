//! Cartas da fila de cobertura do motor (sessão manual de 13/12/2026).
//!
//! - **Predator's Rapport** (erro calado): "Choose target creature you
//!   control. You gain life equal to that creature's power plus its
//!   toughness." O "Choose target" não deixava referente para a instrução
//!   seguinte, e "that creature's …" (`ObjectScope::Demonstrative`) lia 0 —
//!   até a forma que já saía sem aviso. Agora o `TargetOnly` com um único
//!   objeto alvo é o referente da cadeia; e a soma "that creature's power
//!   plus its toughness" é lida.
//! - **Karsus Depthguard**: "As long as this creature's power is 5 or
//!   greater" — o possessivo "~'s" não era sujeito da condição de P/T.
//! - **Feast on the Fallen**: "if an opponent lost life last turn" — só a
//!   forma "during their last turn" era lida; as duas leem o retrato do turno
//!   anterior (`LostLifeLastTurn`).
//! - **Gray Harbor Merfolk**: "as long as you control a commander that's a
//!   creature or planeswalker" — a palavra "commander" só valia sozinha no
//!   fim da frase, e o atalho "you control a commander" engolia o prefixo.
//! - **Enshrouding Mist**: "If it's renowned, untap it" — "renowned" entrou
//!   na lista de propriedades do alvo (`FilterProp::Renowned`).
//! - **Maze's Mantle**: "if enchanted creature has toxic" — toxic sem número
//!   é a palavra-chave inteira (qualquer N), como "with toxic" já era; e o
//!   "that creature" ia para a própria Aura, não para a criatura encantada.
//! - **Wild Slash**: "Ferocious — If you control …, damage can't be
//!   prevented" — a rota das frases de prevenção lia a linha com a palavra de
//!   habilidade na frente e perdia a condição: o dano nunca era prevenível.
//!   E, com a condição de volta, o motor reempilhava a mágica como gatilho e
//!   pedia o mesmo alvo para sempre (vale para toda mágica "If X, A. / B com
//!   alvo"): o alvo já anunciado no lançamento agora basta.
//! - **Thermokarst / Icequake**: "If that land was a snow land, …" — o
//!   supertipo do terreno destruído, lido do último estado conhecido.
//! - **Woebringer Demon / Urgoros / Wasitora**: "If the player can't, …" — o
//!   mesmo "if they can't" (a instrução anterior não moveu nada).
//! - **Herald of Ilharg**: "If that spell has mana value 5 or greater" — o
//!   valor de mana da mágica que disparou, como "that spell's mana value is".
//! - **Frost Augur**: "If it's a snow card, you may reveal it" — o supertipo
//!   no lugar do tipo de carta.
//! - **Arcbound Overseer**: "each creature you control with modular" — modular
//!   sem número é a palavra-chave inteira (`HasKeywordKind`).
//! - **Assassin's Ink / Geistlight Snare**: a redução de custo impressa em duas
//!   partes ("{1} less … and {1} less …", "It also costs {1} less …") vira duas
//!   reduções, cada uma com a própria condição.
//! - **Tunnel Ignus / Confounding Conundrum**: "if that player had another land
//!   enter … this turn" — a mesma contagem do "if you had", para o jogador do
//!   evento.
//! - **Reaper of Night**: "if defending player has two or fewer cards in
//!   hand" — o mesmo "that player has", para o jogador atacado.
//! - **Apothecary White / Amber Gristle O'Maul**: "for each player being
//!   attacked" — os oponentes atacados neste combate.
//! - **Tainted Sigil**: "the total life lost by all players this turn" — a
//!   soma de todos os jogadores.
//! - **Contaminated Drink**: "you get half X rad counters, rounded up" — a
//!   contagem fracionária com o arredondamento depois do substantivo.
//! - **Nuclear Fallout**: "each creature gets twice -X/-X" — o -X/-X dobrado.
//! - **Whispering Specter**: "discards a card for each poison counter they
//!   have" — o veneno do jogador que descarta.
//! - **Great Unclean One**: "Then for each opponent who has less life than
//!   you, create …" — o "Then" não separa mais o "for each" do efeito, e a
//!   vida é comparada com a sua.
//! - **Notorious Throng**: "where X is the damage dealt to your opponents this
//!   turn" — todo dano nos oponentes, de qualquer tipo.
//! - **Splinter, Aging Champion**: "you and another target player each draw a
//!   card" — você e o jogador escolhido compram.
//! - **Winged Hive Tyrant**: o nome de habilidade de seis palavras ("The Will
//!   of the Hive Mind —") derrubava a linha estática inteira.
//! - **Sojourner's Companion**: "Artifact landcycling {2}" — o ciclo de tipo de
//!   duas palavras, que busca um terreno que é artefato.
//! - **Rix Maadi Guildmage**: "target player who lost life this turn" — o alvo
//!   virava qualquer jogador.

use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::phase::Phase;

#[allow(dead_code)]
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

const PREDATORS_RAPPORT: &str = "Choose target creature you control. You gain life equal to that creature's power plus its toughness.";

fn life_after(oracle: &str, power: i32, toughness: i32) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario
        .add_creature(P0, "Chosen Creature", power, toughness)
        .id();
    scenario.add_creature(P1, "Their Big One", 9, 9);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Probe Spell", false, oracle)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[creature])
        .resolve();
    runner.state().players[P0.0 as usize].life
}

#[test]
fn predators_rapport_gains_power_plus_toughness() {
    assert_eq!(life_after(PREDATORS_RAPPORT, 3, 4), 27);
    // Control: a 1/1 gives two, never the opponent's 9/9.
    assert_eq!(life_after(PREDATORS_RAPPORT, 1, 1), 22);
}

/// The single-stat form already parsed with no gap and silently gained 0.
#[test]
fn choose_target_then_that_creatures_power_reads_the_target() {
    let oracle =
        "Choose target creature you control. You gain life equal to that creature's power.";
    assert_eq!(life_after(oracle, 3, 4), 23);
    assert_eq!(life_after(oracle, 1, 4), 21);
}

#[test]
fn predators_rapport_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Predator's Rapport", &["Instant"], PREDATORS_RAPPORT),
        Vec::<String>::new()
    );
}

const KARSUS_DEPTHGUARD: &str = "Defender\nAs long as this creature's power is 5 or greater, it can attack as though it didn't have defender.";

fn karsus_can_attack(power: i32) -> bool {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let karsus = scenario
        .add_creature_from_oracle(P0, "Karsus Depthguard", power, 5, KARSUS_DEPTHGUARD)
        .id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(karsus, AttackTarget::Player(P1))])
        .is_ok()
        && runner
            .state()
            .combat
            .as_ref()
            .is_some_and(|combat| combat.attackers.iter().any(|a| a.object_id == karsus))
}

#[test]
fn karsus_depthguard_attacks_only_with_power_five() {
    assert!(karsus_can_attack(5));
    // Control: power 2 keeps defender.
    assert!(!karsus_can_attack(2));
}

#[test]
fn karsus_depthguard_has_no_coverage_gaps() {
    let body = KARSUS_DEPTHGUARD.trim_start_matches("Defender\n");
    assert_eq!(
        gaps("Karsus Depthguard", &["Creature", "Human", "Soldier"], body),
        Vec::<String>::new()
    );
}

const FEAST_ON_THE_FALLEN: &str = "At the beginning of each upkeep, if an opponent lost life last turn, put a +1/+1 counter on target creature you control.";

/// P0's end step; P1 lost `lost` life this turn. Passes into the next upkeep
/// and returns the +1/+1 counters on P0's creature.
fn feast_counters(lost: u32) -> u32 {
    use engine::types::counter::CounterType;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    scenario.add_enchantment_from_oracle(P0, "Feast on the Fallen", FEAST_ON_THE_FALLEN);
    let creature = scenario.add_creature(P0, "My Creature", 2, 2).id();
    let mut runner = scenario.build();
    runner.state_mut().players[P1.0 as usize].life_lost_this_turn = lost;
    runner.advance_to_upkeep();
    for _ in 0..4 {
        answer_prompts(&mut runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    runner.state().objects[&creature]
        .counters
        .get(&CounterType::Plus1Plus1)
        .copied()
        .unwrap_or(0)
}

#[test]
fn feast_on_the_fallen_reads_life_lost_last_turn() {
    assert_eq!(feast_counters(2), 1);
    // Control: nobody lost life last turn.
    assert_eq!(feast_counters(0), 0);
}

#[test]
fn feast_on_the_fallen_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Feast on the Fallen", &["Enchantment"], FEAST_ON_THE_FALLEN),
        Vec::<String>::new()
    );
}

const GRAY_HARBOR_MERFOLK: &str = "This creature can't be blocked.\nThis creature gets +2/+0 as long as you control a commander that's a creature or planeswalker.";

fn gray_harbor_power(other_is_commander: bool) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let merfolk = scenario
        .add_creature_from_oracle(P0, "Gray Harbor Merfolk", 1, 3, GRAY_HARBOR_MERFOLK)
        .id();
    {
        let mut other = scenario.add_creature(P0, "Other Creature", 2, 2);
        if other_is_commander {
            other.commander();
        }
    }
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    runner.state().objects[&merfolk].power.unwrap_or(0)
}

#[test]
fn gray_harbor_merfolk_checks_for_a_creature_commander() {
    assert_eq!(gray_harbor_power(true), 3);
    // Control: a creature that is not a commander.
    assert_eq!(gray_harbor_power(false), 1);
}

#[test]
fn gray_harbor_merfolk_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Gray Harbor Merfolk",
            &["Creature", "Merfolk", "Advisor"],
            GRAY_HARBOR_MERFOLK
        ),
        Vec::<String>::new()
    );
}

const ENSHROUDING_MIST: &str = "Target creature gets +1/+1 until end of turn. Prevent all damage that would be dealt to it this turn. If it's renowned, untap it.";

/// Casts Enshrouding Mist on a tapped creature; returns whether it untapped.
fn mist_untaps(renowned: bool) -> bool {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let creature = scenario.add_creature(P0, "Mist Target", 2, 2).id();
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Enshrouding Mist", true, ENSHROUDING_MIST)
        .id();
    let mut runner = scenario.build();
    {
        let obj = runner.state_mut().objects.get_mut(&creature).unwrap();
        obj.tapped = true;
        obj.is_renowned = renowned;
    }
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[creature])
        .resolve();
    !runner.state().objects[&creature].tapped
}

#[test]
fn enshrouding_mist_untaps_only_a_renowned_target() {
    assert!(mist_untaps(true));
    // Control: not renowned, stays tapped.
    assert!(!mist_untaps(false));
}

#[test]
fn enshrouding_mist_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Enshrouding Mist", &["Instant"], ENSHROUDING_MIST),
        Vec::<String>::new()
    );
}

const MAZES_MANTLE: &str = "Flash\nEnchant creature\nWhen this Aura enters, if enchanted creature has toxic, that creature gains hexproof until end of turn.\nEnchanted creature gets +2/+2.";

/// Casts Maze's Mantle on a creature; returns whether it ends with hexproof.
fn mantle_gives_hexproof(toxic: bool) -> bool {
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let host = {
        let mut host = scenario.add_creature(P0, "Mantle Host", 2, 2);
        if toxic {
            host.with_keyword(Keyword::Toxic(2));
        }
        host.id()
    };
    let aura = scenario
        .add_spell_to_hand(P0, "Maze's Mantle", false)
        .as_enchantment()
        .with_subtypes(vec!["Aura"])
        .from_oracle_text_with_keywords(&["flash", "enchant"], MAZES_MANTLE)
        .id();
    let mut runner = scenario.build();
    runner.cast(aura).free_cast().target_object(host).resolve();
    answer_prompts(&mut runner);
    runner.advance_until_stack_empty();
    let obj = &runner.state().objects[&host];
    assert_eq!(obj.power, Some(4), "the Aura is attached");
    obj.has_keyword(&Keyword::Hexproof)
}

#[test]
fn mazes_mantle_gives_hexproof_only_to_a_toxic_creature() {
    assert!(mantle_gives_hexproof(true));
    // Control: no toxic, no hexproof.
    assert!(!mantle_gives_hexproof(false));
}

#[test]
fn mazes_mantle_has_no_coverage_gaps() {
    let body = MAZES_MANTLE.trim_start_matches("Flash\nEnchant creature\n");
    assert_eq!(
        gaps("Maze's Mantle", &["Enchantment", "Aura"], body),
        Vec::<String>::new()
    );
}

const WILD_SLASH: &str = "Ferocious — If you control a creature with power 4 or greater, damage can't be prevented this turn.\nWild Slash deals 2 damage to any target.";

/// Casts Wild Slash at the opponent; returns (prevention disabled, opponent life).
fn wild_slash(power: i32) -> (bool, i32) {
    wild_slash_text(power, WILD_SLASH)
}

/// Casts the spell through the legal actions, targeting the opponent with its
/// damage; returns (prevention disabled, opponent life).
fn wild_slash_text(power: i32, text: &str) -> (bool, i32) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P0, "Big Friend", power, power);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, "Wild Slash", true, text)
        .id();
    let mut runner = scenario.build();
    {
        let cast = engine::ai_support::legal_actions(runner.state())
            .into_iter()
            .find(|a| {
                let text = format!("{a:?}");
                text.contains("CastSpell") && text.contains(&format!("{spell:?}"))
            })
            .expect("cast Wild Slash");
        runner.act(cast).expect("cast");
    }
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") && runner.state().stack.is_empty() {
            break;
        }
        let action = if waiting.starts_with("Priority") {
            engine::types::actions::GameAction::PassPriority
        } else {
            let actions = engine::ai_support::legal_actions(runner.state());
            actions
                .into_iter()
                .find(|a| format!("{a:?}").contains("PlayerId(1)"))
                .expect("target the opponent")
        };
        runner.act(action).expect("advance Wild Slash");
    }
    let disabled = runner.state().restrictions.iter().any(|r| {
        matches!(
            r,
            engine::types::ability::GameRestriction::DamagePreventionDisabled { .. }
        )
    });
    (disabled, runner.state().players[1].life)
}

#[test]
fn wild_slash_turns_off_prevention_only_with_ferocious() {
    assert_eq!(wild_slash(4), (true, 18));
    // Control: no creature with power 4, prevention stays on.
    assert_eq!(wild_slash(3), (false, 18));
}

#[test]
fn wild_slash_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Wild Slash", &["Instant"], WILD_SLASH),
        Vec::<String>::new()
    );
}

/// CR 601.2c + CR 608.2c: a spell whose first line is gated by a quantity
/// check and whose next line targets resolves once with the target announced at
/// cast. It was re-pushed as a trigger that asked for the same target again,
/// forever, and the damage never happened — gate true or false.
#[test]
fn quantity_gated_first_line_keeps_the_announced_target() {
    const TRUE_GATE: &str =
        "If you have 30 or less life, you gain 2 life.\nWild Slash deals 2 damage to any target.";
    const FALSE_GATE: &str =
        "If you have 3 or less life, you gain 2 life.\nWild Slash deals 2 damage to any target.";
    assert_eq!(wild_slash_text(4, TRUE_GATE), (false, 18));
    assert_eq!(wild_slash_text(4, FALSE_GATE), (false, 18));
}

const THERMOKARST: &str = "Destroy target land. If that land was a snow land, you gain 1 life.";
const ICEQUAKE: &str =
    "Destroy target land. If that land was a snow land, Icequake deals 1 damage to that land's controller.";

/// Destroys an opponent's land; returns (my life, opponent life).
fn destroy_land(name: &str, text: &str, snow: bool) -> (i32, i32) {
    use engine::types::card_type::Supertype;
    use engine::types::mana::ManaColor;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let land = scenario.add_basic_land(P1, ManaColor::Green);
    let spell = scenario
        .add_spell_to_hand_from_oracle(P0, name, false, text)
        .id();
    let mut runner = scenario.build();
    if snow {
        let obj = runner.state_mut().objects.get_mut(&land).unwrap();
        obj.card_types.supertypes.push(Supertype::Snow);
        obj.base_card_types.supertypes.push(Supertype::Snow);
    }
    runner
        .cast(spell)
        .free_cast()
        .target_objects(&[land])
        .resolve();
    runner.advance_until_stack_empty();
    assert!(
        !runner.state().battlefield.contains(&land),
        "the land is destroyed"
    );
    (
        runner.state().players[0].life,
        runner.state().players[1].life,
    )
}

#[test]
fn thermokarst_gains_life_only_for_a_snow_land() {
    assert_eq!(destroy_land("Thermokarst", THERMOKARST, true), (21, 20));
    // Control: a land that is not snow.
    assert_eq!(destroy_land("Thermokarst", THERMOKARST, false), (20, 20));
}

#[test]
fn icequake_pings_only_for_a_snow_land() {
    assert_eq!(destroy_land("Icequake", ICEQUAKE, true), (20, 19));
    // Control: a land that is not snow.
    assert_eq!(destroy_land("Icequake", ICEQUAKE, false), (20, 20));
}

#[test]
fn snow_land_spells_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Thermokarst", &["Sorcery"], THERMOKARST),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Icequake", &["Sorcery"], ICEQUAKE),
        Vec::<String>::new()
    );
}

const WOEBRINGER_DEMON: &str = "Flying\nAt the beginning of each player's upkeep, that player sacrifices a creature of their choice. If the player can't, sacrifice this creature.";

/// Runs the opponent's upkeep; returns (demon alive, opponent creature alive).
fn woebringer(opponent_has_creature: bool) -> (bool, bool) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    let demon = scenario
        .add_creature_from_oracle(P0, "Woebringer Demon", 4, 4, WOEBRINGER_DEMON)
        .id();
    let victim = opponent_has_creature.then(|| scenario.add_creature(P1, "Victim", 1, 1).id());
    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    for _ in 0..6 {
        answer_prompts(&mut runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    let alive = |id: engine::types::identifiers::ObjectId| runner.state().battlefield.contains(&id);
    (alive(demon), victim.is_some_and(alive))
}

#[test]
fn woebringer_demon_dies_only_when_the_player_cannot_sacrifice() {
    // The opponent sacrifices their creature; the Demon stays.
    assert_eq!(woebringer(true), (true, false));
    // Nothing to sacrifice: the Demon goes.
    assert_eq!(woebringer(false), (false, false));
}

#[test]
fn player_cant_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Woebringer Demon",
            &["Creature", "Demon"],
            WOEBRINGER_DEMON.trim_start_matches("Flying\n")
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Urgoros, the Empty One",
            &["Legendary", "Creature", "Specter"],
            "Whenever Urgoros deals combat damage to a player, that player discards a card at random. If the player can't, you draw a card."
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Wasitora, Nekoru Queen",
            &["Legendary", "Creature", "Cat", "Dragon"],
            "Whenever Wasitora deals combat damage to a player, that player sacrifices a creature of their choice. If the player can't, you create a 3/3 black, red, and green Cat Dragon creature token with flying."
        ),
        Vec::<String>::new()
    );
}

const HERALD_OF_ILHARG: &str = "Trample\nWhenever you cast a creature spell, put two +1/+1 counters on this creature. If that spell has mana value 5 or greater, this creature deals damage equal to the number of counters on it to each opponent.";

/// Casts a creature spell of the given mana value; returns the opponent's life.
fn herald_opponent_life(mana_value: u32) -> i32 {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaCost, ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Herald of Ilharg", 3, 3, HERALD_OF_ILHARG);
    let spell = scenario
        .add_creature_to_hand(P0, "Big Spell", 5, 5)
        .with_mana_cost(ManaCost::generic(mana_value))
        .id();
    let unit = ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]);
    scenario.with_mana_pool(P0, std::iter::repeat_n(unit, mana_value as usize).collect());
    let mut runner = scenario.build();
    runner.cast(spell).resolve();
    runner.advance_until_stack_empty();
    runner.state().players[1].life
}

#[test]
fn herald_of_ilharg_pings_only_for_mana_value_five() {
    // Two counters land, then the Herald deals 2 to each opponent.
    assert_eq!(herald_opponent_life(5), 18);
    // Control: a two-drop only grows the Herald.
    assert_eq!(herald_opponent_life(2), 20);
}

#[test]
fn herald_of_ilharg_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Herald of Ilharg",
            &["Creature", "Ogre", "Warrior"],
            HERALD_OF_ILHARG.trim_start_matches("Trample\n")
        ),
        Vec::<String>::new()
    );
}

const FROST_AUGUR_BODY: &str = "Look at the top card of your library. If it's a snow card, you may reveal it and put it into your hand.";

/// Activates the Augur's ability (with a plain {T} cost: the body is what this
/// covers) over a top card; returns whether that card reached the hand.
fn frost_augur_takes(snow: bool) -> bool {
    frost_augur_takes_text(snow, FROST_AUGUR_BODY)
}

fn frost_augur_takes_text(snow: bool, body: &str) -> bool {
    use engine::types::card_type::Supertype;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let augur = scenario
        .add_creature_from_oracle(P0, "Frost Augur", 1, 2, &format!("{{T}}: {body}"))
        .id();
    let top = scenario.add_land_to_library_top(P0, "Top Land").id();
    let mut runner = scenario.build();
    runner
        .state_mut()
        .objects
        .get_mut(&augur)
        .unwrap()
        .summoning_sick = false;
    if snow {
        let obj = runner.state_mut().objects.get_mut(&top).unwrap();
        obj.card_types.supertypes.push(Supertype::Snow);
        obj.base_card_types.supertypes.push(Supertype::Snow);
    }
    runner.activate(augur, 0).accept_optional().resolve();
    runner.advance_until_stack_empty();
    runner.state().players[0].hand.contains(&top)
}

#[test]
fn frost_augur_takes_only_a_snow_card() {
    assert!(frost_augur_takes(true));
    // Control: a card that is not snow stays on top.
    assert!(!frost_augur_takes(false));
}

#[test]
fn frost_augur_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Frost Augur",
            &["Snow", "Creature", "Human", "Wizard"],
            &format!("{{S}}, {{T}}: {FROST_AUGUR_BODY}")
        ),
        Vec::<String>::new()
    );
}

const ARCBOUND_OVERSEER: &str = "At the beginning of your upkeep, put a +1/+1 counter on each creature you control with modular.";

/// Runs the Overseer controller's upkeep; returns the +1/+1 counters on a
/// creature with modular and on one without it.
fn arcbound_overseer_counters() -> (u32, u32) {
    use engine::types::counter::CounterType;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::End);
    // P1's upkeep is the next one, so P1 controls the Overseer.
    scenario.add_creature_from_oracle(P1, "Arcbound Overseer", 2, 2, ARCBOUND_OVERSEER);
    let modular = {
        let mut builder = scenario.add_creature(P1, "Modular Friend", 1, 1);
        builder.with_keyword(Keyword::Modular(2));
        builder.id()
    };
    let plain = scenario.add_creature(P1, "Plain Friend", 1, 1).id();
    let mut runner = scenario.build();
    runner.advance_to_upkeep();
    for _ in 0..4 {
        answer_prompts(&mut runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    let counters = |id| {
        runner.state().objects[&id]
            .counters
            .get(&CounterType::Plus1Plus1)
            .copied()
            .unwrap_or(0)
    };
    (counters(modular), counters(plain))
}

#[test]
fn arcbound_overseer_feeds_only_modular_creatures() {
    // The modular creature gets one; the control without modular gets none.
    assert_eq!(arcbound_overseer_counters(), (1, 0));
}

#[test]
fn arcbound_overseer_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Arcbound Overseer",
            &["Artifact", "Creature", "Golem"],
            ARCBOUND_OVERSEER
        ),
        Vec::<String>::new()
    );
}

const ASSASSINS_INK: &str = "This spell costs {1} less to cast if you control an artifact and {1} less to cast if you control an enchantment.\nDestroy target creature or planeswalker.";
const GEISTLIGHT_SNARE: &str = "This spell costs {1} less to cast if you control a Spirit. It also costs {1} less to cast if you control an enchantment.\nCounter target spell unless its controller pays {3}.";

/// Whether a {3}{B} instant is castable from a two-mana pool ({1}{B}).
fn castable_with_two_mana(name: &str, text: &str, artifact: bool, enchantment: bool) -> bool {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature(P1, "Target", 2, 2);
    if artifact {
        scenario
            .add_creature(P0, "Some Artifact", 0, 1)
            .as_artifact();
    }
    if enchantment {
        scenario
            .add_creature(P0, "Some Enchantment", 0, 1)
            .as_enchantment();
    }
    let spell = scenario
        .add_spell_to_hand(P0, name, true)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Black],
            generic: 3,
        })
        .from_oracle_text(text)
        .id();
    scenario.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]),
        ],
    );
    let runner = scenario.build();
    engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .any(|a| {
            let text = format!("{a:?}");
            text.contains("CastSpell") && text.contains(&format!("{spell:?}"))
        })
}

#[test]
fn assassins_ink_takes_both_reductions() {
    assert!(castable_with_two_mana(
        "Assassin's Ink",
        ASSASSINS_INK,
        true,
        true
    ));
    // Control: one reduction leaves it at three mana.
    assert!(!castable_with_two_mana(
        "Assassin's Ink",
        ASSASSINS_INK,
        true,
        false
    ));
}

/// Each printed reduction is its own static: Spirit and enchantment for the
/// Snare's "It also costs" sentence.
#[test]
fn geistlight_snare_keeps_both_reductions() {
    let types = vec!["Instant".to_string()];
    let parsed =
        engine::parser::parse_oracle_text(GEISTLIGHT_SNARE, "Geistlight Snare", &[], &types, &[]);
    assert_eq!(parsed.statics.len(), 2, "{:?}", parsed.statics);
    let text = format!("{:?}", parsed.statics);
    assert!(
        text.contains("Spirit") && text.contains("Enchantment"),
        "{text}"
    );
}

#[test]
fn reduction_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Assassin's Ink", &["Instant"], ASSASSINS_INK),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps("Geistlight Snare", &["Instant"], GEISTLIGHT_SNARE),
        Vec::<String>::new()
    );
}

const TUNNEL_IGNUS: &str = "Whenever a land enters under an opponent's control, if that player had another land enter the battlefield under their control this turn, this creature deals 3 damage to that player.";

/// The opponent plays `lands` lands this turn; returns their life afterwards.
fn tunnel_ignus_after(lands: usize) -> i32 {
    use engine::types::actions::GameAction;
    use engine::types::player::PlayerId;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Tunnel Ignus", 2, 1, TUNNEL_IGNUS);
    scenario.add_enchantment_from_oracle(
        P1,
        "Exploration",
        "You may play an additional land on each of your turns.",
    );
    let hand: Vec<_> = (0..lands)
        .map(|i| scenario.add_land_to_hand(P1, &format!("Land {i}")).id())
        .collect();
    let mut runner = scenario.build();
    {
        let state = runner.state_mut();
        state.active_player = P1;
        state.priority_player = P1;
        state.waiting_for = engine::types::game_state::WaitingFor::Priority { player: P1 };
    }
    for land in hand {
        let card_id = runner.state().objects[&land].card_id;
        runner
            .act(GameAction::PlayLand {
                object_id: land,
                card_id,
            })
            .expect("play the land");
        for _ in 0..6 {
            answer_prompts(&mut runner);
            if runner.state().stack.is_empty() {
                break;
            }
            runner.resolve_top();
        }
    }
    let _: PlayerId = P1;
    runner.state().players[1].life
}

#[test]
fn tunnel_ignus_punishes_only_the_second_land() {
    assert_eq!(tunnel_ignus_after(2), 17);
    // Control: a single land drop.
    assert_eq!(tunnel_ignus_after(1), 20);
}

#[test]
fn land_punisher_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps("Tunnel Ignus", &["Creature", "Elemental"], TUNNEL_IGNUS),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Confounding Conundrum",
            &["Enchantment"],
            "When this enchantment enters, draw a card.\nWhenever a land an opponent controls enters, if that player had another land enter the battlefield under their control this turn, they return a land they control to its owner's hand."
        ),
        Vec::<String>::new()
    );
}

const REAPER_OF_NIGHT: &str = "Whenever this creature attacks, if defending player has two or fewer cards in hand, it gains flying until end of turn.";

/// Attacks with the Reaper while the defender holds `cards`; returns whether it
/// flies afterwards.
fn reaper_flies(cards: usize) -> bool {
    use engine::game::combat::AttackTarget;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let reaper = scenario
        .add_creature_from_oracle(P0, "Reaper of Night", 4, 5, REAPER_OF_NIGHT)
        .id();
    for i in 0..cards {
        scenario.add_card_to_hand(P1, &format!("Card {i}"));
    }
    let mut runner = scenario.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(reaper, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..6 {
        answer_prompts(&mut runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    runner.state().objects[&reaper].has_keyword(&Keyword::Flying)
}

#[test]
fn reaper_of_night_flies_only_over_a_small_hand() {
    assert!(reaper_flies(2));
    // Control: three cards in hand.
    assert!(!reaper_flies(3));
}

#[test]
fn reaper_of_night_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Reaper of Night", &["Creature", "Specter"], REAPER_OF_NIGHT),
        Vec::<String>::new()
    );
}

const APOTHECARY_WHITE_TRIGGER: &str =
    "Whenever you attack, you create a Food token for each player being attacked.";

/// Three-player game; P0 attacks with two creatures. With `split`, one goes at
/// each opponent. Returns the Food tokens P0 controls afterwards.
fn apothecary_foods(split: bool) -> usize {
    use engine::game::combat::AttackTarget;
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 7);
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Apothecary White", 2, 2, APOTHECARY_WHITE_TRIGGER);
    let a = scenario.add_creature(P0, "Attacker A", 1, 1).id();
    let b = scenario.add_creature(P0, "Attacker B", 1, 1).id();
    let mut runner = scenario.build();
    runner.advance_to_combat();
    let second = if split { p2 } else { P1 };
    runner
        .declare_attackers(&[
            (a, AttackTarget::Player(P1)),
            (b, AttackTarget::Player(second)),
        ])
        .expect("attack");
    for _ in 0..6 {
        answer_prompts(&mut runner);
        if runner.state().stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| {
            let obj = &runner.state().objects[*id];
            obj.controller == P0 && obj.name == "Food"
        })
        .count()
}

#[test]
fn apothecary_white_makes_a_food_per_attacked_player() {
    assert_eq!(apothecary_foods(true), 2);
    // Control: both attackers at the same player.
    assert_eq!(apothecary_foods(false), 1);
}

#[test]
fn attacked_player_count_cards_have_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Apothecary White",
            &["Creature", "Human", "Wizard"],
            APOTHECARY_WHITE_TRIGGER
        ),
        Vec::<String>::new()
    );
    assert_eq!(
        gaps(
            "Amber Gristle O'Maul",
            &["Legendary", "Creature", "Dwarf", "Barbarian"],
            "Whenever Amber Gristle O'Maul attacks, you may discard your hand. If you do, draw a card for each player being attacked."
        ),
        Vec::<String>::new()
    );
}

const TAINTED_SIGIL: &str = "{T}, Sacrifice this artifact: You gain life equal to the total life lost by all players this turn.";

/// Activates the Sigil after the given losses; returns P0's life gain.
fn tainted_sigil_gain(mine: u32, theirs: u32) -> i32 {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let sigil = scenario
        .add_artifact_from_oracle(P0, "Tainted Sigil", TAINTED_SIGIL)
        .id();
    let mut runner = scenario.build();
    runner.state_mut().players[0].life_lost_this_turn = mine;
    runner.state_mut().players[1].life_lost_this_turn = theirs;
    let before = runner.state().players[0].life;
    runner.activate(sigil, 0).resolve();
    runner.advance_until_stack_empty();
    runner.state().players[0].life - before
}

#[test]
fn tainted_sigil_counts_every_players_loss() {
    assert_eq!(tainted_sigil_gain(2, 3), 5);
    // Control: only the opponent lost life.
    assert_eq!(tainted_sigil_gain(0, 3), 3);
}

#[test]
fn tainted_sigil_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Tainted Sigil", &["Artifact"], TAINTED_SIGIL),
        Vec::<String>::new()
    );
}

const CONTAMINATED_DRINK: &str = "Draw X cards, then you get half X rad counters, rounded up.";

/// Casts Contaminated Drink with `x`; returns (cards drawn, rad counters).
fn contaminated_drink(x: u32) -> (usize, u32) {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
    use engine::types::player::PlayerCounterKind;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for i in 0..6 {
        scenario.add_card_to_library_top(P0, &format!("Library {i}"));
    }
    let drink = scenario
        .add_spell_to_hand_from_oracle(P0, "Contaminated Drink", true, CONTAMINATED_DRINK)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let unit = ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]);
    scenario.with_mana_pool(P0, std::iter::repeat_n(unit, x as usize).collect());
    let mut runner = scenario.build();
    let hand_before = runner.state().players[0].hand.len();
    runner.cast(drink).x(x).resolve();
    runner.advance_until_stack_empty();
    let drawn = runner.state().players[0].hand.len() + 1 - hand_before;
    (
        drawn,
        runner.state().players[0].player_counter(&PlayerCounterKind::Rad),
    )
}

#[test]
fn contaminated_drink_rounds_the_rad_counters_up() {
    assert_eq!(contaminated_drink(3), (3, 2));
    // Control: an even X has nothing to round.
    assert_eq!(contaminated_drink(4), (4, 2));
}

#[test]
fn contaminated_drink_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Contaminated Drink", &["Instant"], CONTAMINATED_DRINK),
        Vec::<String>::new()
    );
}

const NUCLEAR_FALLOUT: &str =
    "Each creature gets twice -X/-X until end of turn. Each player gets X rad counters.";

/// Casts Nuclear Fallout with `x` against a 5/5; returns (5/5 survives, P1 rad).
fn nuclear_fallout(x: u32) -> (bool, u32) {
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaCost, ManaCostShard, ManaType, ManaUnit};
    use engine::types::player::PlayerCounterKind;
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let big = scenario.add_creature(P1, "Big Beast", 5, 5).id();
    let fallout = scenario
        .add_spell_to_hand_from_oracle(P0, "Nuclear Fallout", false, NUCLEAR_FALLOUT)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::X],
            generic: 0,
        })
        .id();
    let unit = ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]);
    scenario.with_mana_pool(P0, std::iter::repeat_n(unit, x as usize).collect());
    let mut runner = scenario.build();
    runner.cast(fallout).x(x).resolve();
    runner.advance_until_stack_empty();
    (
        runner.state().objects[&big].zone == Zone::Battlefield,
        runner.state().players[1].player_counter(&PlayerCounterKind::Rad),
    )
}

#[test]
fn nuclear_fallout_doubles_the_shrink() {
    // X = 3: -6/-6 kills the 5/5 (a plain -3/-3 would not).
    assert_eq!(nuclear_fallout(3), (false, 3));
    // Control: X = 2 is -4/-4, the 5/5 lives.
    assert_eq!(nuclear_fallout(2), (true, 2));
}

#[test]
fn nuclear_fallout_has_no_coverage_gaps() {
    assert_eq!(
        gaps("Nuclear Fallout", &["Sorcery"], NUCLEAR_FALLOUT),
        Vec::<String>::new()
    );
}

const WHISPERING_SPECTER_TRIGGER: &str = "Whenever this creature deals combat damage to a player, you may sacrifice it. If you do, that player discards a card for each poison counter they have.";

/// The Specter (no infect here) hits P1, who already has `poison` counters and
/// five cards; returns how many cards P1 keeps.
fn specter_leaves_in_hand(poison: u32) -> usize {
    use engine::game::combat::AttackTarget;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let specter = scenario
        .add_creature_from_oracle(P0, "Whispering Specter", 1, 1, WHISPERING_SPECTER_TRIGGER)
        .id();
    for i in 0..5 {
        scenario.add_card_to_hand(P1, &format!("Card {i}"));
    }
    let mut runner = scenario.build();
    runner.state_mut().players[1].poison_counters = poison;
    // The controller's own poison must not count.
    runner.state_mut().players[0].poison_counters = 2;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(specter, AttackTarget::Player(P1))])
        .expect("attack");
    runner.combat_damage();
    for _ in 0..24 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("Priority") {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.resolve_top();
            continue;
        }
        // Accept "you may sacrifice it"; any other prompt takes the first answer.
        let actions = engine::ai_support::legal_actions(runner.state());
        let pick = actions
            .iter()
            .find(|a| format!("{a:?}").contains("accept: true"))
            .cloned()
            .or_else(|| actions.into_iter().next());
        let Some(action) = pick else { break };
        runner.act(action).expect("answer the prompt");
    }
    runner.state().players[1].hand.len()
}

#[test]
fn whispering_specter_discards_one_per_poison_counter() {
    // 1 combat damage is not infect here, so P1 stays at 3 poison.
    assert_eq!(specter_leaves_in_hand(3), 2);
    // Control: one poison counter, one discard.
    assert_eq!(specter_leaves_in_hand(1), 4);
}

#[test]
fn whispering_specter_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Whispering Specter",
            &["Creature", "Phyrexian", "Specter"],
            WHISPERING_SPECTER_TRIGGER
        ),
        Vec::<String>::new()
    );
}

const GREAT_UNCLEAN_ONE: &str = "Reverberating Summons — At the beginning of your end step, each opponent loses 2 life. Then for each opponent who has less life than you, create a 1/3 black Demon creature token named Plaguebearer of Nurgle.";

/// P1 starts at `their_life`; returns the Plaguebearers P0 has after its end step.
fn plaguebearers(their_life: i32) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PostCombatMain);
    scenario.add_creature_from_oracle(P0, "Great Unclean One", 7, 7, GREAT_UNCLEAN_ONE);
    let mut runner = scenario.build();
    runner.state_mut().players[1].life = their_life;
    runner.advance_to_end_step();
    runner.advance_until_stack_empty();
    assert_eq!(runner.state().players[1].life, their_life - 2);
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name == "Plaguebearer of Nurgle")
        .count()
}

#[test]
fn great_unclean_one_makes_a_demon_per_opponent_below_you() {
    assert_eq!(plaguebearers(20), 1);
    // Control: still above you after losing 2.
    assert_eq!(plaguebearers(30), 0);
}

#[test]
fn great_unclean_one_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Great Unclean One",
            &["Legendary", "Creature", "Demon"],
            GREAT_UNCLEAN_ONE
        ),
        Vec::<String>::new()
    );
}

const NOTORIOUS_THRONG_BODY: &str = "Create X 1/1 black Faerie Rogue creature tokens with flying, where X is the damage dealt to your opponents this turn. If this spell's prowl cost was paid, take an extra turn after this one.";

/// A 3-damage burn hits `burn_target` first, then the Throng resolves; returns
/// the Faerie Rogues P0 gets.
fn throng_rogues(burn_target: engine::types::player::PlayerId) -> usize {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let burn = scenario
        .add_spell_to_hand_from_oracle(P0, "Burn", true, "Burn deals 3 damage to any target.")
        .id();
    let throng = scenario
        .add_spell_to_hand_from_oracle(P0, "Notorious Throng", false, NOTORIOUS_THRONG_BODY)
        .id();
    let mut runner = scenario.build();
    runner
        .cast(burn)
        .free_cast()
        .target_player(burn_target)
        .resolve();
    runner.advance_until_stack_empty();
    runner.cast(throng).free_cast().resolve();
    runner.advance_until_stack_empty();
    runner
        .state()
        .battlefield
        .iter()
        .filter(|id| runner.state().objects[*id].name.contains("Faerie Rogue"))
        .count()
}

#[test]
fn notorious_throng_counts_damage_to_opponents() {
    assert_eq!(throng_rogues(P1), 3);
    // Control: damage to yourself does not count.
    assert_eq!(throng_rogues(P0), 0);
}

#[test]
fn notorious_throng_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Notorious Throng",
            &["Tribal", "Sorcery", "Faerie", "Rogue"],
            NOTORIOUS_THRONG_BODY
        ),
        Vec::<String>::new()
    );
}

const SPLINTER_LEAVES: &str =
    "When Splinter leaves the battlefield, you and another target player each draw a card.";

#[test]
fn splinter_draws_for_you_and_the_chosen_player() {
    use engine::types::player::PlayerId;
    let p2 = PlayerId(2);
    let mut scenario = GameScenario::new_n_player(3, 11);
    scenario.at_phase(Phase::PreCombatMain);
    let splinter = scenario
        .add_creature_from_oracle(P0, "Splinter, Aging Champion", 3, 3, SPLINTER_LEAVES)
        .id();
    for p in [P0, P1, p2] {
        scenario.add_card_to_library_top(p, "Library Card");
    }
    let kill = scenario
        .add_spell_to_hand_from_oracle(P0, "Kill", true, "Destroy target creature.")
        .id();
    let mut runner = scenario.build();
    let before: Vec<usize> = runner
        .state()
        .players
        .iter()
        .map(|p| p.hand.len())
        .collect();
    // The declared player answers Splinter's trigger (its legal set is the
    // two other players only).
    runner
        .cast(kill)
        .free_cast()
        .target_objects(&[splinter])
        .target_player(P1)
        .resolve();
    runner.advance_until_stack_empty();
    let after: Vec<usize> = runner
        .state()
        .players
        .iter()
        .map(|p| p.hand.len())
        .collect();
    // Kill left P0's hand; P0 then drew one.
    assert_eq!(after[0], before[0]);
    assert_eq!(after[1], before[1] + 1);
    // Control: the player not chosen does not draw.
    assert_eq!(after[2], before[2]);
}

#[test]
fn splinter_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Splinter, Aging Champion",
            &["Legendary", "Creature", "Rat", "Ninja"],
            SPLINTER_LEAVES
        ),
        Vec::<String>::new()
    );
}

const WINGED_HIVE_TYRANT_STATIC: &str = "The Will of the Hive Mind — Other creatures you control with counters on them have flying and haste.";

#[test]
fn winged_hive_tyrant_grants_only_to_countered_creatures() {
    use engine::types::counter::CounterType;
    use engine::types::keywords::Keyword;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    scenario.add_creature_from_oracle(P0, "Winged Hive Tyrant", 4, 4, WINGED_HIVE_TYRANT_STATIC);
    let marked = scenario.add_creature(P0, "Marked", 2, 2).id();
    let plain = scenario.add_creature(P0, "Plain", 2, 2).id();
    scenario.with_counter(marked, CounterType::Plus1Plus1, 1);
    let mut runner = scenario.build();
    engine::game::layers::evaluate_layers(runner.state_mut());
    let obj = |id| &runner.state().objects[&id];
    assert!(obj(marked).has_keyword(&Keyword::Flying));
    assert!(obj(marked).has_keyword(&Keyword::Haste));
    // Control: no counter, no grant.
    assert!(!obj(plain).has_keyword(&Keyword::Flying));
    assert!(!obj(plain).has_keyword(&Keyword::Haste));
}

#[test]
fn winged_hive_tyrant_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Winged Hive Tyrant",
            &["Creature", "Tyranid"],
            WINGED_HIVE_TYRANT_STATIC
        ),
        Vec::<String>::new()
    );
}

/// Cycles the Companion from hand; the library holds a Forest and, with
/// `artifact_land`, a Seat of the Synod. Returns (Seat in hand, Forest in hand).
fn companion_cycle(artifact_land: bool) -> (bool, bool) {
    use engine::types::actions::GameAction;
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaType, ManaUnit};
    use engine::types::zones::Zone;
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let companion = scenario
        .add_creature_to_hand_from_oracle(
            P0,
            "Sojourner's Companion",
            4,
            4,
            "Artifact landcycling {2}",
        )
        .id();
    let forest = scenario.add_land_to_library_top(P0, "Forest").id();
    let seat = artifact_land.then(|| {
        let mut b = scenario.add_land_to_library_top(P0, "Seat of the Synod");
        b.as_artifact();
        b.id()
    });
    let unit = ManaUnit::new(ManaType::Colorless, ObjectId(0), false, vec![]);
    scenario.with_mana_pool(P0, vec![unit.clone(), unit]);
    let mut runner = scenario.build();
    let cycle = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .find(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if *source_id == companion))
        .expect("landcycling is offered from hand");
    runner.act(cycle).expect("cycle");
    for _ in 0..12 {
        let waiting = format!("{:?}", runner.state().waiting_for);
        if waiting.starts_with("SearchChoice") {
            // The search offers only matching cards; take one when there is one.
            let actions = engine::ai_support::legal_actions(runner.state());
            let pick = actions
                .iter()
                .find(|a| matches!(a, GameAction::SelectCards { cards } if !cards.is_empty()))
                .cloned()
                .or_else(|| actions.into_iter().next())
                .expect("a search answer");
            runner.act(pick).expect("search");
            continue;
        }
        if waiting.starts_with("Priority") {
            if runner.state().stack.is_empty() {
                break;
            }
            runner.resolve_top();
            continue;
        }
        answer_prompts(&mut runner);
    }
    let in_hand = |id: ObjectId| runner.state().objects[&id].zone == Zone::Hand;
    (seat.is_some_and(in_hand), in_hand(forest))
}

#[test]
fn sojourners_companion_finds_an_artifact_land() {
    assert_eq!(companion_cycle(true), (true, false));
    // Control: a basic land alone is not an artifact land.
    assert_eq!(companion_cycle(false), (false, false));
}

#[test]
fn sojourners_companion_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Sojourner's Companion",
            &["Artifact", "Creature", "Salamander"],
            "Artifact landcycling {2} ({2}, Discard this card: Search your library for an artifact land card, reveal it, put it into your hand, then shuffle.)"
        ),
        Vec::<String>::new()
    );
}

const RIX_MAADI_DRAIN: &str = "{B}{R}: Target player who lost life this turn loses 1 life.";

/// P1 lost `lost` life this turn; returns whether the drain is offered and P1's
/// life after using it when it is.
fn rix_maadi(lost: u32) -> (bool, i32) {
    use engine::types::actions::GameAction;
    use engine::types::identifiers::ObjectId;
    use engine::types::mana::{ManaType, ManaUnit};
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    let mage = scenario
        .add_creature_from_oracle(P0, "Rix Maadi Guildmage", 2, 2, RIX_MAADI_DRAIN)
        .id();
    scenario.with_mana_pool(
        P0,
        vec![
            ManaUnit::new(ManaType::Black, ObjectId(0), false, vec![]),
            ManaUnit::new(ManaType::Red, ObjectId(0), false, vec![]),
        ],
    );
    let mut runner = scenario.build();
    runner.state_mut().players[1].life_lost_this_turn = lost;
    let offered = engine::ai_support::legal_actions(runner.state())
        .into_iter()
        .any(|a| matches!(a, GameAction::ActivateAbility { source_id, .. } if source_id == mage));
    if offered {
        runner.activate(mage, 0).target_player(P1).resolve();
        runner.advance_until_stack_empty();
    }
    (offered, runner.state().players[1].life)
}

#[test]
fn rix_maadi_targets_only_a_player_who_lost_life() {
    assert_eq!(rix_maadi(2), (true, 19));
    // Control: nobody lost life, so there is no legal target.
    assert_eq!(rix_maadi(0), (false, 20));
}

#[test]
fn rix_maadi_has_no_coverage_gaps() {
    assert_eq!(
        gaps(
            "Rix Maadi Guildmage",
            &["Creature", "Human", "Shaman"],
            RIX_MAADI_DRAIN
        ),
        Vec::<String>::new()
    );
}
