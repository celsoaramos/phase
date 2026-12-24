//! Cobertura da faixa C (mec37): reescolher o alvo de ataque de cada atacante.
//!
//! - Windshaper Planetar: "When this creature enters during the declare
//!   attackers step, for each attacking creature, you may reselect which player
//!   or permanent that creature is attacking." Cada criatura atacante tem a sua
//!   própria reescolha, uma de cada vez (CR 508.7 + CR 608.2c), e continua
//!   atacando (CR 508.7a), sempre um oponente do seu controlador (CR 508.7c).
//! - Tuvok, Chief Tactical Officer: "choose up to two target attacking
//!   creatures. For each of them, you may reselect which player or permanent
//!   that creature is attacking." Só os alvos escolhidos são reescolhidos, cada
//!   um com a sua escolha (CR 115.1d + CR 508.7).
//! - Thought Lash: "When a player doesn't pay this enchantment's cumulative
//!   upkeep, that player exiles all cards from their library." Recusar a
//!   manutenção cumulativa (CR 702.24a) dispara o gatilho antes do sacrifício
//!   que ela causa (CR 603.10 + CR 608.2c); pagar não dispara.
//! - Hope of Ghirapur: "Sacrifice Hope of Ghirapur: Until your next turn,
//!   target player who was dealt combat damage by Hope of Ghirapur this turn
//!   can't cast noncreature spells." O alvo só é legal se recebeu dano de
//!   combate de Hope neste turno (CR 115.1 + CR 510.1), e a proibição vale até
//!   o próximo turno do controlador (CR 611.2a).
//! - Cuombajj Witches: "deals 1 damage to any target and 1 damage to any
//!   target of an opponent's choice" — o segundo alvo é anunciado por um
//!   oponente (CR 601.2c + CR 115.1).
//! - Karplusan Minotaur (só os gatilhos): "Whenever you lose a coin flip, …
//!   deals 1 damage to any target of an opponent's choice" — o alvo do gatilho
//!   é anunciado por um oponente (CR 603.3d + CR 601.2c). A carta segue
//!   bloqueada: pagar "Flip a coin" como custo de manutenção cumulativa exige
//!   retomar um pagamento suspenso pela escolha do Krark's Thumb (CR 614.1a).
//! - Captured by the Consulate: "Whenever an opponent casts a spell, if it has
//!   a single target, change the target to enchanted creature if able." A
//!   condição conta os alvos escolhidos pelo sort (CR 115.9a + CR 603.4) e a
//!   troca forçada mantém o alvo se a criatura não for legal (CR 115.7a).

use engine::game::combat::AttackTarget;
use engine::game::effects::attach::attach_to;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::ability::TargetRef;
use engine::types::actions::GameAction;
use engine::types::counter::CounterType;
use engine::types::game_state::{
    AttackTargetChoicePurpose, CastPaymentMode, GameRng, GameState, RandomDraw, WaitingFor,
};
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaColor, ManaCost, ManaCostShard};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;
use engine::types::zones::Zone;
use rand::Rng;

const P2: PlayerId = PlayerId(2);

const WINDSHAPER: &str = "Flash\nFlying\nWhen this creature enters during the declare attackers step, for each attacking creature, you may reselect which player or permanent that creature is attacking. (It can't attack its controller or their permanents.)";
const TUVOK: &str = "Flash\nWhen Tuvok enters during the declare attackers step, choose up to two target attacking creatures. For each of them, you may reselect which player or permanent that creature is attacking. (A creature can't attack its controller.)";

fn add_windshaper(sc: &mut GameScenario, owner: PlayerId) -> ObjectId {
    sc.add_creature_to_hand_from_oracle(owner, "Windshaper Planetar", 4, 4, WINDSHAPER)
        .from_oracle_text_with_keywords(&["Flash", "Flying"], WINDSHAPER)
        .id()
}

fn add_tuvok(sc: &mut GameScenario, owner: PlayerId) -> ObjectId {
    sc.add_creature_to_hand_from_oracle(owner, "Tuvok, Chief Tactical Officer", 2, 3, TUVOK)
        .from_oracle_text_with_keywords(&["Flash"], TUVOK)
        .id()
}

fn life(state: &GameState, player: PlayerId) -> i32 {
    state.players.iter().find(|p| p.id == player).unwrap().life
}

