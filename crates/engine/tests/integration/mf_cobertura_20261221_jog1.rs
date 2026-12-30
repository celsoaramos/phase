//! Cobertura (faixa A, bloco jog1): cartas da fila jogadas pelo motor.

use engine::game::combat::AttackTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::zones::Zone;

/// Plays out the rest of combat after attackers are declared: no blocks,
/// every optional "may" answered with `accept`, a color choice answered with
/// `color`, and any other prompt with its first legal action. Stops in the
/// second main phase with an empty stack.
fn finish_combat(runner: &mut GameRunner, accept: bool, color: &str) {
    for _ in 0..120 {
        let st = runner.state();
        if st.phase == Phase::PostCombatMain
            && st.stack.is_empty()
            && matches!(st.waiting_for, WaitingFor::Priority { .. })
        {
            return;
        }
        if matches!(st.waiting_for, WaitingFor::DeclareBlockers { .. }) {
            runner.declare_blockers(&[]).expect("sem bloqueio");
            continue;
        }
        let action = match &st.waiting_for {
            WaitingFor::Priority { .. } => GameAction::PassPriority,
            WaitingFor::NamedChoice { .. } => GameAction::ChooseOption {
                choice: color.to_string(),
            },
            _ => {
                let actions = engine::ai_support::legal_actions(st);
                actions
                    .iter()
                    .find(|a| {
                        matches!(a, GameAction::DecideOptionalEffect { accept: x } if *x == accept)
                    })
                    .or_else(|| actions.first())
                    .cloned()
                    .unwrap_or_else(|| panic!("sem ação em {:?}", st.waiting_for))
            }
        };
        runner.act(action).expect("ação aceita");
    }
    panic!("o combate não terminou: {:?}", runner.state().waiting_for);
}

// ---------------------------------------------------------------------------
// Razorfield Ripper
// ---------------------------------------------------------------------------

const RAZORFIELD_RIPPER: &str = "Whenever this creature or equipped creature attacks, you get {E} (an energy counter), then it gets +X/+X until end of turn, where X is the amount of {E} you have.\nReconfigure—Pay {2} or {E}{E}{E}. (Pay {2} or {E}{E}{E}: Attach to target creature you control; or unattach from a creature. Reconfigure only as a sorcery. While attached, this isn't a creature.)";

/// Razorfield Ripper (3/3) of P0, holding `energy` {E}, attacks P1 alone.
/// Returns (its power after combat, P0's energy, P1's life).
fn razorfield_ripper(energy: u32) -> (i32, u32, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Fundo A", "Fundo B"]);
    s.with_library_top(P1, &["Fundo C", "Fundo D"]);
    let ripper = s
        .add_creature(P0, "Razorfield Ripper", 3, 3)
        .from_oracle_text(RAZORFIELD_RIPPER)
        .id();
    let mut runner = s.build();
    runner.state_mut().players[0].energy = energy;
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(ripper, AttackTarget::Player(P1))])
        .expect("ataca");
    finish_combat(&mut runner, true, "");
    let st = runner.state();
    (
        st.objects[&ripper].power.expect("criatura"),
        st.players[0].energy,
        st.players[1].life,
    )
}

/// CR 107.14 + CR 122.1: com dois {E}, o ataque dá o terceiro e o Ripper fica
/// +3/+3 (6/6) — X lê a energia depois de ganhar a nova.
#[test]
fn razorfield_ripper_gets_plus_x_equal_to_energy_you_have() {
    assert_eq!(razorfield_ripper(2), (6, 3, 14));
}

/// Controle: sem energia guardada, X é só o {E} do próprio gatilho (4/4).
#[test]
fn razorfield_ripper_without_stored_energy_gets_only_plus_one() {
    assert_eq!(razorfield_ripper(0), (4, 1, 16));
}

// ---------------------------------------------------------------------------
// Lumbering Megasloth
// ---------------------------------------------------------------------------

const LUMBERING_MEGASLOTH: &str = "This spell costs {1} less to cast for each counter among players and permanents.\nTrample\nThis creature enters tapped.";

