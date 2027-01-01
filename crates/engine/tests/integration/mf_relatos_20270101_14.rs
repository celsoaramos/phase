//! Relatos da mesa de 01/01/2027 (rodada das 14h UTC).

use engine::game::combat::AttackTarget;
use engine::game::effects::attach::attach_to;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::identifiers::ObjectId;
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const ASHMOUTH_HOUND: &str = "First strike\nWhenever this creature blocks or becomes blocked by a creature, this creature deals 1 damage to that creature.";
const FLAILING_DRAKE: &str = "Flying\nWhenever this creature blocks or becomes blocked by a creature, that creature gets +1/+1 until end of turn.";
const SAWTOOTH_OGRE: &str = "Whenever this creature blocks or becomes blocked by a creature, this creature deals 1 damage to that creature at end of combat.";
const MEGLONOTH: &str = "Vigilance, trample\nWhenever this creature blocks a creature, this creature deals damage to that creature's controller equal to this creature's power.";
const ASSEMBLED_ALPHAS: &str = "Whenever this creature blocks or becomes blocked by a creature, this creature deals 3 damage to that creature and 3 damage to that creature's controller.";
const SHIELD_OF_THE_RIGHTEOUS: &str = "Equipped creature gets +0/+2 and has vigilance.\nWhenever equipped creature blocks a creature, that creature doesn't untap during its controller's next untap step.\nEquip {2}";
const BARROW_BLADE: &str = "Equipped creature gets +1/+1.\nWhenever equipped creature blocks or becomes blocked by a creature, that creature loses all abilities until end of turn.\nEquip {1}";
const MAMMOTH_HARNESS: &str = "Enchant creature\nEnchanted creature loses flying.\nWhenever enchanted creature blocks or becomes blocked by a creature, the other creature gains first strike until end of turn.";
const CARNAGE_GLADIATOR: &str =
    "Whenever a creature blocks, that creature's controller loses 1 life.";
const WALL_OF_FROST: &str = "Defender\nWhenever this creature blocks a creature, that creature doesn't untap during its controller's next untap step.";

/// Passa a vez, sem ataques, até a manutenção de `player` num turno depois do atual.
fn to_next_upkeep_of(runner: &mut GameRunner, player: PlayerId) {
    let from = runner.state().turn_number;
    for _ in 0..200 {
        let state = runner.state();
        if state.phase == Phase::Upkeep && state.active_player == player && state.turn_number > from
        {
            return;
        }
        let action = match runner.waiting_for_kind() {
            "DeclareAttackers" => GameAction::DeclareAttackers {
                attacks: vec![],
                bands: vec![],
            },
            "DeclareBlockers" => GameAction::DeclareBlockers {
                assignments: vec![],
            },
            _ => GameAction::PassPriority,
        };
        runner.act(action).expect("the turn goes on");
    }
    panic!("did not reach the upkeep of {player:?}");
}

fn wall_board() -> (GameRunner, ObjectId, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let elite = scenario.add_creature(P0, "Dwynen's Elite", 2, 2).id();
    let visionary = scenario.add_creature(P0, "Elvish Visionary", 1, 1).id();
    let wall = {
        let mut b = scenario.add_creature(P1, "Wall of Frost", 0, 7);
        b.from_oracle_text(WALL_OF_FROST);
        b.id()
    };
    (scenario.build(), elite, visionary, wall)
}

/// Relato abcf4c83 (CR 502.3): a criatura bloqueada segue virada no próximo desvirar do
/// controlador DELA; a que não foi bloqueada desvira; e no turno seguinte as duas desviram.
#[test]
fn wall_of_frost_keeps_the_blocked_attacker_tapped_for_one_untap_step() {
    let (mut runner, elite, visionary, wall) = wall_board();
    runner.advance_to_combat();
    runner
        .declare_attackers(&[
            (elite, AttackTarget::Player(P1)),
            (visionary, AttackTarget::Player(P1)),
        ])
        .expect("attack");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("to blocks");
    }
    runner
        .declare_blockers(&[(wall, elite)])
        .expect("the wall blocks");

    to_next_upkeep_of(&mut runner, P0);
    let tapped = |runner: &GameRunner, id: ObjectId| runner.state().objects[&id].tapped;
    assert!(
        tapped(&runner, elite),
        "the blocked attacker must not untap"
    );
    assert!(
        !tapped(&runner, visionary),
        "the unblocked attacker untaps as usual"
    );
    assert!(!tapped(&runner, wall));

    to_next_upkeep_of(&mut runner, P0);
    assert!(!tapped(&runner, elite), "only one untap step is affected");
}