fn attack_target(state: &GameState, attacker: ObjectId) -> AttackTarget {
    let combat = state.combat.as_ref().expect("combat");
    combat
        .attackers
        .iter()
        .find(|info| info.object_id == attacker)
        .map(|info| info.attack_target)
        .expect("still attacking")
}

/// Three players; P0 attacks P1 with `count` vanilla creatures of power 1, 2, 3, …;
/// P1 holds the flash card built by `card`. Each player has a library.
struct Board {
    r: GameRunner,
    attackers: Vec<ObjectId>,
    card: ObjectId,
}

fn board(count: i32, card: fn(&mut GameScenario, PlayerId) -> ObjectId) -> Board {
    let mut sc = GameScenario::new_n_player(3, 37);
    sc.at_phase(Phase::PreCombatMain);
    let attackers = (1..=count)
        .map(|power| {
            sc.add_creature(P0, &format!("Probe Attacker {power}"), power, 4)
                .id()
        })
        .collect();
    let card = card(&mut sc, P1);
    for player in [P0, P1, P2] {
        for _ in 0..5 {
            sc.add_card_to_library_top(player, "Probe Library Card");
        }
    }
    Board {
        r: sc.build(),
        attackers,
        card,
    }
}

impl Board {
    fn act(&mut self, action: GameAction) {
        self.r
            .act(action.clone())
            .unwrap_or_else(|error| panic!("{action:?} rejected: {error:?}"));
    }

    /// Declare every attacker at P1 and pass until P1 holds priority in the
    /// declare attackers step.
    fn attack_and_pass_to_p1(&mut self) {
        self.r.advance_to_combat();
        let attacks: Vec<_> = self
            .attackers
            .iter()
            .map(|id| (*id, AttackTarget::Player(P1)))
            .collect();
        self.r.declare_attackers(&attacks).expect("legal attack");
        for _ in 0..8 {
            match self.r.state().waiting_for {
                WaitingFor::Priority { player } if player == P1 => break,
                WaitingFor::Priority { .. } => self.act(GameAction::PassPriority),
                ref other => panic!("unexpected prompt before the flash cast: {other:?}"),
            }
        }
        assert_eq!(self.r.state().phase, Phase::DeclareAttackers);
    }

    /// Cast the flash card and pass until the trigger reaches a decision,
    /// answering a trigger target prompt with `targets`.
    fn cast_until_decision(&mut self, targets: &[ObjectId]) {
        self.r.cast(self.card).commit();
        let mut pending_targets = targets.to_vec();
        for _ in 0..24 {
            match self.r.state().waiting_for.clone() {
                WaitingFor::Priority { .. } if self.r.state().stack.is_empty() => return,
                WaitingFor::Priority { .. } => self.act(GameAction::PassPriority),
                WaitingFor::TriggerTargetSelection { .. } => {
                    let target = (!pending_targets.is_empty())
                        .then(|| TargetRef::Object(pending_targets.remove(0)));
                    self.act(GameAction::ChooseTarget { target });
                }
                WaitingFor::OptionalEffectChoice { .. }
                | WaitingFor::EntryAttackTargetChoice { .. } => return,
                other => panic!("unexpected prompt while resolving the trigger: {other:?}"),
            }
        }
        panic!("the trigger never reached a decision");
    }

    /// Answer the "you may" question if it is asked.
    fn accept_optional(&mut self) {
        if matches!(
            self.r.state().waiting_for,
            WaitingFor::OptionalEffectChoice { .. }
        ) {
            self.act(GameAction::DecideOptionalEffect { accept: true });
        }
    }

    /// The pending reselection: its attacker and offered destinations.
    fn reselect_prompt(&self) -> (ObjectId, Vec<AttackTarget>) {
        match &self.r.state().waiting_for {
            WaitingFor::EntryAttackTargetChoice {
                player,
                object_id,
                valid_targets,
                purpose,
                ..
            } => {
                assert_eq!(*player, P1, "the trigger's controller chooses");
                assert_eq!(*purpose, AttackTargetChoicePurpose::Reselect);
                (*object_id, valid_targets.clone())
            }
            other => panic!("expected a reselection prompt, got {other:?}"),
        }
    }