/// Casts Lumbering Megasloth ({10}{G}{G}) from a pool of {G}{G} and one
/// colorless. Counters around: three poison on P1, two +1/+1 on P1's
/// creature, two charge on P0's artifact and, when `energy`, two {E} on P0.
/// Returns whether the Megasloth reached the battlefield (and if it entered
/// tapped).
fn megasloth_cast_with(energy: bool) -> (bool, bool) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let sloth = s
        .add_creature_to_hand_from_oracle(P0, "Lumbering Megasloth", 8, 8, LUMBERING_MEGASLOTH)
        .with_mana_cost(ManaCost::Cost {
            shards: vec![ManaCostShard::Green, ManaCostShard::Green],
            generic: 10,
        })
        .id();
    let bear = s.add_creature(P1, "Urso", 2, 2).id();
    s.with_counter(bear, CounterType::Plus1Plus1, 2);
    let rock = s
        .add_artifact_from_oracle(P0, "Pedra", "{T}: Add {C}.")
        .id();
    s.with_counter(rock, CounterType::Generic("charge".to_string()), 2);
    let mut state = s.build().state().clone();
    state.players[1].poison_counters = 3;
    if energy {
        state.players[0].energy = 2;
    }
    for (index, kind) in [ManaType::Green, ManaType::Green, ManaType::Colorless]
        .into_iter()
        .enumerate()
    {
        state.add_mana_to_pool(
            P0,
            ManaUnit::new(kind, ObjectId(95_000 + index as u64), false, Vec::new()),
        );
    }
    let mut runner = GameRunner::from_state(state);
    let _ = runner.cast(sloth).try_resolve();
    let obj = &runner.state().objects[&sloth];
    (obj.zone == Zone::Battlefield, obj.tapped)
}

/// CR 122.1 + CR 601.2f: 3 venenos + 2 {E} + 2 +1/+1 + 2 de carga = 9
/// marcadores; {10}{G}{G} − 9 = {1}{G}{G}, exatamente a reserva. Entra virada.
#[test]
fn lumbering_megasloth_counts_counters_on_players_and_permanents() {
    assert_eq!(megasloth_cast_with(true), (true, true));
}

/// Controle: sem a energia (marcador de jogador guardado à parte) são 7
/// marcadores e o custo {3}{G}{G} passa da reserva.
#[test]
fn lumbering_megasloth_without_energy_costs_too_much() {
    assert_eq!(megasloth_cast_with(false), (false, false));
}

// ---------------------------------------------------------------------------
// Angrath, Minotaur Pirate
// ---------------------------------------------------------------------------

const ANGRATH: &str = "+2: Angrath deals 1 damage to target opponent or planeswalker and each creature that player or that planeswalker's controller controls.\n−3: Return target Pirate card from your graveyard to the battlefield.\n−11: Destroy all creatures target opponent controls. Angrath deals damage to that player equal to their total power.";

/// P0 activates Angrath's −11 at P1, who controls the creatures of
/// `p1_creatures` (power, toughness); P0 keeps a 4/4. Returns (P1's life,
/// P1's creatures left, P0's creatures left, P0's life).
fn angrath_ultimate(p1_creatures: &[(i32, i32)]) -> (i32, usize, usize, i32) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    let angrath = s
        .add_planeswalker_from_oracle(P0, "Angrath, Minotaur Pirate", "Angrath", 11, ANGRATH)
        .id();
    for (i, (p, t)) in p1_creatures.iter().enumerate() {
        s.add_creature(P1, &format!("Criatura {i}"), *p, *t);
    }
    s.add_creature(P0, "Minha", 4, 4);
    let mut runner = s.build();
    runner
        .activate(angrath, 2)
        .target_players(&[P1])
        .try_resolve()
        .expect("ativa o −11");
    runner.advance_until_stack_empty();
    let st = runner.state();
    let creatures = |player| {
        st.battlefield
            .iter()
            .filter(|id| {
                let o = &st.objects[*id];
                o.controller == player && o.power.is_some()
            })
            .count()
    };
    (
        st.players[1].life,
        creatures(P1),
        creatures(P0),
        st.players[0].life,
    )
}

