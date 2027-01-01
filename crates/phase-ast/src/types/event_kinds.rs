use serde::{Deserialize, Serialize};

use super::player::PlayerId;

/// CR 602.2 + CR 605.1a + CR 606.2: Discriminates which kind of activated
/// ability was activated, so "Whenever you activate a loyalty ability"
/// triggers (CR 606.2), "that isn't a mana ability" qualifiers (CR 605.1a), and
/// ordinary activation triggers share the single `GameEvent::AbilityActivated`
/// event family. The three kinds partition activated abilities: CR 605.1a
/// excludes loyalty abilities from being mana abilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum ActivatedAbilityKind {
    /// CR 602.2: An ordinary (non-loyalty, non-mana) activated ability.
    #[default]
    Normal,
    /// CR 606.1 + CR 606.2: A loyalty ability of a planeswalker.
    Loyalty,
    /// CR 605.1a + CR 605.3: An activated mana ability. Activating it follows
    /// CR 602.2 like any other activation, but it resolves immediately without
    /// using the stack (CR 605.3b).
    Mana,
}

impl ActivatedAbilityKind {
    /// CR 606.1 + CR 605.1a: The single classifier of an activated ability's
    /// kind, from the ability definition bound when it was announced. Never
    /// reads live game state, so an ability removed from its source (a granted
    /// ability, a source that left) is still classified as it was activated.
    pub fn of_definition(def: &super::ability::AbilityDefinition) -> Self {
        if def
            .cost
            .as_ref()
            .is_some_and(super::ability::is_loyalty_ability_cost)
        {
            Self::Loyalty
        } else if crate::types::ability::is_mana_ability(def) {
            Self::Mana
        } else {
            Self::Normal
        }
    }

    /// CR 602.5 + CR 606.1: Whether an activation of this kind falls under a
    /// `CantBeActivated` prohibition's ability-kind axis. That axis predates the
    /// `Mana` kind and distinguishes loyalty from non-loyalty abilities, so a
    /// `Normal` requirement means "non-loyalty" and keeps covering mana
    /// abilities. Mana abilities are carved out on the separate
    /// `ActivationExemption::ManaAbilities` axis (CR 605.1a).
    pub fn satisfies_prohibition_kind(self, required: Self) -> bool {
        match required {
            Self::Normal => matches!(self, Self::Normal | Self::Mana),
            Self::Loyalty => self == Self::Loyalty,
            Self::Mana => self == Self::Mana,
        }
    }
}