    /// Answer every reselection prompt through `pick`, recording which
    /// attackers were asked, in order.
    fn answer_reselections(&mut self, pick: impl Fn(ObjectId) -> AttackTarget) -> Vec<ObjectId> {
        let mut asked = Vec::new();
        for _ in 0..8 {
            self.accept_optional();
            if !matches!(
                self.r.state().waiting_for,
                WaitingFor::EntryAttackTargetChoice { .. }
            ) {
                break;
            }
            let (attacker, offered) = self.reselect_prompt();
            assert_eq!(
                offered.len(),
                2,
                "CR 508.7c: the two opponents of the attacking creature's controller"
            );
            assert!(offered.contains(&AttackTarget::Player(P1)));
            assert!(offered.contains(&AttackTarget::Player(P2)));
            asked.push(attacker);
            self.act(GameAction::ChooseEntryAttackTarget {
                target: pick(attacker),
            });
        }
        asked
    }

    fn assert_trigger_done(&self) {
        assert!(
            self.r.state().stack.is_empty(),
            "{:?}",
            self.r.state().stack
        );
        assert!(
            matches!(self.r.state().waiting_for, WaitingFor::Priority { .. }),
            "{:?}",
            self.r.state().waiting_for
        );
    }

    fn finish_combat(&mut self) {
        for _ in 0..60 {
            if matches!(
                self.r.state().phase,
                Phase::EndCombat | Phase::PostCombatMain
            ) {
                return;
            }
            match self.r.state().waiting_for.clone() {
                WaitingFor::Priority { .. } => self.act(GameAction::PassPriority),
                WaitingFor::DeclareBlockers { .. } => self.act(GameAction::DeclareBlockers {
                    assignments: Vec::new(),
                }),
                other => panic!("unexpected prompt in combat: {other:?}"),
            }
        }
        panic!("combat damage was not reached");
    }
}

/// CR 508.7 + CR 608.2c: Windshaper asks once per attacking creature, in turn;
/// the first moves to P2, the second keeps P1, and combat damage follows.
#[test]
fn windshaper_planetar_reselects_each_attacking_creature() {
    let mut b = board(2, add_windshaper);
    let (first, second) = (b.attackers[0], b.attackers[1]);
    b.attack_and_pass_to_p1();
    b.cast_until_decision(&[]);
    let asked = b.answer_reselections(|attacker| {
        if attacker == first {
            AttackTarget::Player(P2)
        } else {
            AttackTarget::Player(P1)
        }
    });
    assert_eq!(asked.len(), 2, "one reselection per attacking creature");
    assert!(asked.contains(&first) && asked.contains(&second));
    b.assert_trigger_done();
    // CR 508.7a: both creatures are still attacking.
    assert_eq!(attack_target(b.r.state(), first), AttackTarget::Player(P2));
    assert_eq!(attack_target(b.r.state(), second), AttackTarget::Player(P1));

    b.finish_combat();
    assert_eq!(life(b.r.state(), P2), 19, "the 1-power attacker hits P2");
    assert_eq!(
        life(b.r.state(), P1),
        18,
        "the 2-power attacker still hits P1"
    );
}

/// CR 508.7: Windshaper moves every attacking creature when each choice says so.
#[test]
fn windshaper_planetar_moves_every_attacker() {
    let mut b = board(3, add_windshaper);
    b.attack_and_pass_to_p1();
    b.cast_until_decision(&[]);
    let asked = b.answer_reselections(|_| AttackTarget::Player(P2));
    assert_eq!(asked.len(), 3);
    b.assert_trigger_done();
    for attacker in b.attackers.clone() {
        assert_eq!(
            attack_target(b.r.state(), attacker),
            AttackTarget::Player(P2)
        );
    }
    b.finish_combat();
    assert_eq!(life(b.r.state(), P2), 14);
    assert_eq!(life(b.r.state(), P1), 20);
}

/// Control: cast outside the declare attackers step, Windshaper's trigger does
/// not apply, so nothing is reselected.
#[test]
fn windshaper_planetar_outside_declare_attackers_changes_nothing() {
    let mut b = board(1, add_windshaper);
    b.r.advance_to_combat();
    b.r.declare_attackers(&[(b.attackers[0], AttackTarget::Player(P1))])
        .expect("legal attack");
    // Move on to the declare blockers step before P1 flashes it in.
    for _ in 0..12 {
        if b.r.state().phase == Phase::DeclareBlockers
            && matches!(b.r.state().waiting_for, WaitingFor::Priority { player } if player == P1)
        {
            break;
        }
        match b.r.state().waiting_for.clone() {
            WaitingFor::Priority { .. } => b.act(GameAction::PassPriority),
            WaitingFor::DeclareBlockers { .. } => b.act(GameAction::DeclareBlockers {
                assignments: Vec::new(),
            }),
            other => panic!("unexpected prompt: {other:?}"),
        }
    }
    assert_eq!(b.r.state().phase, Phase::DeclareBlockers);
    b.cast_until_decision(&[]);
    b.assert_trigger_done();
    assert_eq!(
        attack_target(b.r.state(), b.attackers[0]),
        AttackTarget::Player(P1)
    );
}