/// CR 608.2c + CR 701.8a: o −11 destrói as criaturas de P1 (3/3 e 2/2) e
/// causa a P1 o poder total delas (5); a criatura de P0 fica.
#[test]
fn angrath_ultimate_deals_total_power_of_destroyed_creatures_to_that_player() {
    assert_eq!(angrath_ultimate(&[(3, 3), (2, 2)]), (15, 0, 1, 20));
}

/// Controle: sem criaturas de P1, nada é destruído e o dano é 0.
#[test]
fn angrath_ultimate_with_no_creatures_deals_no_damage() {
    assert_eq!(angrath_ultimate(&[]), (20, 0, 1, 20));
}

// ---------------------------------------------------------------------------
// Rith, the Awakener
// ---------------------------------------------------------------------------

const RITH: &str = "Flying\nWhenever Rith deals combat damage to a player, you may pay {2}{G}. If you do, choose a color, then create a 1/1 green Saproling creature token for each permanent of that color.";

/// Rith (red, green and white) of P0 attacks P1. P0 also controls a green
/// creature and three Forests; P1 controls a green and a red creature.
/// `pay` answers the "may pay", `color` the color choice. Returns the number
/// of Saprolings P0 controls after combat.
fn rith(pay: bool, color: &str) -> usize {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Fundo A", "Fundo B"]);
    s.with_library_top(P1, &["Fundo C", "Fundo D"]);
    let rith = s
        .add_creature(P0, "Rith, the Awakener", 6, 6)
        .from_oracle_text_with_keywords(&["Flying"], RITH)
        .with_color(vec![ManaColor::Red, ManaColor::Green, ManaColor::White])
        .id();
    s.add_creature(P0, "Elfo", 1, 1)
        .with_color(vec![ManaColor::Green]);
    s.add_creature(P1, "Lobo", 2, 2)
        .with_color(vec![ManaColor::Green]);
    s.add_creature(P1, "Goblin", 1, 1)
        .with_color(vec![ManaColor::Red]);
    for _ in 0..3 {
        s.add_basic_land(P0, ManaColor::Green);
    }
    let mut runner = s.build();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(rith, AttackTarget::Player(P1))])
        .expect("ataca");
    finish_combat(&mut runner, pay, color);
    let st = runner.state();
    st.battlefield
        .iter()
        .filter(|id| {
            let o = &st.objects[*id];
            o.controller == P0 && o.name == "Saproling"
        })
        .count()
}

/// CR 105.4 + CR 608.2c: pagando e escolhendo verde, conta as permanentes
/// verdes de todos os jogadores — Rith, o Elfo e o Lobo: três Saprolings.
#[test]
fn rith_creates_a_saproling_for_each_permanent_of_the_chosen_color() {
    assert_eq!(rith(true, "Green"), 3);
}

/// Controle: escolhendo vermelho, contam Rith e o Goblin (dois).
#[test]
fn rith_counts_only_the_chosen_color() {
    assert_eq!(rith(true, "Red"), 2);
}

/// Controle: recusando pagar, não há escolha nem fichas.
#[test]
fn rith_declining_the_payment_creates_nothing() {
    assert_eq!(rith(false, "Green"), 0);
}

// ---------------------------------------------------------------------------
// Anowon, the Ruin Thief
// ---------------------------------------------------------------------------

const ANOWON: &str = "Other Rogues you control get +1/+1.\nWhenever one or more Rogues you control deal combat damage to a player, that player mills a card for each 1 damage dealt to them. If the player mills at least one creature card this way, you draw a card.";

/// Anowon (2/4) and a 1/1 Rogue (2/2 with Anowon's bonus) of P0 attack P1
/// unblocked: 4 combat damage. P1's library holds six plain cards, with a
/// creature card on top when `creature_on_top`. Returns (cards P1 milled,
/// P1's life, cards P0 drew).
fn anowon(creature_on_top: bool) -> (usize, i32, usize) {
    let mut s = GameScenario::new();
    s.at_phase(Phase::PreCombatMain);
    s.with_library_top(P0, &["Fundo A", "Fundo B", "Fundo C"]);
    s.with_library_top(
        P1,
        &[
            "Carta 1", "Carta 2", "Carta 3", "Carta 4", "Carta 5", "Carta 6",
        ],
    );
    if creature_on_top {
        s.add_creature_to_library_top(P1, "Criatura no topo", 2, 2);
    }
    let anowon = s
        .add_creature(P0, "Anowon, the Ruin Thief", 2, 4)
        .from_oracle_text(ANOWON)
        .with_subtypes(vec!["Vampire", "Rogue"])
        .id();
    let rogue = s
        .add_creature(P0, "Ladino", 1, 1)
        .with_subtypes(vec!["Human", "Rogue"])
        .id();
    let mut runner = s.build();
    let library_before = runner.state().players[1].library.len();
    let hand_before = runner.state().players[0].hand.len();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (anowon, AttackTarget::Player(P1)),
            (rogue, AttackTarget::Player(P1)),
        ])
        .expect("atacam");
    finish_combat(&mut runner, true, "");
    let st = runner.state();
    (
        library_before - st.players[1].library.len(),
        st.players[1].life,
        st.players[0].hand.len() - hand_before,
    )
}