/// `attacker` (P0) ataca e `blocker` (P1) bloqueia; para com os gatilhos ainda na pilha.
fn block(runner: &mut GameRunner, attacker: ObjectId, blocker: ObjectId) {
    runner.advance_to_combat();
    runner
        .declare_attackers(&[(attacker, AttackTarget::Player(P1))])
        .expect("attack");
    for _ in 0..8 {
        if runner.waiting_for_kind() == "DeclareBlockers" {
            break;
        }
        runner.act(GameAction::PassPriority).expect("to blocks");
    }
    runner
        .declare_blockers(&[(blocker, attacker)])
        .expect("block");
}

/// Resolve a pilha sem sair do passo de bloqueadores.
fn resolve_stack(runner: &mut GameRunner) {
    for _ in 0..10 {
        if runner.state().stack.is_empty() {
            return;
        }
        runner.act(GameAction::PassPriority).expect("resolve");
    }
    panic!("the stack did not empty");
}

/// P0 tem `mine`, P1 tem `theirs` (texto Oracle vazio = criatura sem habilidade).
fn duel(
    mine: (&str, i32, i32, &str),
    theirs: (&str, i32, i32, &str),
) -> (GameRunner, ObjectId, ObjectId) {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let mut ids = Vec::new();
    for (player, (name, power, toughness, text)) in [(P0, mine), (P1, theirs)] {
        let mut b = scenario.add_creature(player, name, power, toughness);
        if !text.is_empty() {
            b.from_oracle_text(text);
        }
        ids.push(b.id());
    }
    (scenario.build(), ids[0], ids[1])
}

fn marked(runner: &GameRunner, id: ObjectId) -> u32 {
    runner.state().objects[&id].damage_marked
}

/// "That creature" é a OUTRA criatura do combate, dos dois lados do bloqueio (CR 509.3d).
#[test]
fn block_damage_hits_the_other_creature_on_either_side() {
    let (mut runner, bear, hound) =
        duel(("Bear", 2, 6, ""), ("Ashmouth Hound", 2, 6, ASHMOUTH_HOUND));
    block(&mut runner, bear, hound);
    resolve_stack(&mut runner);
    assert_eq!((marked(&runner, bear), marked(&runner, hound)), (1, 0));

    let (mut runner, hound, bear) =
        duel(("Ashmouth Hound", 2, 6, ASHMOUTH_HOUND), ("Bear", 2, 6, ""));
    block(&mut runner, hound, bear);
    resolve_stack(&mut runner);
    assert_eq!((marked(&runner, bear), marked(&runner, hound)), (1, 0));
}

#[test]
fn block_pump_reaches_the_blocked_attacker() {
    let (mut runner, bear, drake) =
        duel(("Bear", 2, 2, ""), ("Flailing Drake", 2, 3, FLAILING_DRAKE));
    block(&mut runner, bear, drake);
    resolve_stack(&mut runner);
    let power = |id: ObjectId| runner.state().objects[&id].power;
    assert_eq!((power(bear), power(drake)), (Some(3), Some(2)));

    let (mut runner, drake, bear) = duel(
        ("Flailing Drake", 2, 3, FLAILING_DRAKE),
        ("Bear", 2, 2, "Flying"),
    );
    block(&mut runner, drake, bear);
    resolve_stack(&mut runner);
    let power = |id: ObjectId| runner.state().objects[&id].power;
    assert_eq!((power(bear), power(drake)), (Some(3), Some(2)));
}

#[test]
fn end_of_combat_block_damage_reaches_the_blocked_attacker() {
    let (mut runner, bear, ogre) = duel(("Bear", 0, 6, ""), ("Sawtooth Ogre", 0, 6, SAWTOOTH_OGRE));
    block(&mut runner, bear, ogre);
    for _ in 0..30 {
        if runner.state().phase == Phase::PostCombatMain {
            break;
        }
        runner
            .act(GameAction::PassPriority)
            .expect("combat goes on");
    }
    assert_eq!((marked(&runner, bear), marked(&runner, ogre)), (1, 0));
}