/// CR 115.1d + CR 508.7: Tuvok reselects only its two chosen targets, each with
/// its own choice; the third attacker keeps attacking P1.
#[test]
fn tuvok_reselects_each_chosen_attacking_creature() {
    let mut b = board(3, add_tuvok);
    let (first, second, third) = (b.attackers[0], b.attackers[1], b.attackers[2]);
    b.attack_and_pass_to_p1();
    b.cast_until_decision(&[first, second]);
    let asked = b.answer_reselections(|attacker| {
        if attacker == first {
            AttackTarget::Player(P2)
        } else {
            AttackTarget::Player(P1)
        }
    });
    assert_eq!(asked, vec![first, second], "the two targets, in order");
    b.assert_trigger_done();
    assert_eq!(attack_target(b.r.state(), first), AttackTarget::Player(P2));
    assert_eq!(attack_target(b.r.state(), second), AttackTarget::Player(P1));
    assert_eq!(attack_target(b.r.state(), third), AttackTarget::Player(P1));

    b.finish_combat();
    assert_eq!(life(b.r.state(), P2), 19);
    assert_eq!(life(b.r.state(), P1), 15);
}

/// CR 508.7: Tuvok with both targets sent to P2 moves both; the untargeted
/// attacker is never asked.
#[test]
fn tuvok_moves_both_targets_and_leaves_the_rest() {
    let mut b = board(3, add_tuvok);
    let (first, second, third) = (b.attackers[0], b.attackers[1], b.attackers[2]);
    b.attack_and_pass_to_p1();
    b.cast_until_decision(&[second, third]);
    let asked = b.answer_reselections(|_| AttackTarget::Player(P2));
    assert_eq!(asked, vec![second, third]);
    assert!(!asked.contains(&first));
    b.assert_trigger_done();
    assert_eq!(attack_target(b.r.state(), first), AttackTarget::Player(P1));
    assert_eq!(attack_target(b.r.state(), second), AttackTarget::Player(P2));
    assert_eq!(attack_target(b.r.state(), third), AttackTarget::Player(P2));
}

// Verbatim Oracle text (Scryfall).
const THOUGHT_LASH: &str = "Cumulative upkeep\u{2014}Exile the top card of your library. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhen a player doesn't pay this enchantment's cumulative upkeep, that player exiles all cards from their library.\nExile the top card of your library: Prevent the next 1 damage that would be dealt to you this turn.";

/// Thought Lash under P0 with one age counter already on it, both libraries
/// seeded, paused at its cumulative upkeep prompt: the trigger added the
/// second age counter, so the cost is "exile the top two cards".
fn thought_lash_at_upkeep_prompt() -> (GameRunner, ObjectId) {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::Untap);
    sc.with_library_top(P0, &["Lash A", "Lash B", "Lash C", "Lash D", "Lash E"]);
    sc.with_library_top(P1, &["Other A", "Other B", "Other C", "Other D", "Other E"]);
    let lash = sc
        .add_enchantment_from_oracle(P0, "Thought Lash", THOUGHT_LASH)
        .id();
    sc.with_counter(lash, CounterType::Age, 1);
    let mut runner = sc.build();
    runner.advance_to_upkeep();
    runner.resolve_top();
    assert_eq!(
        runner.state().objects[&lash]
            .counters
            .get(&CounterType::Age)
            .copied(),
        Some(2),
        "reach: the upkeep trigger adds the second age counter"
    );
    assert!(
        matches!(
            runner.state().waiting_for,
            WaitingFor::UnlessPayment { player, .. } if player == P0
        ),
        "reach: P0 is asked to pay the cumulative upkeep; got {:?}",
        runner.state().waiting_for
    );
    (runner, lash)
}

fn library_len(state: &GameState, player: PlayerId) -> usize {
    state
        .players
        .iter()
        .find(|p| p.id == player)
        .unwrap()
        .library
        .len()
}