/// CR 701.17a + CR 608.2c: 4 de dano de combate → P1 mói 4 cartas; uma delas
/// é a criatura do topo, então P0 compra uma carta.
#[test]
fn anowon_mills_a_card_per_damage_and_draws_on_a_milled_creature() {
    assert_eq!(anowon(true), (4, 16, 1));
}

/// Controle: as 4 cartas moídas não são criaturas, então P0 não compra.
#[test]
fn anowon_without_a_milled_creature_draws_nothing() {
    assert_eq!(anowon(false), (4, 16, 0));
}

// ---------------------------------------------------------------------------
// Happily Ever After
// ---------------------------------------------------------------------------

const HAPPILY_EVER_AFTER: &str = "When this enchantment enters, each player gains 5 life and draws a card.\nAt the beginning of your upkeep, if there are five colors among permanents you control, there are six or more card types among permanents you control and/or cards in your graveyard, and your life total is greater than or equal to your starting life total, you win the game.";

/// P1 controls Happily Ever After (enchantment), five monocolored creatures
/// (one of each color, or four colors when `five_colors` is false), an
/// artifact and a land, with an instant and a sorcery in the graveyard: six
/// card types. P1's life is `life`. Runs P1's upkeep and returns whether P1
/// won.
fn happily_ever_after(five_colors: bool, life: i32) -> bool {
    let mut s = GameScenario::new();
    s.at_phase(Phase::End);
    s.with_library_top(P0, &["Fundo A", "Fundo B"]);
    s.with_library_top(P1, &["Fundo C", "Fundo D"]);
    s.add_enchantment_from_oracle(P1, "Happily Ever After", HAPPILY_EVER_AFTER);
    let colors = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ];
    let used = if five_colors { 5 } else { 4 };
    for (i, color) in colors.iter().take(used).enumerate() {
        s.add_creature(P1, &format!("Criatura {i}"), 1, 1)
            .with_color(vec![*color]);
    }
    s.add_artifact_from_oracle(P1, "Pedra", "{T}: Add {C}.");
    s.add_land(P1, "Campo");
    s.add_spell_to_graveyard(P1, "Instantânea", true);
    s.add_spell_to_graveyard(P1, "Feitiço", false);
    let mut runner = s.build();
    runner.state_mut().players[1].life = life;
    runner.advance_to_upkeep();
    for _ in 0..20 {
        let st = runner.state();
        if matches!(st.waiting_for, WaitingFor::GameOver { .. }) || st.stack.is_empty() {
            break;
        }
        runner.resolve_top();
    }
    let st = runner.state();
    matches!(st.waiting_for, WaitingFor::GameOver { winner: Some(w) } if w == P1)
        || st.players[0].is_eliminated
}

/// CR 104.2b + CR 603.4: cinco cores, seis tipos de card e vida igual à
/// inicial — P1 vence na própria manutenção.
#[test]
fn happily_ever_after_wins_with_all_three_conditions() {
    assert!(happily_ever_after(true, 20));
}

/// Controle: com 19 de vida (abaixo da inicial) a terceira condição falha.
#[test]
fn happily_ever_after_needs_starting_life() {
    assert!(!happily_ever_after(true, 19));
}

/// Controle: só quatro cores entre as permanentes — não vence.
#[test]
fn happily_ever_after_needs_five_colors() {
    assert!(!happily_ever_after(false, 20));
}
