//! Cobertura 02/01, faixa C, bloco mec61: Awesome Presence — o imposto por
//! bloqueador de uma criatura que "can't be blocked unless defending player pays".
//! Cada teste joga a carta pelo motor com o texto Oracle verbatim, em mesa de 3.

use engine::game::combat::AttackTarget;
use engine::game::game_object::AttachTarget;
use engine::game::scenario::{GameRunner, GameScenario, P0, P1};
use engine::types::actions::GameAction;
use engine::types::game_state::WaitingFor;
use engine::types::identifiers::ObjectId;
use engine::types::mana::{ManaCost, ManaType, ManaUnit};
use engine::types::phase::Phase;
use engine::types::player::PlayerId;

const P2: PlayerId = PlayerId(2);

const AWESOME_PRESENCE: &str = "Enchant creature\nEnchanted creature can't be blocked unless defending player pays {3} for each creature they control that's blocking it.";

fn generic(n: u32) -> ManaCost {
    ManaCost::Cost {
        shards: vec![],
        generic: n,
    }
}

fn give_mana(runner: &mut GameRunner, player: PlayerId, n: usize) {
    let pool = &mut runner.state_mut().players[player.0 as usize].mana_pool;
    for _ in 0..n {
        pool.add(ManaUnit::new(
            ManaType::Colorless,
            ObjectId(0),
            false,
            vec![],
        ));
    }
}

struct Board {
    runner: GameRunner,
    enchanted: ObjectId,
    plain: ObjectId,
    blockers: [ObjectId; 3],
}

/// P0 ataca P1 com a criatura encantada e com outra sem a Aura; P1 tem três
/// bloqueadores e P2 assiste.
fn board() -> Board {
    let mut s = GameScenario::new_n_player(3, 11);
    s.at_phase(Phase::PreCombatMain);
    for p in [P0, P1, P2] {
        s.with_library_top(p, &["A", "B", "C", "D", "E"]);
    }
    let presence = s
        .add_enchantment_from_oracle(P0, "Awesome Presence", AWESOME_PRESENCE)
        .with_subtypes(vec!["Aura"])
        .id();
    let enchanted = s.add_creature(P0, "Enchanted Elk", 3, 3).id();
    let plain = s.add_creature(P0, "Plain Ox", 3, 3).id();
    let blockers = ["Wall One", "Wall Two", "Wall Three"].map(|n| s.add_creature(P1, n, 0, 5).id());
    let mut runner = s.build();
    {
        let state = runner.state_mut();
        state.objects.get_mut(&presence).unwrap().attached_to =
            Some(AttachTarget::Object(enchanted));
        state
            .objects
            .get_mut(&enchanted)
            .unwrap()
            .attachments
            .push(presence);
        state.layers_dirty.mark_full();
    }
    while !matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareAttackers { .. }
    ) {
        runner.act(GameAction::PassPriority).expect("pass");
    }
    runner
        .declare_attackers(&[
            (enchanted, AttackTarget::Player(P1)),
            (plain, AttackTarget::Player(P1)),
        ])
        .expect("attack");
    while !matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) {
        runner.act(GameAction::PassPriority).expect("pass");
    }
    Board {
        runner,
        enchanted,
        plain,
        blockers,
    }
}

fn blocks_of(runner: &GameRunner, attacker: ObjectId) -> usize {
    runner.state().combat.as_ref().map_or(0, |combat| {
        combat
            .blocker_to_attacker
            .values()
            .filter(|attackers| attackers.contains(&attacker))
            .count()
    })
}

/// CR 509.1d + CR 118.12a: dois bloqueadores na criatura encantada custam {3}
/// cada; o que bloqueia a outra criatura não paga nada. Pago, o bloqueio fica.
#[test]
fn awesome_presence_charges_three_for_each_blocker_of_the_enchanted_creature() {
    let Board {
        mut runner,
        enchanted,
        plain,
        blockers,
    } = board();
    give_mana(&mut runner, P1, 6);
    runner
        .declare_blockers(&[
            (blockers[0], enchanted),
            (blockers[1], enchanted),
            (blockers[2], plain),
        ])
        .expect("blocks");
    let WaitingFor::CombatTaxPayment {
        player,
        total_cost,
        per_creature,
        ..
    } = runner.state().waiting_for.clone()
    else {
        panic!("expected the tax: {:?}", runner.state().waiting_for)
    };
    assert_eq!(player, P1);
    assert_eq!(total_cost, generic(6));
    let mut taxed: Vec<_> = per_creature.iter().map(|(id, _)| *id).collect();
    taxed.sort();
    let mut expected = vec![blockers[0], blockers[1]];
    expected.sort();
    assert_eq!(
        taxed, expected,
        "only the enchanted creature's blockers pay"
    );
    runner
        .act(GameAction::PayCombatTax { accept: true })
        .expect("pays");
    assert_eq!(blocks_of(&runner, enchanted), 2);
    assert_eq!(blocks_of(&runner, plain), 1);
    assert_eq!(
        runner.state().players[1].mana_pool.total(),
        0,
        "the {{6}} was spent"
    );
}

/// CR 509.1d: recusado o imposto, a criatura encantada não é bloqueada.
#[test]
fn awesome_presence_unpaid_leaves_the_enchanted_creature_unblocked() {
    let Board {
        mut runner,
        enchanted,
        plain,
        blockers,
    } = board();
    runner
        .declare_blockers(&[(blockers[0], enchanted), (blockers[2], plain)])
        .expect("blocks");
    assert!(matches!(
        runner.state().waiting_for,
        WaitingFor::CombatTaxPayment { .. }
    ));
    runner
        .act(GameAction::PayCombatTax { accept: false })
        .expect("declines");
    if matches!(
        runner.state().waiting_for,
        WaitingFor::DeclareBlockers { .. }
    ) {
        runner
            .declare_blockers(&[(blockers[2], plain)])
            .expect("blocks again");
    }
    assert_eq!(blocks_of(&runner, enchanted), 0);
    assert_eq!(blocks_of(&runner, plain), 1);
}

/// Controle: bloquear só a criatura sem a Aura não pede imposto.
#[test]
fn awesome_presence_leaves_other_attackers_free_to_block() {
    let Board {
        mut runner,
        plain,
        blockers,
        ..
    } = board();
    runner
        .declare_blockers(&[(blockers[0], plain), (blockers[1], plain)])
        .expect("blocks");
    assert!(
        !matches!(
            runner.state().waiting_for,
            WaitingFor::CombatTaxPayment { .. }
        ),
        "no tax for blocking a creature without the Aura"
    );
    assert_eq!(blocks_of(&runner, plain), 2);
}