#[test]
fn thought_lash_unpaid_upkeep_exiles_that_players_library() {
    let (mut runner, lash) = thought_lash_at_upkeep_prompt();
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();

    runner
        .act(GameAction::PayUnlessCost { pay: false })
        .expect("declining the cumulative upkeep is legal");
    runner.advance_until_stack_empty();

    assert_eq!(
        runner.state().objects[&lash].zone,
        Zone::Graveyard,
        "CR 702.24a: unpaid, Thought Lash is sacrificed"
    );
    assert_eq!(
        library_len(runner.state(), P0),
        0,
        "P0 exiles their whole library"
    );
    assert!(
        library
            .iter()
            .all(|id| runner.state().objects[id].zone == Zone::Exile),
        "every card of P0's library is exiled"
    );
    assert_eq!(
        library_len(runner.state(), P1),
        5,
        "the other library is untouched"
    );
}

#[test]
fn thought_lash_paid_upkeep_keeps_the_library() {
    let (mut runner, lash) = thought_lash_at_upkeep_prompt();
    let library: Vec<ObjectId> = runner.state().players[0].library.iter().copied().collect();

    runner
        .act(GameAction::PayUnlessCost { pay: true })
        .expect("paying the cumulative upkeep is legal");
    runner.advance_until_stack_empty();

    assert_eq!(
        runner.state().objects[&lash].zone,
        Zone::Battlefield,
        "paid, Thought Lash stays"
    );
    assert_eq!(
        library_len(runner.state(), P0),
        3,
        "only the two cards paid for the two age counters left the library"
    );
    assert!(
        library[..2]
            .iter()
            .all(|id| runner.state().objects[id].zone == Zone::Exile),
        "the paid cost exiled the top two cards"
    );
    assert_eq!(library_len(runner.state(), P1), 5);
}

const HOPE_OF_GHIRAPUR: &str = "Flying\nSacrifice Hope of Ghirapur: Until your next turn, target player who was dealt combat damage by Hope of Ghirapur this turn can't cast noncreature spells.";

/// P0 controls Hope of Ghirapur in its precombat main; P1 has two Mountains,
/// Shock and a flash creature in hand. Both libraries are seeded.
struct HopeBoard {
    r: GameRunner,
    hope: ObjectId,
    shock: ObjectId,
    flash_bear: ObjectId,
}

fn hope_board() -> HopeBoard {
    let red = ManaCost::Cost {
        shards: vec![ManaCostShard::Red],
        generic: 0,
    };
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::PreCombatMain);
    let hope = sc
        .add_creature(P0, "Hope of Ghirapur", 1, 1)
        .from_oracle_text_with_keywords(&["Flying"], HOPE_OF_GHIRAPUR)
        .id();
    for _ in 0..2 {
        sc.add_basic_land(P1, ManaColor::Red);
    }
    let shock = sc
        .add_spell_to_hand_from_oracle(P1, "Shock", true, "Shock deals 2 damage to any target.")
        .with_mana_cost(red.clone())
        .id();
    let flash_bear = sc
        .add_creature_to_hand_from_oracle(P1, "Probe Flash Bear", 2, 2, "Flash")
        .from_oracle_text_with_keywords(&["Flash"], "Flash")
        .with_mana_cost(red)
        .id();
    for player in [P0, P1] {
        for _ in 0..8 {
            sc.add_card_to_library_top(player, "Probe Library Card");
        }
    }
    HopeBoard {
        r: sc.build(),
        hope,
        shock,
        flash_bear,
    }
}

impl HopeBoard {
    /// Hope attacks P1 alone and deals its combat damage; stop in P0's
    /// postcombat main with P0 holding priority.
    fn connect(&mut self) {
        self.r.advance_to_combat();
        self.r
            .declare_attackers(&[(self.hope, AttackTarget::Player(P1))])
            .expect("legal attack");
        self.pass_until(|s| s.phase == Phase::PostCombatMain && s.active_player == P0);
        assert_eq!(
            life(self.r.state(), P1),
            19,
            "reach: Hope dealt P1 combat damage"
        );
    }

