//! The order a layer's effects run in, and how one order turns into another.

use super::Stage;
use super::copies::Key;

/// One effect in a layer: the first of its kind, which every layer has, or a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectId {
    First(Stage),
    Copy(Key),
}

/// An effect in the order they run in, where a subchain follows its holder. One that goes to
/// another subchain, or leaves its own, counts as another node, so it fades even if it stays
/// between the same neighbours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: EffectId,
    /// The effect whose subchain it is in.
    pub holder: Option<EffectId>,
}

impl Node {
    pub fn first(stage: Stage) -> Self {
        Self { id: EffectId::First(stage), holder: None }
    }
}

/// What [`find_moves`] works out for one node.
#[derive(Clone, Copy)]
pub struct Move {
    /// Where the node goes, or None if it goes away.
    place: Option<usize>,
    weight: usize,
    previous: Option<usize>,
    /// Whether the node has to fall silent before the new order can start.
    pub held: bool,
}

/// Finds which nodes of `from` have to move to turn it into `to`, in the order of `from`. The rest
/// already follow each other in the right order. Those that are switched on stay in place where
/// possible, since moving one interrupts it.
pub fn find_moves(from: &[Node], to: &[Node], is_on: impl Fn(Node) -> bool, moves: &mut Vec<Move>) {
    moves.clear();
    // The heaviest run of nodes whose places rise, by the node it ends with.
    let mut last = 0;
    for (end, node) in from.iter().enumerate() {
        let place = to.iter().position(|other| other == node);
        let before = (0..end)
            .filter(|earlier| moves[*earlier].place.is_some() && moves[*earlier].place < place)
            .max_by_key(|earlier| moves[*earlier].weight);
        let own = match place {
            None => 0,
            Some(_) if is_on(*node) => from.len(),
            Some(_) => 1,
        };
        let weight = own + before.map_or(0, |before| moves[before].weight);
        moves.push(Move { place, weight, previous: before, held: true });
        if weight > moves[last].weight {
            last = end;
        }
    }
    let mut kept = Some(last);
    while let Some(index) = kept {
        moves[index].held = moves[index].place.is_none();
        kept = moves[index].previous;
    }
}