/// "That creature's controller" também é o do atacante bloqueado (Meglonoth, Assembled Alphas).
#[test]
fn block_damage_to_that_creatures_controller_hits_the_attacking_player() {
    let (mut runner, bear, meglonoth) = duel(("Bear", 2, 2, ""), ("Meglonoth", 6, 6, MEGLONOTH));
    let before = (runner.life(P0), runner.life(P1));
    block(&mut runner, bear, meglonoth);
    resolve_stack(&mut runner);
    assert_eq!((runner.life(P0), runner.life(P1)), (before.0 - 6, before.1));

    for alphas_attack in [false, true] {
        let alphas = ("Assembled Alphas", 5, 9, ASSEMBLED_ALPHAS);
        let bear = ("Bear", 2, 9, "");
        let (mut runner, mine, theirs) = if alphas_attack {
            duel(alphas, bear)
        } else {
            duel(bear, alphas)
        };
        let before = (runner.life(P0), runner.life(P1));
        block(&mut runner, mine, theirs);
        resolve_stack(&mut runner);
        let (bear, alphas, lost) = if alphas_attack {
            (theirs, mine, (0, 3))
        } else {
            (mine, theirs, (3, 0))
        };
        assert_eq!((marked(&runner, bear), marked(&runner, alphas)), (3, 0));
        assert_eq!(
            (before.0 - runner.life(P0), before.1 - runner.life(P1)),
            lost
        );
    }
}

/// Com Equipamento a fonte não é o bloqueador: quem fica virado é o atacante.
#[test]
fn equipped_blocker_keeps_the_attacker_tapped() {
    let mut scenario = GameScenario::new();
    scenario.at_phase(Phase::PreCombatMain);
    for player in [P0, P1] {
        scenario.with_library_top(player, &["Plains"; 12]);
    }
    let bear = scenario.add_creature(P0, "Bear", 2, 2).id();
    let knight = scenario.add_creature(P1, "Knight", 1, 4).id();
    let shield = {
        let mut b = scenario.add_creature(P1, "Shield of the Righteous", 0, 0);
        b.as_artifact().with_subtypes(vec!["Equipment"]);
        b.from_oracle_text(SHIELD_OF_THE_RIGHTEOUS);
        b.id()
    };
    let mut runner = scenario.build();
    attach_to(runner.state_mut(), shield, knight);
    block(&mut runner, bear, knight);
    to_next_upkeep_of(&mut runner, P0);
    assert!(runner.state().objects[&bear].tapped);
}

/// Barrow-Blade: quem perde as habilidades é a outra criatura, dos dois lados do bloqueio.
#[test]
fn equipped_creature_on_either_side_names_its_block_partner() {
    for equipped_attacks in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let mine = scenario.add_creature(P0, "Mine", 2, 2).vigilance().id();
        let theirs = scenario.add_creature(P1, "Theirs", 2, 2).vigilance().id();
        let (owner, host, partner) = if equipped_attacks {
            (P0, mine, theirs)
        } else {
            (P1, theirs, mine)
        };
        let blade = {
            let mut b = scenario.add_creature(owner, "Barrow-Blade", 0, 0);
            b.as_artifact().with_subtypes(vec!["Equipment"]);
            b.from_oracle_text(BARROW_BLADE);
            b.id()
        };
        let mut runner = scenario.build();
        attach_to(runner.state_mut(), blade, host);
        block(&mut runner, mine, theirs);
        resolve_stack(&mut runner);
        let keywords = |id: ObjectId| runner.state().objects[&id].keywords.len();
        assert_eq!((keywords(host), keywords(partner)), (1, 0));
    }
}

/// Controle: sem "blocks a creature", "that creature" é quem bloqueou.
#[test]
fn bare_block_trigger_still_names_the_blocker() {
    let (mut runner, bear, gladiator) = duel(
        ("Bear", 2, 2, ""),
        ("Carnage Gladiator", 4, 2, CARNAGE_GLADIATOR),
    );
    let before = (runner.life(P0), runner.life(P1));
    block(&mut runner, bear, gladiator);
    resolve_stack(&mut runner);
    assert_eq!((runner.life(P0), runner.life(P1)), (before.0, before.1 - 1));
}

/// Mammoth Harness: "the other creature" ganha iniciativa, nunca a encantada.
#[test]
fn enchanted_creature_on_either_side_gives_first_strike_to_the_other() {
    for host_attacks in [false, true] {
        let mut scenario = GameScenario::new();
        scenario.at_phase(Phase::PreCombatMain);
        let mine = scenario.add_creature(P0, "Mine", 2, 2).id();
        let theirs = scenario.add_creature(P1, "Theirs", 2, 2).id();
        let (host, other) = if host_attacks {
            (mine, theirs)
        } else {
            (theirs, mine)
        };
        let harness = {
            let mut b = scenario.add_creature(P0, "Mammoth Harness", 0, 0);
            b.as_enchantment().with_subtypes(vec!["Aura"]);
            b.from_oracle_text(MAMMOTH_HARNESS);
            b.id()
        };
        let mut runner = scenario.build();
        attach_to(runner.state_mut(), harness, host);
        block(&mut runner, mine, theirs);
        resolve_stack(&mut runner);
        let keywords = |id: ObjectId| runner.state().objects[&id].keywords.len();
        assert_eq!((keywords(host), keywords(other)), (0, 1));
    }
}