    /// Pass priority until `stop` holds while a player has priority.
    fn pass_until(&mut self, stop: impl Fn(&GameState) -> bool) {
        for _ in 0..200 {
            let state = self.r.state();
            if matches!(state.waiting_for, WaitingFor::Priority { .. }) && stop(state) {
                return;
            }
            match state.waiting_for.clone() {
                WaitingFor::Priority { .. } => {
                    self.r.act(GameAction::PassPriority).expect("pass priority");
                }
                // P1's flash creature could attack on P1's turn; it stays home.
                WaitingFor::DeclareAttackers { .. } => {
                    self.r
                        .act(GameAction::DeclareAttackers {
                            attacks: Vec::new(),
                            bands: Vec::new(),
                        })
                        .expect("no attack");
                }
                other => panic!("unexpected prompt while passing: {other:?}"),
            }
        }
        panic!("the stop condition was never reached");
    }

    /// P0 passes with an empty stack so P1 holds priority in the same step.
    fn hand_priority_to_p1(&mut self) {
        assert!(
            matches!(self.r.state().waiting_for, WaitingFor::Priority { player } if player == P0)
        );
        self.r.act(GameAction::PassPriority).expect("P0 passes");
        assert!(
            matches!(self.r.state().waiting_for, WaitingFor::Priority { player } if player == P1),
            "reach: P1 holds priority; got {:?}",
            self.r.state().waiting_for
        );
    }

    fn p1_shocks_p0(&mut self) -> bool {
        self.r
            .cast(self.shock)
            .target_player(P0)
            .try_resolve()
            .is_ok()
    }
}

#[test]
fn hope_of_ghirapur_stops_noncreature_spells_until_your_next_turn() {
    let mut b = hope_board();
    b.connect();
    b.r.activate(b.hope, 0).target_player(P1).resolve();
    assert_eq!(
        b.r.state().objects[&b.hope].zone,
        Zone::Graveyard,
        "Hope is sacrificed to pay its cost"
    );

    // CR 101.2: P1 can't cast Shock, but a creature spell is still allowed.
    b.hand_priority_to_p1();
    assert!(!b.p1_shocks_p0(), "P1 can't cast a noncreature spell");
    assert_eq!(b.r.state().objects[&b.shock].zone, Zone::Hand);
    b.r.cast(b.flash_bear).resolve();
    assert_eq!(
        b.r.state().objects[&b.flash_bear].zone,
        Zone::Battlefield,
        "a creature spell is not prohibited"
    );

    // CR 611.2a: "until your next turn" holds through P1's whole turn …
    b.pass_until(|s| s.active_player == P1 && s.phase == Phase::PreCombatMain);
    assert!(!b.p1_shocks_p0(), "still prohibited during P1's own turn");

    // … and ends when P0's next turn begins.
    b.pass_until(|s| s.active_player == P0 && s.phase == Phase::Upkeep);
    b.hand_priority_to_p1();
    assert!(b.p1_shocks_p0(), "the prohibition ended at P0's next turn");
    assert_eq!(life(b.r.state(), P0), 18);
}

/// Control: a player Hope has not dealt combat damage to this turn is not a
/// legal target, so the ability can't be activated and Hope stays.
#[test]
fn hope_of_ghirapur_needs_a_player_it_damaged_this_turn() {
    let mut b = hope_board();
    let refused = b.r.act(GameAction::ActivateAbility {
        source_id: b.hope,
        ability_index: 0,
        payment_mode: CastPaymentMode::Auto,
    });
    assert!(
        refused.is_err(),
        "P1 was not dealt combat damage by Hope this turn, so no player is a legal target"
    );
    assert_eq!(b.r.state().objects[&b.hope].zone, Zone::Battlefield);

    b.hand_priority_to_p1();
    assert!(b.p1_shocks_p0(), "with no restriction P1 casts Shock");
}

const CUOMBAJJ_WITCHES: &str = "{T}: This creature deals 1 damage to any target and 1 damage to any target of an opponent's choice.";

fn announcer(state: &GameState) -> PlayerId {
    match &state.waiting_for {
        WaitingFor::TargetSelection { player, .. }
        | WaitingFor::TriggerTargetSelection { player, .. } => *player,
        other => panic!("expected a target prompt, got {other:?}"),
    }
}

fn choose(runner: &mut GameRunner, target: TargetRef) {
    runner
        .act(GameAction::ChooseTarget {
            target: Some(target),
        })
        .expect("legal target");
}

fn damage_on(state: &GameState, id: ObjectId) -> u32 {
    state.objects[&id].damage_marked
}