/// Avatar crossover: The four elemental bending types, tracked per-turn on each player.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BendingType {
    Fire,
    Air,
    Earth,
    Water,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum PlayerActionKind {
    /// A player accepted a resolution-time optional effect.
    AcceptedOptionalEffect,
    SearchedLibrary,
    Scry,
    Surveil,
    CollectEvidence,
    /// CR 701.24a: A player shuffled their library.
    ShuffledLibrary,
    /// CR 701.34a: A player proliferated.
    Proliferate,
    /// CR 701.16a: A player investigated (created a Clue token).
    Investigate,
    /// CR 701.61a: A player foraged by exiling three cards from their graveyard
    /// or sacrificing a Food.
    Forage,
    /// A player completed a draw instruction that delivered at least
    /// one card. Emitted once per settled draw INSTRUCTION (at draw-sequence
    /// completion), not once per card — so a multi-card draw records a single
    /// event. Recorded so "for each opponent who drew a card this way" (Cut a
    /// Deal) resolves via `PlayerFilter::PerformedActionThisWay` — a count over
    /// players, not objects — and so `PlayerActionsThisTurn { Draw }` would count
    /// draw events rather than cards. `player_actions_this_way` (a set) counts the
    /// drawing player once; a draw that delivered no card (empty library, or every
    /// unit replaced away) emits nothing because that player did not draw.
    Draw,
    /// CR 701.9a: A player actually discarded at least one card.
    Discard,
    /// A player chose one or more modes for a spell or ability. The
    /// face-a-dilemma rule (absent from the pinned rules edition) counts one
    /// action per mode-choice announcement, not per mode. CR 700.2a, CR 700.2b,
    /// and CR 700.2e govern who chooses the modes.
    FaceDilemma,
    /// CR 116.2b + CR 702.37e + CR 708.8: A player turned a face-down permanent
    /// face up — by the special action or by a resolving effect ("you turned a
    /// permanent face up this turn", Oblivious Bookworm).
    TurnFaceUp,
    /// CR 116.2h + CR 702.143a: A player foretold a card — exiled it face down
    /// from their hand by the foretell special action ("the first card you
    /// foretell each turn", Ranar the Ever-Watchful).
    Foretell,
    /// CR 702.177b: A player began to activate an exhaust ability (Elvish Refueler).
    ActivateExhaust,
    /// CR 706.1 + CR 706.6 + CR 706.7: A player rolled one die — recorded once
    /// per surviving die (an ignored roll never happened), the planar die
    /// included, so "you've rolled three or more dice this turn" (The Space
    /// Family Goblinson) counts dice, not roll instructions.
    RollDie,
    /// CR 705.1 + CR 705.2: A player flipped a coin, keyed by its result in the
    /// engine's flip vocabulary (`Won` is the coin coming up heads, `Lost` tails),
    /// so "each player whose coin comes up tails" reads the players whose flip of
    /// this resolution came up tails (Goblin Assassin).
    FlippedCoin {
        result: super::ability::CoinFlipResult,
    },
    /// CR 106.12: A player tapped a land for mana — activated a mana ability of
    /// a land whose activation cost includes {T} ("each player who tapped a
    /// land for mana this turn", Desolation). Recorded once per such
    /// activation, from the single `TappedForMana` event it emits.
    TappedLandForMana,
    /// CR 119.4: A player paid an amount of life greater than 0 at a
    /// resolution's "pay any amount of life" instruction. Paying 0 life is no
    /// payment here (CR 119.4b lets a player always pay 0), so "repeat this
    /// process until no one pays life" (Plague of Vermin) reads the players who
    /// paid more than 0 on the pass that just ended.
    PaidLife,
}

impl PlayerActionKind {
    /// CR 608.2c: whether a repeated process's pass performs this action anew —
    /// a pass's predicate reads only that pass's coin flips (Mana Clash) and life
    /// payments (Plague of Vermin), never an earlier pass's.
    pub fn is_per_pass(self) -> bool {
        match self {
            Self::FlippedCoin { .. } | Self::PaidLife => true,
            Self::AcceptedOptionalEffect
            | Self::SearchedLibrary
            | Self::Scry
            | Self::Surveil
            | Self::CollectEvidence
            | Self::ShuffledLibrary
            | Self::Proliferate
            | Self::Investigate
            | Self::Forage
            | Self::Draw
            | Self::Discard
            | Self::FaceDilemma
            | Self::TurnFaceUp
            | Self::Foretell
            | Self::RollDie
            | Self::TappedLandForMana
            | Self::ActivateExhaust => false,
        }
    }
}

/// CR 701.30d: Result of a clash — whether the controller won, lost, or tied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClashResult {
    Won,
    Lost,
    Tied,
}

impl ClashResult {
    /// CR 701.30d: A clash's `result` is stated from the clash controller's
    /// perspective (the player who initiated the clash). Re-express it from
    /// `player`'s perspective, returning `None` if `player` did not participate.
    /// The controller sees `self`; the opponent sees the mirror (Won ⇄ Lost, Tied
    /// unchanged).
    ///
    /// Single source of truth shared by resolution-time "if you won" gating
    /// (`event_outcome_was_won_by_controller`) and trigger MATCHING
    /// (`match_clash`'s `clash_result` gate) so both agree on who won.
    pub fn for_player(
        self,
        clash_controller: PlayerId,
        opponent: PlayerId,
        player: PlayerId,
    ) -> Option<ClashResult> {
        if player == clash_controller {
            Some(self)
        } else if player == opponent {
            Some(match self {
                ClashResult::Won => ClashResult::Lost,
                ClashResult::Lost => ClashResult::Won,
                ClashResult::Tied => ClashResult::Tied,
            })
        } else {
            None
        }
    }
}