/// CR 601.2c + CR 115.1: Cuombajj Witches' controller announces the first
/// "any target", an opponent announces the second; both are targets of the
/// controller's ability.
#[test]
fn cuombajj_witches_second_target_is_announced_by_an_opponent() {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::PreCombatMain);
    let witches = sc
        .add_creature_from_oracle(P0, "Cuombajj Witches", 1, 3, CUOMBAJJ_WITCHES)
        .id();
    let own_bear = sc.add_creature(P0, "Own Bear", 2, 2).id();
    let mut runner = sc.build();

    runner
        .act(GameAction::ActivateAbility {
            source_id: witches,
            ability_index: 0,
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the Witches can tap");
    assert_eq!(
        announcer(runner.state()),
        P0,
        "the controller announces the first target"
    );
    choose(&mut runner, TargetRef::Player(P1));
    assert_eq!(
        announcer(runner.state()),
        P1,
        "the opponent announces the target of their choice"
    );
    choose(&mut runner, TargetRef::Object(own_bear));
    runner.advance_until_stack_empty();

    assert_eq!(
        life(runner.state(), P1),
        19,
        "the controller's target took 1"
    );
    assert_eq!(
        damage_on(runner.state(), own_bear),
        1,
        "the opponent aimed the second damage at the controller's creature"
    );
}

const KARPLUSAN_MINOTAUR: &str = "Cumulative upkeep\u{2014}Flip a coin. (At the beginning of your upkeep, put an age counter on this permanent, then sacrifice it unless you pay its upkeep cost for each age counter on it.)\nWhenever you win a coin flip, this creature deals 1 damage to any target.\nWhenever you lose a coin flip, this creature deals 1 damage to any target of an opponent's choice.";

/// Pin the next coin flips' outcomes by reseeding the game RNG.
fn pin_coin_flips(runner: &mut GameRunner, outcomes: &[bool]) {
    let seed = (0..100_000)
        .find(|&seed| {
            let mut rng = GameRng::seed_from_u64(seed);
            outcomes
                .iter()
                .all(|&won| rng.draw(RandomDraw::Outcome).random_bool(0.5) == won)
        })
        .expect("a seed gives the requested coin flips");
    let state = runner.state_mut();
    state.rng_seed = seed;
    state.rng_word_pos = 0;
    state.rng = GameRng::seed_from_u64(seed);
}

/// P0 controls Karplusan Minotaur and a free "Flip a coin." sorcery; P1 has a
/// creature to aim at. The flip is pinned to `won`.
fn karplusan_flip(won: bool) -> (GameRunner, ObjectId, ObjectId) {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::PreCombatMain);
    let minotaur = sc
        .add_creature_from_oracle(P0, "Karplusan Minotaur", 3, 3, KARPLUSAN_MINOTAUR)
        .id();
    let opp_bear = sc.add_creature(P1, "Opp Bear", 2, 2).id();
    let flip = sc
        .add_spell_to_hand_from_oracle(P0, "Probe Flip", false, "Flip a coin.")
        .with_mana_cost(ManaCost::zero())
        .id();
    let mut runner = sc.build();
    pin_coin_flips(&mut runner, &[won]);
    let card_id = runner.state().objects[&flip].card_id;
    runner
        .act(GameAction::CastSpell {
            object_id: flip,
            card_id,
            targets: vec![],
            payment_mode: CastPaymentMode::Auto,
        })
        .expect("the free sorcery casts");
    // Both players pass: the sorcery resolves, the flip triggers Karplusan.
    for _ in 0..4 {
        if matches!(
            runner.state().waiting_for,
            WaitingFor::TriggerTargetSelection { .. } | WaitingFor::TargetSelection { .. }
        ) {
            break;
        }
        runner.act(GameAction::PassPriority).expect("pass");
    }
    assert_eq!(runner.state().objects[&minotaur].zone, Zone::Battlefield);
    (runner, opp_bear, flip)
}

/// CR 603.3d: a won flip — Karplusan's controller announces the
/// damage target.
#[test]
fn karplusan_minotaur_won_flip_controller_aims() {
    let (mut runner, opp_bear, _) = karplusan_flip(true);
    assert_eq!(announcer(runner.state()), P0);
    choose(&mut runner, TargetRef::Object(opp_bear));
    runner.advance_until_stack_empty();
    assert_eq!(damage_on(runner.state(), opp_bear), 1);
    assert_eq!(life(runner.state(), P0), 20);
}

/// CR 603.3d + CR 601.2c: a lost flip — an opponent announces the target of
/// the damage Karplusan deals.
#[test]
fn karplusan_minotaur_lost_flip_opponent_aims() {
    let (mut runner, opp_bear, _) = karplusan_flip(false);
    assert_eq!(
        announcer(runner.state()),
        P1,
        "the opponent chooses the target of the lost-flip damage"
    );
    choose(&mut runner, TargetRef::Player(P0));
    runner.advance_until_stack_empty();
    assert_eq!(life(runner.state(), P0), 19, "the opponent aimed it at P0");
    assert_eq!(damage_on(runner.state(), opp_bear), 0);
}

const CAPTURED_BY_THE_CONSULATE: &str = "Enchant creature you don't control\nEnchanted creature can't attack.\nWhenever an opponent casts a spell, if it has a single target, change the target to enchanted creature if able.";

/// P0's Captured by the Consulate enchants P1's Bear; P1 also has an Elf and
/// one free instant in hand. P1 holds priority in P0's main phase.
struct ConsulateBoard {
    r: GameRunner,
    bear: ObjectId,
    elf: ObjectId,
    spell: ObjectId,
}

fn consulate_board(spell_name: &str, spell_oracle: &str) -> ConsulateBoard {
    let mut sc = GameScenario::new_n_player(2, 37);
    sc.at_phase(Phase::PreCombatMain);
    let aura = sc
        .add_enchantment_from_oracle(P0, "Captured by the Consulate", CAPTURED_BY_THE_CONSULATE)
        .with_subtypes(vec!["Aura"])
        .id();
    let bear = sc.add_creature(P1, "Captured Bear", 2, 2).id();
    let elf = sc.add_creature(P1, "Free Elf", 1, 1).id();
    let spell = sc
        .add_spell_to_hand_from_oracle(P1, spell_name, true, spell_oracle)
        .with_mana_cost(ManaCost::zero())
        .id();
    for player in [P0, P1] {
        for _ in 0..4 {
            sc.add_card_to_library_top(player, "Probe Library Card");
        }
    }
    let mut r = sc.build();
    attach_to(r.state_mut(), aura, bear);
    r.act(GameAction::PassPriority).expect("P0 passes");
    assert!(
        matches!(r.state().waiting_for, WaitingFor::Priority { player } if player == P1),
        "reach: P1 holds priority"
    );
    ConsulateBoard {
        r,
        bear,
        elf,
        spell,
    }
}

/// CR 115.7a: P1's single-target Shock aimed at P0 is moved to the enchanted
/// creature, which takes the damage instead.
#[test]
fn captured_by_the_consulate_redirects_a_single_target_spell() {
    let mut b = consulate_board("Shock", "Shock deals 2 damage to any target.");
    b.r.cast(b.spell).target_player(P0).resolve();
    b.r.advance_until_stack_empty();
    assert_eq!(life(b.r.state(), P0), 20, "the Shock no longer hits P0");
    assert_eq!(
        b.r.state().objects[&b.bear].zone,
        Zone::Graveyard,
        "the enchanted creature took the 2 damage"
    );
}

/// CR 603.4 + CR 115.9a: a spell with two targets doesn't have a single
/// target, so the trigger doesn't fire and both targets stay.
#[test]
fn captured_by_the_consulate_ignores_a_two_target_spell() {
    let mut b = consulate_board(
        "Probe Twin Boost",
        "Target creature gets +1/+1 until end of turn. Target creature gets +1/+1 until end of turn.",
    );
    b.r.cast(b.spell).target_objects(&[b.elf, b.elf]).resolve();
    b.r.advance_until_stack_empty();
    let elf = &b.r.state().objects[&b.elf];
    assert_eq!(
        (elf.power, elf.toughness),
        (Some(3), Some(3)),
        "both boosts hit the Elf"
    );
    let bear = &b.r.state().objects[&b.bear];
    assert_eq!((bear.power, bear.toughness), (Some(2), Some(2)));
}

/// CR 115.7a "if able": when the enchanted creature isn't a legal target for
/// the spell, the target stays unchanged.
#[test]
fn captured_by_the_consulate_keeps_a_target_the_creature_cannot_replace() {
    let mut b = consulate_board("Probe Insight", "Target player draws two cards.");
    let hand_before = b.r.state().players[1].hand.len();
    b.r.cast(b.spell).target_player(P1).resolve();
    b.r.advance_until_stack_empty();
    assert_eq!(
        b.r.state().players[1].hand.len(),
        hand_before + 1,
        "P1 cast the spell (−1) and drew two (+2)"
    );
}
